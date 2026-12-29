// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cable/fido_tunnel_device.{h,cc}`.
//!
//! `FidoTunnelDevice` is a caBLEv2 device that talks to the tunnel server. It
//! runs the handshake, then the post-handshake message, and then hands the
//! connection to an [`EstablishedConnection`].
//!
//! The network is the caller's. The C++ creates a `WebSocketAdapter` on a
//! `NetworkContext` and receives its events as callbacks. Here, the caller
//! implements [`TunnelConnector`] (the `NetworkContextFactory` and
//! `CreateWebSocket`) and [`TunnelWebSocket`] (`Write`). The caller reports the
//! events of the socket with [`FidoTunnelDevice::on_tunnel_ready`] and
//! [`FidoTunnelDevice::on_tunnel_data`]. Once the connection is established,
//! `on_tunnel_data` is routed to the [`EstablishedConnection`], as the C++
//! reparents the socket's callbacks to it.
//!
//! The device is created in an `Rc<RefCell<_>>`, since `FidoDevice::get_weak_ptr`
//! hands out a `Weak`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::hex_encode;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_cbor_s1::reader::Reader;
use components_cbor_s1::values::{ArrayValue, MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::random::rand_bytes;
use device_fido_cable_3::constants::{FidoRequestType, RequestType};
use device_fido_cable_3::eid;
use device_fido_cable_3::handshake::{
    derive, Crypter, DerivedValueType, HandshakeHash, HandshakeInitiator,
};
use device_fido_cable_3::request_type::request_type_to_string;
use device_fido_cable_3::traits::{Crypto, NoiseState};
use device_fido_cable_3::tunnel_server;
use device_fido_cable_3::websocket_adapter::{ConnectSignalSupport, TunnelResult};
use device_fido_s1::cable_v2_constants::tunnelserver::KnownDomainId;
use device_fido_s1::cable_v2_constants::{Event, Feature, MessageType};
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, CtapRequestCommand, AAGUID_LENGTH};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::{Ctap2Version, ProtocolVersion};
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s5::pairing::Pairing;
use device_fido_s7::fido_tunnel_device::FidoTunnelDevice as FidoTunnelDeviceTrait;
use device_fido_s8::fido_device::{
    CancelToken, DeviceCallback, FidoDevice, FidoDeviceState, INVALID_CANCEL_TOKEN,
};
use third_party_api::crypto::SecureRandom;

/// `kEIDKeySize`.
const EID_KEY_SIZE: usize = 64;
/// `kQRSeedSize`.
const QR_SEED_SIZE: usize = 32;
/// `kPSKSize`, which `QRInfo::kPskSize` and `PairedInfo::kPskSize` also have.
const PSK_SIZE: usize = 32;
/// `kP256X962Length`.
const P256_X962_LENGTH: usize = 65;
/// `kClientNonceSize`.
const CLIENT_NONCE_SIZE: usize = 16;
/// `kRoutingIdSize`.
const ROUTING_ID_SIZE: usize = 3;
/// `kAdvertSize`.
const ADVERT_SIZE: usize = 16 + 4;
/// `CableEidArray`.
const CABLE_EID_SIZE: usize = 16;
/// `kTunnelIdSize`, the size of a tunnel ID.
const TUNNEL_ID_SIZE: usize = 16;

/// `kCableWebSocketProtocol`.
const CABLE_WEBSOCKET_PROTOCOL: &str = "fido.cable";
/// `kCableClientPayloadHeader`.
const CABLE_CLIENT_PAYLOAD_HEADER: &str = "X-caBLE-Client-Payload";
/// `kCableSignalConnectionHeader`.
const CABLE_SIGNAL_CONNECTION_HEADER: &str = "X-caBLE-Signal-Connection";

/// `network::mojom::kWebSocketOptionBlockAllCookies`.
const WEBSOCKET_OPTION_BLOCK_ALL_COOKIES: u32 = 1;
/// `network::mojom::kWebSocketOptionMaximumPriority`.
const WEBSOCKET_OPTION_MAXIMUM_PRIORITY: u32 = 4;

/// The delay before a locally shut down connection is closed anyway, `3 min`.
const SHUTDOWN_TIMEOUT: TimeDelta = TimeDelta::from_secs(3 * 60);

thread_local! {
    /// The histograms of the thread, for the `UmaHistogram*` calls of this file.
    static HISTOGRAMS: Histograms = Histograms::default();

    /// `g_num_established_connection_instances`: counts the live
    /// `EstablishedConnection` objects, so tests can check for leaks.
    static NUM_ESTABLISHED_CONNECTION_INSTANCES: Cell<i32> = const { Cell::new(0) };
}

/// The histograms that this file records to. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// `CableV2TunnelEvent`. Keep synced with `enums.xml`. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum CableV2TunnelEvent {
    StartedKeyed = 0,
    StartedLinked = 1,
    TunnelOk = 2,
    TunnelGone = 3,
    TunnelFailed410 = 4,
    TunnelFailed = 5,
    HandshakeFailed = 6,
    PostHandshakeFailed = 7,
    TunnelEstablished = 8,
    DecryptFailed = 9,
}

/// `GetWebSocketOptions`.
pub fn get_websocket_options() -> u32 {
    WEBSOCKET_OPTION_BLOCK_ALL_COOKIES | WEBSOCKET_OPTION_MAXIMUM_PRIORITY
}

/// `RecordEvent`. Records the event for all tunnel servers, and again for the
/// tunnel server that is used.
fn record_event(event: CableV2TunnelEvent, domain: KnownDomainId) {
    // Record an aggregate metric for all tunnel servers.
    histograms().record("WebAuthentication.CableV2.TunnelEvent", event as i64);

    // And a separate one for the specific tunnel server.
    let suffix = match domain.value() {
        0 => ".Google",
        1 => ".Apple",
        _ => ".Other",
    };
    histograms().record(
        &format!("WebAuthentication.CableV2.TunnelEvent{suffix}"),
        event as i64,
    );
}

/// `RandomId`: eight random bytes, which identify the device.
fn random_id(rng: &dyn SecureRandom) -> [u8; 8] {
    let mut ret = [0u8; 8];
    rand_bytes(rng, &mut ret);
    ret
}

/// The tunnel server domain as the `KnownDomainID` of `device/fido/cable`.
/// The two Rust types of the same value differ only in their module.
fn to_cable3_domain(domain: KnownDomainId) -> device_fido_cable_3::tunnel_server::KnownDomainId {
    device_fido_cable_3::tunnel_server::KnownDomainId::new(domain.value())
}

/// `DecodePaddedCBORMap`, on the CBOR values of `components_cbor_s1`. The
/// current format has a native-endian `u16` padding length at the end. The old
/// format has one byte at the end, which is the padding length minus one.
/// Returns the value only if it is a map.
fn decode_padded_cbor_map(input: &[u8]) -> Option<Value> {
    decode_padded_cbor_map16(input).or_else(|| decode_padded_cbor_map8(input))
}

fn decode_padded_cbor_map16(input: &[u8]) -> Option<Value> {
    let (rest, length_bytes) = input.split_last_chunk::<2>()?;
    let padding_length = usize::from(u16::from_ne_bytes(*length_bytes));
    let unpadded = rest.get(..rest.len().checked_sub(padding_length)?)?;
    let payload = read_cbor(unpadded)?;
    payload.is_map().then_some(payload)
}

fn decode_padded_cbor_map8(input: &[u8]) -> Option<Value> {
    // The C++ keeps `input.first(size - last - 1)`: the last byte is the length,
    // and `last` bytes of padding come before it.
    let (&last, rest) = input.split_last()?;
    let padding_length = usize::from(last);
    let unpadded = rest.get(..rest.len().checked_sub(padding_length)?)?;
    let payload = read_cbor(unpadded)?;
    payload.is_map().then_some(payload)
}

