// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/enclave/transact.h` and `.cc`: one transaction with the
//! enclave over a WebSocket. It runs the Noise handshake, checks the
//! attestation of the enclave, sends the signed and encrypted request and
//! reports the decrypted response.
//!
//! The C++ globals are arguments here, in [`TransactEnv`]: the crypto
//! implementation, the hash primitives, the attestation check, the WebSocket
//! transport, the network context factory, the feature list, the histograms,
//! the clock and the send-cookies switch.
//!
//! The transaction is an `Rc<RefCell<_>>`. The WebSocket client holds a `Weak`
//! reference to it, as the C++ `WeakPtr` does. The client is kept in its own
//! `Rc<RefCell<_>>`, shared with the handle returned by [`transact`], so that
//! the response of the client can be handled while the client is borrowed.
//! Responses from the client, and the completion of the signing callback, are
//! handled in posted tasks, and the transaction is not borrowed while a
//! callback runs.
//!
//! Logging (`FIDO_LOG`), including the diagnostic dumps of requests and
//! responses, is left out.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chrome_installer_s1::device::fido::enclave::types::{EnclaveIdentity, SigningCallback};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::Value;
use crypto_s1::primitives::Primitives;
use device_fido_cable_3::handshake::{Crypter, HandshakeInitiator, RESPONSE_SIZE};
use device_fido_cable_3::traits::{Crypto, NoiseState};
use device_fido_s1::features::{
    WEBAUTHN_ENCLAVE_ATTESTATION, WEBAUTHN_ENCLAVE_AUTHENTICATOR_DELAY,
};
use device_fido_s1::network_context_factory::NetworkContextFactory;
use device_fido_s11::enclave_attestation::AttestationResult;
use device_fido_s3::enclave_websocket_client::{
    EnclaveWebSocketClient, EnclaveWebSocketTransport, OnResponseCallback, SocketStatus,
};
use device_fido_s8::device_operation::current_default;

use crate::enclave_protocol_utils::build_command_request_body;

/// This is used for metrics and must be kept in sync with the corresponding
/// entry in tools/metrics/histograms/metadata/webauthn/enums.xml.
/// Entries should not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnclaveTransactionResult {
    /// `kSuccess`.
    Success = 0,
    /// `kUnknownClient`.
    UnknownClient = 1,
    /// `kMissingKey`.
    MissingKey = 2,
    /// `kSignatureVerificationFailed`.
    SignatureVerificationFailed = 3,
    /// `kHandshakeFailed`.
    HandshakeFailed = 4,
    /// `kDecryptionFailed`.
    DecryptionFailed = 5,
    /// `kParseFailure`.
    ParseFailure = 6,
    /// `kOtherError`.
    OtherError = 7,
    /// `kWebSocketError`.
    WebSocketError = 8,
}

/// `kMaxValue` of [`EnclaveTransactionResult`].
pub const ENCLAVE_TRANSACTION_RESULT_MAX_VALUE: EnclaveTransactionResult =
    EnclaveTransactionResult::WebSocketError;

/// `device::enclave::TransactError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactError {
    // The first group of error codes represent values received from the service
    // for whole message failures, which means no individual requests within the
    // message were processed.
    // They need to match 'Error' in
    // //third_party/cloud_authenticator/processor/src/lib.rs.
    /// `kUnknownClient`.
    UnknownClient = 0,
    /// `kMissingKey`.
    MissingKey = 1,
    /// `kSignatureVerificationFailed`.
    SignatureVerificationFailed = 2,

    // The following are internal codes that don't correspond to any specific
    // service response:
    /// `kHandshakeFailed`.
    HandshakeFailed = 3,
    /// `kSigningFailed`.
    SigningFailed = 4,
    /// `kUnknownServiceError`.
    UnknownServiceError = 5,
    /// `kWebSocketError`.
    WebSocketError = 6,

    /// `kOther`: mainly invalid responses received from the service.
    Other = 7,
}

/// `device::enclave::EnclaveTransactionTypeForUMA`: the type of transaction,
/// for the UMA logging. These correspond to either a single enclave command, or
/// a concatenation of multiple commands in a single transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnclaveTransactionTypeForUMA {
    /// `kDeviceRegister`.
    DeviceRegister,
    /// `kKeysWrapSecrets`.
    KeysWrapSecrets,
    /// `kDeviceForget`.
    DeviceForget,
    /// `kRecoveryKeyStoreWrapPINAndSecret`.
    RecoveryKeyStoreWrapPinAndSecret,
    /// `kRecoveryKeyStoreRewrapPIN`.
    RecoveryKeyStoreRewrapPin,
    /// `kRecoveryKeyStoreWrapPINAndKeysWrap`.
    RecoveryKeyStoreWrapPinAndKeysWrap,
    /// `kPasskeyAssert`.
    PasskeyAssert,
    /// `kPasskeyCreate`.
    PasskeyCreate,
}

