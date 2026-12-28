// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cable/v2_authenticator.{h,cc}`.
//!
//! The C++ runs callbacks from Mojo, timers and the platform. Here nothing is
//! run from inside a call. The tunnel and processor methods return the
//! `TunnelOutput` or `Output` values that the C++ would have sent, and the
//! caller makes the platform calls, the WebSocket calls and the BLE advert.
//! See the crate documentation for what is not ported.

use std::collections::BTreeSet;
use std::marker::PhantomData;

use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value as CborValue};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s2::keypair::KeyLibrary;
use device_fido_cable_3::eid;
use device_fido_cable_3::handshake::{
    self, calculate_pairing_signature, derive, identity_key, Crypter, DerivedValueType,
    HandshakeHash,
};
use device_fido_cable_3::traits::{Crypto, NoiseState};
use device_fido_cable_3::tunnel_server::{self, to_known_domain_id};
use device_fido_cable_3::websocket_adapter::{AdapterEvent, TunnelResult};
use device_fido_s1::cable_v2_constants::{Feature, MessageType, PayloadType, TUNNEL_SERVER};
use device_fido_s1::fido_constants::{
    CtapDeviceResponseCode, CtapRequestCommand, CABLE_WEB_SOCKET_PROTOCOL,
};
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use third_party_api::crypto::SecureRandom;

/// `kPaddingTarget`: the expected plaintext size of the update message.
const PADDING_TARGET: usize = 512;
/// `kAaguidLength`.
const AAGUID_LENGTH: usize = 16;
/// `kPairingIDSize`.
const PAIRING_ID_SIZE: usize = 8;
/// `kRootSecretSize`.
const ROOT_SECRET_SIZE: usize = 32;
/// `kPSKSize`.
const PSK_SIZE: usize = 32;
/// `kEIDKeySize`.
const EID_KEY_SIZE: usize = 64;
/// `kTunnelIdSize`.
const TUNNEL_ID_SIZE: usize = 16;
/// `kClientNonceSize`.
const CLIENT_NONCE_SIZE: usize = 16;
/// `kRoutingIdSize`.
const ROUTING_ID_SIZE: usize = 3;
/// `kNonceSize`.
const NONCE_SIZE: usize = 10;
/// `kP256X962Length`.
const P256_X962_LENGTH: usize = 65;
/// `kAdvertSize`.
const ADVERT_SIZE: usize = 20;

/// `Platform::Status`. The values match `CableAuthenticatorUI.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    TunnelServerConnect = 1,
    HandshakeComplete = 2,
    RequestReceived = 3,
    CtapError = 4,
    FirstTransactionDone = 5,
}

/// `Platform::Error`. The values match `CableAuthenticatorUI.java`. Zero is
/// not an error there, so it is not a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnexpectedEof = 100,
    TunnelServerConnectFailed = 101,
    HandshakeFailed = 102,
    DecryptFailure = 103,
    InvalidCbor = 104,
    InvalidCtap = 105,
    UnknownCommand = 106,
    InternalError = 107,
    ServerLinkWrongLength = 108,
    ServerLinkNotOnCurve = 109,
    NoScreenlock = 110,
    NoBluetoothPermission = 111,
    QrUriError = 112,
    EofWhileProcessing = 113,
    AuthenticatorSelectionReceived = 114,
    DiscoverableCredentialsRequest = 115,
    InvalidJson = 116,
}

/// `Transport::Update`. `Disconnected` is `Transport::Disconnected::kDisconnected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// A message from the peer.
    Message(PayloadType, Vec<u8>),
    /// `Platform::Error` reported by the transport.
    Failure(Error),
    /// `Platform::Status` reported by the transport.
    Status(Status),
    /// `Transport::Disconnected`.
    Disconnected,
}

/// What a `TunnelTransport` asks the caller to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelOutput {
    /// `update_callback_.Run`: the update goes to the processor.
    Update(Update),
    /// `websocket_client_->Write`: send these bytes as a WebSocket message.
    Frame(Vec<u8>),
    /// `platform_->SendBLEAdvert`: advertise this payload. Dropping the
    /// advert stops it, so the caller keeps it while it is needed.
    Advertise([u8; ADVERT_SIZE]),
}

/// What a processor asks the caller to do.
pub enum Output<K> {
    /// `transport_->Write`.
    Write(PayloadType, Vec<u8>),
    /// `platform_->OnStatus`.
    Status(Status),
    /// `platform_->OnCompleted`.
    Completed(Option<Error>),
    /// `platform_->MakeCredential`. The response comes back through
    /// `Ctap2Processor::on_make_credential_response`.
    MakeCredential {
        request: Box<CtapMakeCredentialRequest<K>>,
        was_discoverable_credential_request: bool,
    },
    /// `platform_->GetAssertion`. The response comes back through
    /// `Ctap2Processor::on_get_assertion_response`.
    GetAssertion {
        request: Box<CtapGetAssertionRequest>,
        was_empty_allowlist_request: bool,
    },
}