/// The map of a CBOR value, if it is a map.
fn map_of(value: &Value) -> Option<&MapValue> {
    match value {
        Value::Map(map) => Some(map),
        _ => None,
    }
}

/// The array of a CBOR value, if it is an array.
fn array_of(value: &Value) -> Option<&ArrayValue> {
    match value {
        Value::Array(array) => Some(array),
        _ => None,
    }
}

/// `cbor::Reader::Read` with the default nesting limit.
fn read_cbor(input: &[u8]) -> Option<Value> {
    Reader::read(input, None, DEFAULT_MAX_NESTING_DEPTH as i32)
}

/// `base::RepeatingCallback<void(std::unique_ptr<Pairing>)>`.
type PairingCallback = Rc<dyn Fn(Box<Pairing>)>;

/// The QR data that an established connection keeps: the pairing callback and
/// the identity seed.
type QrConnectionInfo = (Option<PairingCallback>, [u8; QR_SEED_SIZE]);

/// The initial state of a handshake that has not started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TunnelState {
    /// The tunnel server connection is being made.
    Connecting,
    /// The handshake has been sent, and the reply is awaited.
    HandshakeSent,
    /// Waiting for the peer to signal that it connected to the tunnel.
    WaitingForConnectSignal,
    /// Waiting for a BLE advert, to start the handshake.
    WaitingForEid,
    /// Waiting for either a BLE advert or the connect signal.
    WaitingForEidOrConnectSignal,
    /// The handshake is done, and the post-handshake message is awaited.
    WaitingForPostHandshakeMessage,
    /// The connection is ready, and is held by an `EstablishedConnection`.
    Ready,
    /// The tunnel failed.
    Error,
}

/// `FidoTunnelDevice::QRInfo`: the data of a QR-initiated connection.
struct QrInfo {
    psk: [u8; PSK_SIZE],
    pairing_callback: Option<PairingCallback>,
    local_identity_seed: [u8; QR_SEED_SIZE],
    tunnel_server_domain: KnownDomainId,
}

/// `FidoTunnelDevice::PairedInfo`: the data of a pairing-initiated connection.
struct PairedInfo {
    eid_encryption_key: [u8; EID_KEY_SIZE],
    peer_identity: [u8; P256_X962_LENGTH],
    secret: Vec<u8>,
    psk: Option<[u8; PSK_SIZE]>,
    pairing_is_invalid: Option<Box<dyn FnOnce()>>,
    tunnel_server_domain: KnownDomainId,
}

/// The `variant<QRInfo, PairedInfo>` of the device.
enum Info {
    Qr(QrInfo),
    Paired(PairedInfo),
}

/// The socket to the tunnel server, as the caller makes it. Dropping it closes
/// the socket.
pub trait TunnelWebSocket {
    /// `WebSocketAdapter::Write`, after its size check. The caller sends the
    /// bytes as one message.
    fn write(&mut self, data: &[u8]);
}

/// Makes the WebSocket connections to the tunnel server. This stands for the
/// `NetworkContextFactory` of the C++ and the `CreateWebSocket` call on it.
pub trait TunnelConnector {
    /// Opens a connection to `url`, with the subprotocol `protocol`, the
    /// `options` of [`get_websocket_options`] and `additional_headers`. The
    /// caller reports the outcome with `FidoTunnelDevice::on_tunnel_ready`.
    fn create_web_socket(
        &self,
        url: &str,
        protocol: &str,
        options: u32,
        additional_headers: Vec<(String, String)>,
    ) -> Box<dyn TunnelWebSocket>;
}

/// `FidoTunnelDevice::EstablishedConnection::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectionState {
    Running,
    LocallyShutdown,
    RemoteShutdown,
    Closed,
}

/// `FidoTunnelDevice::EstablishedConnection`: a connection where the handshake
/// has completed.
///
/// `self_reference` keeps the connection alive while it closes, as the C++
/// `self_reference_` does. It is cleared where the C++ clears it, so the
/// connection is freed once the closing handshake is over, or after the
/// timeout.
pub struct EstablishedConnection<C: Crypto + 'static> {
    crypto: &'static C,
    self_reference: Option<Rc<RefCell<EstablishedConnection<C>>>>,
    state: ConnectionState,
    websocket_client: Option<Box<dyn TunnelWebSocket>>,
    queue: TaskQueue,
    protocol_revision: i32,
    crypter: Crypter,
    handshake_hash: HandshakeHash,
    tunnel_server_domain: KnownDomainId,
    pairing_callback: Option<PairingCallback>,
    local_identity_seed: Option<[u8; QR_SEED_SIZE]>,
    /// The `timer_`: a three minute timeout, after a local shutdown.
    timer: Option<TaskId>,
    callback: Option<DeviceCallback>,
    expected_reply_type: Option<MessageType>,
}

impl<C: Crypto + 'static> Drop for EstablishedConnection<C> {
    /// `~EstablishedConnection`.
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
        NUM_ESTABLISHED_CONNECTION_INSTANCES.with(|n| n.set(n.get() - 1));
    }
}

/// What `EstablishedConnection::process_update` decided.
enum UpdateOutcome {
    /// The update was valid. It carries the linking information, if any.
    Accepted(Option<Box<Pairing>>),
    /// The update was not valid.
    Invalid,
}