/// `TransactionTypeToSuffix`.
fn transaction_type_to_suffix(transaction_type: EnclaveTransactionTypeForUMA) -> &'static str {
    match transaction_type {
        EnclaveTransactionTypeForUMA::DeviceRegister => ".DeviceRegister",
        EnclaveTransactionTypeForUMA::KeysWrapSecrets => ".KeysWrapSecrets",
        EnclaveTransactionTypeForUMA::DeviceForget => ".DeviceForget",
        EnclaveTransactionTypeForUMA::RecoveryKeyStoreWrapPinAndSecret => {
            ".RecoveryKeyStoreWrapPINAndSecret"
        }
        EnclaveTransactionTypeForUMA::RecoveryKeyStoreRewrapPin => ".RecoveryKeyStoreRewrapPIN",
        EnclaveTransactionTypeForUMA::RecoveryKeyStoreWrapPinAndKeysWrap => {
            ".RecoveryKeyStoreWrapPINAndKeysWrap"
        }
        EnclaveTransactionTypeForUMA::PasskeyAssert => ".PasskeyAssert",
        EnclaveTransactionTypeForUMA::PasskeyCreate => ".PasskeyCreate",
    }
}

/// The attestation check of the enclave: `ProcessAttestation`. It is a trait
/// because it needs the key library and the signature checks of BoringSSL.
pub trait EnclaveAttestation {
    /// Checks the attestation, which is a CBOR map that the enclave sends after
    /// the handshake, and that is signed with `handshake_hash`. Returns the
    /// firmware versions of the CPU, or the reason the check failed.
    fn process_attestation(
        &self,
        attestation: &[u8],
        handshake_hash: &[u8; 32],
    ) -> Result<AttestationResult, String>;
}

/// The callback of a transaction.
pub type TransactCallback = Box<dyn FnOnce(Result<Value, TransactError>)>;

/// The things that a transaction takes from the process. `crypto` lives for
/// the whole program, as BoringSSL does in C++.
pub struct TransactEnv<C: Crypto + 'static, N: NoiseState + 'static> {
    /// The crypto implementation of the handshake and the crypter.
    pub crypto: &'static C,
    /// The hash primitives, for the signed command.
    pub primitives: Rc<dyn Primitives>,
    /// The attestation check. It runs when `kWebAuthnEnclaveAttestation` is on.
    pub attestation: Rc<dyn EnclaveAttestation>,
    /// The WebSocket transport.
    pub transport: Rc<dyn EnclaveWebSocketTransport>,
    /// The network context factory of the WebSocket client.
    pub network_context_factory: NetworkContextFactory,
    /// The feature list.
    pub features: Rc<FeatureList>,
    /// The histograms, for the metrics.
    pub histograms: Histograms,
    /// The clock, for the latency.
    pub clock: Rc<dyn Clock>,
    /// Whether the WebSocket client sends cookies
    /// (`--enclave-send-cookies`).
    pub send_cookies: bool,
    noise: PhantomData<N>,
}

impl<C: Crypto + 'static, N: NoiseState + 'static> TransactEnv<C, N> {
    /// Makes the environment of a transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        crypto: &'static C,
        primitives: Rc<dyn Primitives>,
        attestation: Rc<dyn EnclaveAttestation>,
        transport: Rc<dyn EnclaveWebSocketTransport>,
        network_context_factory: NetworkContextFactory,
        features: Rc<FeatureList>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
        send_cookies: bool,
    ) -> Self {
        Self {
            crypto,
            primitives,
            attestation,
            transport,
            network_context_factory,
            features,
            histograms,
            clock,
            send_cookies,
            noise: PhantomData,
        }
    }
}

/// `device::enclave::EnclaveTransaction`: the handle of a transaction in
/// progress. Dropping it cancels the transaction, and its callback does not
/// run. The C++ class has no methods; [`EnclaveTransaction::client`] is the
/// WebSocket client, which the caller feeds with the events of the transport.
pub trait EnclaveTransaction {
    /// The WebSocket client of the transaction, until the transaction has
    /// finished.
    fn client(&self) -> Option<Rc<RefCell<EnclaveWebSocketClient>>>;
}