/// `BuildGetInfoResponse`: the CBOR-encoded getInfo response, or `None` if it
/// cannot be encoded.
pub fn build_get_info_response() -> Option<Vec<u8>> {
    let versions = CborValue::Array(vec![
        CborValue::String("FIDO_2_0".to_string()),
        CborValue::String("FIDO_2_1".to_string()),
    ]);
    let mut options = MapValue::new();
    // This code only runs when a screen lock is configured, so `uv` is true.
    options.insert(CborValue::String("uv".to_string()), CborValue::Bool(true));
    options.insert(CborValue::String("rk".to_string()), CborValue::Bool(true));
    let transports = CborValue::Array(
        ["cable", "hybrid", "internal"]
            .into_iter()
            .map(|t| CborValue::String(t.to_string()))
            .collect(),
    );
    let extensions = CborValue::Array(vec![CborValue::String("prf".to_string())]);
    let mut response_map = MapValue::new();
    response_map.insert(CborValue::Integer(1), versions);
    response_map.insert(CborValue::Integer(2), extensions);
    response_map.insert(
        CborValue::Integer(3),
        CborValue::ByteString(vec![0u8; AAGUID_LENGTH]),
    );
    response_map.insert(CborValue::Integer(4), CborValue::Map(options));
    response_map.insert(CborValue::Integer(9), transports);
    encode(&CborValue::Map(response_map))
}

/// `RandomNonce`.
pub fn random_nonce<R: SecureRandom>(rng: &R) -> [u8; NONCE_SIZE] {
    let mut ret = [0u8; NONCE_SIZE];
    rng.fill(&mut ret);
    ret
}

/// `ToCBOR` for the feature set: an array of the feature names, sorted.
pub fn features_to_cbor(features: &BTreeSet<Feature>) -> CborValue {
    let mut names: Vec<&str> = features
        .iter()
        .map(|feature| match feature {
            Feature::Ctap => "ctap",
            Feature::DigitialIdentities => "dc",
        })
        .collect();
    names.sort_unstable();
    CborValue::Array(
        names
            .into_iter()
            .map(|name| CborValue::String(name.to_string()))
            .collect(),
    )
}

/// Encodes a value as CBOR, as `cbor::Writer::Write` with the default depth.
fn encode(value: &CborValue) -> Option<Vec<u8>> {
    value.visit(|view| Writer::write(view, DEFAULT_MAX_NESTING_DEPTH))
}

/// `DerivePairedSecret`. A contact ID, if any, is used to derive a secret from
/// the root secret first, so that the paired secret changes after an unlink.
pub fn derive_paired_secret<C: Crypto>(
    crypto: &C,
    root_secret: &[u8; ROOT_SECRET_SIZE],
    contact_id: Option<&[u8]>,
    pairing_id: &[u8; PAIRING_ID_SIZE],
) -> [u8; 32] {
    let per_contact_id_secret: [u8; ROOT_SECRET_SIZE];
    let secret: &[u8] = match contact_id {
        Some(contact_id) => {
            per_contact_id_secret = derive::<C, ROOT_SECRET_SIZE>(
                crypto,
                root_secret,
                contact_id,
                DerivedValueType::PerContactIdSecret,
            );
            &per_contact_id_secret
        }
        None => root_secret,
    };
    derive::<C, 32>(crypto, secret, pairing_id, DerivedValueType::PairedSecret)
}

/// `PairingDataGenerator`. Makes the linking information that is sent after a
/// handshake, if there is a contact ID.
#[derive(Clone, Debug)]
pub struct PairingDataGenerator {
    root_secret: [u8; ROOT_SECRET_SIZE],
    name: String,
    contact_id: Option<Vec<u8>>,
}

impl PairingDataGenerator {
    /// The constructor. `GetClosure` in the C++ wraps this.
    pub fn new(
        root_secret: [u8; ROOT_SECRET_SIZE],
        name: &str,
        contact_id: Option<Vec<u8>>,
    ) -> Self {
        Self {
            root_secret,
            name: name.to_string(),
            contact_id,
        }
    }