impl<C: Crypto + 'static> EstablishedConnection<C> {
    /// Creates the connection and keeps a reference to it, as the C++
    /// `self_reference_(this)`. Returns the `Rc` to the connection.
    #[allow(clippy::too_many_arguments)]
    fn create(
        queue: TaskQueue,
        crypto: &'static C,
        websocket_client: Box<dyn TunnelWebSocket>,
        protocol_revision: i32,
        crypter: Crypter,
        handshake_hash: &HandshakeHash,
        tunnel_server_domain: KnownDomainId,
        maybe_qr_info: Option<QrConnectionInfo>,
    ) -> Rc<RefCell<Self>> {
        NUM_ESTABLISHED_CONNECTION_INSTANCES.with(|n| n.set(n.get() + 1));
        let (pairing_callback, local_identity_seed) = match maybe_qr_info {
            Some((callback, seed)) => (callback, Some(seed)),
            None => (None, None),
        };
        let connection = Rc::new(RefCell::new(Self {
            crypto,
            self_reference: None,
            state: ConnectionState::Running,
            // `Reparent` is not needed: the caller routes the events to this
            // connection.
            websocket_client: Some(websocket_client),
            queue,
            protocol_revision,
            crypter,
            handshake_hash: *handshake_hash,
            tunnel_server_domain,
            pairing_callback,
            local_identity_seed,
            timer: None,
            callback: None,
            expected_reply_type: None,
        }));
        connection.borrow_mut().self_reference = Some(Rc::clone(&connection));
        connection
    }

    /// `Transact`: sends `message`, and runs `callback` with the reply.
    pub fn transact(
        &mut self,
        msg_type: MessageType,
        mut message: Vec<u8>,
        callback: DeviceCallback,
    ) {
        debug_assert!(
            self.state == ConnectionState::Running || self.state == ConnectionState::RemoteShutdown
        );

        if self.protocol_revision >= 1 {
            message.insert(0, msg_type as u8);
        }

        if self.state == ConnectionState::RemoteShutdown
            || !self.crypter.encrypt(self.crypto, &mut message)
        {
            self.queue.post(move || callback(None));
            return;
        }

        debug_assert!(self.callback.is_none());
        self.expected_reply_type = Some(msg_type);
        self.callback = Some(callback);
        if let Some(websocket) = self.websocket_client.as_mut() {
            websocket.write(&message);
        }
    }

    /// `Close`: closes the connection. The closing handshake is run when the
    /// protocol supports it. Callbacks are run after the borrow of `this` ends.
    pub fn close(this: &Rc<RefCell<Self>>) {
        let state = this.borrow().state;
        match state {
            ConnectionState::Running => {
                if this.borrow().protocol_revision < 1 {
                    Self::on_remote_close(this);
                    debug_assert_eq!(this.borrow().state, ConnectionState::RemoteShutdown);
                    Self::close(this);
                    return;
                }

                // The callback is dropped, after the borrow ends, since dropping
                // it can run code.
                let dropped_callback = {
                    let mut s = this.borrow_mut();
                    let dropped = s.callback.take();
                    s.state = ConnectionState::LocallyShutdown;
                    let mut shutdown_msg = vec![MessageType::Shutdown as u8];
                    let crypto = s.crypto;
                    if s.crypter.encrypt(crypto, &mut shutdown_msg) {
                        if let Some(websocket) = s.websocket_client.as_mut() {
                            websocket.write(&shutdown_msg);
                        }
                    }
                    let weak = Rc::downgrade(this);
                    let timer = s.queue.post_delayed(SHUTDOWN_TIMEOUT, move || {
                        if let Some(connection) = weak.upgrade() {
                            Self::on_timeout(&connection);
                        }
                    });
                    s.timer = Some(timer);
                    dropped
                };
                drop(dropped_callback);
            }

            ConnectionState::RemoteShutdown => {
                let previous_reference = {
                    let mut s = this.borrow_mut();
                    s.state = ConnectionState::Closed;
                    s.self_reference.take()
                };
                // `this` may be freed now, if this was the last reference.
                drop(previous_reference);
            }

            ConnectionState::LocallyShutdown | ConnectionState::Closed => {
                panic!("EstablishedConnection::Close called in a state that is not running");
            }
        }
    }

    /// `OnTunnelData`: a message from the tunnel, or `None` when the tunnel is
    /// closed. Runs the callback of the request, after the borrow ends.
    pub fn on_tunnel_data(this: &Rc<RefCell<Self>>, data: Option<&[u8]>) {
        debug_assert!(matches!(
            this.borrow().state,
            ConnectionState::Running | ConnectionState::LocallyShutdown
        ));

        let Some(data) = data else {
            Self::on_remote_close(this);
            return;
        };

        let mut plaintext = Vec::new();
        let decrypted = {
            let mut s = this.borrow_mut();
            let crypto = s.crypto;
            let decrypted = s.crypter.decrypt(crypto, data, &mut plaintext);
            if !decrypted {
                record_event(CableV2TunnelEvent::DecryptFailed, s.tunnel_server_domain);
            }
            decrypted
        };
        if !decrypted {
            // The log says that the caBLE message failed to decrypt.
            Self::on_remote_close(this);
            return;
        }

        if this.borrow().protocol_revision >= 1 {
            if plaintext.is_empty() {
                // The log says that the message was empty.
                Self::on_remote_close(this);
                return;
            }

            let message_type_byte = plaintext.remove(0);

            if message_type_byte > MessageType::MAX_VALUE as u8 {
                // The log says that the message type is invalid.
                Self::on_remote_close(this);
                return;
            }

            let message_type = match message_type_byte {
                0 => MessageType::Shutdown,
                1 => MessageType::Ctap,
                2 => MessageType::Update,
                _ => MessageType::Json,
            };
            match message_type {
                MessageType::Shutdown => {
                    // Authenticators don't send shutdown alerts, only clients.
                    Self::on_remote_close(this);
                    return;
                }

                MessageType::Ctap | MessageType::Json => {
                    let expected = this.borrow().expected_reply_type;
                    if expected != Some(message_type) {
                        // The log says that the reply has the wrong type.
                        Self::on_remote_close(this);
                        return;
                    }
                }

                MessageType::Update => {
                    let outcome = this.borrow_mut().process_update(&plaintext);
                    match outcome {
                        UpdateOutcome::Invalid => {
                            // The log says that the update frame is invalid.
                            Self::on_remote_close(this);
                        }
                        UpdateOutcome::Accepted(None) => {}
                        UpdateOutcome::Accepted(Some(pairing)) => {
                            // Run the callback without the borrow.
                            let callback = this.borrow().pairing_callback.clone();
                            if let Some(callback) = callback {
                                callback(pairing);
                            }
                        }
                    }
                    return;
                }
            }
        }

        let callback = this.borrow_mut().callback.take();
        match callback {
            Some(callback) => callback(Some(plaintext)),
            None => {
                if this.borrow().state == ConnectionState::LocallyShutdown {
                    // `callback_` was erased by the local shutdown, so this
                    // might have been a valid reply.
                    return;
                }
                // The log says that the message was not expected.
                Self::on_remote_close(this);
            }
        }
    }

    /// `ProcessUpdate`: the linking information of an update message.
    fn process_update(&mut self, plaintext: &[u8]) -> UpdateOutcome {
        let Some(payload) = read_cbor(plaintext) else {
            return UpdateOutcome::Invalid;
        };
        let Some(map) = map_of(&payload) else {
            return UpdateOutcome::Invalid;
        };
        let Some(linking) = map.get(&Value::Integer(1)) else {
            return UpdateOutcome::Accepted(None);
        };
        if !linking.is_map() {
            return UpdateOutcome::Invalid;
        }
        let Some(seed) = self.local_identity_seed else {
            // The log says that unexpected linking information was discarded.
            return UpdateOutcome::Accepted(None);
        };
        if self.pairing_callback.is_none() {
            // The log says that unexpected linking information was discarded.
            return UpdateOutcome::Accepted(None);
        }

        let crypto = self.crypto;
        let Some(pairing) = Pairing::parse(
            crypto,
            linking,
            self.tunnel_server_domain,
            &seed,
            &self.handshake_hash,
        ) else {
            return UpdateOutcome::Invalid;
        };

        // The log says that linking information was received.
        UpdateOutcome::Accepted(Some(pairing))
    }

    /// `OnRemoteClose`: the tunnel is closed by the other side, or by an error.
    fn on_remote_close(this: &Rc<RefCell<Self>>) {
        // Dropping the socket can run code, so it is dropped after the borrow.
        let socket = this.borrow_mut().websocket_client.take();
        drop(socket);

        let state = this.borrow().state;
        match state {
            ConnectionState::Running => {
                let callback = {
                    let mut s = this.borrow_mut();
                    s.state = ConnectionState::RemoteShutdown;
                    s.callback.take()
                };
                if let Some(callback) = callback {
                    callback(None);
                }
            }

            ConnectionState::LocallyShutdown => {
                let previous_reference = {
                    let mut s = this.borrow_mut();
                    s.state = ConnectionState::Closed;
                    if let Some(timer) = s.timer.take() {
                        s.queue.cancel(timer);
                    }
                    s.self_reference.take()
                };
                // `this` may be freed now, if this was the last reference.
                drop(previous_reference);
            }

            ConnectionState::RemoteShutdown | ConnectionState::Closed => {
                panic!("EstablishedConnection::OnRemoteClose called after the remote closed");
            }
        }
    }

    /// `OnTimeout`: the closing handshake did not finish in time.
    fn on_timeout(this: &Rc<RefCell<Self>>) {
        {
            let mut s = this.borrow_mut();
            // The timer has fired, so there is nothing to cancel.
            s.timer = None;
            if s.state != ConnectionState::LocallyShutdown {
                return;
            }
        }
        // The log says that the connection is closed due to the timeout.
        Self::on_remote_close(this);
    }
}