/// What a response of the client leads to.
enum Step {
    /// The transaction is finished with this result.
    Complete(Result<Value, TransactError>),
    /// The command is built, and it is signed by `signing`.
    Sign {
        command: Value,
        signing: Option<SigningCallback>,
        handshake_hash: [u8; 32],
    },
}

/// `Transaction`: the state of one transaction.
struct Transaction<C: Crypto + 'static, N: NoiseState + 'static> {
    env: Rc<TransactEnv<C, N>>,
    transaction_type: EnclaveTransactionTypeForUMA,
    request: Value,
    signing_callback: Option<SigningCallback>,
    callback: Option<TransactCallback>,
    handshake: HandshakeInitiator<'static, C, N>,
    client: Option<Rc<RefCell<EnclaveWebSocketClient>>>,
    crypter: Option<Crypter>,
    handshake_hash: Option<[u8; 32]>,
    done_handshake: bool,
    start_time: Option<TimeTicks>,
    request_size: Option<usize>,
    response_size: Option<usize>,
    transaction_result: Option<EnclaveTransactionResult>,
    weak_self: Weak<RefCell<Self>>,
}

impl<C: Crypto + 'static, N: NoiseState + 'static> Transaction<C, N> {
    /// `RecordTransactionResult`.
    fn record_transaction_result(&mut self, result: EnclaveTransactionResult) {
        self.transaction_result = Some(result);
    }

    /// `RecordMetrics`: the detailed and the aggregate histograms.
    ///
    /// # Panics
    ///
    /// If the transaction has not started, which the C++ `CHECK` also rules out.
    fn record_metrics(&self) {
        let cmd_suffix = transaction_type_to_suffix(self.transaction_type);
        let detailed_prefix = format!("WebAuthentication.EnclaveTransaction{cmd_suffix}");
        let aggregate_prefix = "WebAuthentication.EnclaveTransaction";
        let histograms = &self.env.histograms;

        let Some(start_time) = self.start_time else {
            panic!("CHECK failed: !start_time_.is_null()");
        };
        let latency = self.env.clock.now_ticks() - start_time;

        if let Some(result) = self.transaction_result {
            histograms.record(&format!("{detailed_prefix}.Result"), result as i64);
            histograms.record(&format!("{aggregate_prefix}.Result"), result as i64);
        }

        histograms.record(&format!("{detailed_prefix}.Latency"), latency.in_millis());
        histograms.record(&format!("{aggregate_prefix}.Latency"), latency.in_millis());

        if let Some(request_size) = self.request_size {
            histograms.record(
                &format!("{detailed_prefix}.RequestSize"),
                request_size as i64,
            );
            histograms.record(
                &format!("{aggregate_prefix}.RequestSize"),
                request_size as i64,
            );
        }

        if let Some(response_size) = self.response_size {
            histograms.record(
                &format!("{detailed_prefix}.ResponseSize"),
                response_size as i64,
            );
            histograms.record(
                &format!("{aggregate_prefix}.ResponseSize"),
                response_size as i64,
            );
        }
    }

    /// `CompleteHandshake`: processes the handshake response, and checks the
    /// attestation that follows it.
    fn complete_handshake(&mut self, data: &[u8]) -> bool {
        if data.len() < RESPONSE_SIZE {
            return false;
        }
        let (response, attestation) = data.split_at(RESPONSE_SIZE);

        let Some((crypter, handshake_hash)) = self.handshake.process_response(response) else {
            return false;
        };

        if self.env.features.is_enabled(&WEBAUTHN_ENCLAVE_ATTESTATION) {
            // The C++ notes that a minimum firmware version is not enforced yet, and
            // that an UMA for attestation failures would help. `attestation_result`
            // is not checked against a bar here.
            if self
                .env
                .attestation
                .process_attestation(attestation, &handshake_hash)
                .is_err()
            {
                return false;
            }
        }

        self.crypter = Some(crypter);
        self.handshake_hash = Some(handshake_hash);
        self.done_handshake = true;

        true
    }