    /// `Generate`. Returns `None` if there is no contact ID, or if the
    /// signature or identity key cannot be made (the C++ CHECK-fails there).
    pub fn generate<C: Crypto, R: SecureRandom>(
        &self,
        crypto: &C,
        rng: &R,
        peer_public_key_x962: &[u8; P256_X962_LENGTH],
        handshake_hash: &HandshakeHash,
    ) -> Option<CborValue> {
        let contact_id = self.contact_id.as_ref()?;
        let mut pairing_id = [0u8; PAIRING_ID_SIZE];
        rng.fill(&mut pairing_id);
        let paired_secret =
            derive_paired_secret(crypto, &self.root_secret, Some(contact_id), &pairing_id);

        let identity = identity_key(crypto, &self.root_secret)?;
        let public_key = crypto.p256_public_uncompressed(&identity);
        let signature =
            calculate_pairing_signature(crypto, &identity, peer_public_key_x962, handshake_hash)?;

        let mut map = MapValue::new();
        map.insert(
            CborValue::Integer(1),
            CborValue::ByteString(contact_id.clone()),
        );
        map.insert(
            CborValue::Integer(2),
            CborValue::ByteString(pairing_id.to_vec()),
        );
        map.insert(
            CborValue::Integer(3),
            CborValue::ByteString(paired_secret.to_vec()),
        );
        map.insert(
            CborValue::Integer(4),
            CborValue::ByteString(public_key.to_vec()),
        );
        map.insert(CborValue::Integer(5), CborValue::String(self.name.clone()));
        map.insert(CborValue::Integer(6), CborValue::ByteString(signature));
        Some(CborValue::Map(map))
    }
}

/// The state of a `TunnelTransport`. `kNone` is only seen during construction,
/// so it has no variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Connecting,
    ConnectingPaired,
    Connected,
    ConnectedPaired,
    Ready,
}

/// `TunnelTransport`: a transport that uses a WebSocket to a tunnel server, and
/// BLE adverts to show proximity. This is the sans-IO form. The caller opens
/// the WebSocket from `start_reading`, feeds the adapter's events back with
/// `on_adapter_event`, and sends the frames and adverts it returns.
pub struct TunnelTransport<C: Crypto, N: NoiseState, R: SecureRandom> {
    crypto: C,
    rng: R,
    state: State,
    tunnel_id: [u8; TUNNEL_ID_SIZE],
    eid_key: [u8; EID_KEY_SIZE],
    /// `peer_identity_`. Set only for a fresh (QR) connection.
    peer_identity: Option<[u8; P256_X962_LENGTH]>,
    psk: [u8; PSK_SIZE],
    secret: Vec<u8>,
    /// `generate_pairing_data_`. `None` means no pairing data.
    pairing: Option<PairingDataGenerator>,
    features: BTreeSet<Feature>,
    local_identity: Option<C::Key>,
    /// `target_`. `None` if the URL could not be formed.
    target: Option<String>,
    crypter: Option<Crypter>,
    first_message: bool,
    _noise: PhantomData<N>,
}

impl<C: Crypto, N: NoiseState, R: SecureRandom> TunnelTransport<C, N, R> {
    /// The constructor for a fresh connection, from a QR code. The `secret` is
    /// the QR secret.
    pub fn new_fresh(
        crypto: C,
        rng: R,
        secret: &[u8],
        peer_identity: [u8; P256_X962_LENGTH],
        pairing: Option<PairingDataGenerator>,
        features: BTreeSet<Feature>,
    ) -> Self {
        let tunnel_id =
            derive::<C, TUNNEL_ID_SIZE>(&crypto, secret, &[], DerivedValueType::TunnelId);
        let eid_key = derive::<C, EID_KEY_SIZE>(&crypto, secret, &[], DerivedValueType::EidKey);
        let target = to_known_domain_id(TUNNEL_SERVER.value())
            .and_then(|domain| tunnel_server::get_new_tunnel_url(&crypto, domain, &tunnel_id));
        Self {
            crypto,
            rng,
            state: State::Connecting,
            tunnel_id,
            eid_key,
            peer_identity: Some(peer_identity),
            psk: [0u8; PSK_SIZE],
            secret: secret.to_vec(),
            pairing,
            features,
            local_identity: None,
            target,
            crypter: None,
            first_message: true,
            _noise: PhantomData,
        }
    }

    /// The constructor for a paired connection, from FCM. The `secret` is the
    /// paired secret.
    #[allow(clippy::too_many_arguments)]
    pub fn new_paired(
        crypto: C,
        rng: R,
        secret: &[u8],
        client_nonce: &[u8; CLIENT_NONCE_SIZE],
        routing_id: [u8; ROUTING_ID_SIZE],
        tunnel_id: [u8; TUNNEL_ID_SIZE],
        local_identity: Option<C::Key>,
    ) -> Self {
        let eid_key =
            derive::<C, EID_KEY_SIZE>(&crypto, secret, client_nonce, DerivedValueType::EidKey);
        let target = to_known_domain_id(TUNNEL_SERVER.value()).and_then(|domain| {
            tunnel_server::get_connect_url(&crypto, domain, &routing_id, &tunnel_id)
        });
        Self {
            crypto,
            rng,
            state: State::ConnectingPaired,
            tunnel_id,
            eid_key,
            peer_identity: None,
            psk: [0u8; PSK_SIZE],
            secret: secret.to_vec(),
            pairing: None,
            features: BTreeSet::from([Feature::Ctap]),
            local_identity,
            target,
            crypter: None,
            first_message: true,
            _noise: PhantomData,
        }
    }