/// `FidoTunnelDevice`: a caBLEv2 device that connects through the tunnel
/// server.
///
/// The crypto is `&'static`, because the handshake keeps it while the tunnel
/// is being set up. A device that has no state of its own is a unit struct.
pub struct FidoTunnelDevice<C: Crypto + 'static, N: NoiseState + 'static> {
    weak_self: Weak<RefCell<Self>>,
    crypto: &'static C,
    queue: TaskQueue,
    connector: Rc<dyn TunnelConnector>,
    /// The members of `FidoDevice` that its functions use.
    device_state: FidoDeviceState,
    tunnel_state: TunnelState,
    info: Info,
    id: [u8; 8],
    event_callback: Option<Rc<dyn Fn(Event)>>,
    must_support_ctap: bool,
    features: Option<BTreeSet<Feature>>,
    /// `discover_callback_`, with the feature list it is to run with.
    discover_callback: Option<(FeatureList, Box<dyn FnOnce()>)>,
    handshake: Option<HandshakeInitiator<'static, C, N>>,
    handshake_hash: Option<HandshakeHash>,
    getinfo_response_bytes: Vec<u8>,
    /// `websocket_client_`: `None` when in state `kReady`.
    websocket_client: Option<Box<dyn TunnelWebSocket>>,
    crypter: Option<Crypter>,
    /// `established_connection_`: valid only in state `kReady`.
    established_connection: Option<Rc<RefCell<EstablishedConnection<C>>>>,
}

impl<C: Crypto + 'static, N: NoiseState + 'static> FidoTunnelDevice<C, N> {
    /// The constructor for QR-initiated connections.
    ///
    /// `pairing_callback` runs with the linking information that the peer
    /// sends. `event_callback` runs with the state changes that the device
    /// reports. If `must_support_ctap` is true, the peer must support CTAP,
    /// otherwise the handshake fails. If false, the user must check
    /// `features()` first.
    ///
    /// # Panics
    ///
    /// If `decrypted_eid` has a domain that is not a known one. The C++ takes
    /// the domain from `Decrypt`, which has already checked it.
    #[allow(clippy::too_many_arguments)]
    pub fn new_qr(
        queue: TaskQueue,
        connector: Rc<dyn TunnelConnector>,
        rng: Rc<dyn SecureRandom>,
        crypto: &'static C,
        pairing_callback: Option<PairingCallback>,
        event_callback: Option<Rc<dyn Fn(Event)>>,
        secret: &[u8],
        local_identity_seed: &[u8; QR_SEED_SIZE],
        decrypted_eid: &[u8; CABLE_EID_SIZE],
        must_support_ctap: bool,
    ) -> Rc<RefCell<Self>> {
        let Some(components) = eid::to_components(decrypted_eid) else {
            panic!("CHECK failed: the decrypted EID has an unknown tunnel server domain");
        };
        let tunnel_server_domain = KnownDomainId::new(components.tunnel_server_domain.value());

        let psk: [u8; PSK_SIZE] = derive(crypto, secret, decrypted_eid, DerivedValueType::Psk);
        let tunnel_id: [u8; TUNNEL_ID_SIZE] =
            derive(crypto, secret, &[], DerivedValueType::TunnelId);

        let info = Info::Qr(QrInfo {
            psk,
            pairing_callback,
            local_identity_seed: *local_identity_seed,
            tunnel_server_domain,
        });
        let device = Self::new_with(
            queue,
            connector,
            rng,
            crypto,
            info,
            event_callback,
            must_support_ctap,
        );

        let url = tunnel_server::get_connect_url(
            crypto,
            to_cable3_domain(tunnel_server_domain),
            &components.routing_id,
            &tunnel_id,
        );
        device.borrow_mut().start_connection(
            url.unwrap_or_default(),
            Vec::new(),
            CableV2TunnelEvent::StartedKeyed,
        );
        device
    }

    /// The constructor for pairing-initiated connections. If the peer reports
    /// the pairing as invalid, which happens when the user unlinks all devices,
    /// `pairing_is_invalid` runs. Paired connections always use CTAP.
    ///
    /// # Panics
    ///
    /// If the client payload cannot be encoded, which the C++ CHECKs.
    #[allow(clippy::too_many_arguments)]
    pub fn new_paired(
        queue: TaskQueue,
        connector: Rc<dyn TunnelConnector>,
        rng: Rc<dyn SecureRandom>,
        crypto: &'static C,
        request_type: FidoRequestType,
        pairing: Pairing,
        pairing_is_invalid: Box<dyn FnOnce()>,
        event_callback: Option<Rc<dyn Fn(Event)>>,
    ) -> Rc<RefCell<Self>> {
        let mut client_nonce = [0u8; CLIENT_NONCE_SIZE];
        rand_bytes(rng.as_ref(), &mut client_nonce);

        let mut client_payload = MapValue::new();
        client_payload.insert(Value::Integer(1), Value::ByteString(pairing.id.clone()));
        client_payload.insert(Value::Integer(2), Value::ByteString(client_nonce.to_vec()));
        client_payload.insert(
            Value::Integer(3),
            Value::String(request_type_to_string(RequestType::Fido(request_type)).to_string()),
        );
        let Some(client_payload_bytes) =
            Writer::write(ValueView::Map(&client_payload), DEFAULT_MAX_NESTING_DEPTH)
        else {
            panic!("CHECK failed: the client payload could not be encoded");
        };
        let client_payload_hex = hex_encode(&client_payload_bytes);

        let eid_encryption_key: [u8; EID_KEY_SIZE] = derive(
            crypto,
            &pairing.secret,
            &client_nonce,
            DerivedValueType::EidKey,
        );
        let url = tunnel_server::get_contact_url(
            crypto,
            to_cable3_domain(pairing.tunnel_server_domain),
            &pairing.contact_id,
        );
        let info = Info::Paired(PairedInfo {
            eid_encryption_key,
            peer_identity: pairing.peer_public_key_x962,
            secret: pairing.secret.clone(),
            psk: None,
            pairing_is_invalid: Some(pairing_is_invalid),
            tunnel_server_domain: pairing.tunnel_server_domain,
        });
        let device = Self::new_with(queue, connector, rng, crypto, info, event_callback, true);

        let headers = vec![
            (CABLE_CLIENT_PAYLOAD_HEADER.to_string(), client_payload_hex),
            (
                CABLE_SIGNAL_CONNECTION_HEADER.to_string(),
                "true".to_string(),
            ),
        ];
        device.borrow_mut().start_connection(
            url.unwrap_or_default(),
            headers,
            CableV2TunnelEvent::StartedLinked,
        );
        device
    }

