// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/enclave/enclave_authenticator.h` and `.cc`: the
//! `EnclaveAuthenticator`, which makes and checks passkeys through the enclave.
//!
//! The C++ class is a `FidoAuthenticator`. Its state lives in
//! [`EnclaveAuthenticatorCore`], which is shared through an `Rc`, so that the
//! callbacks that the enclave transaction runs can hold a `Weak` reference to
//! it, as the C++ `WeakPtr` does. The methods that the C++ class has as
//! overrides are inherent methods of [`EnclaveAuthenticator`] here.
//!
//! The calls into the enclave protocol and the transport are the trait
//! [`EnclaveProtocol`]. The compression, the data decoder service, the feature
//! list, the enclave identity and the histograms are the values of
//! [`EnclaveDeps`]. The C++ globals are taken from these values, so that the
//! tests can replace them.
//!
//! `FIDO_LOG` is not ported.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chrome_installer_s1::device::fido::enclave::types::{
    ClaimedPin, CredentialRequest, EnclaveIdentity, PinValidationResult, SigningCallback,
    UserPresentAndVerifiedBits,
};
use chrome_installer_s1::device::fido::json_request::JsonRequest;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64url_encode, hex_encode};
use chromium_base::value::Value as JsonValue;
use chromium_proto::components::sync::protocol::webauthn_credential_specifics::{
    WebauthnCredentialSpecifics, WebauthnCredentialSpecifics_EncryptedDataOneof,
};
use components_cbor_s1::values::Value as CborValue;
use crypto_s1::random::rand_bytes_as_array;
use device_fido_s1::features::WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION;
use device_fido_s1::fido_constants::MAX_LARGE_BLOB_READ_SIZE;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::{AuthenticatorType, LargeBlobSupportType};
use device_fido_s1::network_context_factory::NetworkContextFactory;
use device_fido_s12::enclave_protocol_utils::{build_add_uv_key_command, ErrorResponse};
use device_fido_s12::transact::{
    EnclaveTransaction, EnclaveTransactionTypeForUMA, TransactCallback, TransactError,
};
use device_fido_s2::enclave_constants::{
    get_request_error, RequestError, RECOVERY_KEY_STORE_CERT_FILE_URL,
    RECOVERY_KEY_STORE_SIG_FILE_URL,
};
use device_fido_s2::enclave_metrics::{record_event, Event};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s5::authenticator_supported_options::{
    AuthenticatorSupportedOptions, PlatformDevice, UserVerificationAvailability,
};
use device_fido_s5::large_blob_compression::{
    deflate_large_blob_sync, deflate_large_blob_with_data_decoder, inflate_large_blob_sync,
    inflate_large_blob_with_data_decoder, Compression,
};
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s6::ctap_get_assertion_request::{
    CtapGetAssertionOptions, CtapGetAssertionRequest,
};
use device_fido_s7::ctap_make_credential_request::{
    CtapMakeCredentialRequest, MakeCredentialOptions,
};
use device_fido_s7::fido_authenticator::{
    GetAssertionCallback, GetAssertionStatus, MakeCredentialCallback, MakeCredentialStatus,
};
use services_device_s3::data_decoder::DataDecoder;
use third_party_api::crypto::SecureRandom;

/// `kMetricPrefix`.
const METRIC_PREFIX: &str = "WebAuthentication.EnclaveRequestResult.";
/// `kExtensionsKey`.
const EXTENSIONS_KEY: &str = "extensions";
/// `kLargeBlobKey`.
const LARGE_BLOB_KEY: &str = "largeBlob";
/// `kLargeBlobWriteKey`.
const LARGE_BLOB_WRITE_KEY: &str = "write";
/// `kLargeBlobSizeKey`.
const LARGE_BLOB_SIZE_KEY: &str = "largeBlobSize";

/// `kEnclaveTrustedVaultCohort`: the feature that holds the locations of the
/// cert.xml and cert.sig.xml files, to roll out a new Vault cohort.
pub static ENCLAVE_TRUSTED_VAULT_COHORT: Feature = Feature {
    name: "WebAuthenticationEnclaveTrustedVaultCohort",
    enabled_by_default: true,
};

/// `kCertXmlUrlFeature`: the `cert_xml` parameter of the cohort feature.
pub static CERT_XML_URL_FEATURE: FeatureParam<&'static str> = FeatureParam {
    feature: &ENCLAVE_TRUSTED_VAULT_COHORT,
    name: "cert_xml",
    default: RECOVERY_KEY_STORE_CERT_FILE_URL,
};

/// `kSigXmlUrlFeature`: the `sig_xml` parameter of the cohort feature.
pub static SIG_XML_URL_FEATURE: FeatureParam<&'static str> = FeatureParam {
    feature: &ENCLAVE_TRUSTED_VAULT_COHORT,
    name: "sig_xml",
    default: RECOVERY_KEY_STORE_SIG_FILE_URL,
};

/// `EnclaveRequestResult`: used for metrics. It must be kept in sync with the
/// corresponding entry in tools/metrics/histograms/metadata/webauthn/enums.xml.
/// Entries should not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum EnclaveRequestResult {
    /// `kSuccess`.
    Success = 0,
    /// `kNoSupportedAlgorithm`.
    NoSupportedAlgorithm = 1,
    /// `kDuplicate`.
    Duplicate = 2,
    /// `kIncorrectPIN`.
    IncorrectPin = 3,
    /// `kPINLocked`.
    PinLocked = 4,
    /// `kPINOutdated`.
    PinOutdated = 5,
    /// `kRecoveryKeyStoreDowngrade`.
    RecoveryKeyStoreDowngrade = 6,
    /// `kFailedTransaction`.
    FailedTransaction = 7,
    /// `kOtherError`.
    OtherError = 8,
    /// `kCohortNotYetDeprecated`.
    CohortNotYetDeprecated = 9,
}

/// `RecordRequestResult`: records `result` under the request type.
fn record_request_result(
    histograms: &Histograms,
    request_type: &str,
    result: EnclaveRequestResult,
) {
    histograms.record(
        &format!("{METRIC_PREFIX}{request_type}"),
        i64::from(result as i32),
    );
}

/// `EnclaveAuthenticatorOptions()`: the options of the enclave authenticator.
pub fn enclave_authenticator_options() -> AuthenticatorSupportedOptions {
    AuthenticatorSupportedOptions {
        is_platform_device: PlatformDevice::Yes,
        supports_resident_key: true,
        user_verification_availability: UserVerificationAvailability::SupportedAndConfigured,
        large_blob_type: Some(LargeBlobSupportType::Bespoke),
        supports_user_presence: false,
        supports_cmtg_key: true,
        ..Default::default()
    }
}

/// `RandomId()`: the 8 random bytes of the authenticator's ID.
fn random_id(rng: &dyn SecureRandom) -> [u8; 8] {
    rand_bytes_as_array::<8>(rng)
}

/// `EnclaveErrorToEnclaveRequestResult`.
fn enclave_error_to_enclave_request_result(enclave_code: i32) -> EnclaveRequestResult {
    match get_request_error(enclave_code) {
        RequestError::NoSupportedAlgorithm => EnclaveRequestResult::NoSupportedAlgorithm,
        RequestError::IncorrectPin => EnclaveRequestResult::IncorrectPin,
        RequestError::PinLocked => EnclaveRequestResult::PinLocked,
        RequestError::PinOutdated => EnclaveRequestResult::PinOutdated,
        RequestError::Duplicate => EnclaveRequestResult::Duplicate,
        RequestError::RecoveryKeyStoreDowngrade => EnclaveRequestResult::RecoveryKeyStoreDowngrade,
        RequestError::CohortNotYetDeprecated => EnclaveRequestResult::CohortNotYetDeprecated,
        RequestError::Unknown => EnclaveRequestResult::OtherError,
    }
}

