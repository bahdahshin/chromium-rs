// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/oobe_quick_start/second_device_auth_broker.h`
//! and `.cc`.
//!
//! The C++ object hands out `base::WeakPtr`s to its callbacks. Here the state
//! lives in an `Rc<RefCell<..>>`, and the callbacks hold a `Weak` to it. A
//! callback whose broker has been dropped is dropped without running, as a
//! `base::WeakPtr` does. No `RefCell` borrow is held while a user callback,
//! an attestation flow or the endpoint fetcher is called.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s16::channel_info::get_channel;
use chromeos_ash_s16::version_info_channel::Channel as AshChannel;
use chromeos_ash_s19::quick_start_metrics::{
    AttestationCertificateRequestErrorCode, GaiaAuthenticationResult, MetricsSink,
    QuickStartMetrics,
};
use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile, AttestationStatus, DEVICE_SETUP_KEY,
};
use chromeos_ash_s24::attestation_features::{self, AttestationFeatures};
use chromeos_ash_s29::attestation_flow::messages::{
    DeviceSetupCertificateRequestMetadata, KeyType,
};
use chromeos_ash_s29::attestation_flow::{
    AttestationFlow, CertProfileSpecificData, CertificateCallback,
};
use chromeos_ash_s32::quick_start_types::{
    base64_url_transcode, Base64String, Base64UrlString, PemCertChain,
};
use chromium_base::strings::base64_encode;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    AccessTokenSource, AuthType, EndpointFetcher, EndpointResponse, FetchErrorType, HttpMethod,
    RequestLoader, RequestParamsBuilder,
};
use components_user_manager_s1::account_id::empty_account_id;
use components_variations_s2::channel::Channel;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::fido_assertion_info::FidoAssertionInfo;

// API endpoints.
const DEVICE_SIGNIN_BASE_URL: &str = "https://devicesignin-pa.googleapis.com";
const GET_CHALLENGE_DATA_API: &str = "/v1/getchallengedata";
const START_SESSION_API: &str = "/v1/startsession";

// JSON keys.
const CHALLENGE_DATA_KEY: &str = "challengeData";
const CHALLENGE_KEY: &str = "challenge";
const SESSION_STATUS_KEY: &str = "sessionStatus";
const REJECTION_REASON_KEY: &str = "rejectionReason";
const TARGET_FALLBACK_URL_KEY: &str = "targetFallbackUrl";
const SOURCE_DEVICE_FALLBACK_URL_KEY: &str = "sourceDeviceFallbackUrl";
const EMAIL_KEY: &str = "email";
const OBFUSCATED_GAIA_ID_KEY: &str = "obfuscatedGaiaId";
const TARGET_SESSION_IDENTIFIER_KEY: &str = "targetSessionIdentifier";
const CREDENTIAL_ID_KEY: &str = "credentialId";
const AUTHENTICATOR_DATA_KEY: &str = "authenticatorData";
const CLIENT_DATA_KEY: &str = "clientData";
const SIGNATURE_KEY: &str = "signature";
const FULFILLED_CHALLENGE_TYPE_KEY: &str = "fulfilledChallengeType";
const ASSERTION_INFO_KEY: &str = "assertionInfo";
const FALLBACK_OPTION_KEY: &str = "fallbackOption";
const DEVICE_TYPE_KEY: &str = "deviceType";
const DEVICE_ATTESTATION_CERTIFICATE_KEY: &str = "deviceAttestationCertificate";
const CLIENT_ID_KEY: &str = "clientId";
const CHROMEOS_DEVICE_INFO_KEY: &str = "chromeOsDeviceInfo";
const FULFILLED_CHALLENGE_KEY: &str = "fulfilledChallenge";
const PLATFORM_DATA_KEY: &str = "platformData";
const SOURCE_DEVICE_INFO_KEY: &str = "sourceDeviceInfo";
const TARGET_DEVICE_INFO_KEY: &str = "targetDeviceInfo";
const CREDENTIAL_DATA_KEY: &str = "credentialData";
const OAUTH_TOKEN_KEY: &str = "oauthToken";

const GET_CHALLENGE_DATA_TIMEOUT_MINUTES: i64 = 3;
const START_SESSION_TIMEOUT_MINUTES: i64 = 3;
const HTTP_CONTENT_TYPE: &str = "application/json";

const GET_CHALLENGE_DATA_REQUEST: &str = r#"{
      "targetDeviceType": "CHROME_OS"
    }"#;

/// `kRejectionReasonErrorMap`: the lowercase reason text and its enum value.
const REJECTION_REASON_ERROR_MAP: &[(&str, AuthCodeRejectionReason)] = &[
    (
        "invalid_oauth_token",
        AuthCodeRejectionReason::InvalidOAuthToken,
    ),
    (
        "account_not_supported",
        AuthCodeRejectionReason::AccountNotSupported,
    ),
    (
        "less_secure_device",
        AuthCodeRejectionReason::LessSecureDevice,
    ),
    (
        "already_authenticated",
        AuthCodeRejectionReason::AlreadyAuthenticated,
    ),
    ("session_expired", AuthCodeRejectionReason::SessionExpired),
    (
        "challenge_expired",
        AuthCodeRejectionReason::ChallengeExpired,
    ),
    (
        "credential_id_mismatch",
        AuthCodeRejectionReason::CredentialIdMismatch,
    ),
    (
        "account_not_supported_federated_dasher",
        AuthCodeRejectionReason::FederatedEnterpriseAccountNotSupported,
    ),
    (
        "account_not_supported_kid",
        AuthCodeRejectionReason::UnicornAccountNotEnabled,
    ),
    (
        "account_lookup_account_not_found",
        AuthCodeRejectionReason::AccountNotFound,
    ),
    (
        "account_lookup_captcha_required",
        AuthCodeRejectionReason::CaptchaRequired,
    ),
];