    /// The shared part of the constructors. The device is created in its
    /// `Rc`, so that `get_weak_ptr` can return a `Weak` of it.
    fn new_with(
        queue: TaskQueue,
        connector: Rc<dyn TunnelConnector>,
        rng: Rc<dyn SecureRandom>,
        crypto: &'static C,
        info: Info,
        event_callback: Option<Rc<dyn Fn(Event)>>,
        must_support_ctap: bool,
    ) -> Rc<RefCell<Self>> {
        let id = random_id(rng.as_ref());
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                weak_self: weak.clone(),
                crypto,
                queue,
                connector,
                device_state: FidoDeviceState::default(),
                tunnel_state: TunnelState::Connecting,
                info,
                id,
                event_callback,
                must_support_ctap,
                features: None,
                discover_callback: None,
                handshake: None,
                handshake_hash: None,
                getinfo_response_bytes: Vec::new(),
                websocket_client: None,
                crypter: None,
                established_connection: None,
            })
        })
    }

    /// Opens the tunnel socket, and records the start of the connection.
    fn start_connection(
        &mut self,
        url: String,
        headers: Vec<(String, String)>,
        event: CableV2TunnelEvent,
    ) {
        // The log says that the caBLEv2 tunnel is being connected.
        record_event(event, self.tunnel_server_domain());
        self.websocket_client = Some(self.connector.create_web_socket(
            &url,
            CABLE_WEBSOCKET_PROTOCOL,
            get_websocket_options(),
            headers,
        ));
    }

    /// `MatchAdvert`: only valid for a pairing-initiated connection. Returns
    /// true if the advert matched this pending tunnel, and so the device is
    /// now ready.
    ///
    /// # Panics
    ///
    /// If the device is not a pairing-initiated connection. The C++
    /// `std::get` throws in that case.
    pub fn match_advert(&mut self, advert: &[u8; ADVERT_SIZE]) -> bool {
        let crypto = self.crypto;
        let Info::Paired(info) = &mut self.info else {
            panic!("MatchAdvert called on a device that is not paired");
        };

        let Some(plaintext) = eid::decrypt(crypto, advert, &info.eid_encryption_key) else {
            return false;
        };

        let psk: [u8; PSK_SIZE] = derive(crypto, &info.secret, &plaintext, DerivedValueType::Psk);
        info.psk = Some(psk);

        if self.tunnel_state == TunnelState::WaitingForEid
            || self.tunnel_state == TunnelState::WaitingForEidOrConnectSignal
        {
            // We were waiting for this BLE advert in order to start the handshake.
            debug_assert!(self.handshake.is_none());
            let mut handshake = HandshakeInitiator::<C, N>::new(
                crypto,
                Some(&psk),
                Some(&info.peer_identity),
                None,
            );
            let initial = handshake.build_initial_message();
            self.handshake = Some(handshake);
            if let (Some(message), Some(websocket)) = (initial, self.websocket_client.as_mut()) {
                websocket.write(&message);
            }
            self.tunnel_state = if self.tunnel_state == TunnelState::WaitingForEid {
                TunnelState::HandshakeSent
            } else {
                TunnelState::WaitingForConnectSignal
            };
        }

        true
    }

    /// `DeviceTransactJSON`: sends a JSON request to the device.
    pub fn device_transact_json(&mut self, json: Vec<u8>, callback: DeviceCallback) -> CancelToken {
        self.do_transact(MessageType::Json, json, callback)
    }

    /// `features()`: the features that the peer's post-handshake message
    /// advertises. `None` if the tunnel failed before receiving it.
    pub fn features(&self) -> Option<&BTreeSet<Feature>> {
        debug_assert!(self.features.is_some() || self.tunnel_state == TunnelState::Error);
        self.features.as_ref()
    }

    /// `tunnel_server_domain()`.
    pub fn tunnel_server_domain(&self) -> KnownDomainId {
        match &self.info {
            Info::Qr(info) => info.tunnel_server_domain,
            Info::Paired(info) => info.tunnel_server_domain,
        }
    }

    /// `GetNumEstablishedConnectionInstancesForTesting`: the number of live
    /// `EstablishedConnection` objects. It is only for tests, to check for leaks.
    pub fn get_num_established_connection_instances_for_testing() -> i32 {
        NUM_ESTABLISHED_CONNECTION_INSTANCES.with(Cell::get)
    }

    /// `OnTunnelReady`: the tunnel server has answered the connection. Called
    /// once, by the caller, after [`TunnelConnector::create_web_socket`].
    pub fn on_tunnel_ready(
        &mut self,
        result: TunnelResult,
        routing_id: Option<[u8; ROUTING_ID_SIZE]>,
        connect_signal_support: ConnectSignalSupport,
    ) {
        debug_assert_eq!(self.tunnel_state, TunnelState::Connecting);
        let _ = routing_id;

        let crypto = self.crypto;
        match result {
            TunnelResult::Ok => {
                debug_assert!(self.handshake.is_none());
                record_event(CableV2TunnelEvent::TunnelOk, self.tunnel_server_domain());

                match &self.info {
                    Info::Qr(info) => {
                        // A QR handshake can start as soon as the tunnel is connected.
                        self.handshake = Some(HandshakeInitiator::<C, N>::new(
                            crypto,
                            Some(&info.psk),
                            None,
                            Some(&info.local_identity_seed),
                        ));
                    }
                    Info::Paired(info) => {
                        // A paired handshake may be able to start if we have already
                        // seen the BLE advert.
                        if let Some(psk) = info.psk {
                            self.handshake = Some(HandshakeInitiator::<C, N>::new(
                                crypto,
                                Some(&psk),
                                Some(&info.peer_identity),
                                None,
                            ));
                        }
                    }
                }

                let connect_signal = connect_signal_support == ConnectSignalSupport::Yes;
                if let Some(handshake) = self.handshake.as_mut() {
                    let initial = handshake.build_initial_message();
                    if let (Some(message), Some(websocket)) =
                        (initial, self.websocket_client.as_mut())
                    {
                        websocket.write(&message);
                    }
                    self.tunnel_state = if connect_signal {
                        TunnelState::WaitingForConnectSignal
                    } else {
                        TunnelState::HandshakeSent
                    };
                } else {
                    self.tunnel_state = if connect_signal {
                        TunnelState::WaitingForEidOrConnectSignal
                    } else {
                        TunnelState::WaitingForEid
                    };
                }
            }

            TunnelResult::Gone => {
                if let Info::Paired(info) = &mut self.info {
                    // The log says that the contact ID is invalid.
                    record_event(CableV2TunnelEvent::TunnelGone, info.tunnel_server_domain);
                    if let Some(pairing_is_invalid) = info.pairing_is_invalid.take() {
                        pairing_is_invalid();
                    }
                } else {
                    // The log says that the server reported an invalid contact ID for
                    // an unpaired connection.
                    record_event(
                        CableV2TunnelEvent::TunnelFailed410,
                        self.tunnel_server_domain(),
                    );
                }
                // Falls through to the failure, as the C++ does.
                self.fail_tunnel();
            }

            TunnelResult::Failed => self.fail_tunnel(),
        }
    }

    /// The `FAILED` case of `OnTunnelReady`.
    fn fail_tunnel(&mut self) {
        record_event(
            CableV2TunnelEvent::TunnelFailed,
            self.tunnel_server_domain(),
        );
        // The log says that the tunnel failed to connect.
        self.on_error();
    }

    /// `OnTunnelData`: a message from the tunnel, or `None` when the tunnel
    /// closed. After the connection is established, the message goes to the
    /// [`EstablishedConnection`].
    ///
    /// This takes the `Rc`, not `&mut self`: the callbacks of a request run
    /// inside the established connection, and the GetInfo callback of
    /// `DiscoverSupportedProtocolAndDeviceInfo` uses the device. The device is
    /// not borrowed while they run.
    pub fn on_tunnel_data(this: &Rc<RefCell<Self>>, data: Option<&[u8]>) {
        // In `kReady` the socket's events go to the established connection, and
        // that includes the close, which the C++ reports to it as well.
        let (ready, established) = {
            let device = this.borrow();
            (
                device.tunnel_state == TunnelState::Ready,
                device.established_connection.clone(),
            )
        };
        if ready {
            if let Some(connection) = established {
                EstablishedConnection::on_tunnel_data(&connection, data);
            }
            return;
        }

        this.borrow_mut().on_handshake_data(data);
    }

    /// The part of `OnTunnelData` before the connection is established.
    fn on_handshake_data(&mut self, data: Option<&[u8]>) {
        let Some(data) = data else {
            self.on_error();
            return;
        };

        match self.tunnel_state {
            TunnelState::Error => {}

            TunnelState::Connecting | TunnelState::WaitingForEid => self.on_error(),

            TunnelState::WaitingForConnectSignal | TunnelState::WaitingForEidOrConnectSignal => {
                self.process_connect_signal(data);
            }

            TunnelState::HandshakeSent => {
                // This is the handshake response.
                let Some(mut handshake) = self.handshake.take() else {
                    self.on_error();
                    return;
                };
                let result = handshake.process_response(data);
                drop(handshake);

                let Some((crypter, handshake_hash)) = result else {
                    // The log says that the caBLEv2 handshake failed.
                    record_event(
                        CableV2TunnelEvent::HandshakeFailed,
                        self.tunnel_server_domain(),
                    );
                    self.on_error();
                    return;
                };
                self.crypter = Some(crypter);
                self.handshake_hash = Some(handshake_hash);
                self.tunnel_state = TunnelState::WaitingForPostHandshakeMessage;
            }

            TunnelState::WaitingForPostHandshakeMessage => {
                self.process_post_handshake_message(data);
            }

            TunnelState::Ready => {
                // Handled by `on_tunnel_data`, before this is reached.
            }
        }
    }

    /// The `kWaitingForPostHandshakeMessage` case of `OnTunnelData`. This is the
    /// post-handshake message, with the getInfo response and, optionally, the
    /// linking information.
    fn process_post_handshake_message(&mut self, data: &[u8]) {
        let crypto = self.crypto;
        let Some(crypter) = self.crypter.as_mut() else {
            self.on_error();
            return;
        };
        let mut decrypted = Vec::new();
        if !crypter.decrypt(crypto, data, &mut decrypted) {
            // The log says that decryption failed for the post-handshake message.
            record_event(
                CableV2TunnelEvent::PostHandshakeFailed,
                self.tunnel_server_domain(),
            );
            self.on_error();
            return;
        }

        let mut protocol_revision = 1;
        let mut payload = read_cbor(&decrypted);
        if payload.is_none() {
            // This message was padded in revision zero, which makes the reader
            // fail.
            protocol_revision = 0;
            payload = decode_padded_cbor_map(&decrypted);
        }
        let Some(payload) = payload.filter(Value::is_map) else {
            // The log says that the post-handshake message did not decode.
            record_event(
                CableV2TunnelEvent::PostHandshakeFailed,
                self.tunnel_server_domain(),
            );
            self.on_error();
            return;
        };
        let Some(map) = map_of(&payload) else {
            self.on_error();
            return;
        };

        let mut features = BTreeSet::new();
        if let Some(features_value) = map.get(&Value::Integer(3)) {
            let Some(array) = array_of(features_value) else {
                // The log says that the features data is invalid.
                record_event(
                    CableV2TunnelEvent::PostHandshakeFailed,
                    self.tunnel_server_domain(),
                );
                self.features = Some(features);
                self.on_error();
                return;
            };
            for capability in array {
                if !capability.is_string() {
                    continue;
                }
                match capability.get_string() {
                    "dc" => {
                        features.insert(Feature::DigitialIdentities);
                    }
                    "ctap" => {
                        features.insert(Feature::Ctap);
                    }
                    _ => {}
                }
            }
        } else {
            // If the peer doesn't advertise any features then we assume that CTAP
            // is supported.
            features.insert(Feature::Ctap);
        }
        let supports_ctap = features.contains(&Feature::Ctap);
        self.features = Some(features);

        if self.must_support_ctap && !supports_ctap {
            // The log says that the caBLE device does not support CTAP.
            record_event(
                CableV2TunnelEvent::PostHandshakeFailed,
                self.tunnel_server_domain(),
            );
            self.on_error();
            return;
        }

        let getinfo = map.get(&Value::Integer(1));
        if supports_ctap {
            let Some(getinfo_bytes) = getinfo.and_then(|value| {
                value
                    .is_bytestring()
                    .then(|| value.get_bytestring().to_vec())
            }) else {
                // The log says that the getInfo response is missing.
                record_event(
                    CableV2TunnelEvent::PostHandshakeFailed,
                    self.tunnel_server_domain(),
                );
                self.on_error();
                return;
            };
            self.getinfo_response_bytes = getinfo_bytes;
        } else if getinfo.is_some() {
            // The log says that a getInfo response was sent without CTAP support.
            record_event(
                CableV2TunnelEvent::PostHandshakeFailed,
                self.tunnel_server_domain(),
            );
            self.on_error();
            return;
        }

        // Linking information is always optional. It is ignored outside of a QR
        // handshake.
        let linking = map.get(&Value::Integer(2)).cloned();
        if let Some(linking) = linking {
            if !linking.is_map() {
                // The log says that the linking data is invalid.
                record_event(
                    CableV2TunnelEvent::PostHandshakeFailed,
                    self.tunnel_server_domain(),
                );
                self.on_error();
                return;
            }
            if let Info::Qr(info) = &self.info {
                let Some(handshake_hash) = self.handshake_hash else {
                    self.on_error();
                    return;
                };
                let Some(pairing) = Pairing::parse(
                    crypto,
                    &linking,
                    info.tunnel_server_domain,
                    &info.local_identity_seed,
                    &handshake_hash,
                ) else {
                    // The log says that the linking data is invalid.
                    record_event(
                        CableV2TunnelEvent::PostHandshakeFailed,
                        self.tunnel_server_domain(),
                    );
                    self.on_error();
                    return;
                };
                // The log says that the linking information was processed. The
                // callback runs here, before the connection is established, as in
                // the C++.
                if let Some(callback) = info.pairing_callback.clone() {
                    callback(pairing);
                }
            }
        } else {
            // The log says that no linking information was received.
        }

        // The log says that the connection was established.
        record_event(
            CableV2TunnelEvent::TunnelEstablished,
            self.tunnel_server_domain(),
        );

        let Some(handshake_hash) = self.handshake_hash else {
            self.on_error();
            return;
        };
        let (websocket, crypter) = match (self.websocket_client.take(), self.crypter.take()) {
            (Some(websocket), Some(crypter)) => (websocket, crypter),
            _ => {
                self.on_error();
                return;
            }
        };
        let qr_info = match &self.info {
            Info::Qr(info) => Some((info.pairing_callback.clone(), info.local_identity_seed)),
            Info::Paired(_) => None,
        };
        let domain = self.tunnel_server_domain();
        let connection = EstablishedConnection::create(
            self.queue.clone(),
            crypto,
            websocket,
            protocol_revision,
            crypter,
            &handshake_hash,
            domain,
            qr_info,
        );
        self.established_connection = Some(connection);
        self.tunnel_state = TunnelState::Ready;

        // The event runs after the state is updated.
        if let Some(event_callback) = self.event_callback.clone() {
            event_callback(Event::Ready);
        }

        if let Some((feature_list, done)) = self.discover_callback.take() {
            // The C++ CHECKs this.
            assert!(self.features.is_some(), "CHECK failed: features are known");
            self.discover_supported_protocol_and_device_info_with(&feature_list, done);
        }
    }

    /// The `kWaitingForConnectSignal` and `kWaitingForEIDOrConnectSignal` cases.
    fn process_connect_signal(&mut self, data: &[u8]) {
        if data != [0] {
            // The log says that the connect signal is bad.
            self.on_error();
            return;
        }
        // The log says that the authenticator has connected to the tunnel server.
        self.tunnel_state = if self.tunnel_state == TunnelState::WaitingForConnectSignal {
            TunnelState::HandshakeSent
        } else {
            TunnelState::WaitingForEid
        };
        if let Some(event_callback) = self.event_callback.clone() {
            event_callback(Event::PhoneConnected);
        }
    }

    /// `OnError`.
    fn on_error(&mut self) {
        let previous_state = self.tunnel_state;
        self.tunnel_state = TunnelState::Error;

        if previous_state == TunnelState::Ready {
            debug_assert!(self.websocket_client.is_none());
            if let Some(connection) = self.established_connection.take() {
                EstablishedConnection::close(&connection);
            }
        } else {
            self.features = None;
            // Dropping the socket can run code, so it is dropped first.
            let socket = self.websocket_client.take();
            drop(socket);
            if let Some((feature_list, done)) = self.discover_callback.take() {
                self.discover_supported_protocol_and_device_info_with(&feature_list, done);
            }
        }
    }

    /// `DoTransact`.
    fn do_transact(
        &mut self,
        msg_type: MessageType,
        msg: Vec<u8>,
        callback: DeviceCallback,
    ) -> CancelToken {
        if self.tunnel_state == TunnelState::Error {
            self.queue.post(move || callback(None));
            return INVALID_CANCEL_TOKEN + 1;
        }
        assert_eq!(
            self.tunnel_state,
            TunnelState::Ready,
            "CHECK_EQ(state_, kReady)"
        );
        assert!(
            msg_type != MessageType::Ctap
                || self
                    .features
                    .as_ref()
                    .is_some_and(|f| f.contains(&Feature::Ctap)),
            "CHECK failed: CTAP needs the CTAP feature"
        );

        let is_get_info = msg_type == MessageType::Ctap
            && msg.len() == 1
            && msg[0] == CtapRequestCommand::AuthenticatorGetInfo as u8;
        if !is_get_info {
            let Some(connection) = self.established_connection.clone() else {
                panic!("CHECK failed: the connection is established in state kReady");
            };
            // Cancelation is not supported here. It would need the GMSCore action
            // to be cancelable on Android, which it currently is not.
            connection.borrow_mut().transact(msg_type, msg, callback);
            return INVALID_CANCEL_TOKEN + 1;
        }

        assert!(
            !self.getinfo_response_bytes.is_empty(),
            "CHECK failed: the getInfo response is known"
        );
        let mut reply = Vec::with_capacity(1 + self.getinfo_response_bytes.len());
        reply.push(CtapDeviceResponseCode::Success as u8);
        reply.extend_from_slice(&self.getinfo_response_bytes);
        self.queue.post(move || callback(Some(reply)));

        INVALID_CANCEL_TOKEN + 1
    }

    /// `DiscoverSupportedProtocolAndDeviceInfo`, with the feature list that the
    /// base class uses to read the getInfo response.
    fn discover_supported_protocol_and_device_info_with(
        &mut self,
        feature_list: &FeatureList,
        done: Box<dyn FnOnce()>,
    ) {
        let has_ctap = self
            .features
            .as_ref()
            .is_some_and(|features| features.contains(&Feature::Ctap));
        if has_ctap {
            // The base class sends the getInfo request.
            self.base_discover(feature_list, done);
        } else if self.features.is_none() && self.tunnel_state != TunnelState::Error {
            // The post-handshake message has not been processed yet.
            self.discover_callback = Some((feature_list.clone(), done));
        } else {
            // Either this is a non-CTAP2 device, in which case making a getInfo
            // request doesn't make sense, or else the state is `kError` and we
            // can't. Here CTAP2 is set to satisfy other parts of the stack, but
            // `DoTransact` CHECKs that it is never used.
            let zero_aaguid = [0u8; AAGUID_LENGTH];
            self.device_state.supported_protocol = ProtocolVersion::Ctap2;
            self.set_device_info(AuthenticatorGetInfoResponse::new(
                BTreeSet::from([ProtocolVersion::Ctap2]),
                BTreeSet::from([Ctap2Version::Ctap20]),
                zero_aaguid,
            ));
            self.queue.post(done);
        }
    }

    /// The base class `FidoDevice::DiscoverSupportedProtocolAndDeviceInfo`. It
    /// is the default body of the trait, which this type can't call.
    fn base_discover(&mut self, feature_list: &FeatureList, done: Box<dyn FnOnce()>) {
        self.device_state.supported_protocol = ProtocolVersion::Ctap2;
        let weak = self.get_weak_ptr();
        let feature_list = feature_list.clone();
        let command = vec![CtapRequestCommand::AuthenticatorGetInfo as u8];
        let _token = self.device_transact(
            command,
            Box::new(move |response| {
                if let Some(device) = weak.upgrade() {
                    let proceed = device
                        .borrow_mut()
                        .on_device_info_received(&feature_list, response);
                    if proceed {
                        done();
                    }
                }
            }),
        );
    }
}