    /// The tunnel ID, derived from the secret.
    pub fn tunnel_id(&self) -> &[u8; TUNNEL_ID_SIZE] {
        &self.tunnel_id
    }

    /// `StartReading`. Returns the URL that the caller must open as a WebSocket
    /// with the `CABLE_WEB_SOCKET_PROTOCOL` subprotocol, or `None` if the URL
    /// could not be formed. The C++ waits 250ms before it opens the socket;
    /// that delay is the caller's job.
    pub fn start_reading(&mut self) -> Option<String> {
        self.target.clone()
    }

    /// The subprotocol to request, `kCableWebSocketProtocol`.
    pub fn websocket_protocol() -> &'static str {
        CABLE_WEB_SOCKET_PROTOCOL
    }

    /// `Write`. Encrypts a message and returns the frame to send, or `None` if
    /// the transport is not ready or encryption fails.
    pub fn write(&mut self, payload_type: PayloadType, data: Vec<u8>) -> Option<Vec<u8>> {
        if self.state != State::Ready {
            return None;
        }
        let mut data = data;
        let type_byte = match payload_type {
            PayloadType::Ctap => MessageType::Ctap as u8,
            PayloadType::Json => MessageType::Json as u8,
        };
        data.insert(0, type_byte);
        let crypter = self.crypter.as_mut()?;
        if !crypter.encrypt(&self.crypto, &mut data) {
            return None;
        }
        Some(data)
    }

    /// Handles one event from the WebSocket adapter.
    pub fn on_adapter_event(&mut self, event: AdapterEvent) -> Vec<TunnelOutput> {
        match event {
            AdapterEvent::TunnelReady {
                result, routing_id, ..
            } => self.on_tunnel_ready(result, routing_id),
            AdapterEvent::Message(message) => self.on_tunnel_data(Some(&message)),
            AdapterEvent::Closed => self.on_tunnel_data(None),
            AdapterEvent::ResumeFrames => Vec::new(),
        }
    }

    /// `OnTunnelReady`.
    fn on_tunnel_ready(
        &mut self,
        result: TunnelResult,
        routing_id: Option<[u8; ROUTING_ID_SIZE]>,
    ) -> Vec<TunnelOutput> {
        let failed = vec![TunnelOutput::Update(Update::Failure(
            Error::TunnelServerConnectFailed,
        ))];
        let routing_id = match (result, self.state, routing_id) {
            (TunnelResult::Ok, State::Connecting, Some(routing_id)) => Some(routing_id),
            (TunnelResult::Ok, State::ConnectingPaired, _) => None,
            // The C++ also fails when a fresh connection gets no routing ID.
            _ => return failed,
        };

        let plaintext_eid: [u8; 16] = if let Some(routing_id) = routing_id {
            let Some(domain) = to_known_domain_id(TUNNEL_SERVER.value()) else {
                return vec![TunnelOutput::Update(Update::Failure(Error::InternalError))];
            };
            let components = eid::Components {
                tunnel_server_domain: domain,
                routing_id,
                nonce: random_nonce(&self.rng),
            };
            self.state = State::Connected;
            eid::from_components(&components)
        } else {
            let mut eid = [0u8; 16];
            self.rng.fill(&mut eid);
            // The first byte is reserved so that the format can change.
            eid[0] = 0;
            self.state = State::ConnectedPaired;
            eid
        };

        let mut out = Vec::new();
        match eid::encrypt(&self.crypto, &plaintext_eid, &self.eid_key) {
            Some(advert) => out.push(TunnelOutput::Advertise(advert)),
            None => {
                return vec![TunnelOutput::Update(Update::Failure(Error::InternalError))];
            }
        }
        self.psk = derive::<C, PSK_SIZE>(
            &self.crypto,
            &self.secret,
            &plaintext_eid,
            DerivedValueType::Psk,
        );
        out.push(TunnelOutput::Update(Update::Status(
            Status::TunnelServerConnect,
        )));
        out
    }

    /// `OnTunnelData`. `None` means the tunnel closed.
    fn on_tunnel_data(&mut self, msg: Option<&[u8]>) -> Vec<TunnelOutput> {
        let Some(msg) = msg else {
            return vec![TunnelOutput::Update(Update::Disconnected)];
        };
        let mut out = Vec::new();
        match self.state {
            State::ConnectedPaired | State::Connected => self.on_handshake(msg, &mut out),
            State::Ready => self.on_ready_message(msg, &mut out),
            // The C++ has NOTREACHED here. Frames cannot arrive before the
            // tunnel is ready, so nothing is returned.
            State::Connecting | State::ConnectingPaired => {}
        }
        out
    }

    /// The handshake branch of `OnTunnelData`.
    fn on_handshake(&mut self, msg: &[u8], out: &mut Vec<TunnelOutput>) {
        let identity = self.local_identity.take();
        let mut response = Vec::new();
        let Some((crypter, hash)) = handshake::respond_to_handshake::<C, N>(
            &self.crypto,
            Some(&self.psk),
            identity,
            self.peer_identity.as_ref(),
            msg,
            &mut response,
        ) else {
            out.push(TunnelOutput::Update(Update::Failure(
                Error::HandshakeFailed,
            )));
            return;
        };
        out.push(TunnelOutput::Update(Update::Status(
            Status::HandshakeComplete,
        )));
        out.push(TunnelOutput::Frame(response));
        self.crypter = Some(crypter);

        let mut post_handshake = MapValue::new();
        post_handshake.insert(CborValue::Integer(3), features_to_cbor(&self.features));
        if self.features.contains(&Feature::Ctap) {
            let Some(info) = build_get_info_response() else {
                return;
            };
            post_handshake.insert(CborValue::Integer(1), CborValue::ByteString(info));
        }
        let Some(mut post_handshake_bytes) = encode(&CborValue::Map(post_handshake)) else {
            // The C++ logs and returns, leaving the state unchanged.
            return;
        };
        let Some(crypter) = self.crypter.as_mut() else {
            return;
        };
        if !crypter.encrypt(&self.crypto, &mut post_handshake_bytes) {
            return;
        }
        out.push(TunnelOutput::Frame(post_handshake_bytes));

        if self.state == State::Connected {
            // Linking information can be sent at any time. It is sent right
            // after the post-handshake message.
            let pairing = match (&self.pairing, self.peer_identity) {
                (Some(pairing), Some(peer)) => {
                    pairing.generate(&self.crypto, &self.rng, &peer, &hash)
                }
                _ => None,
            };

            // The padding aims 16 bytes short of the target, because `encrypt`
            // pads to 32 bytes. It allows for the map key and a two-byte
            // length on the bytestring.
            let mut padding_length = PADDING_TARGET - 16 - 1 - 3;
            if let Some(pairing) = &pairing {
                let mut measurement = MapValue::new();
                measurement.insert(CborValue::Integer(1), pairing.clone());
                if let Some(bytes) = encode(&CborValue::Map(measurement)) {
                    if bytes.len() < padding_length {
                        padding_length -= bytes.len();
                    }
                }
            }

            let mut update_msg = MapValue::new();
            update_msg.insert(
                CborValue::Integer(0),
                CborValue::ByteString(vec![0u8; padding_length]),
            );
            if let Some(pairing) = pairing {
                update_msg.insert(CborValue::Integer(1), pairing);
            }
            let Some(mut update_bytes) = encode(&CborValue::Map(update_msg)) else {
                return;
            };
            update_bytes.insert(0, MessageType::Update as u8);
            let Some(crypter) = self.crypter.as_mut() else {
                return;
            };
            if !crypter.encrypt(&self.crypto, &mut update_bytes) {
                return;
            }
            out.push(TunnelOutput::Frame(update_bytes));
        }
        self.state = State::Ready;
    }

    /// The `kReady` branch of `OnTunnelData`.
    fn on_ready_message(&mut self, msg: &[u8], out: &mut Vec<TunnelOutput>) {
        let decrypt_failed = TunnelOutput::Update(Update::Failure(Error::DecryptFailure));
        let Some(crypter) = self.crypter.as_mut() else {
            out.push(decrypt_failed);
            return;
        };
        let mut plaintext = Vec::new();
        if !crypter.decrypt(&self.crypto, msg, &mut plaintext) || plaintext.is_empty() {
            out.push(decrypt_failed);
            return;
        }
        let type_byte = plaintext.remove(0);
        let message_type = [
            MessageType::Shutdown,
            MessageType::Ctap,
            MessageType::Update,
            MessageType::Json,
        ]
        .into_iter()
        .find(|message_type| *message_type as u8 == type_byte);
        let Some(message_type) = message_type else {
            out.push(TunnelOutput::Update(Update::Disconnected));
            return;
        };
        match message_type {
            MessageType::Shutdown => {
                out.push(TunnelOutput::Update(Update::Disconnected));
                return;
            }
            MessageType::Ctap | MessageType::Json => {}
            MessageType::Update => {
                // The payload is ignored, but it must be well formed.
                if Reader::read(&plaintext, None, CBOR_MAX_DEPTH).is_none() {
                    out.push(TunnelOutput::Update(Update::Disconnected));
                }
                return;
            }
        }
        if self.first_message {
            out.push(TunnelOutput::Update(Update::Status(
                Status::RequestReceived,
            )));
            self.first_message = false;
        }
        let payload_type = if message_type == MessageType::Json {
            PayloadType::Json
        } else {
            PayloadType::Ctap
        };
        out.push(TunnelOutput::Update(Update::Message(
            payload_type,
            plaintext,
        )));
    }
}