/// `SecondDeviceAuthBroker::AuthCodeRejectionResponse::Reason`, as a type of
/// the map. The values are the same as the ones of [`AuthCodeRejectionResponse`].
type AuthCodeRejectionReason = AuthCodeRejectionResponseReason;

/// The network traffic annotation of the challenge bytes request.
fn challenge_data_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("quick_start_challenge_bytes_fetcher"),
        "",
    )
}

/// The network traffic annotation of the start session request.
fn start_session_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("quick_start_session_auth_requester"),
        "",
    )
}

/// `ash::GetChannel()`, as the type of the endpoint fetcher.
fn ash_channel() -> Channel {
    match get_channel() {
        AshChannel::Unknown => Channel::Unknown,
        AshChannel::Canary => Channel::Canary,
        AshChannel::Dev => Channel::Dev,
        AshChannel::Beta => Channel::Beta,
        AshChannel::Stable => Channel::Stable,
    }
}

/// `GURL(kDeviceSigninBaseUrl).Resolve(path)`.
fn device_signin_url(path: &str) -> GURL {
    gurl(DEVICE_SIGNIN_BASE_URL).resolve(&url_parse_s1::Url::default(), path.as_bytes())
}

/// `AttestationErrorType`: whether a failed attestation may be tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttestationErrorType {
    /// The error was temporary / transient and the request can be tried again.
    TransientError,
    /// The error was permanent and the request should not be retried.
    PermanentError,
}

/// `AuthCodeParsingErrorResponse`: the response could not be parsed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeParsingErrorResponse;

/// `AuthCodeUnknownErrorResponse`: the request failed with an unknown error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeUnknownErrorResponse;

/// `AuthCodeSuccessResponse`: the request completed successfully.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeSuccessResponse {
    /// User's email. May be empty.
    pub email: String,
    /// OAuth Authorization Code.
    pub auth_code: String,
    /// Obfuscated Gaia id of the user. May be empty.
    pub gaia_id: GaiaId,
}

/// `AuthCodeRejectionResponse::Reason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthCodeRejectionResponseReason {
    /// Google's authentication server rejected the request but did not tell us
    /// why.
    #[default]
    UnknownReason,
    /// The token on the source device is invalid.
    InvalidOAuthToken,
    /// Sign in with this account type is not supported.
    AccountNotSupported,
    /// Sign-in device is less secure.
    LessSecureDevice,
    /// Session is already authenticated.
    AlreadyAuthenticated,
    /// Session has expired.
    SessionExpired,
    /// Challenge expired error thrown during FIDO assertion verification.
    ChallengeExpired,
    /// Credential ID mismatch thrown during FIDO assertion verification.
    CredentialIdMismatch,
    /// Federated Enterprise accounts are currently not supported.
    FederatedEnterpriseAccountNotSupported,
    /// A Unicorn account was used for QuickStart when QuickStart is disallowed
    /// for the account.
    UnicornAccountNotEnabled,
    /// Account lookup failed - account not found.
    AccountNotFound,
    /// Account lookup failed - captcha required.
    CaptchaRequired,
}

/// `AuthCodeRejectionResponse`: the request was rejected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeRejectionResponse {
    /// User's email. May be empty.
    pub email: String,
    pub reason: AuthCodeRejectionResponseReason,
}

/// `AuthCodeAdditionalChallengesOnSourceResponse`: the user needs additional
/// challenges on the source device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeAdditionalChallengesOnSourceResponse {
    /// User's email. May be empty.
    pub email: String,
    /// The url to be loaded in a webview to show additional challenges.
    pub fallback_url: String,
    /// Session identifier for target session. Do NOT log this field anywhere.
    /// May be empty.
    pub target_session_identifier: String,
}

/// `AuthCodeAdditionalChallengesOnTargetResponse`: the user needs additional
/// challenges on the target device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthCodeAdditionalChallengesOnTargetResponse {
    /// User's email. May be empty.
    pub email: String,
    /// The url to be loaded in a webview to show additional challenges.
    pub fallback_url: String,
}

/// `SecondDeviceAuthBroker::AuthCodeResponse`: one of the possible results of
/// `FetchAuthCode`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthCodeResponse {
    UnknownError(AuthCodeUnknownErrorResponse),
    Success(AuthCodeSuccessResponse),
    ParsingError(AuthCodeParsingErrorResponse),
    Rejection(AuthCodeRejectionResponse),
    AdditionalChallengesOnSource(AuthCodeAdditionalChallengesOnSourceResponse),
    AdditionalChallengesOnTarget(AuthCodeAdditionalChallengesOnTargetResponse),
}