impl<C: Crypto + 'static, N: NoiseState + 'static> Drop for FidoTunnelDevice<C, N> {
    /// `~FidoTunnelDevice`.
    fn drop(&mut self) {
        if self.tunnel_state == TunnelState::Ready {
            if let Some(connection) = self.established_connection.take() {
                EstablishedConnection::close(&connection);
            }
        }
    }
}

impl<C: Crypto + 'static, N: NoiseState + 'static> FidoDevice for FidoTunnelDevice<C, N> {
    fn state(&self) -> &FidoDeviceState {
        &self.device_state
    }

    fn state_mut(&mut self) -> &mut FidoDeviceState {
        &mut self.device_state
    }

    /// `DeviceTransact`: a CTAP request.
    fn device_transact(&mut self, command: Vec<u8>, callback: DeviceCallback) -> CancelToken {
        self.do_transact(MessageType::Ctap, command, callback)
    }

    /// `Cancel`. The C++ only checks the sequence.
    fn cancel(&mut self, _token: CancelToken) {}

    /// `GetId`: `tunnel-` and the hex of the device ID.
    fn get_id(&self) -> String {
        format!("tunnel-{}", hex_encode(&self.id))
    }

    /// `DeviceTransport`: a tunnel is a hybrid transport.
    fn device_transport(&self) -> FidoTransportProtocol {
        FidoTransportProtocol::Hybrid
    }