/// `CTAP2Processor`: runs CTAP2 requests from the transport, and sends the
/// responses back. The platform calls are returned as `Output` values.
#[derive(Debug, Default)]
pub struct Ctap2Processor {
    have_completed: bool,
    transaction_received: bool,
    transaction_done: bool,
}

impl Ctap2Processor {
    /// The constructor. The caller starts reading from the transport.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OnTransportUpdate`.
    pub fn on_transport_update<L: KeyLibrary>(
        &mut self,
        lib: &L,
        update: Update,
    ) -> Vec<Output<L::Key>> {
        let mut out = Vec::new();
        if self.have_completed {
            // The transport may send more updates after an error. These are
            // not passed on.
            return out;
        }
        match update {
            Update::Failure(error) => {
                self.have_completed = true;
                out.push(Output::Completed(Some(error)));
            }
            Update::Status(status) => out.push(Output::Status(status)),
            Update::Disconnected => {
                let error = if !self.transaction_received {
                    Some(Error::UnexpectedEof)
                } else if !self.transaction_done {
                    Some(Error::EofWhileProcessing)
                } else {
                    None
                };
                self.have_completed = true;
                out.push(Output::Completed(error));
            }
            Update::Message(payload_type, message) => {
                if payload_type != PayloadType::Ctap {
                    self.have_completed = true;
                    out.push(Output::Completed(Some(Error::InvalidCtap)));
                    return out;
                }
                match self.process_ctap_message(lib, &message, &mut out) {
                    Err(error) => {
                        self.have_completed = true;
                        out.push(Output::Completed(Some(error)));
                    }
                    // An empty response means it is pending.
                    Ok(response) if response.is_empty() => {}
                    Ok(response) => out.push(Output::Write(PayloadType::Ctap, response)),
                }
            }
        }
        out
    }