/// `ChallengeBytesOrError`.
pub type ChallengeBytesOrError = Result<Base64UrlString, GoogleServiceAuthError>;
/// `ChallengeBytesCallback`.
pub type ChallengeBytesCallback = Box<dyn FnOnce(ChallengeBytesOrError)>;
/// `AttestationCertificateOrError`.
pub type AttestationCertificateOrError = Result<PemCertChain, AttestationErrorType>;
/// `AttestationCertificateCallback`.
pub type AttestationCertificateCallback = Box<dyn FnOnce(AttestationCertificateOrError)>;
/// `AuthCodeCallback`.
pub type AuthCodeCallback = Box<dyn FnOnce(AuthCodeResponse)>;

/// `AccessTokenSource` for the requests that use the API key, which never
/// need an identity. `EndpointFetcher` is given `None` for it.
pub struct NoIdentity;

impl AccessTokenSource for NoIdentity {
    fn has_primary_account(
        &self,
        _consent_level: components_signin_s1::consent_level::ConsentLevel,
    ) -> bool {
        false
    }

    fn fetch_access_token(
        &self,
        _oauth_consumer_id: components_signin_s1::oauth_consumer_id::OAuthConsumerId,
        _consent_level: components_signin_s1::consent_level::ConsentLevel,
        _callback: Box<
            dyn FnOnce(
                GoogleServiceAuthError,
                components_signin_s1::access_token_info::AccessTokenInfo,
            ),
        >,
    ) {
        // The API key requests never ask for an access token. The callback is
        // dropped, as a pending request is when its fetcher is gone.
    }
}

/// The network and the keys that the broker needs: a [`RequestLoader`] and the
/// API key and OAuth client id of Chrome.
pub trait BrokerLoader: RequestLoader {
    /// `google_apis::GetAPIKey()`.
    fn api_key(&self) -> String;

    /// `google_apis::GetOAuth2ClientID(OAuth2Client::CLIENT_MAIN)`.
    fn oauth2_client_id_main(&self) -> String;
}

/// `SecondDeviceAuthBroker`: fetches the challenge bytes, the remote
/// attestation certificate and the OAuth authorization code from Gaia.
pub struct SecondDeviceAuthBroker<L: BrokerLoader + 'static> {
    inner: Rc<RefCell<Inner<L>>>,
}

struct Inner<L: BrokerLoader + 'static> {
    /// Must be between 0 (exclusive) and 64 (inclusive) characters.
    device_id: String,
    loader: Rc<L>,
    metrics: QuickStartMetrics,
    /// Its existence is used to check for pending requests.
    endpoint_fetcher: Option<Rc<EndpointFetcher<NoIdentity, L>>>,
    /// Used for interacting with Google's Privacy CA, for getting a Remote
    /// Attestation certificate.
    attestation: Rc<dyn AttestationFlow>,
}