/// `EnclaveErrorToGetAssertionStatus`.
fn enclave_error_to_get_assertion_status(enclave_code: i32) -> GetAssertionStatus {
    match get_request_error(enclave_code) {
        RequestError::IncorrectPin | RequestError::PinLocked => {
            GetAssertionStatus::UserConsentDenied
        }
        // NoSupportedAlgorithm is not valid for GetAssertion. PinOutdated is a
        // temporary error, and the request fails. The others are not valid
        // errors for a passkey request.
        RequestError::NoSupportedAlgorithm
        | RequestError::PinOutdated
        | RequestError::Duplicate
        | RequestError::RecoveryKeyStoreDowngrade
        | RequestError::CohortNotYetDeprecated
        | RequestError::Unknown => GetAssertionStatus::EnclaveError,
    }
}

/// `EnclaveErrorToMakeCredentialStatus`.
fn enclave_error_to_make_credential_status(enclave_code: i32) -> MakeCredentialStatus {
    match get_request_error(enclave_code) {
        RequestError::NoSupportedAlgorithm => MakeCredentialStatus::NoCommonAlgorithms,
        RequestError::IncorrectPin | RequestError::PinLocked => {
            MakeCredentialStatus::UserConsentDenied
        }
        // PinOutdated is a temporary error, and the request fails. The others
        // are not valid errors for a passkey request.
        RequestError::PinOutdated
        | RequestError::Duplicate
        | RequestError::RecoveryKeyStoreDowngrade
        | RequestError::CohortNotYetDeprecated
        | RequestError::Unknown => MakeCredentialStatus::EnclaveError,
    }
}

/// `SelectDeviceKeyForMake`: the first CMTG device key, if there is one.
fn select_device_key_for_make(device_keys: Option<Vec<Vec<u8>>>) -> Option<Vec<u8>> {
    device_keys.and_then(|keys| keys.into_iter().next())
}

/// The `CHECK` of a value that must be set, such as a callback or an optional
/// value.
///
/// # Panics
///
/// Panics if `value` is `None`.
fn required<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what} is not set"),
    }
}

/// The JSON value of a request, for the edits of the large blob write. The
/// C++ request is owned by the pending request, so a request that is shared
/// here is copied before it is edited.
///
/// # Panics
///
/// Panics if the request has no JSON.
fn json_value_mut(json: &mut Option<Rc<JsonRequest>>) -> &mut JsonValue {
    let request = required(json.as_mut(), "the JSON request");
    if Rc::get_mut(request).is_none() {
        let copy = JsonRequest::new((*request.value).clone());
        *request = Rc::new(copy);
    }
    let Some(json_request) = Rc::get_mut(request) else {
        panic!("CHECK failed: the JSON request is unique");
    };
    &mut json_request.value
}

/// `EnclaveAuthenticator::PendingGetAssertionRequest`: a GetAssertion request
/// that waits for the connection to the enclave.
struct PendingGetAssertionRequest {
    request: CtapGetAssertionRequest,
    options: CtapGetAssertionOptions<()>,
    /// Taken when the request completes, as the C++ `std::move` does.
    callback: Option<GetAssertionCallback>,
}

impl PendingGetAssertionRequest {
    /// `PendingGetAssertionRequest(request, options, callback)`.
    fn new(
        request: CtapGetAssertionRequest,
        options: CtapGetAssertionOptions<()>,
        callback: GetAssertionCallback,
    ) -> Self {
        Self {
            request,
            options,
            callback: Some(callback),
        }
    }
}

/// `EnclaveAuthenticator::PendingMakeCredentialRequest`: a MakeCredential
/// request that waits for the connection to the enclave.
struct PendingMakeCredentialRequest {
    request: CtapMakeCredentialRequest<()>,
    options: MakeCredentialOptions,
    /// Taken when the request completes, as the C++ `std::move` does.
    callback: Option<MakeCredentialCallback>,
}

impl PendingMakeCredentialRequest {
    /// `PendingMakeCredentialRequest(request, options, callback)`.
    fn new(
        request: CtapMakeCredentialRequest<()>,
        options: MakeCredentialOptions,
        callback: MakeCredentialCallback,
    ) -> Self {
        Self {
            request,
            options,
            callback: Some(callback),
        }
    }
}

/// The calls that the class makes into the enclave protocol and the transport:
/// `device/fido/enclave/transact.h` and `enclave_protocol_utils.h`. A platform
/// implements it with the functions of `device-fido-s12`, which take the key
/// library, the hash primitives, the random source and the feature list.
pub trait EnclaveProtocol {
    /// `Transact()`: starts a transaction with the enclave. The returned
    /// handle keeps the transaction alive: dropping it cancels the transaction.
    #[allow(clippy::too_many_arguments)]
    fn transact(
        &self,
        network_context_factory: NetworkContextFactory,
        enclave: &EnclaveIdentity,
        access_token: String,
        reauthentication_token: Option<String>,
        request: CborValue,
        transaction_type: EnclaveTransactionTypeForUMA,
        signing_callback: Option<SigningCallback>,
        callback: TransactCallback,
    ) -> Box<dyn EnclaveTransaction>;

    /// `BuildMakeCredentialCommand()`.
    #[allow(clippy::too_many_arguments)]
    fn build_make_credential_command(
        &self,
        json: Option<Arc<JsonRequest>>,
        claimed_pin: Option<Box<ClaimedPin>>,
        wrapped_secret: Option<Vec<u8>>,
        secret: Option<Vec<u8>>,
        up_and_uv_bits: UserPresentAndVerifiedBits,
        client_data_json: &[u8],
        cmtg_device_key: Option<Vec<u8>>,
    ) -> CborValue;

    /// `BuildGetAssertionCommand()`.
    #[allow(clippy::too_many_arguments)]
    fn build_get_assertion_command(
        &self,
        entity: &WebauthnCredentialSpecifics,
        json: Option<Rc<JsonRequest>>,
        client_data_json: &str,
        claimed_pin: Option<Box<ClaimedPin>>,
        wrapped_secret: Option<Vec<u8>>,
        secret: Option<Vec<u8>>,
        cmtg_device_keys: Option<Vec<Vec<u8>>>,
    ) -> CborValue;

    /// `ParseMakeCredentialResponse()`: the response and the new passkey
    /// entity, or the error that the enclave reported.
    fn parse_make_credential_response(
        &self,
        response: CborValue,
        request: &CtapMakeCredentialRequest<()>,
        key_version: i32,
        up_and_uv_bits: UserPresentAndVerifiedBits,
    ) -> Result<
        (
            AuthenticatorMakeCredentialResponse,
            WebauthnCredentialSpecifics,
        ),
        ErrorResponse,
    >;

    /// `ParseGetAssertionResponse()`.
    fn parse_get_assertion_response(
        &self,
        response: CborValue,
        credential_id: &[u8],
    ) -> Result<AuthenticatorGetAssertionResponse, ErrorResponse>;
}

/// The things that the authenticator takes from the process.
pub struct EnclaveDeps {
    /// The enclave protocol and the transport.
    pub protocol: Rc<dyn EnclaveProtocol>,
    /// `DeflateLargeBlobSync` and `InflateLargeBlobSync`: the DEFLATE
    /// implementation.
    pub compression: Rc<dyn Compression>,
    /// `data_decoder()`: makes the data decoder service on first use.
    pub data_decoder: Box<dyn Fn() -> DataDecoder>,
    /// `base::FeatureList`.
    pub features: Rc<FeatureList>,
    /// `GetEnclaveIdentity()`, which is called for each transaction.
    pub enclave_identity: Box<dyn Fn() -> EnclaveIdentity>,
    /// The UMA histograms.
    pub histograms: Histograms,
}

/// The mutable state of the authenticator, behind a `RefCell`.
#[derive(Default)]
struct State {
    pending_get_assertion_request: Option<PendingGetAssertionRequest>,
    pending_make_credential_request: Option<PendingMakeCredentialRequest>,
    pending_transaction: Option<Box<dyn EnclaveTransaction>>,
    /// Set to true when the request included a deferred UV key creation.
    includes_new_uv_key: bool,
    data_decoder: Option<Rc<DataDecoder>>,
}