    /// `ProcessCTAPMessage`. An empty `Ok` is a response that is pending. Any
    /// platform call it starts is pushed onto `out`.
    fn process_ctap_message<L: KeyLibrary>(
        &mut self,
        lib: &L,
        message: &[u8],
        out: &mut Vec<Output<L::Key>>,
    ) -> Result<Vec<u8>, Error> {
        let Some((&command, cbor_bytes)) = message.split_first() else {
            return Err(Error::InvalidCtap);
        };
        let payload = if cbor_bytes.is_empty() {
            None
        } else {
            Some(Reader::read(cbor_bytes, None, CBOR_MAX_DEPTH).ok_or(Error::InvalidCtap)?)
        };

        if command == CtapRequestCommand::AuthenticatorGetInfo as u8 {
            if payload.is_some() {
                return Err(Error::InvalidCtap);
            }
            let response = build_get_info_response().ok_or(Error::InternalError)?;
            let mut with_status = Vec::with_capacity(response.len() + 1);
            with_status.push(CtapDeviceResponseCode::Success as u8);
            with_status.extend_from_slice(&response);
            Ok(with_status)
        } else if command == CtapRequestCommand::AuthenticatorMakeCredential as u8 {
            let Some(CborValue::Map(map)) = &payload else {
                return Err(Error::InvalidCtap);
            };
            let request = CtapMakeCredentialRequest::parse(lib, map).ok_or(Error::InvalidCtap)?;
            let was_discoverable = request.resident_key_required;
            self.transaction_received = true;
            out.push(Output::MakeCredential {
                request: Box::new(request),
                was_discoverable_credential_request: was_discoverable,
            });
            Ok(Vec::new())
        } else if command == CtapRequestCommand::AuthenticatorGetAssertion as u8 {
            let Some(CborValue::Map(map)) = &payload else {
                return Err(Error::InvalidCtap);
            };
            let request = CtapGetAssertionRequest::parse(lib, map).ok_or(Error::InvalidCtap)?;
            self.transaction_received = true;
            let was_empty_allowlist = request.allow_list.is_empty();
            out.push(Output::GetAssertion {
                request: Box::new(request),
                was_empty_allowlist_request: was_empty_allowlist,
            });
            Ok(Vec::new())
        } else if command == CtapRequestCommand::AuthenticatorSelection as u8 {
            if payload.is_some() {
                return Err(Error::InvalidCtap);
            }
            Err(Error::AuthenticatorSelectionReceived)
        } else {
            Err(Error::InvalidCtap)
        }
    }