    /// `OnData`, up to the point where the transaction must not be borrowed:
    /// the signing and the completion.
    fn on_data_step(&mut self, status: SocketStatus, data: Vec<u8>) -> Step {
        if status != SocketStatus::Ok {
            self.record_transaction_result(EnclaveTransactionResult::WebSocketError);
            return Step::Complete(Err(TransactError::WebSocketError));
        }

        if !self.done_handshake {
            if !self.complete_handshake(&data) {
                self.record_transaction_result(EnclaveTransactionResult::HandshakeFailed);
                return Step::Complete(Err(TransactError::HandshakeFailed));
            }

            let command = std::mem::replace(&mut self.request, Value::Null);
            let signing = self.signing_callback.take();
            return Step::Sign {
                command,
                signing,
                handshake_hash: self.handshake_hash.unwrap_or_default(),
            };
        }

        self.response_size = Some(data.len());
        let crypto = self.env.crypto;
        let mut plaintext = Vec::new();
        let decrypted = match self.crypter.as_mut() {
            Some(crypter) => crypter.decrypt(crypto, &data, &mut plaintext),
            None => false,
        };
        if !decrypted {
            self.record_transaction_result(EnclaveTransactionResult::DecryptionFailed);
            return Step::Complete(Err(TransactError::Other));
        }

        let Some(response) = Reader::read(&plaintext, None, CBOR_MAX_DEPTH) else {
            self.record_transaction_result(EnclaveTransactionResult::ParseFailure);
            return Step::Complete(Err(TransactError::Other));
        };
        let Value::Map(map) = &response else {
            self.record_transaction_result(EnclaveTransactionResult::ParseFailure);
            return Step::Complete(Err(TransactError::Other));
        };

        if let Some(ok) = map.get(&Value::from("ok")) {
            self.record_transaction_result(EnclaveTransactionResult::Success);
            return Step::Complete(Ok(ok.clone()));
        }

        if let Some(Value::Integer(code)) = map.get(&Value::from("err")) {
            // The C++ `int` is narrowed from the 64-bit CBOR integer.
            let code = *code as i32;
            if code == TransactError::UnknownClient as i32 {
                self.record_transaction_result(EnclaveTransactionResult::UnknownClient);
                return Step::Complete(Err(TransactError::UnknownClient));
            }
            if code == TransactError::MissingKey as i32 {
                self.record_transaction_result(EnclaveTransactionResult::MissingKey);
                return Step::Complete(Err(TransactError::MissingKey));
            }
            if code == TransactError::SignatureVerificationFailed as i32 {
                self.record_transaction_result(
                    EnclaveTransactionResult::SignatureVerificationFailed,
                );
                return Step::Complete(Err(TransactError::SignatureVerificationFailed));
            }
            // Any other code deliberately falls through to
            // kUnknownServiceError.
        }
        self.record_transaction_result(EnclaveTransactionResult::OtherError);
        Step::Complete(Err(TransactError::UnknownServiceError))
    }