/// Which request an error completes: `std::variant<GetAssertionStatus,
/// MakeCredentialStatus>` in C++.
enum ErrorStatus {
    GetAssertion(GetAssertionStatus),
    MakeCredential(MakeCredentialStatus),
}

/// The state and the logic of the authenticator. It is shared through an `Rc`,
/// and the callbacks hold a `Weak` reference to it.
///
/// Nothing in here is borrowed while a callback of the caller runs, so a
/// callback can call back into the authenticator.
pub struct EnclaveAuthenticatorCore {
    id: [u8; 8],
    network_context_factory: NetworkContextFactory,
    options: AuthenticatorSupportedOptions,
    deps: EnclaveDeps,
    ui_request: RefCell<Box<CredentialRequest>>,
    state: RefCell<State>,
    weak_self: Weak<EnclaveAuthenticatorCore>,
}

/// `device::enclave::EnclaveAuthenticator`: a passkey authenticator that makes
/// and checks credentials through the enclave.
pub struct EnclaveAuthenticator {
    core: Rc<EnclaveAuthenticatorCore>,
}

impl EnclaveAuthenticator {
    /// `EnclaveAuthenticator(ui_request, network_context_factory)`. `rng` gives
    /// the authenticator's random ID, as `crypto::RandBytes` does in C++.
    pub fn new(
        ui_request: Box<CredentialRequest>,
        network_context_factory: NetworkContextFactory,
        deps: EnclaveDeps,
        rng: &dyn SecureRandom,
    ) -> Self {
        let id = random_id(rng);
        let core = Rc::new_cyclic(|weak| EnclaveAuthenticatorCore {
            id,
            network_context_factory,
            options: enclave_authenticator_options(),
            deps,
            ui_request: RefCell::new(ui_request),
            state: RefCell::new(State::default()),
            weak_self: weak.clone(),
        });
        Self { core }
    }

    /// `FidoAuthenticator::GetAssertion`.
    pub fn get_assertion(
        &self,
        request: CtapGetAssertionRequest,
        options: CtapGetAssertionOptions<()>,
        callback: GetAssertionCallback,
    ) {
        self.core.get_assertion(request, options, callback);
    }

    /// `FidoAuthenticator::MakeCredential`.
    pub fn make_credential(
        &self,
        request: CtapMakeCredentialRequest<()>,
        options: MakeCredentialOptions,
        callback: MakeCredentialCallback,
    ) {
        self.core.make_credential(request, options, callback);
    }

    /// `FidoAuthenticator::InitializeAuthenticator`: runs `callback` at once.
    pub fn initialize_authenticator(&self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// `FidoAuthenticator::Cancel`: does nothing, as in C++.
    pub fn cancel(&self) {}

    /// `FidoAuthenticator::GetType`.
    pub fn get_type(&self) -> AuthenticatorType {
        AuthenticatorType::Enclave
    }

    /// `FidoAuthenticator::GetId`: `enclave-` and the hex form of the ID.
    pub fn get_id(&self) -> String {
        format!("enclave-{}", hex_encode(&self.core.id))
    }

    /// `FidoAuthenticator::Options`.
    pub fn options(&self) -> &AuthenticatorSupportedOptions {
        &self.core.options
    }

    /// `FidoAuthenticator::AuthenticatorTransport`: always internal.
    pub fn authenticator_transport(&self) -> Option<FidoTransportProtocol> {
        Some(FidoTransportProtocol::Internal)
    }

    /// `FidoAuthenticator::GetWeakPtr`: a `Weak` reference to the shared state.
    pub fn get_weak_ptr(&self) -> Weak<EnclaveAuthenticatorCore> {
        self.core.weak_self.clone()
    }
}

impl EnclaveAuthenticatorCore {
    /// A `Weak` reference to this authenticator, for the callbacks.
    fn weak(&self) -> Weak<EnclaveAuthenticatorCore> {
        self.weak_self.clone()
    }

    /// Whether a transaction with the enclave is in progress.
    pub fn has_pending_transaction(&self) -> bool {
        self.state.borrow().pending_transaction.is_some()
    }

    /// Wraps the completion of a transaction: `handler` runs while this
    /// authenticator is alive, as the C++ `BindOnce` with a `WeakPtr` does.
    fn transaction_callback(
        &self,
        handler: fn(&EnclaveAuthenticatorCore, Result<CborValue, TransactError>),
    ) -> TransactCallback {
        let weak = self.weak();
        Box::new(move |response| {
            if let Some(core) = weak.upgrade() {
                handler(&core, response);
            }
        })
    }

    /// `RunUnregister`: calls the unregister callback, which is required.
    fn run_unregister(&self) {
        let callback = self.ui_request.borrow_mut().unregister_callback.take();
        (required(callback, "the unregister callback"))();
    }

    /// The data decoder service of this authenticator, made on first use.
    /// `data_decoder()` in C++.
    fn data_decoder(&self) -> Rc<DataDecoder> {
        if let Some(existing) = self.state.borrow().data_decoder.clone() {
            return existing;
        }
        let created = Rc::new((self.deps.data_decoder)());
        self.state.borrow_mut().data_decoder = Some(created.clone());
        created
    }

    /// The access token, and the signing callback, which move into a
    /// transaction.
    fn take_transaction_inputs(&self) -> (String, Option<SigningCallback>) {
        let mut ui = self.ui_request.borrow_mut();
        (
            std::mem::take(&mut ui.access_token),
            ui.signing_callback.take(),
        )
    }

    /// Starts a transaction with the enclave for `request`, and leaves the
    /// handle in the state.
    fn start_transaction(
        &self,
        request: CborValue,
        transaction_type: EnclaveTransactionTypeForUMA,
        callback: TransactCallback,
    ) {
        let (access_token, signing_callback) = self.take_transaction_inputs();
        let identity = (self.deps.enclave_identity)();
        let transaction = self.deps.protocol.transact(
            self.network_context_factory.clone(),
            &identity,
            access_token,
            None,
            request,
            transaction_type,
            signing_callback,
            callback,
        );
        self.state.borrow_mut().pending_transaction = Some(transaction);
    }

    /// The MakeCredential command of the pending request. It moves the JSON,
    /// the PIN and the secrets out of the request, as the C++ code does.
    fn make_credential_command(&self) -> CborValue {
        let (json, client_data_json) = {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_make_credential_request.as_mut(),
                "a pending MakeCredential request",
            );
            (
                pending.options.json.take(),
                pending.request.client_data_json.clone(),
            )
        };
        let (claimed_pin, wrapped_secret, secret, up_and_uv_bits, cmtg_device_key) = {
            let mut ui = self.ui_request.borrow_mut();
            (
                ui.claimed_pin.take(),
                ui.wrapped_secret.take(),
                ui.secret.take(),
                ui.up_and_uv_bits,
                select_device_key_for_make(ui.cmtg_device_keys.take()),
            )
        };
        self.deps.protocol.build_make_credential_command(
            json,
            claimed_pin,
            wrapped_secret,
            secret,
            up_and_uv_bits,
            client_data_json.as_bytes(),
            cmtg_device_key,
        )
    }