impl<L: BrokerLoader + 'static> SecondDeviceAuthBroker<L> {
    /// Constructs an instance of `SecondDeviceAuthBroker`. `device_id` must be
    /// between 0 (exclusive) and 64 (inclusive) characters.
    ///
    /// The histograms are recorded into a new [`MetricsSink`], which
    /// [`Self::metrics_sink`] returns.
    pub fn new(device_id: &str, loader: Rc<L>, attestation_flow: Box<dyn AttestationFlow>) -> Self {
        Self::with_metrics_sink(device_id, loader, attestation_flow, MetricsSink::default())
    }

    /// Same as [`Self::new`], but records the histograms into `sink`.
    pub fn with_metrics_sink(
        device_id: &str,
        loader: Rc<L>,
        attestation_flow: Box<dyn AttestationFlow>,
        sink: MetricsSink,
    ) -> Self {
        // `device_id_` is used as the Common Name (CN) of Remote Attestation
        // certificates and hence, must be between 0 (exclusive) and 64
        // (inclusive) characters.
        assert!(!device_id.is_empty(), "Check failed: !device_id_.empty()");
        assert!(
            device_id.len() <= 64,
            "Check failed: device_id_.size() <= 64"
        );
        Self {
            inner: Rc::new(RefCell::new(Inner {
                device_id: device_id.to_string(),
                loader,
                metrics: QuickStartMetrics::new(sink),
                endpoint_fetcher: None,
                attestation: Rc::from(attestation_flow),
            })),
        }
    }

    /// The sink that the metrics of this broker are recorded into.
    pub fn metrics_sink(&self) -> MetricsSink {
        self.inner.borrow().metrics.sink().clone()
    }

    /// Fetches Base64Url encoded nonce challenge bytes from Gaia SecondDeviceAuth
    /// service. The callback is completed with either the challenge bytes - for
    /// successful execution, or with a `GoogleServiceAuthError` - for a failed
    /// execution.
    pub fn fetch_challenge_bytes(&self, challenge_callback: ChallengeBytesCallback) {
        let (fetcher, api_key) = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(
                inner.endpoint_fetcher.is_none(),
                "This class can handle only one request at a time"
            );
            let params = RequestParamsBuilder::new(HttpMethod::Post, challenge_data_annotation())
                .set_auth_type(AuthType::ChromeApiKey)
                .set_channel(ash_channel())
                .set_content_type(HTTP_CONTENT_TYPE)
                .set_post_data(GET_CHALLENGE_DATA_REQUEST)
                .set_timeout(TimeDelta::from_minutes(GET_CHALLENGE_DATA_TIMEOUT_MINUTES))
                .set_url(device_signin_url(GET_CHALLENGE_DATA_API))
                .build();
            let fetcher = EndpointFetcher::<NoIdentity, L>::new(None, inner.loader.clone(), params);
            inner.endpoint_fetcher = Some(fetcher.clone());
            inner.metrics.record_challenge_bytes_requested();
            (fetcher, inner.loader.api_key())
        };

        let weak = Rc::downgrade(&self.inner);
        fetcher.perform_request(
            Box::new(move |response| {
                if let Some(inner) = weak.upgrade() {
                    on_challenge_bytes_fetched(&inner, challenge_callback, *response);
                }
            }),
            &api_key,
        );
    }

    /// Fetches a new Remote Attestation certificate - for proving device
    /// integrity. The callback is completed with either a PEM encoded
    /// certificate chain string, or with the type of error which occurred.
    pub fn fetch_attestation_certificate(
        &self,
        fido_credential_id: &Base64UrlString,
        certificate_callback: AttestationCertificateCallback,
    ) {
        self.inner
            .borrow_mut()
            .metrics
            .record_attestation_certificate_requested();
        let weak = Rc::downgrade(&self.inner);
        let fido_credential_id = fido_credential_id.clone();
        attestation_features::get_features(Box::new(move |features| {
            if let Some(inner) = weak.upgrade() {
                fetch_attestation_certificate_internal(
                    &inner,
                    fido_credential_id,
                    certificate_callback,
                    features,
                );
            }
        }));
    }

    /// Fetches an OAuth authorization code. `certificate` is a PEM encoded
    /// certificate chain retrieved earlier using
    /// [`Self::fetch_attestation_certificate`]. `auth_code_callback` is
    /// completed with one of a possible set of result types.
    pub fn fetch_auth_code(
        &self,
        fido_assertion_info: &FidoAssertionInfo,
        certificate: &PemCertChain,
        auth_code_callback: AuthCodeCallback,
    ) {
        let (fetcher, api_key) = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(
                inner.endpoint_fetcher.is_none(),
                "This class can handle only one request at a time"
            );
            let body = create_start_session_request_data(
                fido_assertion_info,
                certificate,
                &inner.loader.oauth2_client_id_main(),
            );
            let params = RequestParamsBuilder::new(HttpMethod::Post, start_session_annotation())
                .set_auth_type(AuthType::ChromeApiKey)
                .set_channel(ash_channel())
                .set_content_type(HTTP_CONTENT_TYPE)
                .set_post_data(&body)
                .set_timeout(TimeDelta::from_minutes(START_SESSION_TIMEOUT_MINUTES))
                .set_url(device_signin_url(START_SESSION_API))
                .build();
            let fetcher = EndpointFetcher::<NoIdentity, L>::new(None, inner.loader.clone(), params);
            inner.endpoint_fetcher = Some(fetcher.clone());
            inner.metrics.record_gaia_authentication_started();
            (fetcher, inner.loader.api_key())
        };

        let weak = Rc::downgrade(&self.inner);
        fetcher.perform_request(
            Box::new(move |response| {
                if let Some(inner) = weak.upgrade() {
                    on_authorization_code_fetched(&inner, auth_code_callback, *response);
                }
            }),
            &api_key,
        );
    }
}

/// `SecondDeviceAuthBroker::OnChallengeBytesFetched`.
fn on_challenge_bytes_fetched<L: BrokerLoader + 'static>(
    inner_rc: &Rc<RefCell<Inner<L>>>,
    challenge_callback: ChallengeBytesCallback,
    response: EndpointResponse,
) {
    let (callback, value) = {
        let mut inner = inner_rc.borrow_mut();
        debug_assert!(
            inner.endpoint_fetcher.is_some(),
            "Received a callback for challenge bytes without a pending request"
        );
        // Reset the fetcher. Its existence is used to check for pending requests.
        inner.endpoint_fetcher = None;

        if response.http_status_code != ApiErrorCode::HTTP_SUCCESS.0 {
            let error = challenge_bytes_error_for_response(&response);
            run_challenge_bytes_callback_with_error(&mut inner.metrics, challenge_callback, error)
        } else {
            let response_value = read_dict(&response.response);
            let challenge = get_challenge_bytes_from_parsed_response(response_value);
            run_challenge_bytes_callback(&mut inner.metrics, challenge_callback, challenge)
        }
    };
    callback(value);
}

/// `HandleFetchChallengeBytesErrorResponse`: the error that the callback gets.
fn challenge_bytes_error_for_response(response: &EndpointResponse) -> GoogleServiceAuthError {
    let code = response.http_status_code;
    match response.error_type {
        None => GoogleServiceAuthError::from_unexpected_service_response(&format!(
            "An unknown error occurred. HTTP Status of the response is: {code}"
        )),
        Some(FetchErrorType::AuthError) => GoogleServiceAuthError::from_service_error(&format!(
            "An auth error occurred. HTTP status of the response is: {code}"
        )),
        Some(FetchErrorType::NetError) => GoogleServiceAuthError::from_unexpected_service_response(
            &format!("A network error occurred. HTTP status of the response is: {code}"),
        ),
        Some(FetchErrorType::ResultParseError) => {
            GoogleServiceAuthError::from_unexpected_service_response(&format!(
                "Error parsing response. HTTP status of the response is: {code}"
            ))
        }
    }
}