    /// `GetTunnelDevice`: this device.
    fn get_tunnel_device(&mut self) -> Option<&mut dyn FidoTunnelDeviceTrait> {
        Some(self)
    }

    /// `GetWeakPtr`.
    fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>> {
        self.weak_self.clone()
    }

    /// `DiscoverSupportedProtocolAndDeviceInfo`.
    fn discover_supported_protocol_and_device_info(
        &mut self,
        feature_list: &FeatureList,
        done: Box<dyn FnOnce()>,
    ) {
        self.discover_supported_protocol_and_device_info_with(feature_list, done);
    }
}

impl<C: Crypto + 'static, N: NoiseState + 'static> FidoTunnelDeviceTrait
    for FidoTunnelDevice<C, N>
{
}

#[cfg(test)]
mod tests {
    use super::*;
    use device_fido_cable_3::traits::NoiseHandshakeType;

    #[test]
    fn websocket_options_are_block_all_cookies_and_maximum_priority() {
        assert_eq!(get_websocket_options(), 1 | 4);
    }

    /// The CBOR map `{1: 2}`, which is three bytes.
    const MAP_BYTES: [u8; 3] = [0xA1, 0x01, 0x02];

    fn expected_map() -> Value {
        let mut map = MapValue::new();
        map.insert(Value::Integer(1), Value::Integer(2));
        Value::Map(map)
    }

    #[test]
    fn padded_map_in_the_current_format_decodes() {
        // Five zero bytes of padding, then the padding length as a native-endian
        // `u16`.
        let mut input = MAP_BYTES.to_vec();
        input.extend_from_slice(&[0; 5]);
        input.extend_from_slice(&5u16.to_ne_bytes());
        assert_eq!(decode_padded_cbor_map(&input), Some(expected_map()));
    }

    #[test]
    fn padded_map_in_the_old_format_decodes() {
        // Five zero bytes of padding, then one byte that is the number of
        // padding bytes before it. The current format is tried first, and does
        // not fit.
        let mut input = MAP_BYTES.to_vec();
        input.extend_from_slice(&[0; 5]);
        input.push(5);
        assert_eq!(decode_padded_cbor_map(&input), Some(expected_map()));
    }

    #[test]
    fn padding_longer_than_the_input_is_refused() {
        let mut input = MAP_BYTES.to_vec();
        input.extend_from_slice(&[0xFF, 0xFF]);
        assert_eq!(decode_padded_cbor_map(&input), None);
        assert_eq!(decode_padded_cbor_map(&[]), None);
    }