    /// The GetAssertion command of the pending request.
    fn get_assertion_command(&self) -> CborValue {
        let (json, client_data_json) = {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_get_assertion_request.as_mut(),
                "a pending GetAssertion request",
            );
            (
                pending.options.json.take(),
                pending.request.client_data_json.clone(),
            )
        };
        let (claimed_pin, wrapped_secret, secret, cmtg_device_keys) = {
            let mut ui = self.ui_request.borrow_mut();
            (
                ui.claimed_pin.take(),
                ui.wrapped_secret.take(),
                ui.secret.take(),
                ui.cmtg_device_keys.take(),
            )
        };
        let ui = self.ui_request.borrow();
        let entity = required(ui.entity.as_deref(), "the passkey entity");
        self.deps.protocol.build_get_assertion_command(
            entity,
            json,
            &client_data_json,
            claimed_pin,
            wrapped_secret,
            secret,
            cmtg_device_keys,
        )
    }

    /// `EnclaveAuthenticator::GetAssertion`.
    fn get_assertion(
        &self,
        request: CtapGetAssertionRequest,
        options: CtapGetAssertionOptions<()>,
        callback: GetAssertionCallback,
    ) {
        {
            let state = self.state.borrow();
            assert!(
                state.pending_get_assertion_request.is_none()
                    && state.pending_make_credential_request.is_none()
            );
        }
        {
            let ui = self.ui_request.borrow();
            assert!(request.allow_list.len() == 1);
            assert!(ui.wrapped_secret.is_some() ^ ui.secret.is_some());
        }

        // The C++ code compresses the local copy of the large blob write, and
        // the pending request keeps the options.
        let large_blob_write = options.large_blob_write.clone();
        self.state.borrow_mut().pending_get_assertion_request =
            Some(PendingGetAssertionRequest::new(request, options, callback));

        // Large blob write preprocessing: compress, then encode.
        let Some(data) = large_blob_write else {
            self.dispatch_get_assertion();
            return;
        };
        let original_size = data.len();
        {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_get_assertion_request.as_mut(),
                "a pending GetAssertion request",
            );
            let root = json_value_mut(&mut pending.options.json);
            let dict = required(root.as_dict_mut(), "a dictionary JSON request");
            if let Some(exts) = dict
                .get_mut(EXTENSIONS_KEY)
                .and_then(JsonValue::as_dict_mut)
            {
                exts.remove(LARGE_BLOB_KEY);
            }
        }

        if self
            .deps
            .features
            .is_enabled(&WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION)
        {
            let deflated = deflate_large_blob_sync(&*self.deps.compression, &data);
            self.on_have_reencoded_large_blob(original_size, deflated);
            return;
        }

        let data_decoder = self.data_decoder();
        let weak = self.weak();
        deflate_large_blob_with_data_decoder(
            &data,
            &data_decoder,
            Box::new(move |deflated| {
                if let Some(core) = weak.upgrade() {
                    core.on_have_reencoded_large_blob(original_size, deflated);
                }
            }),
        );
    }

    /// `OnHaveReencodedLargeBlob`: writes the compressed blob and its size into
    /// the JSON request, and continues with the GetAssertion.
    fn on_have_reencoded_large_blob(&self, original_size: usize, maybe_deflated: Option<Vec<u8>>) {
        let Some(deflated) = maybe_deflated else {
            self.complete_request_with_error(ErrorStatus::GetAssertion(
                GetAssertionStatus::EnclaveError,
            ));
            return;
        };
        {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_get_assertion_request.as_mut(),
                "a pending GetAssertion request",
            );
            let root = json_value_mut(&mut pending.options.json);
            let dict = required(root.as_dict_mut(), "a dictionary JSON request");
            let exts = required(
                dict.get_mut(EXTENSIONS_KEY)
                    .and_then(JsonValue::as_dict_mut),
                "the extensions of the JSON request",
            );
            // FindDict() is null when the entry is not a dictionary, and Set()
            // then replaces it with a new one.
            if exts
                .get(LARGE_BLOB_KEY)
                .and_then(JsonValue::as_dict)
                .is_none()
            {
                exts.insert(LARGE_BLOB_KEY.to_owned(), JsonValue::Dict(BTreeMap::new()));
            }
            let large_blob = required(
                exts.get_mut(LARGE_BLOB_KEY)
                    .and_then(JsonValue::as_dict_mut),
                "the largeBlob dictionary",
            );
            large_blob.insert(
                LARGE_BLOB_WRITE_KEY.to_owned(),
                JsonValue::String(base64url_encode(&deflated, false)),
            );
            large_blob.insert(
                LARGE_BLOB_SIZE_KEY.to_owned(),
                JsonValue::Int(original_size as i32),
            );
        }
        self.dispatch_get_assertion();
    }

    /// `DispatchGetAssertion`: sends the GetAssertion, after the deferred UV key
    /// creation if there is one.
    fn dispatch_get_assertion(&self) {
        let uv_key_creation = self.ui_request.borrow_mut().uv_key_creation_callback.take();
        if let Some(uv_key_creation) = uv_key_creation {
            self.state.borrow_mut().includes_new_uv_key = true;
            let weak = self.weak();
            uv_key_creation(Box::new(move |uv_public_key: &[u8]| {
                if let Some(core) = weak.upgrade() {
                    core.dispatch_get_assertion_with_new_uv_key(uv_public_key);
                }
            }));
            return;
        }

        record_event(Event::GetAssertion);
        let command = self.get_assertion_command();
        self.start_transaction(
            command,
            EnclaveTransactionTypeForUMA::PasskeyAssert,
            self.transaction_callback(Self::process_get_assertion_response),
        );
    }

    /// `DispatchGetAssertionWithNewUVKey`: adds the new UV key before the
    /// GetAssertion.
    fn dispatch_get_assertion_with_new_uv_key(&self, uv_public_key: &[u8]) {
        if uv_public_key.is_empty() {
            // "Failed deferred UV key creation" is logged in C++.
            self.complete_request_with_error(ErrorStatus::GetAssertion(
                GetAssertionStatus::EnclaveError,
            ));
            return;
        }

        let mut requests = vec![build_add_uv_key_command(uv_public_key)];
        requests.push(self.get_assertion_command());
        self.start_transaction(
            CborValue::Array(requests),
            EnclaveTransactionTypeForUMA::PasskeyAssert,
            self.transaction_callback(Self::process_get_assertion_response),
        );
    }

    /// `EnclaveAuthenticator::MakeCredential`.
    fn make_credential(
        &self,
        request: CtapMakeCredentialRequest<()>,
        options: MakeCredentialOptions,
        callback: MakeCredentialCallback,
    ) {
        {
            let state = self.state.borrow();
            assert!(
                state.pending_get_assertion_request.is_none()
                    && state.pending_make_credential_request.is_none()
            );
        }
        let excluded = {
            let ui = self.ui_request.borrow();
            assert!(ui.wrapped_secret.is_some() ^ ui.secret.is_some());
            assert!(ui.key_version.is_some());
            request
                .exclude_list
                .iter()
                .any(|excluded| ui.existing_cred_ids.contains(&excluded.id))
        };
        if excluded {
            callback(MakeCredentialStatus::UserConsentButCredentialExcluded, None);
            return;
        }

        self.state.borrow_mut().pending_make_credential_request = Some(
            PendingMakeCredentialRequest::new(request, options, callback),
        );

        let uv_key_creation = self.ui_request.borrow_mut().uv_key_creation_callback.take();
        if let Some(uv_key_creation) = uv_key_creation {
            self.state.borrow_mut().includes_new_uv_key = true;
            let weak = self.weak();
            uv_key_creation(Box::new(move |uv_public_key: &[u8]| {
                if let Some(core) = weak.upgrade() {
                    core.dispatch_make_credential_with_new_uv_key(uv_public_key);
                }
            }));
            return;
        }

        record_event(Event::MakeCredential);
        let command = self.make_credential_command();
        self.start_transaction(
            command,
            EnclaveTransactionTypeForUMA::PasskeyCreate,
            self.transaction_callback(Self::process_make_credential_response),
        );
    }

    /// `DispatchMakeCredentialWithNewUVKey`: adds the new UV key before the
    /// MakeCredential.
    fn dispatch_make_credential_with_new_uv_key(&self, uv_public_key: &[u8]) {
        if uv_public_key.is_empty() {
            // "Failed deferred UV key creation" is logged in C++.
            self.complete_request_with_error(ErrorStatus::MakeCredential(
                MakeCredentialStatus::EnclaveError,
            ));
            return;
        }

        let mut requests = vec![build_add_uv_key_command(uv_public_key)];
        requests.push(self.make_credential_command());
        self.start_transaction(
            CborValue::Array(requests),
            EnclaveTransactionTypeForUMA::PasskeyCreate,
            self.transaction_callback(Self::process_make_credential_response),
        );
    }

    /// `ProcessMakeCredentialResponse`: the result of the MakeCredential
    /// transaction.
    fn process_make_credential_response(&self, maybe_response: Result<CborValue, TransactError>) {
        let response = match maybe_response {
            Ok(response) => response,
            Err(error) => {
                let includes_new_uv_key = self.state.borrow().includes_new_uv_key;
                if includes_new_uv_key {
                    record_request_result(
                        &self.deps.histograms,
                        "DeferredUvKeySubmission",
                        EnclaveRequestResult::FailedTransaction,
                    );
                }
                // A failure to submit a new UV key, or learning that the client
                // is unrecognized, is fatal to the registration of the device.
                if includes_new_uv_key
                    || error == TransactError::MissingKey
                    || error == TransactError::UnknownClient
                {
                    self.run_unregister();
                }
                let status = if error == TransactError::SigningFailed {
                    MakeCredentialStatus::EnclaveCancel
                } else {
                    MakeCredentialStatus::EnclaveError
                };
                record_request_result(
                    &self.deps.histograms,
                    "MakeCredential",
                    EnclaveRequestResult::FailedTransaction,
                );
                self.complete_request_with_error(ErrorStatus::MakeCredential(status));
                return;
            }
        };

        let key_version = required(self.ui_request.borrow().key_version, "the key version");
        let up_and_uv_bits = self.ui_request.borrow().up_and_uv_bits;
        let parse_result = {
            let state = self.state.borrow();
            let pending = required(
                state.pending_make_credential_request.as_ref(),
                "a pending MakeCredential request",
            );
            self.deps.protocol.parse_make_credential_response(
                response,
                &pending.request,
                key_version,
                up_and_uv_bits,
            )
        };
        let (attestation, entity) = match parse_result {
            Ok(parsed) => parsed,
            Err(error) => {
                self.process_error_response(&error);
                return;
            }
        };

        let pin_result = self.ui_request.borrow_mut().pin_result_callback.take();
        if let Some(pin_result) = pin_result {
            pin_result(PinValidationResult::Success);
        }
        let save_passkey = required(
            self.ui_request.borrow_mut().save_passkey_callback.take(),
            "the save passkey callback",
        );
        save_passkey(entity);
        record_request_result(
            &self.deps.histograms,
            "MakeCredential",
            EnclaveRequestResult::Success,
        );
        self.complete_make_credential_request(MakeCredentialStatus::Success, Some(attestation));
    }

    /// `ProcessGetAssertionResponse`: the result of the GetAssertion
    /// transaction.
    fn process_get_assertion_response(&self, maybe_response: Result<CborValue, TransactError>) {
        let response = match maybe_response {
            Ok(response) => response,
            Err(error) => {
                let includes_new_uv_key = self.state.borrow().includes_new_uv_key;
                if includes_new_uv_key {
                    record_request_result(
                        &self.deps.histograms,
                        "DeferredUvKeySubmission",
                        EnclaveRequestResult::FailedTransaction,
                    );
                }
                if includes_new_uv_key
                    || error == TransactError::MissingKey
                    || error == TransactError::UnknownClient
                {
                    self.run_unregister();
                }
                let status = if error == TransactError::SigningFailed {
                    GetAssertionStatus::EnclaveCancel
                } else {
                    GetAssertionStatus::EnclaveError
                };
                record_request_result(
                    &self.deps.histograms,
                    "GetAssertion",
                    EnclaveRequestResult::FailedTransaction,
                );
                self.complete_request_with_error(ErrorStatus::GetAssertion(status));
                return;
            }
        };

        let credential_id = {
            let ui = self.ui_request.borrow();
            required(ui.entity.as_deref(), "the passkey entity")
                .credential_id()
                .to_vec()
        };
        let parse_result = self
            .deps
            .protocol
            .parse_get_assertion_response(response, &credential_id);
        let mut assertion = match parse_result {
            Ok(assertion) => assertion,
            Err(error) => {
                self.process_error_response(&error);
                return;
            }
        };

        let pin_result = self.ui_request.borrow_mut().pin_result_callback.take();
        if let Some(pin_result) = pin_result {
            pin_result(PinValidationResult::Success);
        }

        let save_passkey_present = self.ui_request.borrow().save_passkey_callback.is_some();
        if let (Some(encrypted), true) = (
            assertion.updated_encrypted_passkey.as_ref(),
            save_passkey_present,
        ) {
            let entity = {
                let mut ui = self.ui_request.borrow_mut();
                let entity = required(ui.entity.as_mut(), "the passkey entity");
                entity.encrypted_data = Some(
                    WebauthnCredentialSpecifics_EncryptedDataOneof::Encrypted(encrypted.clone()),
                );
                // `std::move(*entity)`: the entity is moved out, and it stays
                // behind in its moved-from state.
                std::mem::take(&mut **entity)
            };
            let save_passkey = required(
                self.ui_request.borrow_mut().save_passkey_callback.take(),
                "the save passkey callback",
            );
            save_passkey(entity);
        }

        // Large blob read.
        if let Some(original_size) = assertion
            .large_blob_extension
            .as_ref()
            .map(|large_blob| large_blob.original_size)
        {
            if original_size > MAX_LARGE_BLOB_READ_SIZE as u64 {
                // "Large blob original size exceeds maximum allowed size" is
                // logged in C++.
                self.return_get_assertion_success(assertion);
                return;
            }
            let large_blob = required(
                assertion.large_blob_extension.take(),
                "the large blob extension",
            );
            if self
                .deps
                .features
                .is_enabled(&WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION)
            {
                let inflated = inflate_large_blob_sync(&*self.deps.compression, &large_blob);
                self.on_have_inflated_large_blob_for_get_assertion(assertion, inflated);
                return;
            }
            let data_decoder = self.data_decoder();
            let weak = self.weak();
            inflate_large_blob_with_data_decoder(
                &large_blob,
                &data_decoder,
                Box::new(move |inflated| {
                    if let Some(core) = weak.upgrade() {
                        core.on_have_inflated_large_blob_for_get_assertion(assertion, inflated);
                    }
                }),
            );
            return;
        }
        self.return_get_assertion_success(assertion);
    }

    /// `ReturnGetAssertionSuccess`: records the large blob outcome, and completes
    /// the request.
    fn return_get_assertion_success(&self, response: AuthenticatorGetAssertionResponse) {
        let (large_blob_read, large_blob_write_requested) = {
            let state = self.state.borrow();
            let pending = required(
                state.pending_get_assertion_request.as_ref(),
                "a pending GetAssertion request",
            );
            (
                pending.options.large_blob_read,
                pending.options.large_blob_write.is_some(),
            )
        };
        if large_blob_read {
            self.deps.histograms.record(
                "WebAuthentication.GPM.GetAssertion.LargeBlobSucceeded.Read",
                i64::from(response.large_blob.is_some()),
            );
        } else if large_blob_write_requested {
            self.deps.histograms.record(
                "WebAuthentication.GPM.GetAssertion.LargeBlobSucceeded.Write",
                i64::from(response.large_blob_written),
            );
        }
        record_request_result(
            &self.deps.histograms,
            "GetAssertion",
            EnclaveRequestResult::Success,
        );
        self.complete_get_assertion_request(GetAssertionStatus::Success, vec![response]);
    }

    /// `OnHaveInflatedLargeBlobForGetAssertion`: moves the uncompressed blob, if
    /// there is one, into the response.
    fn on_have_inflated_large_blob_for_get_assertion(
        &self,
        mut response: AuthenticatorGetAssertionResponse,
        maybe_blob: Option<Vec<u8>>,
    ) {
        if let Some(blob) = maybe_blob {
            response.large_blob = Some(blob);
        }
        self.return_get_assertion_success(response);
    }

    /// `CompleteRequestWithError`. The C++ `Complete*` methods run callbacks
    /// that can destroy `this`, so they are called last.
    fn complete_request_with_error(&self, error: ErrorStatus) {
        match error {
            ErrorStatus::GetAssertion(status) => {
                assert!(self.state.borrow().pending_get_assertion_request.is_some());
                self.complete_get_assertion_request(status, Vec::new());
            }
            ErrorStatus::MakeCredential(status) => {
                assert!(self
                    .state
                    .borrow()
                    .pending_make_credential_request
                    .is_some());
                self.complete_make_credential_request(status, None);
            }
        }
    }

    /// `CompleteMakeCredentialRequest`. The pending request stays in place, as
    /// it does in C++, and only its callback is taken.
    fn complete_make_credential_request(
        &self,
        status: MakeCredentialStatus,
        response: Option<AuthenticatorMakeCredentialResponse>,
    ) {
        let callback = {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_make_credential_request.as_mut(),
                "a pending MakeCredential request",
            );
            required(pending.callback.take(), "the MakeCredential callback")
        };
        callback(status, response);
    }

    /// `CompleteGetAssertionRequest`. The pending request stays in place, as it
    /// does in C++, and only its callback is taken.
    fn complete_get_assertion_request(
        &self,
        status: GetAssertionStatus,
        responses: Vec<AuthenticatorGetAssertionResponse>,
    ) {
        let callback = {
            let mut state = self.state.borrow_mut();
            let pending = required(
                state.pending_get_assertion_request.as_mut(),
                "a pending GetAssertion request",
            );
            required(pending.callback.take(), "the GetAssertion callback")
        };
        callback(status, responses);
    }

    /// `ProcessErrorResponse`: maps an error of the enclave to a status.
    fn process_error_response(&self, error: &ErrorResponse) {
        let includes_new_uv_key = self.state.borrow().includes_new_uv_key;
        let is_get_assertion = self.state.borrow().pending_get_assertion_request.is_some();

        if includes_new_uv_key && error.index < 1 {
            // An error while a new UV key is registered is fatal to the
            // registration. An error with a higher index belongs to a request
            // after the UV key submission, which is fine.
            self.run_unregister();
            if error.error_string.is_some() {
                record_request_result(
                    &self.deps.histograms,
                    "DeferredUvKeySubmission",
                    EnclaveRequestResult::OtherError,
                );
                self.complete_request_with_error(if is_get_assertion {
                    ErrorStatus::GetAssertion(GetAssertionStatus::EnclaveError)
                } else {
                    ErrorStatus::MakeCredential(MakeCredentialStatus::EnclaveError)
                });
            } else {
                let code = required(error.error_code, "the error code");
                record_request_result(
                    &self.deps.histograms,
                    "DeferredUvKeySubmission",
                    enclave_error_to_enclave_request_result(code),
                );
                self.complete_request_with_error(if is_get_assertion {
                    ErrorStatus::GetAssertion(enclave_error_to_get_assertion_status(code))
                } else {
                    ErrorStatus::MakeCredential(enclave_error_to_make_credential_status(code))
                });
            }
            return;
        }

        if error.error_string.is_some() {
            // "Error in registration response from server" is logged in C++.
            if is_get_assertion {
                record_request_result(
                    &self.deps.histograms,
                    "GetAssertion",
                    EnclaveRequestResult::OtherError,
                );
                self.complete_request_with_error(ErrorStatus::GetAssertion(
                    GetAssertionStatus::EnclaveError,
                ));
            } else {
                record_request_result(
                    &self.deps.histograms,
                    "MakeCredential",
                    EnclaveRequestResult::OtherError,
                );
                self.complete_request_with_error(ErrorStatus::MakeCredential(
                    MakeCredentialStatus::EnclaveError,
                ));
            }
            return;
        }

        let code = required(error.error_code, "the error code");
        let pin_result = if code == RequestError::IncorrectPin as i32
            || code == RequestError::PinLocked as i32
        {
            self.ui_request.borrow_mut().pin_result_callback.take()
        } else {
            None
        };
        if let Some(pin_result) = pin_result {
            pin_result(if code == RequestError::IncorrectPin as i32 {
                PinValidationResult::Incorrect
            } else {
                PinValidationResult::Locked
            });
        }
        // "Received an error response from the enclave" is logged in C++.
        if is_get_assertion {
            record_request_result(
                &self.deps.histograms,
                "GetAssertion",
                enclave_error_to_enclave_request_result(code),
            );
            self.complete_request_with_error(ErrorStatus::GetAssertion(
                enclave_error_to_get_assertion_status(code),
            ));
        } else {
            record_request_result(
                &self.deps.histograms,
                "MakeCredential",
                enclave_error_to_enclave_request_result(code),
            );
            self.complete_request_with_error(ErrorStatus::MakeCredential(
                enclave_error_to_make_credential_status(code),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chrome_installer_s1::device::fido::enclave::types::{
        CredentialRequest, EnclaveIdentity, PinValidationResult,
    };
    use chrome_installer_s1::device::fido::json_request::JsonRequest;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::value::Value as JsonValue;
    use chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics;
    use components_cbor_s1::values::Value as CborValue;
    use crypto_s1::reference::ReferencePrimitives;
    use device_fido_s1::features::WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION;
    use device_fido_s1::fido_types::CredentialType;
    use device_fido_s1::network_context_factory::NetworkContextFactory;
    use device_fido_s12::enclave_protocol_utils::ErrorResponse;
    use device_fido_s12::transact::{
        EnclaveTransaction, EnclaveTransactionTypeForUMA, TransactCallback, TransactError,
    };
    use device_fido_s3::enclave_websocket_client::EnclaveWebSocketClient;
    use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
    use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
    use device_fido_s5::large_blob_compression::Compression;
    use device_fido_s5::public_key_credential_params::PublicKeyCredentialParams;
    use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
    use device_fido_s6::ctap_get_assertion_request::{
        CtapGetAssertionOptions, CtapGetAssertionRequest,
    };
    use device_fido_s7::ctap_make_credential_request::{
        CtapMakeCredentialRequest, MakeCredentialOptions,
    };
    use device_fido_s7::fido_authenticator::{GetAssertionStatus, MakeCredentialStatus};
    use third_party_api::crypto::SecureRandom;

    use super::*;

    /// `SecureRandom` with a fixed byte.
    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            out.fill(0xAB);
        }
    }

    /// `Compression` that reverses the data, or that fails.
    struct ReverseCompression {
        fail: bool,
    }

    impl Compression for ReverseCompression {
        fn deflate(&self, data: &[u8]) -> Option<Vec<u8>> {
            if self.fail {
                None
            } else {
                Some(data.iter().rev().copied().collect())
            }
        }

        fn inflate(&self, data: &[u8], _max_uncompressed_size: usize) -> Option<Vec<u8>> {
            Some(data.to_vec())
        }
    }

    /// The transaction handle of the fake protocol.
    struct FakeTransaction;

    impl EnclaveTransaction for FakeTransaction {
        fn client(&self) -> Option<Rc<RefCell<EnclaveWebSocketClient>>> {
            None
        }
    }

    /// The enclave protocol, with the transactions kept for the test to finish.
    #[derive(Default)]
    struct FakeProtocol {
        callbacks: RefCell<Vec<TransactCallback>>,
        transaction_types: RefCell<Vec<EnclaveTransactionTypeForUMA>>,
        requests: RefCell<Vec<CborValue>>,
        last_json: RefCell<Option<Rc<JsonRequest>>>,
        get_assertion_error: RefCell<Option<ErrorResponse>>,
    }

    impl EnclaveProtocol for FakeProtocol {
        fn transact(
            &self,
            _network_context_factory: NetworkContextFactory,
            _enclave: &EnclaveIdentity,
            _access_token: String,
            _reauthentication_token: Option<String>,
            request: CborValue,
            transaction_type: EnclaveTransactionTypeForUMA,
            _signing_callback: Option<SigningCallback>,
            callback: TransactCallback,
        ) -> Box<dyn EnclaveTransaction> {
            self.transaction_types.borrow_mut().push(transaction_type);
            self.requests.borrow_mut().push(request);
            self.callbacks.borrow_mut().push(callback);
            Box::new(FakeTransaction)
        }

        fn build_make_credential_command(
            &self,
            _json: Option<Arc<JsonRequest>>,
            _claimed_pin: Option<Box<ClaimedPin>>,
            _wrapped_secret: Option<Vec<u8>>,
            _secret: Option<Vec<u8>>,
            _up_and_uv_bits: UserPresentAndVerifiedBits,
            _client_data_json: &[u8],
            _cmtg_device_key: Option<Vec<u8>>,
        ) -> CborValue {
            CborValue::Array(vec![CborValue::String("make".to_owned())])
        }

        fn build_get_assertion_command(
            &self,
            _entity: &WebauthnCredentialSpecifics,
            json: Option<Rc<JsonRequest>>,
            _client_data_json: &str,
            _claimed_pin: Option<Box<ClaimedPin>>,
            _wrapped_secret: Option<Vec<u8>>,
            _secret: Option<Vec<u8>>,
            _cmtg_device_keys: Option<Vec<Vec<u8>>>,
        ) -> CborValue {
            *self.last_json.borrow_mut() = json;
            CborValue::Array(vec![CborValue::String("assert".to_owned())])
        }

        fn parse_make_credential_response(
            &self,
            _response: CborValue,
            _request: &CtapMakeCredentialRequest<()>,
            _key_version: i32,
            _up_and_uv_bits: UserPresentAndVerifiedBits,
        ) -> Result<
            (
                AuthenticatorMakeCredentialResponse,
                WebauthnCredentialSpecifics,
            ),
            ErrorResponse,
        > {
            Err(ErrorResponse {
                index: -1,
                error_code: None,
                error_string: Some("not used by these tests".to_owned()),
            })
        }

        fn parse_get_assertion_response(
            &self,
            _response: CborValue,
            _credential_id: &[u8],
        ) -> Result<AuthenticatorGetAssertionResponse, ErrorResponse> {
            let error = self.get_assertion_error.borrow_mut().take();
            Err(error.unwrap_or(ErrorResponse {
                index: -1,
                error_code: None,
                error_string: Some("no error was set".to_owned()),
            }))
        }
    }

    /// The results of a test: the statuses that the callbacks got, and whether
    /// the unregister callback ran.
    struct Harness {
        protocol: Rc<FakeProtocol>,
        histograms: Histograms,
        unregistered: Rc<Cell<bool>>,
        pin_results: Rc<RefCell<Vec<PinValidationResult>>>,
        auth: EnclaveAuthenticator,
    }

    /// A request with a secret, the key version and a passkey entity.
    fn ui_request(
        protocol_histograms: &Histograms,
        unregistered: &Rc<Cell<bool>>,
        pin_results: &Rc<RefCell<Vec<PinValidationResult>>>,
    ) -> CredentialRequest {
        let _ = protocol_histograms;
        let unregistered = unregistered.clone();
        let pin_results = pin_results.clone();
        CredentialRequest {
            secret: Some(vec![1, 2, 3]),
            key_version: Some(1),
            entity: Some(Box::new(WebauthnCredentialSpecifics::default())),
            unregister_callback: Some(Box::new(move || unregistered.set(true))),
            pin_result_callback: Some(Box::new(move |result| {
                pin_results.borrow_mut().push(result)
            })),
            ..Default::default()
        }
    }

    fn make_authenticator(
        ui: CredentialRequest,
        compression_fails: bool,
        rust_compression: bool,
    ) -> Harness {
        let protocol = Rc::new(FakeProtocol::default());
        let histograms = Histograms::default();
        let mut features = FeatureList::default();
        features.set_enabled(&WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION, rust_compression);
        let deps = EnclaveDeps {
            protocol: protocol.clone(),
            compression: Rc::new(ReverseCompression {
                fail: compression_fails,
            }),
            data_decoder: Box::new(|| panic!("the data decoder is not used by these tests")),
            features: Rc::new(features),
            enclave_identity: Box::new(EnclaveIdentity::default),
            histograms: histograms.clone(),
        };
        let network_context_factory: NetworkContextFactory = Rc::new(|| None);
        let auth =
            EnclaveAuthenticator::new(Box::new(ui), network_context_factory, deps, &FixedRandom);
        Harness {
            protocol,
            histograms,
            unregistered: Rc::new(Cell::new(false)),
            pin_results: Rc::new(RefCell::new(Vec::new())),
            auth,
        }
    }

    fn harness_with(ui_secret: bool, compression_fails: bool, rust_compression: bool) -> Harness {
        let histograms = Histograms::default();
        let unregistered = Rc::new(Cell::new(false));
        let pin_results = Rc::new(RefCell::new(Vec::new()));
        let mut ui = ui_request(&histograms, &unregistered, &pin_results);
        if !ui_secret {
            ui.secret = None;
            ui.wrapped_secret = Some(vec![4]);
        }
        let mut harness = make_authenticator(ui, compression_fails, rust_compression);
        harness.unregistered = unregistered;
        harness.pin_results = pin_results;
        harness
    }

    fn make_request(
        exclude_list: Vec<PublicKeyCredentialDescriptor>,
    ) -> CtapMakeCredentialRequest<()> {
        let mut request = CtapMakeCredentialRequest::new(
            &ReferencePrimitives,
            "{}".to_owned(),
            PublicKeyCredentialRpEntity {
                id: "example.com".to_owned(),
                name: None,
            },
            PublicKeyCredentialUserEntity::new(vec![1]),
            PublicKeyCredentialParams::new(Vec::new()),
        );
        request.exclude_list = exclude_list;
        request
    }

    fn get_request() -> CtapGetAssertionRequest {
        let mut request = CtapGetAssertionRequest::new(
            &ReferencePrimitives,
            "example.com".to_owned(),
            "{}".to_owned(),
        );
        request.allow_list.push(PublicKeyCredentialDescriptor::new(
            CredentialType::PublicKey,
            vec![2],
        ));
        request
    }

    /// Completes the oldest transaction with `result`.
    fn finish(protocol: &FakeProtocol, result: Result<CborValue, TransactError>) {
        let callback = protocol.callbacks.borrow_mut().remove(0);
        callback(result);
    }

    #[test]
    fn error_codes_map_to_the_cpp_statuses() {
        // RequestError codes: 3 is kIncorrectPIN, 7 is kCohortNotYetDeprecated.
        assert_eq!(
            enclave_error_to_get_assertion_status(3),
            GetAssertionStatus::UserConsentDenied
        );
        assert_eq!(
            enclave_error_to_get_assertion_status(4),
            GetAssertionStatus::UserConsentDenied
        );
        assert_eq!(
            enclave_error_to_get_assertion_status(1),
            GetAssertionStatus::EnclaveError
        );
        assert_eq!(
            enclave_error_to_get_assertion_status(9999),
            GetAssertionStatus::EnclaveError
        );
        assert_eq!(
            enclave_error_to_make_credential_status(1),
            MakeCredentialStatus::NoCommonAlgorithms
        );
        assert_eq!(
            enclave_error_to_make_credential_status(3),
            MakeCredentialStatus::UserConsentDenied
        );
        assert_eq!(
            enclave_error_to_make_credential_status(5),
            MakeCredentialStatus::EnclaveError
        );
        assert_eq!(
            enclave_error_to_enclave_request_result(3),
            EnclaveRequestResult::IncorrectPin
        );
        // kCohortNotYetDeprecated is 7 in RequestError and 9 in the metrics.
        assert_eq!(
            enclave_error_to_enclave_request_result(7),
            EnclaveRequestResult::CohortNotYetDeprecated
        );
        assert_eq!(EnclaveRequestResult::CohortNotYetDeprecated as i32, 9);
        // An unknown code is kOtherError (8) in the metrics.
        assert_eq!(
            enclave_error_to_enclave_request_result(1234),
            EnclaveRequestResult::OtherError
        );
    }

    #[test]
    fn select_device_key_takes_the_first_key() {
        assert_eq!(select_device_key_for_make(None), None);
        assert_eq!(select_device_key_for_make(Some(Vec::new())), None);
        assert_eq!(
            select_device_key_for_make(Some(vec![vec![1, 2], vec![3]])),
            Some(vec![1, 2])
        );
    }

    #[test]
    fn options_type_transport_and_id_match_cpp() {
        let harness = harness_with(true, false, true);
        let options = harness.auth.options();
        assert_eq!(options.is_platform_device, PlatformDevice::Yes);
        assert!(options.supports_resident_key);
        assert_eq!(
            options.user_verification_availability,
            UserVerificationAvailability::SupportedAndConfigured
        );
        assert_eq!(options.large_blob_type, Some(LargeBlobSupportType::Bespoke));
        assert!(!options.supports_user_presence);
        assert!(options.supports_cmtg_key);
        assert_eq!(harness.auth.get_type(), AuthenticatorType::Enclave);
        assert_eq!(
            harness.auth.authenticator_transport(),
            Some(FidoTransportProtocol::Internal)
        );
        // The ID is "enclave-" and the eight bytes of the RNG in upper-case hex.
        assert_eq!(harness.auth.get_id(), "enclave-ABABABABABABABAB");
    }

    #[test]
    fn excluded_credential_completes_without_a_transaction() {
        let histograms = Histograms::default();
        let unregistered = Rc::new(Cell::new(false));
        let pin_results = Rc::new(RefCell::new(Vec::new()));
        let mut ui = ui_request(&histograms, &unregistered, &pin_results);
        ui.existing_cred_ids = vec![vec![2]];
        let harness = make_authenticator(ui, false, true);

        let statuses = Rc::new(RefCell::new(Vec::new()));
        let sink = statuses.clone();
        let excluded = PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, vec![2]);
        harness.auth.make_credential(
            make_request(vec![excluded]),
            MakeCredentialOptions::default(),
            Box::new(move |status, response| {
                sink.borrow_mut().push((status, response.is_none()));
            }),
        );

        assert_eq!(
            *statuses.borrow(),
            vec![(MakeCredentialStatus::UserConsentButCredentialExcluded, true)]
        );
        assert!(harness.protocol.callbacks.borrow().is_empty());
        assert!(!harness.auth.core.has_pending_transaction());
    }

    #[test]
    fn signing_failure_cancels_the_make_credential_and_records_it() {
        let harness = harness_with(true, false, true);
        let statuses = Rc::new(RefCell::new(Vec::new()));
        let sink = statuses.clone();
        harness.auth.make_credential(
            make_request(Vec::new()),
            MakeCredentialOptions::default(),
            Box::new(move |status, _| sink.borrow_mut().push(status)),
        );
        assert_eq!(
            *harness.protocol.transaction_types.borrow(),
            vec![EnclaveTransactionTypeForUMA::PasskeyCreate]
        );

        finish(&harness.protocol, Err(TransactError::SigningFailed));

        assert_eq!(
            *statuses.borrow(),
            vec![MakeCredentialStatus::EnclaveCancel]
        );
        assert!(!harness.unregistered.get());
        assert_eq!(
            harness
                .histograms
                .samples("WebAuthentication.EnclaveRequestResult.MakeCredential"),
            vec![EnclaveRequestResult::FailedTransaction as i64]
        );
    }

    #[test]
    fn missing_key_unregisters_and_fails_the_get_assertion() {
        let harness = harness_with(true, false, true);
        let statuses = Rc::new(RefCell::new(Vec::new()));
        let sink = statuses.clone();
        harness.auth.get_assertion(
            get_request(),
            CtapGetAssertionOptions::default(),
            Box::new(move |status, responses| sink.borrow_mut().push((status, responses.len()))),
        );
        assert_eq!(
            *harness.protocol.transaction_types.borrow(),
            vec![EnclaveTransactionTypeForUMA::PasskeyAssert]
        );

        finish(&harness.protocol, Err(TransactError::MissingKey));

        assert!(harness.unregistered.get());
        assert_eq!(
            *statuses.borrow(),
            vec![(GetAssertionStatus::EnclaveError, 0)]
        );
        assert_eq!(
            harness
                .histograms
                .samples("WebAuthentication.EnclaveRequestResult.GetAssertion"),
            vec![EnclaveRequestResult::FailedTransaction as i64]
        );
    }

    #[test]
    fn incorrect_pin_error_code_reports_the_pin_result() {
        let harness = harness_with(true, false, true);
        *harness.protocol.get_assertion_error.borrow_mut() = Some(ErrorResponse {
            index: 0,
            error_code: Some(RequestError::IncorrectPin as i32),
            error_string: None,
        });
        let statuses = Rc::new(RefCell::new(Vec::new()));
        let sink = statuses.clone();
        harness.auth.get_assertion(
            get_request(),
            CtapGetAssertionOptions::default(),
            Box::new(move |status, _| sink.borrow_mut().push(status)),
        );

        finish(&harness.protocol, Ok(CborValue::Array(Vec::new())));

        assert_eq!(
            *harness.pin_results.borrow(),
            vec![PinValidationResult::Incorrect]
        );
        assert_eq!(
            *statuses.borrow(),
            vec![GetAssertionStatus::UserConsentDenied]
        );
        assert_eq!(
            harness
                .histograms
                .samples("WebAuthentication.EnclaveRequestResult.GetAssertion"),
            vec![EnclaveRequestResult::IncorrectPin as i64]
        );
    }

    #[test]
    fn large_blob_write_is_deflated_into_the_json_request() {
        let harness = harness_with(true, false, true);
        let mut large_blob = BTreeMap::new();
        large_blob.insert("read".to_owned(), JsonValue::Bool(true));
        let mut extensions = BTreeMap::new();
        extensions.insert("largeBlob".to_owned(), JsonValue::Dict(large_blob));
        let mut root = BTreeMap::new();
        root.insert("extensions".to_owned(), JsonValue::Dict(extensions));
        let options = CtapGetAssertionOptions {
            json: Some(Rc::new(JsonRequest::new(JsonValue::Dict(root)))),
            large_blob_write: Some(b"abcd".to_vec()),
            ..Default::default()
        };

        harness
            .auth
            .get_assertion(get_request(), options, Box::new(|_, _| {}));

        // The old largeBlob entry is removed. The new one holds the reversed
        // data ("dcba") as base64url without padding, and the original size.
        let json = harness.protocol.last_json.borrow().clone();
        let json = json.expect("the JSON request reaches the command");
        let exts = json.value.as_dict().and_then(|dict| dict.get("extensions"));
        let large_blob = exts
            .and_then(JsonValue::as_dict)
            .and_then(|dict| dict.get("largeBlob"))
            .and_then(JsonValue::as_dict)
            .expect("largeBlob dictionary");
        let mut expected = BTreeMap::new();
        expected.insert("write".to_owned(), JsonValue::String("ZGNiYQ".to_owned()));
        expected.insert("largeBlobSize".to_owned(), JsonValue::Int(4));
        assert_eq!(*large_blob, expected);
    }

    #[test]
    fn failed_deflate_completes_with_enclave_error() {
        let harness = harness_with(true, true, true);
        let statuses = Rc::new(RefCell::new(Vec::new()));
        let sink = statuses.clone();
        let options = CtapGetAssertionOptions {
            json: Some(Rc::new(JsonRequest::new(JsonValue::Dict(BTreeMap::from(
                [("extensions".to_owned(), JsonValue::Dict(BTreeMap::new()))],
            ))))),
            large_blob_write: Some(vec![1, 2]),
            ..Default::default()
        };
        harness.auth.get_assertion(
            get_request(),
            options,
            Box::new(move |status, _| sink.borrow_mut().push(status)),
        );

        assert_eq!(*statuses.borrow(), vec![GetAssertionStatus::EnclaveError]);
        assert!(harness.protocol.requests.borrow().is_empty());
    }

    #[test]
    fn cohort_feature_parameters_default_to_the_recovery_key_store_urls() {
        let features = FeatureList::default();
        assert_eq!(
            CERT_XML_URL_FEATURE.get_string(&features),
            RECOVERY_KEY_STORE_CERT_FILE_URL
        );
        assert_eq!(
            SIG_XML_URL_FEATURE.get_string(&features),
            RECOVERY_KEY_STORE_SIG_FILE_URL
        );
        assert!(ENCLAVE_TRUSTED_VAULT_COHORT.enabled_by_default);
    }
}