/// `RunChallengeBytesCallbackWithError`. Returns the callback with its value,
/// so that the caller runs it without a borrow.
fn run_challenge_bytes_callback_with_error(
    metrics: &mut QuickStartMetrics,
    challenge_callback: ChallengeBytesCallback,
    error: GoogleServiceAuthError,
) -> (ChallengeBytesCallback, ChallengeBytesOrError) {
    metrics.record_challenge_bytes_request_ended(&error);
    (challenge_callback, Err(error))
}

/// `RunChallengeBytesCallback`.
fn run_challenge_bytes_callback(
    metrics: &mut QuickStartMetrics,
    challenge_callback: ChallengeBytesCallback,
    challenge: Base64UrlString,
) -> (ChallengeBytesCallback, ChallengeBytesOrError) {
    if challenge.0.is_empty() {
        return run_challenge_bytes_callback_with_error(
            metrics,
            challenge_callback,
            GoogleServiceAuthError::from_unexpected_service_response("Could not parse response"),
        );
    }
    metrics.record_challenge_bytes_request_ended(&GoogleServiceAuthError::auth_error_none());
    (challenge_callback, Ok(challenge))
}

/// `SecondDeviceAuthBroker::FetchAttestationCertificateInternal`, which the
/// attestation features call back with.
fn fetch_attestation_certificate_internal<L: BrokerLoader + 'static>(
    inner_rc: &Rc<RefCell<Inner<L>>>,
    fido_credential_id: Base64UrlString,
    certificate_callback: AttestationCertificateCallback,
    attestation_features: Option<Rc<dyn AttestationFeatures>>,
) {
    let plan = {
        let mut inner = inner_rc.borrow_mut();
        plan_attestation_request(
            &mut inner,
            &fido_credential_id,
            certificate_callback,
            attestation_features,
        )
    };
    match plan {
        AttestationPlan::Done(callback, value) => callback(value),
        AttestationPlan::Request {
            flow,
            key_type,
            metadata,
            callback,
        } => {
            let weak = Rc::downgrade(inner_rc);
            flow.get_certificate(
                AttestationCertificateProfile::ProfileDeviceSetupCertificate,
                empty_account_id(),
                "",
                true,
                key_type,
                DEVICE_SETUP_KEY,
                Some(CertProfileSpecificData::DeviceSetup(metadata)),
                Box::new(
                    move |status: AttestationStatus, pem_certificate_chain: String| {
                        let Some(inner) = weak.upgrade() else {
                            return;
                        };
                        let (callback, value) = {
                            let mut inner = inner.borrow_mut();
                            run_attestation_certificate_callback(
                                &mut inner.metrics,
                                callback,
                                status,
                                &pem_certificate_chain,
                            )
                        };
                        callback(value);
                    },
                ) as CertificateCallback,
            );
        }
    }
}

/// What `FetchAttestationCertificateInternal` does next. The request is sent
/// after the borrow of the broker is released.
enum AttestationPlan {
    /// Run the callback with the value.
    Done(
        AttestationCertificateCallback,
        AttestationCertificateOrError,
    ),
    /// Send the certificate request to the attestation flow.
    Request {
        flow: Rc<dyn AttestationFlow>,
        key_type: KeyType,
        metadata: DeviceSetupCertificateRequestMetadata,
        callback: AttestationCertificateCallback,
    },
}

fn plan_attestation_request<L: BrokerLoader + 'static>(
    inner: &mut Inner<L>,
    fido_credential_id: &Base64UrlString,
    certificate_callback: AttestationCertificateCallback,
    attestation_features: Option<Rc<dyn AttestationFeatures>>,
) -> AttestationPlan {
    let Some(features) = attestation_features else {
        // "Failed to get AttestationFeatures"
        return AttestationPlan::Done(
            certificate_callback,
            handle_attestation_unknown_error(
                &mut inner.metrics,
                AttestationErrorType::PermanentError,
            ),
        );
    };

    if !features.is_attestation_available() {
        // "Attestation is not available"
        return AttestationPlan::Done(
            certificate_callback,
            handle_attestation_not_available_error(&mut inner.metrics),
        );
    }

    if !features.is_ecc_supported() && !features.is_rsa_supported() {
        // "Could not find any supported attestation key type"
        return AttestationPlan::Done(
            certificate_callback,
            handle_attestation_not_available_error(&mut inner.metrics),
        );
    }

    let key_type = if features.is_ecc_supported() {
        KeyType::Ecc
    } else {
        KeyType::Rsa
    };
    let metadata = DeviceSetupCertificateRequestMetadata {
        id: inner.device_id.as_bytes().to_vec(),
        content_binding: fido_credential_id.0.clone(),
    };
    AttestationPlan::Request {
        flow: inner.attestation.clone(),
        key_type,
        metadata,
        callback: certificate_callback,
    }
}

/// `HandleAttestationNotAvailableError`.
fn handle_attestation_not_available_error(
    metrics: &mut QuickStartMetrics,
) -> AttestationCertificateOrError {
    metrics.record_attestation_certificate_request_ended(Some(
        AttestationCertificateRequestErrorCode::AttestationNotSupportedOnDevice,
    ));
    Err(AttestationErrorType::PermanentError)
}