    /// `OnMakeCredentialResponse`.
    pub fn on_make_credential_response<K>(
        &mut self,
        was_discoverable_credential_request: bool,
        response: Vec<u8>,
    ) -> Vec<Output<K>> {
        self.on_platform_response(
            response,
            CtapDeviceResponseCode::Ctap2ErrUnsupportedOption,
            was_discoverable_credential_request,
            Error::DiscoverableCredentialsRequest,
        )
    }

    /// `OnGetAssertionResponse`.
    pub fn on_get_assertion_response<K>(
        &mut self,
        was_empty_allowlist_request: bool,
        response: Vec<u8>,
    ) -> Vec<Output<K>> {
        self.on_platform_response(
            response,
            CtapDeviceResponseCode::Ctap2ErrNoCredentials,
            was_empty_allowlist_request,
            Error::DiscoverableCredentialsRequest,
        )
    }

    /// The shared part of `OnMakeCredentialResponse` and
    /// `OnGetAssertionResponse`. `discoverable_error` is the status that the
    /// caller treats as a request for discoverable credentials.
    fn on_platform_response<K>(
        &mut self,
        mut response: Vec<u8>,
        discoverable_error: CtapDeviceResponseCode,
        was_discoverable_request: bool,
        completion: Error,
    ) -> Vec<Output<K>> {
        let mut out = Vec::new();
        if response.is_empty() {
            response = vec![CtapDeviceResponseCode::Ctap2ErrOther as u8];
        }
        let ctap_status = response[0];
        if ctap_status == CtapDeviceResponseCode::Success as u8 {
            // Success.
        } else if was_discoverable_request && ctap_status == discoverable_error as u8 {
            self.have_completed = true;
            out.push(Output::Completed(Some(completion)));
            return out;
        } else {
            out.push(Output::Status(Status::CtapError));
        }
        if !self.transaction_done {
            out.push(Output::Status(Status::FirstTransactionDone));
            self.transaction_done = true;
        }
        out.push(Output::Write(PayloadType::Ctap, response));
        out
    }
}

/// `DigitalIdentityProcessor`: sends one fixed response once the peer sends a
/// well-formed JSON request.
#[derive(Debug)]
pub struct DigitalIdentityProcessor {
    have_completed: bool,
    response_payload_type: PayloadType,
    response: Vec<u8>,
}

impl DigitalIdentityProcessor {
    /// The constructor. The caller starts reading from the transport.
    pub fn new(response_payload_type: PayloadType, response: Vec<u8>) -> Self {
        Self {
            have_completed: false,
            response_payload_type,
            response,
        }
    }

    /// `OnTransportUpdate`. The C++ CHECKs that the processor has not
    /// completed. Here an update after completion returns nothing.
    pub fn on_transport_update<K>(&mut self, update: Update) -> Vec<Output<K>> {
        let mut out = Vec::new();
        if self.have_completed {
            return out;
        }
        match update {
            Update::Failure(error) => {
                self.have_completed = true;
                out.push(Output::Completed(Some(error)));
            }
            Update::Status(status) => out.push(Output::Status(status)),
            Update::Disconnected => {
                self.have_completed = true;
                out.push(Output::Completed(None));
            }
            Update::Message(payload_type, message) => {
                let json_ok = payload_type == PayloadType::Json
                    && std::str::from_utf8(&message)
                        .ok()
                        .and_then(chromium_base::value::Value::from_json)
                        .is_some();
                if json_ok {
                    out.push(Output::Write(
                        self.response_payload_type,
                        self.response.clone(),
                    ));
                } else {
                    self.have_completed = true;
                    out.push(Output::Completed(Some(Error::InvalidJson)));
                }
            }
        }
        out
    }
}

/// `TransactWithPlaintextTransport`. The transport is the caller's, so this
/// gives the processor that reads from it.
pub fn transact_with_plaintext_transport() -> Ctap2Processor {
    Ctap2Processor::new()
}

/// `TransactFromQRCode`. Returns the tunnel transport and the CTAP processor
/// for it.
pub fn transact_from_qr_code<C: Crypto, N: NoiseState, R: SecureRandom>(
    crypto: C,
    rng: R,
    root_secret: &[u8; ROOT_SECRET_SIZE],
    authenticator_name: &str,
    qr_secret: &[u8; 16],
    peer_identity: [u8; P256_X962_LENGTH],
    contact_id: Option<Vec<u8>>,
) -> (TunnelTransport<C, N, R>, Ctap2Processor) {
    let pairing = PairingDataGenerator::new(*root_secret, authenticator_name, contact_id);
    let transport = TunnelTransport::new_fresh(
        crypto,
        rng,
        qr_secret,
        peer_identity,
        Some(pairing),
        BTreeSet::from([Feature::Ctap]),
    );
    (transport, Ctap2Processor::new())
}