    #[test]
    fn a_padded_value_that_is_not_a_map_is_refused() {
        // The CBOR integer 2, with no padding, in the current format.
        let mut input = vec![0x02];
        input.extend_from_slice(&0u16.to_ne_bytes());
        assert_eq!(decode_padded_cbor_map(&input), None);
    }

    /// A `Crypto` whose functions all panic. The test below decrypts nothing,
    /// so it reaches none of them.
    struct NoCryptoHere;

    impl Crypto for NoCryptoHere {
        type Key = ();
        type Point = ();
        fn sha256(&self, _: &[u8]) -> [u8; 32] {
            panic!("the hash is not expected in this test")
        }
        fn hmac_sha256(&self, _: &[u8], _: &[u8]) -> [u8; 32] {
            panic!("HMAC is not expected in this test")
        }
        fn hkdf_sha256(&self, _: &mut [u8], _: &[u8], _: &[u8], _: &[u8]) {
            panic!("HKDF is not expected in this test")
        }
        fn aes256_encrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
            panic!("AES is not expected in this test")
        }
        fn aes256_decrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
            panic!("AES is not expected in this test")
        }
        fn aes256_gcm_seal(&self, _: &[u8; 32], _: &[u8; 12], _: &[u8]) -> Vec<u8> {
            panic!("AES-GCM is not expected in this test")
        }
        fn aes256_gcm_open(&self, _: &[u8; 32], _: &[u8; 12], _: &[u8]) -> Option<Vec<u8>> {
            panic!("AES-GCM is not expected in this test")
        }
        fn p256_key_from_seed(&self, _: &[u8; 32]) -> Option<()> {
            panic!("P-256 is not expected in this test")
        }
        fn p256_generate_key(&self) -> Option<()> {
            panic!("P-256 is not expected in this test")
        }
        fn p256_public_uncompressed(&self, _: &()) -> [u8; 65] {
            panic!("P-256 is not expected in this test")
        }
        fn p256_public_compressed(&self, _: &()) -> [u8; 33] {
            panic!("P-256 is not expected in this test")
        }
        fn p256_point_from_x962(&self, _: &[u8]) -> Option<()> {
            panic!("P-256 is not expected in this test")
        }
        fn p256_point_to_uncompressed(&self, _: &()) -> [u8; 65] {
            panic!("P-256 is not expected in this test")
        }
        fn p256_ecdh(&self, _: &(), _: &()) -> Option<[u8; 32]> {
            panic!("P-256 is not expected in this test")
        }
    }

    /// A `NoiseState` whose functions all panic. The handshake is not run.
    struct NoNoise;

    impl NoiseState for NoNoise {
        fn new() -> Self {
            NoNoise
        }
        fn init(&mut self, _: NoiseHandshakeType) {
            panic!("the handshake is not expected in this test")
        }
        fn mix_hash(&mut self, _: &[u8]) {
            panic!("the handshake is not expected in this test")
        }
        fn mix_key(&mut self, _: &[u8]) {
            panic!("the handshake is not expected in this test")
        }
        fn mix_key_and_hash(&mut self, _: &[u8]) {
            panic!("the handshake is not expected in this test")
        }
        fn encrypt_and_hash(&mut self, _: &[u8]) -> Vec<u8> {
            panic!("the handshake is not expected in this test")
        }
        fn decrypt_and_hash(&mut self, _: &[u8]) -> Option<Vec<u8>> {
            panic!("the handshake is not expected in this test")
        }
        fn handshake_hash(&self) -> [u8; 32] {
            panic!("the handshake is not expected in this test")
        }
        fn traffic_keys(&self) -> ([u8; 32], [u8; 32]) {
            panic!("the handshake is not expected in this test")
        }
    }

    /// A socket that must not be written to in this test.
    struct NullSocket;

    impl TunnelWebSocket for NullSocket {
        fn write(&mut self, _: &[u8]) {
            panic!("nothing is written in this test")
        }
    }

    struct NoConnector;

    impl TunnelConnector for NoConnector {
        fn create_web_socket(
            &self,
            _: &str,
            _: &str,
            _: u32,
            _: Vec<(String, String)>,
        ) -> Box<dyn TunnelWebSocket> {
            panic!("no connection is made in this test")
        }
    }

    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            out.fill(0x5A);
        }
    }

    #[test]
    fn a_closed_tunnel_in_the_ready_state_reaches_the_established_connection() {
        // In `kReady` the socket's events go to the `EstablishedConnection`, as
        // the C++ reparents them. A closed tunnel there runs the pending request
        // with no reply, and the connection moves to `kRemoteShutdown`. The
        // device stays in `kReady`.
        static CRYPTO: NoCryptoHere = NoCryptoHere;
        let queue = TaskQueue::default();
        let info = Info::Qr(QrInfo {
            psk: [0; PSK_SIZE],
            pairing_callback: None,
            local_identity_seed: [0; QR_SEED_SIZE],
            tunnel_server_domain: KnownDomainId::new(0),
        });
        let device = FidoTunnelDevice::<NoCryptoHere, NoNoise>::new_with(
            queue.clone(),
            Rc::new(NoConnector),
            Rc::new(FixedRandom),
            &CRYPTO,
            info,
            None,
            false,
        );
        let connection = EstablishedConnection::create(
            queue,
            &CRYPTO,
            Box::new(NullSocket),
            1,
            Crypter::new([0; 32], [0; 32]),
            &[0; 32],
            KnownDomainId::new(0),
            None,
        );
        let reply: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&reply);
        connection.borrow_mut().callback = Some(Box::new(move |result: Option<Vec<u8>>| {
            *seen.borrow_mut() = Some(result);
        }));
        device.borrow_mut().tunnel_state = TunnelState::Ready;
        device.borrow_mut().established_connection = Some(Rc::clone(&connection));
        FidoTunnelDevice::on_tunnel_data(&device, None);
        assert_eq!(device.borrow().tunnel_state, TunnelState::Ready);
        assert_eq!(*reply.borrow(), Some(None));
        assert_eq!(connection.borrow().state, ConnectionState::RemoteShutdown);
    }

    #[test]
    fn a_request_callback_in_the_ready_state_can_use_the_device() {
        // The GetInfo callback of `DiscoverSupportedProtocolAndDeviceInfo` uses
        // the device while the reply is being delivered. The device must not be
        // borrowed then, or that borrow panics.
        static CRYPTO: NoCryptoHere = NoCryptoHere;
        let queue = TaskQueue::default();
        let info = Info::Qr(QrInfo {
            psk: [0; PSK_SIZE],
            pairing_callback: None,
            local_identity_seed: [0; QR_SEED_SIZE],
            tunnel_server_domain: KnownDomainId::new(0),
        });
        let device = FidoTunnelDevice::<NoCryptoHere, NoNoise>::new_with(
            queue.clone(),
            Rc::new(NoConnector),
            Rc::new(FixedRandom),
            &CRYPTO,
            info,
            None,
            false,
        );
        let connection = EstablishedConnection::create(
            queue,
            &CRYPTO,
            Box::new(NullSocket),
            1,
            Crypter::new([0; 32], [0; 32]),
            &[0; 32],
            KnownDomainId::new(0),
            None,
        );
        let used_device = Rc::new(Cell::new(false));
        let weak = Rc::downgrade(&device);
        let flag = Rc::clone(&used_device);
        connection.borrow_mut().callback = Some(Box::new(move |_: Option<Vec<u8>>| {
            let device = weak.upgrade().expect("the device is alive");
            let _borrow = device.borrow_mut();
            flag.set(true);
        }));
        device.borrow_mut().tunnel_state = TunnelState::Ready;
        device.borrow_mut().established_connection = Some(Rc::clone(&connection));
        FidoTunnelDevice::on_tunnel_data(&device, None);
        assert!(used_device.get());
    }
}