/// `HandleAttestationUnknownError`.
fn handle_attestation_unknown_error(
    metrics: &mut QuickStartMetrics,
    error_type: AttestationErrorType,
) -> AttestationCertificateOrError {
    metrics.record_attestation_certificate_request_ended(Some(
        AttestationCertificateRequestErrorCode::UnknownError,
    ));
    Err(error_type)
}

/// `SecondDeviceAuthBroker::RunAttestationCertificateCallback`. Returns the
/// callback and the value that it gets.
fn run_attestation_certificate_callback(
    metrics: &mut QuickStartMetrics,
    callback: AttestationCertificateCallback,
    status: AttestationStatus,
    pem_certificate_chain: &str,
) -> (
    AttestationCertificateCallback,
    AttestationCertificateOrError,
) {
    let value = match status {
        AttestationStatus::Success => {
            if pem_certificate_chain.is_empty() {
                // "Got an empty certificate chain with a success response from
                // attestation server"
                handle_attestation_unknown_error(metrics, AttestationErrorType::PermanentError)
            } else {
                metrics.record_attestation_certificate_request_ended(None);
                Ok(PemCertChain(pem_certificate_chain.to_string()))
            }
        }
        AttestationStatus::UnspecifiedFailure => {
            handle_attestation_unknown_error(metrics, AttestationErrorType::TransientError)
        }
        AttestationStatus::ServerBadRequestFailure => {
            metrics.record_attestation_certificate_request_ended(Some(
                AttestationCertificateRequestErrorCode::BadRequest,
            ));
            Err(AttestationErrorType::PermanentError)
        }
        AttestationStatus::NotAvailable => handle_attestation_not_available_error(metrics),
    };
    (callback, value)
}

/// `CreateStartSessionRequestData`: the JSON body of the start session request.
fn create_start_session_request_data(
    fido_assertion_info: &FidoAssertionInfo,
    certificate: &PemCertChain,
    oauth2_client_id: &str,
) -> String {
    let mut assertion_info = Dict::new();
    assertion_info.insert(
        EMAIL_KEY.to_string(),
        Value::String(fido_assertion_info.email.clone()),
    );
    assertion_info.insert(
        CREDENTIAL_ID_KEY.to_string(),
        Value::String(bytes_to_string(&fido_assertion_info.credential_id.0)),
    );
    // The following fields are binary data that will be represented as a
    // protobuf `bytes` field on Google's side. Protobuf guarantees a stable
    // translation between byte arrays and Base64 encoded JSON fields.
    assertion_info.insert(
        AUTHENTICATOR_DATA_KEY.to_string(),
        Value::String(base64_encode(&fido_assertion_info.authenticator_data)),
    );
    assertion_info.insert(
        CLIENT_DATA_KEY.to_string(),
        Value::String(base64_encode(&fido_assertion_info.client_data)),
    );
    assertion_info.insert(
        SIGNATURE_KEY.to_string(),
        Value::String(base64_encode(&fido_assertion_info.signature)),
    );

    let mut fulfilled_challenge = Dict::new();
    fulfilled_challenge.insert(
        FULFILLED_CHALLENGE_TYPE_KEY.to_string(),
        Value::String("FIDO".to_string()),
    );
    fulfilled_challenge.insert(ASSERTION_INFO_KEY.to_string(), Value::Dict(assertion_info));

    let mut platform_data = Dict::new();
    platform_data.insert(
        FALLBACK_OPTION_KEY.to_string(),
        Value::String("TARGET_ONLY".to_string()),
    );

    let mut source_device_info = Dict::new();
    source_device_info.insert(
        DEVICE_TYPE_KEY.to_string(),
        Value::String("ANDROID".to_string()),
    );

    // Gaia expects a byte array of cert chain in their request proto. We need
    // to Base64 encode the cert chain on top of the PEM encoding.
    let mut chrome_os_device_info = Dict::new();
    chrome_os_device_info.insert(
        DEVICE_ATTESTATION_CERTIFICATE_KEY.to_string(),
        Value::String(base64_encode(certificate.0.as_bytes())),
    );
    chrome_os_device_info.insert(
        CLIENT_ID_KEY.to_string(),
        Value::String(oauth2_client_id.to_string()),
    );

    let mut target_device_info = Dict::new();
    target_device_info.insert(
        CHROMEOS_DEVICE_INFO_KEY.to_string(),
        Value::Dict(chrome_os_device_info),
    );
    target_device_info.insert(
        DEVICE_TYPE_KEY.to_string(),
        Value::String("CHROME_OS".to_string()),
    );

    let mut request = Dict::new();
    request.insert(
        FULFILLED_CHALLENGE_KEY.to_string(),
        Value::Dict(fulfilled_challenge),
    );
    request.insert(PLATFORM_DATA_KEY.to_string(), Value::Dict(platform_data));
    request.insert(
        SOURCE_DEVICE_INFO_KEY.to_string(),
        Value::Dict(source_device_info),
    );
    request.insert(
        TARGET_DEVICE_INFO_KEY.to_string(),
        Value::Dict(target_device_info),
    );

    Value::Dict(request).to_json()
}

/// The bytes of a Base64 text, as the C++ `std::string` of the JSON value. The
/// base64 text is ASCII, so the conversion is exact for every valid value.
fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `base::JSONReader::ReadDict(text, JSON_PARSE_RFC)`.
fn read_dict(body: &[u8]) -> Option<Dict> {
    let text = std::str::from_utf8(body).ok()?;
    match Value::from_json(text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// `DictValue::FindStr`.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `DictValue::FindDict`.
fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        Some(Value::Dict(inner)) => Some(inner),
        _ => None,
    }
}