/// `TransactDigitalIdentityFromQRCodeForTesting`.
pub fn transact_digital_identity_from_qr_code_for_testing<
    C: Crypto,
    N: NoiseState,
    R: SecureRandom,
>(
    crypto: C,
    rng: R,
    qr_secret: &[u8; 16],
    peer_identity: [u8; P256_X962_LENGTH],
    response_payload_type: PayloadType,
    response: Vec<u8>,
) -> (TunnelTransport<C, N, R>, DigitalIdentityProcessor) {
    let transport = TunnelTransport::new_fresh(
        crypto,
        rng,
        qr_secret,
        peer_identity,
        None,
        BTreeSet::from([Feature::DigitialIdentities]),
    );
    (
        transport,
        DigitalIdentityProcessor::new(response_payload_type, response),
    )
}

/// `TransactFromQRCodeDeprecated`. The C++ wraps a Mojo `NetworkContext` in a
/// factory. The sans-IO transport has no factory, so this is the same as
/// `transact_from_qr_code`.
pub fn transact_from_qr_code_deprecated<C: Crypto, N: NoiseState, R: SecureRandom>(
    crypto: C,
    rng: R,
    root_secret: &[u8; ROOT_SECRET_SIZE],
    authenticator_name: &str,
    qr_secret: &[u8; 16],
    peer_identity: [u8; P256_X962_LENGTH],
    contact_id: Option<Vec<u8>>,
) -> (TunnelTransport<C, N, R>, Ctap2Processor) {
    transact_from_qr_code(
        crypto,
        rng,
        root_secret,
        authenticator_name,
        qr_secret,
        peer_identity,
        contact_id,
    )
}

/// `TransactFromFCM`. The routing ID and tunnel ID come from the FCM message.
#[allow(clippy::too_many_arguments)]
pub fn transact_from_fcm<C: Crypto, N: NoiseState, R: SecureRandom>(
    crypto: C,
    rng: R,
    root_secret: &[u8; ROOT_SECRET_SIZE],
    routing_id: [u8; ROUTING_ID_SIZE],
    tunnel_id: [u8; TUNNEL_ID_SIZE],
    pairing_id: &[u8; PAIRING_ID_SIZE],
    client_nonce: &[u8; CLIENT_NONCE_SIZE],
    contact_id: Option<&[u8]>,
) -> (TunnelTransport<C, N, R>, Ctap2Processor) {
    let paired_secret = derive_paired_secret(&crypto, root_secret, contact_id, pairing_id);
    let local_identity = identity_key(&crypto, root_secret);
    let transport = TunnelTransport::new_paired(
        crypto,
        rng,
        &paired_secret,
        client_nonce,
        routing_id,
        tunnel_id,
        local_identity,
    );
    (transport, Ctap2Processor::new())
}

/// `TransactFromFCMDeprecated`. Same as `transact_from_fcm` here, as with
/// `transact_from_qr_code_deprecated`.
#[allow(clippy::too_many_arguments)]
pub fn transact_from_fcm_deprecated<C: Crypto, N: NoiseState, R: SecureRandom>(
    crypto: C,
    rng: R,
    root_secret: &[u8; ROOT_SECRET_SIZE],
    routing_id: [u8; ROUTING_ID_SIZE],
    tunnel_id: [u8; TUNNEL_ID_SIZE],
    pairing_id: &[u8; PAIRING_ID_SIZE],
    client_nonce: &[u8; CLIENT_NONCE_SIZE],
    contact_id: Option<&[u8]>,
) -> (TunnelTransport<C, N, R>, Ctap2Processor) {
    transact_from_fcm(
        crypto,
        rng,
        root_secret,
        routing_id,
        tunnel_id,
        pairing_id,
        client_nonce,
        contact_id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_are_sorted_by_name() {
        let features = BTreeSet::from([Feature::DigitialIdentities, Feature::Ctap]);
        assert_eq!(
            features_to_cbor(&features),
            CborValue::Array(vec![
                CborValue::String("ctap".to_string()),
                CborValue::String("dc".to_string()),
            ])
        );
    }

    #[test]
    fn get_info_response_has_the_documented_keys() {
        let bytes = build_get_info_response().expect("encodes");
        let value = Reader::read(&bytes, None, CBOR_MAX_DEPTH).expect("decodes");
        let CborValue::Map(map) = value else {
            panic!("getInfo response is not a map");
        };
        let keys: Vec<CborValue> = map.iter().map(|(key, _)| key.clone()).collect();
        assert_eq!(keys, [1, 2, 3, 4, 9].map(CborValue::Integer).to_vec());
    }

    #[test]
    fn padding_target_is_a_multiple_of_the_crypter_granularity() {
        assert_eq!(PADDING_TARGET % 32, 0);
        assert_eq!(PADDING_TARGET - 16 - 1 - 3, 492);
    }
}