    /// `OnTransactionComplete`: records the metrics, drops the client, and runs
    /// the callback. The callback runs after the transaction is no longer
    /// borrowed.
    fn finish(this: &Rc<RefCell<Self>>, result: Result<Value, TransactError>) {
        let (callback, client) = {
            let mut transaction = this.borrow_mut();
            transaction.record_metrics();
            (transaction.callback.take(), transaction.client.take())
        };
        drop(client);
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `OnData`: the response of the client.
    fn on_data(this: &Rc<RefCell<Self>>, status: SocketStatus, data: Vec<u8>) {
        let step = this.borrow_mut().on_data_step(status, data);
        match step {
            Step::Complete(result) => Self::finish(this, result),
            Step::Sign {
                command,
                signing,
                handshake_hash,
            } => {
                let (primitives, weak) = {
                    let transaction = this.borrow();
                    (
                        transaction.env.primitives.clone(),
                        transaction.weak_self.clone(),
                    )
                };
                build_command_request_body(
                    primitives.as_ref(),
                    command,
                    signing,
                    &handshake_hash,
                    Box::new(move |request: Option<Vec<u8>>| {
                        if let Some(transaction) = weak.upgrade() {
                            Self::request_ready(&transaction, request);
                        }
                    }),
                );
            }
        }
    }

    /// `RequestReady`: the signed command, which is encrypted and sent.
    fn request_ready(this: &Rc<RefCell<Self>>, request: Option<Vec<u8>>) {
        if this.borrow().callback.is_none() {
            // The signing callback completed after the transaction was finalized.
            return;
        }
        let Some(mut request) = request else {
            // Signing failed, potentially due to the user canceling.
            Self::finish(this, Err(TransactError::SigningFailed));
            return;
        };

        let (encrypted, client) = {
            let mut transaction = this.borrow_mut();
            let crypto = transaction.env.crypto;
            let encrypted = match transaction.crypter.as_mut() {
                Some(crypter) => crypter.encrypt(crypto, &mut request),
                None => false,
            };
            if encrypted {
                transaction.request_size = Some(request.len());
            }
            (encrypted, transaction.client.clone())
        };
        if !encrypted {
            Self::finish(this, Err(TransactError::Other));
            return;
        }
        if let Some(client) = client {
            client.borrow_mut().write(&request);
        }
    }

    /// `StartInternal`: sends the first handshake message.
    fn start_internal(this: &Rc<RefCell<Self>>) {
        let (message, client) = {
            let mut transaction = this.borrow_mut();
            transaction.start_time = Some(transaction.env.clock.now_ticks());
            let message = transaction.handshake.build_initial_message();
            (message, transaction.client.clone())
        };
        match message {
            Some(message) => {
                if let Some(client) = client {
                    client.borrow_mut().write(&message);
                }
            }
            None => {
                this.borrow_mut()
                    .record_transaction_result(EnclaveTransactionResult::HandshakeFailed);
                Self::finish(this, Err(TransactError::HandshakeFailed));
            }
        }
    }

    /// `Start()`. With `kWebAuthnEnclaveAuthenticatorDelay`, the handshake
    /// starts after five seconds. The posted task holds a `Weak` reference, so it
    /// does nothing once the transaction is dropped, as the C++ timer does.
    fn start(this: &Rc<RefCell<Self>>) {
        let delayed = this
            .borrow()
            .env
            .features
            .is_enabled(&WEBAUTHN_ENCLAVE_AUTHENTICATOR_DELAY);
        if delayed {
            let weak = Rc::downgrade(this);
            current_default().post_delayed(TimeDelta::from_secs(5), move || {
                if let Some(transaction) = weak.upgrade() {
                    Self::start_internal(&transaction);
                }
            });
            return;
        }
        Self::start_internal(this);
    }
}

/// The handle of a transaction in progress.
struct TransactionHandle<C: Crypto + 'static, N: NoiseState + 'static> {
    transaction: Rc<RefCell<Transaction<C, N>>>,
}

impl<C: Crypto + 'static, N: NoiseState + 'static> EnclaveTransaction for TransactionHandle<C, N> {
    fn client(&self) -> Option<Rc<RefCell<EnclaveWebSocketClient>>> {
        self.transaction.borrow().client.clone()
    }
}

/// `Transact()`: performs a transaction with the enclave.
///
/// Serialises and sends `request` and calls `callback` with the response, or
/// with an error. The returned handle keeps the transaction alive: dropping it
/// cancels the transaction.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn transact<C: Crypto + 'static, N: NoiseState + 'static>(
    env: Rc<TransactEnv<C, N>>,
    enclave: &EnclaveIdentity,
    access_token: String,
    reauthentication_token: Option<String>,
    request: Value,
    transaction_type: EnclaveTransactionTypeForUMA,
    signing_callback: Option<SigningCallback>,
    callback: TransactCallback,
) -> Box<dyn EnclaveTransaction> {
    let handshake = HandshakeInitiator::new(env.crypto, None, Some(&enclave.public_key), None);
    let transaction = Rc::new_cyclic(|weak| {
        RefCell::new(Transaction {
            env: env.clone(),
            transaction_type,
            request,
            signing_callback,
            callback: Some(callback),
            handshake,
            client: None,
            crypter: None,
            handshake_hash: None,
            done_handshake: false,
            start_time: None,
            request_size: None,
            response_size: None,
            transaction_result: None,
            weak_self: weak.clone(),
        })
    });

    let weak = Rc::downgrade(&transaction);
    let on_response: OnResponseCallback = Box::new(move |status, data| {
        // The response is handled in a posted task, so that the client is not
        // borrowed while the transaction runs.
        let weak = weak.clone();
        current_default().post(move || {
            if let Some(transaction) = weak.upgrade() {
                Transaction::on_data(&transaction, status, data);
            }
        });
    });
    let client = Rc::new(RefCell::new(EnclaveWebSocketClient::new(
        env.transport.clone(),
        enclave.url.clone(),
        access_token,
        reauthentication_token,
        env.network_context_factory.clone(),
        on_response,
        env.histograms.clone(),
        env.send_cookies,
    )));
    transaction.borrow_mut().client = Some(client);

    Transaction::start(&transaction);
    Box::new(TransactionHandle { transaction })
}