/// `GetChallengeBytesFromParsedResponse`. Produces an empty string in case of a
/// parsing error.
fn get_challenge_bytes_from_parsed_response(response: Option<Dict>) -> Base64UrlString {
    let Some(response) = response else {
        return Base64UrlString::default();
    };
    let Some(challenge_dict) = find_dict(&response, CHALLENGE_DATA_KEY) else {
        return Base64UrlString::default();
    };
    let Some(challenge_base64) = find_str(challenge_dict, CHALLENGE_KEY) else {
        return Base64UrlString::default();
    };

    // Android doesn't handle the standard Base64 encoding, so the challenge
    // bytes are converted to Base64Url.
    base64_url_transcode(&Base64String(challenge_base64.as_bytes().to_vec())).unwrap_or_default()
}

/// `SecondDeviceAuthBroker::OnAuthorizationCodeFetched`.
fn on_authorization_code_fetched<L: BrokerLoader + 'static>(
    inner_rc: &Rc<RefCell<Inner<L>>>,
    auth_code_callback: AuthCodeCallback,
    response: EndpointResponse,
) {
    let response_value = {
        let mut inner = inner_rc.borrow_mut();
        debug_assert!(
            inner.endpoint_fetcher.is_some(),
            "Received a callback for authorization code without a pending request"
        );
        // Reset the fetcher. Its existence is used to check for pending requests.
        inner.endpoint_fetcher = None;
        read_dict(&response.response)
    };
    let value = {
        let mut inner = inner_rc.borrow_mut();
        run_auth_code_callback_from_parsed_response(
            &mut inner.metrics,
            response.error_type,
            response_value,
        )
    };
    auth_code_callback(value);
}

/// `SecondDeviceAuthBroker::RunAuthCodeCallbackFromParsedResponse`. Every path
/// gives exactly one response, and records its metric.
fn run_auth_code_callback_from_parsed_response(
    metrics: &mut QuickStartMetrics,
    error_type: Option<FetchErrorType>,
    response: Option<Dict>,
) -> AuthCodeResponse {
    let Some(response) = response else {
        // When we can't even parse the response, it most probably is an error
        // from Google's FrontEnd (GFE) - which may not be sending JSON
        // responses. Check if it's an auth error from GFE.
        if error_type == Some(FetchErrorType::AuthError) {
            // "Received an auth error from server"
            return handle_gaia_authentication_rejection_error(
                metrics,
                AuthCodeRejectionResponse::default(),
            );
        }
        // "Error parsing response from server"
        return handle_gaia_authentication_parsing_error(metrics);
    };

    let Some(session_status) = find_str(&response, SESSION_STATUS_KEY) else {
        // "Error parsing session status"
        return handle_gaia_authentication_parsing_error(metrics);
    };

    if session_status.eq_ignore_ascii_case("rejected") {
        run_auth_code_callback_with_rejection_response(metrics, &response)
    } else if session_status.eq_ignore_ascii_case("continue_on_target") {
        run_auth_code_callback_with_additional_challenges_on_target_response(metrics, &response)
    } else if session_status.eq_ignore_ascii_case("pending") {
        run_auth_code_callback_with_additional_challenges_on_source_response(metrics, &response)
    } else if session_status.eq_ignore_ascii_case("authenticated") {
        parse_auth_code_and_run_callback(metrics, &response)
    } else {
        // Unknown session status.
        handle_gaia_authentication_unknown_error(metrics)
    }
}

fn handle_gaia_authentication_unknown_error(metrics: &mut QuickStartMetrics) -> AuthCodeResponse {
    metrics.record_gaia_authentication_request_ended(GaiaAuthenticationResult::UnknownError);
    AuthCodeResponse::UnknownError(AuthCodeUnknownErrorResponse)
}

fn handle_gaia_authentication_parsing_error(metrics: &mut QuickStartMetrics) -> AuthCodeResponse {
    metrics
        .record_gaia_authentication_request_ended(GaiaAuthenticationResult::ResponseParsingError);
    AuthCodeResponse::ParsingError(AuthCodeParsingErrorResponse)
}

fn handle_gaia_authentication_rejection_error(
    metrics: &mut QuickStartMetrics,
    response: AuthCodeRejectionResponse,
) -> AuthCodeResponse {
    metrics.record_gaia_authentication_request_ended(GaiaAuthenticationResult::Rejection);
    AuthCodeResponse::Rejection(response)
}

/// `RunAuthCodeCallbackWithRejectionResponse`.
fn run_auth_code_callback_with_rejection_response(
    metrics: &mut QuickStartMetrics,
    response: &Dict,
) -> AuthCodeResponse {
    // Note that email may be empty.
    let mut rejection_response = AuthCodeRejectionResponse {
        email: find_str(response, EMAIL_KEY).unwrap_or("").to_string(),
        reason: AuthCodeRejectionResponseReason::UnknownReason,
    };

    let Some(rejection_reason) = find_str(response, REJECTION_REASON_KEY) else {
        // "Request rejected without providing a reason"
        return handle_gaia_authentication_rejection_error(metrics, rejection_response);
    };

    let rejection_reason_lowercase = rejection_reason.to_ascii_lowercase();
    match REJECTION_REASON_ERROR_MAP
        .iter()
        .find(|(name, _)| *name == rejection_reason_lowercase)
    {
        None => {
            // "Request rejected with unknown reason"
            handle_gaia_authentication_rejection_error(metrics, rejection_response)
        }
        Some((_, reason)) => {
            rejection_response.reason = *reason;
            handle_gaia_authentication_rejection_error(metrics, rejection_response)
        }
    }
}

/// `RunAuthCodeCallbackWithAdditionalChallengesOnTargetResponse`.
fn run_auth_code_callback_with_additional_challenges_on_target_response(
    metrics: &mut QuickStartMetrics,
    response: &Dict,
) -> AuthCodeResponse {
    // Note that email may be empty.
    let email = find_str(response, EMAIL_KEY).unwrap_or("").to_string();
    let Some(fallback_url) = find_str(response, TARGET_FALLBACK_URL_KEY) else {
        // "Request required additional target challenges on unknown URL"
        return handle_gaia_authentication_parsing_error(metrics);
    };

    metrics.record_gaia_authentication_request_ended(
        GaiaAuthenticationResult::AdditionalChallengesOnTarget,
    );
    AuthCodeResponse::AdditionalChallengesOnTarget(AuthCodeAdditionalChallengesOnTargetResponse {
        email,
        fallback_url: fallback_url.to_string(),
    })
}

/// `RunAuthCodeCallbackWithAdditionalChallengesOnSourceResponse`.
fn run_auth_code_callback_with_additional_challenges_on_source_response(
    metrics: &mut QuickStartMetrics,
    response: &Dict,
) -> AuthCodeResponse {
    // Note that email may be empty.
    let email = find_str(response, EMAIL_KEY).unwrap_or("").to_string();
    // May be empty.
    let target_session_identifier = find_str(response, TARGET_SESSION_IDENTIFIER_KEY)
        .unwrap_or("")
        .to_string();
    let Some(fallback_url) = find_str(response, SOURCE_DEVICE_FALLBACK_URL_KEY) else {
        // "Request required additional source challenges on unknown URL"
        return handle_gaia_authentication_parsing_error(metrics);
    };

    metrics.record_gaia_authentication_request_ended(
        GaiaAuthenticationResult::AdditionalChallengesOnSource,
    );
    AuthCodeResponse::AdditionalChallengesOnSource(AuthCodeAdditionalChallengesOnSourceResponse {
        email,
        fallback_url: fallback_url.to_string(),
        target_session_identifier,
    })
}

/// `ParseAuthCodeAndRunCallback`.
fn parse_auth_code_and_run_callback(
    metrics: &mut QuickStartMetrics,
    response: &Dict,
) -> AuthCodeResponse {
    let Some(credential_data) = find_dict(response, CREDENTIAL_DATA_KEY) else {
        // "Could not find credential_data"
        return handle_gaia_authentication_parsing_error(metrics);
    };
    let Some(auth_code) = find_str(credential_data, OAUTH_TOKEN_KEY) else {
        // "Could not find oauth_token"
        return handle_gaia_authentication_parsing_error(metrics);
    };

    // Gaia id may be empty. We need to handle this gracefully.
    let gaia_id = GaiaId::new(
        find_str(response, OBFUSCATED_GAIA_ID_KEY)
            .unwrap_or("")
            .to_string(),
    );
    let email = find_str(response, EMAIL_KEY).unwrap_or("").to_string();

    run_auth_code_callback(metrics, email, auth_code, gaia_id)
}

/// `RunAuthCodeCallback`: the success response of the auth code.
fn run_auth_code_callback(
    metrics: &mut QuickStartMetrics,
    email: String,
    auth_code: &str,
    gaia_id: GaiaId,
) -> AuthCodeResponse {
    metrics.record_gaia_authentication_request_ended(GaiaAuthenticationResult::Success);
    AuthCodeResponse::Success(AuthCodeSuccessResponse {
        email,
        auth_code: auth_code.to_string(),
        gaia_id,
    })
}

/// `operator<<` for `AuthCodeRejectionResponse::Reason`.
pub fn rejection_reason_to_string(reason: AuthCodeRejectionResponseReason) -> &'static str {
    match reason {
        AuthCodeRejectionResponseReason::InvalidOAuthToken => "[Invalid OAuth Token]",
        AuthCodeRejectionResponseReason::AccountNotSupported => "[Account not supported]",
        AuthCodeRejectionResponseReason::AlreadyAuthenticated => "[Already authenticated]",
        AuthCodeRejectionResponseReason::ChallengeExpired => "[Challenge expired]",
        AuthCodeRejectionResponseReason::CredentialIdMismatch => "[Credential ID mismatch]",
        AuthCodeRejectionResponseReason::SessionExpired => "[Session expired]",
        AuthCodeRejectionResponseReason::LessSecureDevice => "[Less secure device]",
        AuthCodeRejectionResponseReason::UnknownReason => "[Unknown reason]",
        _ => "[Unknown Enum Value]",
    }
}

/// `operator<<` for `AttestationErrorType`.
pub fn attestation_error_type_to_string(error: AttestationErrorType) -> &'static str {
    match error {
        AttestationErrorType::PermanentError => "[Permanent error]",
        AttestationErrorType::TransientError => "[Transient error]",
    }
}
