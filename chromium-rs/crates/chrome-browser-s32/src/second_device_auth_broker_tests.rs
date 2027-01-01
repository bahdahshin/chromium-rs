// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/oobe_quick_start/second_device_auth_broker_unittest.cc`.
//!
//! The network is a fake loader that answers with the responses that a test
//! adds. Its requests are answered when the test calls `run_pending`, as a
//! `TestURLLoaderFactory` answers in a later task. The attestation flow is a
//! fake that checks the arguments of each call, as the gmock expectations do.
//! Histograms are read from the [`MetricsSink`] of the broker.
//!
//! The C++ checks the durations with `ScopedMockElapsedTimersForTest`. The Rust
//! metrics measure the real time, so the durations are not compared: the tests
//! check only the number of samples.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromeos_ash_s19::quick_start_metrics::{
    AttestationCertificateRequestErrorCode, GaiaAuthenticationResult, MetricsSink,
};
use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile, AttestationStatus, DEVICE_SETUP_KEY,
};
use chromeos_ash_s24::attestation_features::DelayedTasks;
use chromeos_ash_s24::stub_attestation_features::{
    ScopedStubAttestationFeatures, StubAttestationFeatures,
};
use chromeos_ash_s29::attestation_flow::messages::KeyType;
use chromeos_ash_s29::attestation_flow::{
    AttestationFlow, CertProfileSpecificData, CertificateCallback,
};
use chromeos_ash_s32::quick_start_types::{base64_url_encode, Base64UrlString, PemCertChain};
use chromium_base::strings::base64_decode;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, JsonOptions, Value};
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    HeaderList, LoadResult, OutgoingRequest, RequestLoader,
};
use components_user_manager_s1::account_id::empty_account_id;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::State;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

use crate::fido_assertion_info::FidoAssertionInfo;
use crate::second_device_auth_broker::{
    AttestationCertificateOrError, AttestationErrorType,
    AuthCodeAdditionalChallengesOnSourceResponse, AuthCodeAdditionalChallengesOnTargetResponse,
    AuthCodeRejectionResponse, AuthCodeRejectionResponseReason, AuthCodeResponse,
    AuthCodeSuccessResponse, AuthCodeUnknownErrorResponse, BrokerLoader, ChallengeBytesOrError,
    SecondDeviceAuthBroker,
};

const GET_CHALLENGE_DATA_URL: &str = "https://devicesignin-pa.googleapis.com/v1/getchallengedata";
const START_SESSION_URL: &str = "https://devicesignin-pa.googleapis.com/v1/startsession";
const FAKE_CHALLENGE_DATA_RESPONSE: &str = r#"{
      "challengeData": {
        "challenge": "eA=="
      }
    }"#;
const INVALID_BASE64_CHALLENGE_DATA_RESPONSE: &str = r#"{
      "challengeData": {
        "challenge": "Not-a-base64-character)("
      }
    }"#;
const PEM_CERTIFICATE_STRING: &str = r#"{
-----BEGIN CERTIFICATE-----
MIICUTCCAfugAwIBAgIBADANBgkqhkiG9w0BAQQFADBXMQswCQYDVQQGEwJDTjEL
MAkGA1UECBMCUE4xCzAJBgNVBAcTAkNOMQswCQYDVQQKEwJPTjELMAkGA1UECxMC
VU4xFDASBgNVBAMTC0hlcm9uZyBZYW5nMB4XDTA1MDcxNTIxMTk0N1oXDTA1MDgx
NDIxMTk0N1owVzELMAkGA1UEBhMCQ04xCzAJBgNVBAgTAlBOMQswCQYDVQQHEwJD
TjELMAkGA1UEChMCT04xCzAJBgNVBAsTAlVOMRQwEgYDVQQDEwtIZXJvbmcgWWFu
ZzBcMA0GCSqGSIb3DQEBAQUAA0sAMEgCQQCp5hnG7ogBhtlynpOS21cBewKE/B7j
V14qeyslnr26xZUsSVko36ZnhiaO/zbMOoRcKK9vEcgMtcLFuQTWDl3RAgMBAAGj
gbEwga4wHQYDVR0OBBYEFFXI70krXeQDxZgbaCQoR4jUDncEMH8GA1UdIwR4MHaA
FFXI70krXeQDxZgbaCQoR4jUDncEoVukWTBXMQswCQYDVQQGEwJDTjELMAkGA1UE
CBMCUE4xCzAJBgNVBAcTAkNOMQswCQYDVQQKEwJPTjELMAkGA1UECxMCVU4xFDAS
BgNVBAMTC0hlcm9uZyBZYW5nggEAMAwGA1UdEwQFMAMBAf8wDQYJKoZIhvcNAQEE
BQADQQA/ugzBrjjK9jcWnDVfGHlk3icNRq0oV7Ri32z/+HQX67aRfgZu7KWdI+Ju
Wm7DCfrPNGVwFWUQOmsPue9rZBgO
-----END CERTIFICATE-----
    }"#;
const FAKE_EMAIL: &str = "fake-user@example.com";
const FIDO_CREDENTIAL_ID_BYTES: &str = "fake-fido-credential-id";
const FAKE_DEVICE_ID: &str = "fake-device-id";
const FAKE_API_KEY: &str = "fake-api-key";
const FAKE_OAUTH_CLIENT_ID: &str = "fake-oauth-client-id";

const CHALLENGE_BYTES_FETCH_DURATION: &str = "QuickStart.ChallengeBytes.FetchDuration";
const CHALLENGE_BYTES_FAILURE_REASON: &str = "QuickStart.ChallengeBytes.FailureReason";
const CHALLENGE_BYTES_FETCH_RESULT: &str = "QuickStart.ChallengeBytes.FetchResult";
const ATTESTATION_CERTIFICATE_FAILURE_REASON: &str =
    "QuickStart.AttestationCertificate.FailureReason";
const ATTESTATION_CERTIFICATE_FETCH_RESULT: &str = "QuickStart.AttestationCertificate.FetchResult";
const ATTESTATION_CERTIFICATE_FETCH_DURATION: &str =
    "QuickStart.AttestationCertificate.FetchDuration";
const GAIA_AUTHENTICATION_DURATION: &str = "QuickStart.GaiaAuthentication.Duration";
const GAIA_AUTHENTICATION_RESULT: &str = "QuickStart.GaiaAuthentication.Result";

/// The `ChromeOsDeviceInfo` and `TargetDeviceInfo` keys of the start session
/// request.
const TARGET_DEVICE_TYPE: &str = "targetDeviceType";
const TARGET_DEVICE_INFO_KEY: &str = "targetDeviceInfo";
const CHROMEOS_DEVICE_INFO_KEY: &str = "chromeOsDeviceInfo";
const DEVICE_ATTESTATION_CERTIFICATE_KEY: &str = "deviceAttestationCertificate";
const CHROME_OS: &str = "CHROME_OS";

/// `AuthCodeSuccessResponse`-style values for the checks of the tests.
fn success_response(email: &str, auth_code: &str, gaia_id: &str) -> AuthCodeResponse {
    AuthCodeResponse::Success(AuthCodeSuccessResponse {
        email: email.to_string(),
        auth_code: auth_code.to_string(),
        gaia_id: GaiaId::new(gaia_id.to_string()),
    })
}

fn rejection_response(email: &str, reason: AuthCodeRejectionResponseReason) -> AuthCodeResponse {
    AuthCodeResponse::Rejection(AuthCodeRejectionResponse {
        email: email.to_string(),
        reason,
    })
}

/// The deps of the response headers. The tests use only the status line.
struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// One response of the fake network: a status code and a body.
#[derive(Clone)]
struct FakeResponse {
    status: i32,
    body: Vec<u8>,
}

type Interceptor = Rc<dyn Fn(&FakeLoader, &OutgoingRequest)>;

/// A request that is answered by [`FakeLoader::run_pending`].
type PendingRequest = (Box<dyn FnOnce(LoadResult)>, LoadResult);

/// The network of the tests: a `TestURLLoaderFactory`. The requests are
/// answered by [`FakeLoader::run_pending`].
#[derive(Default)]
struct FakeLoader {
    responses: RefCell<HashMap<String, FakeResponse>>,
    interceptor: RefCell<Option<Interceptor>>,
    pending: RefCell<Vec<PendingRequest>>,
}

impl FakeLoader {
    /// `AddResponse`: the latest response of `url` is used.
    fn add_response(&self, url: &str, body: &str, status: i32) {
        self.responses.borrow_mut().insert(
            url.to_string(),
            FakeResponse {
                status,
                body: body.as_bytes().to_vec(),
            },
        );
    }

    /// `SetInterceptor`: it runs before each request is answered.
    fn set_interceptor(&self, interceptor: Interceptor) {
        *self.interceptor.borrow_mut() = Some(interceptor);
    }

    /// Delivers the answers of the requests that are pending, until none are
    /// left. The borrow is released before each callback runs.
    fn run_pending(&self) {
        loop {
            let pending = std::mem::take(&mut *self.pending.borrow_mut());
            if pending.is_empty() {
                break;
            }
            for (callback, result) in pending {
                callback(result);
            }
        }
    }
}

fn spec_of(request: &OutgoingRequest) -> String {
    String::from_utf8_lossy(request.url.spec()).into_owned()
}

impl RequestLoader for FakeLoader {
    fn load(&self, request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>) {
        let interceptor = self.interceptor.borrow().clone();
        if let Some(interceptor) = interceptor {
            interceptor(self, &request);
        }
        let spec = spec_of(&request);
        let response = self.responses.borrow().get(&spec).cloned();
        let Some(response) = response else {
            // No answer: the request stays pending, as in the C++ test factory.
            return;
        };
        let raw_headers = format!("HTTP/1.1 {} Status\0\0", response.status);
        let headers = HttpResponseHeaders::new(&HeaderDeps, raw_headers.as_bytes());
        let result = LoadResult {
            headers: Some(Rc::new(headers)),
            net_error_code: 0,
            body: Some(response.body),
        };
        self.pending.borrow_mut().push((callback, result));
    }

    fn oauth2_chrome_client_id(&self) -> String {
        FAKE_OAUTH_CLIENT_ID.to_string()
    }

    fn add_default_api_key(&self, headers: &mut HeaderList, _channel: Channel) {
        headers.set_header("X-Developer-Key", FAKE_API_KEY);
    }
}

impl BrokerLoader for FakeLoader {
    fn api_key(&self) -> String {
        FAKE_API_KEY.to_string()
    }

    fn oauth2_client_id_main(&self) -> String {
        FAKE_OAUTH_CLIENT_ID.to_string()
    }
}

/// One `EXPECT_CALL` of `GetCertificate`, with the action that it runs.
#[derive(Clone)]
struct CertificateExpectation {
    /// The key type, or `None` for `_`.
    key_type: Option<KeyType>,
    /// The content binding of the profile data, or `None` for `_`.
    content_binding: Option<Vec<u8>>,
    status: AttestationStatus,
    pem_certificate_chain: String,
}

/// The fake attestation flow. Each call must match the expectation that is set
/// for it, and it answers once, as `WillOnce` does.
#[derive(Default)]
struct FakeAttestationFlow {
    expectation: RefCell<Option<CertificateExpectation>>,
}

impl FakeAttestationFlow {
    fn expect(&self, expectation: CertificateExpectation) {
        *self.expectation.borrow_mut() = Some(expectation);
    }
}

impl AttestationFlow for FakeAttestationFlow {
    fn get_certificate(
        &self,
        certificate_profile: AttestationCertificateProfile,
        account_id: &components_user_manager_s1::account_id::AccountId,
        request_origin: &str,
        _force_new_key: bool,
        key_crypto_type: KeyType,
        key_name: &str,
        profile_specific_data: Option<CertProfileSpecificData>,
        callback: CertificateCallback,
    ) {
        let expectation = self
            .expectation
            .borrow_mut()
            .take()
            .expect("GetCertificate was called without an expectation");
        assert_eq!(
            certificate_profile,
            AttestationCertificateProfile::ProfileDeviceSetupCertificate
        );
        assert_eq!(account_id, empty_account_id());
        assert_eq!(request_origin, "");
        assert_eq!(key_name, DEVICE_SETUP_KEY);
        if let Some(key_type) = expectation.key_type {
            assert_eq!(key_crypto_type, key_type);
        }
        if let Some(content_binding) = &expectation.content_binding {
            match profile_specific_data {
                Some(CertProfileSpecificData::DeviceSetup(metadata)) => {
                    assert_eq!(&metadata.content_binding, content_binding);
                }
                None => panic!("the profile specific data is missing"),
            }
        }
        callback(expectation.status, expectation.pem_certificate_chain);
    }
}

/// Gives the test fixture's flow to the broker, without the broker owning it.
struct FlowHandle(Rc<FakeAttestationFlow>);

impl AttestationFlow for FlowHandle {
    fn get_certificate(
        &self,
        certificate_profile: AttestationCertificateProfile,
        account_id: &components_user_manager_s1::account_id::AccountId,
        request_origin: &str,
        force_new_key: bool,
        key_crypto_type: KeyType,
        key_name: &str,
        profile_specific_data: Option<CertProfileSpecificData>,
        callback: CertificateCallback,
    ) {
        self.0.get_certificate(
            certificate_profile,
            account_id,
            request_origin,
            force_new_key,
            key_crypto_type,
            key_name,
            profile_specific_data,
            callback,
        );
    }
}

/// The delayed tasks of the features. The features are ready at once, so no
/// task is posted.
struct FakeTasks;

impl DelayedTasks for FakeTasks {
    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }

    fn post_delayed(&self, _delay: TimeDelta, _task: Box<dyn FnOnce()>) {}
}

/// The fixture: a broker with a fake network, a fake attestation flow and the
/// attestation features of the stub.
struct Fixture {
    tasks: Rc<FakeTasks>,
    _features: Option<ScopedStubAttestationFeatures>,
    available: bool,
    ecc: bool,
    rsa: bool,
    loader: Rc<FakeLoader>,
    flow: Rc<FakeAttestationFlow>,
    broker: SecondDeviceAuthBroker<FakeLoader>,
    certificate: PemCertChain,
}

impl Fixture {
    fn new() -> Self {
        let tasks = Rc::new(FakeTasks);
        let loader = Rc::new(FakeLoader::default());
        let flow = Rc::new(FakeAttestationFlow::default());
        let broker = SecondDeviceAuthBroker::new(
            FAKE_DEVICE_ID,
            loader.clone(),
            Box::new(FlowHandle(flow.clone())),
        );
        let mut fixture = Fixture {
            tasks,
            _features: None,
            available: true,
            ecc: true,
            rsa: false,
            loader,
            flow,
            broker,
            certificate: PemCertChain(PEM_CERTIFICATE_STRING.to_string()),
        };
        fixture.apply_features();
        fixture
    }

    /// Installs the stub features with the current state. The features of a
    /// stub can change only before they are shared, so they are replaced.
    fn apply_features(&mut self) {
        self._features = None;
        let mut stub = StubAttestationFeatures::create_support_all();
        let state = Rc::get_mut(&mut stub).expect("the stub features are not shared yet");
        state.clear();
        state.set_is_available(self.available);
        state.set_is_ecc_supported(self.ecc);
        state.set_is_rsa_supported(self.rsa);
        self._features = Some(ScopedStubAttestationFeatures::with_features(
            stub,
            self.tasks.clone(),
        ));
    }

    fn make_attestation_unavailable(&mut self) {
        self.available = false;
        self.apply_features();
    }

    fn make_ecc_certificate_keys_available(&mut self) {
        self.ecc = true;
        self.apply_features();
    }

    fn make_ecc_certificate_keys_unavailable(&mut self) {
        self.ecc = false;
        self.apply_features();
    }

    fn make_rsa_certificate_keys_available(&mut self) {
        self.rsa = true;
        self.apply_features();
    }

    fn make_rsa_certificate_keys_unavailable(&mut self) {
        self.rsa = false;
        self.apply_features();
    }

    fn fido_credential_id(&self) -> Base64UrlString {
        base64_url_encode(FIDO_CREDENTIAL_ID_BYTES.as_bytes())
    }

    fn metrics(&self) -> MetricsSink {
        self.broker.metrics_sink()
    }

    fn add_fake_response(&self, url: &str, response: &str) {
        self.loader.add_response(url, response, 200);
    }

    fn add_fake_rejection_response(&self, email: Option<&str>, rejection_reason: Option<&str>) {
        let email_part = email
            .map(|email| format!(r#""email": "{email}","#))
            .unwrap_or_default();
        let reason_part = rejection_reason
            .map(|reason| format!(r#""rejectionReason": "{reason}""#))
            .unwrap_or_default();
        let body = format!(
            r#"{{
          "sessionStatus": "REJECTED",
          {email_part}
          {reason_part}
        }}"#
        );
        self.add_fake_response(START_SESSION_URL, &body);
    }

    fn simulate_auth_error(&self, url: &str) {
        self.loader.add_response(url, "", 401);
    }

    fn simulate_http_gateway_timeout(&self, url: &str) {
        self.loader.add_response(url, "", 504);
    }

    /// `SetupChallengeBytesRequestInterceptor`: answers a valid request with
    /// the challenge bytes, and any other with a bad request.
    fn setup_challenge_bytes_request_interceptor(&self) {
        self.loader
            .set_interceptor(Rc::new(|loader: &FakeLoader, request: &OutgoingRequest| {
                if spec_of(request) != GET_CHALLENGE_DATA_URL {
                    return;
                }
                let Some((body, _)) = &request.body else {
                    loader.add_response(GET_CHALLENGE_DATA_URL, "", 400);
                    return;
                };
                let Some(request_body) = read_dict(body) else {
                    loader.add_response(GET_CHALLENGE_DATA_URL, "", 400);
                    return;
                };
                if find_str(&request_body, TARGET_DEVICE_TYPE) != Some(CHROME_OS) {
                    loader.add_response(GET_CHALLENGE_DATA_URL, "", 400);
                    return;
                }
                loader.add_response(GET_CHALLENGE_DATA_URL, FAKE_CHALLENGE_DATA_RESPONSE, 200);
            }));
    }

    /// Expects a remote attestation request that gets a bad request error.
    fn set_bad_attestation_request_expectation(&self) {
        self.flow.expect(CertificateExpectation {
            key_type: None,
            content_binding: None,
            status: AttestationStatus::ServerBadRequestFailure,
            pem_certificate_chain: String::new(),
        });
    }

    /// Expects a remote attestation request that gets an "unknown" error.
    fn set_unknown_attestation_error_expectation(&self) {
        self.flow.expect(CertificateExpectation {
            key_type: None,
            content_binding: None,
            status: AttestationStatus::UnspecifiedFailure,
            pem_certificate_chain: String::new(),
        });
    }

    /// Expects a remote attestation request that succeeds.
    fn set_attestation_success_expectation(&self) {
        self.flow.expect(CertificateExpectation {
            key_type: None,
            content_binding: Some(self.fido_credential_id().0),
            status: AttestationStatus::Success,
            pem_certificate_chain: self.certificate.0.clone(),
        });
    }

    /// Same as above, except that it expects a particular attestation key type.
    fn set_attestation_success_expectation_with_key_type(&self, key_type: KeyType) {
        self.flow.expect(CertificateExpectation {
            key_type: Some(key_type),
            content_binding: Some(self.fido_credential_id().0),
            status: AttestationStatus::Success,
            pem_certificate_chain: self.certificate.0.clone(),
        });
    }

    fn fetch_challenge_bytes(&self) -> ChallengeBytesOrError {
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        self.broker.fetch_challenge_bytes(Box::new(move |value| {
            *sink.borrow_mut() = Some(value);
        }));
        self.loader.run_pending();
        let value = slot.borrow_mut().take();
        value.expect("the challenge bytes callback did not run")
    }

    fn fetch_attestation_certificate(
        &self,
        fido_credential_id: &Base64UrlString,
    ) -> AttestationCertificateOrError {
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        self.broker.fetch_attestation_certificate(
            fido_credential_id,
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        self.loader.run_pending();
        let value = slot.borrow_mut().take();
        value.expect("the attestation certificate callback did not run")
    }

    fn fetch_auth_code(&self, fido_assertion_info: &FidoAssertionInfo) -> AuthCodeResponse {
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        self.broker.fetch_auth_code(
            fido_assertion_info,
            &self.certificate,
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        self.loader.run_pending();
        let value = slot.borrow_mut().take();
        value.expect("the auth code callback did not run")
    }

    /// Fetches the auth code for an empty assertion, and gives the response.
    fn fetch_auth_code_default(&self) -> AuthCodeResponse {
        self.fetch_auth_code(&FidoAssertionInfo::default())
    }
}

/// `ProtoBufContentBindingEq` and the other matchers: the checks of the tests
/// are written inline.
fn read_dict(body: &str) -> Option<Dict> {
    match Value::from_json_with(body, JsonOptions::CHROMIUM_EXTENSIONS)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

fn find_dict<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    match dict.get(key) {
        Some(Value::Dict(inner)) => Some(inner),
        _ => None,
    }
}

/// `HistogramTester::ExpectBucketCount`.
fn expect_bucket_count(sink: &MetricsSink, name: &str, sample: i64, expected: usize) {
    assert_eq!(sink.histograms().count(name, sample), expected, "{name}");
}

/// `HistogramTester::ExpectUniqueTimeSample`, without the value: see the
/// module documentation.
fn expect_unique_time_sample(sink: &MetricsSink, name: &str) {
    assert_eq!(sink.histograms().total(name), 1, "{name}");
}

fn error_state(result: &ChallengeBytesOrError) -> State {
    match result {
        Err(error) => error.state(),
        Ok(_) => panic!("expected an error"),
    }
}

fn is_ok_with_value(result: &ChallengeBytesOrError) -> bool {
    matches!(result, Ok(value) if !value.0.is_empty())
}

/// `SecondDeviceAuthBrokerDeathTest.SecondDeviceAuthBrokerValidatesDeviceId`:
/// the two `CHECK`s on the device id. Both must fail.
#[test]
fn second_device_auth_broker_validates_device_id() {
    let construct = |device_id: String| {
        std::panic::catch_unwind(move || {
            let loader = Rc::new(FakeLoader::default());
            let _ = SecondDeviceAuthBroker::new(
                &device_id,
                loader,
                Box::new(FlowHandle(Rc::new(FakeAttestationFlow::default()))),
            );
        })
        .is_err()
    };
    // "Using an empty device_id should CHECK"
    assert!(construct(String::new()));
    // "Using a device_id of length greater than 64 should CHECK"
    assert!(construct("0".repeat(65)));
}

#[test]
fn fetch_challenge_bytes_returns_an_error_for_auth_errors() {
    let fixture = Fixture::new();
    fixture.simulate_auth_error(GET_CHALLENGE_DATA_URL);
    assert_eq!(
        error_state(&fixture.fetch_challenge_bytes()),
        State::ServiceError
    );
}

#[test]
fn fetch_challenge_bytes_logs_metrics_for_auth_errors() {
    let fixture = Fixture::new();
    fixture.simulate_auth_error(GET_CHALLENGE_DATA_URL);
    let _ = fixture.fetch_challenge_bytes();
    let sink = fixture.metrics();
    expect_bucket_count(&sink, CHALLENGE_BYTES_FETCH_RESULT, 0, 1);
    expect_bucket_count(
        &sink,
        CHALLENGE_BYTES_FAILURE_REASON,
        State::ServiceError as i64,
        1,
    );
    expect_unique_time_sample(&sink, CHALLENGE_BYTES_FETCH_DURATION);
}

#[test]
fn fetch_challenge_bytes_returns_an_error_for_malformed_responses() {
    let fixture = Fixture::new();
    fixture.add_fake_response(GET_CHALLENGE_DATA_URL, "");
    assert_eq!(
        error_state(&fixture.fetch_challenge_bytes()),
        State::UnexpectedServiceResponse
    );

    fixture.add_fake_response(GET_CHALLENGE_DATA_URL, "{}");
    assert_eq!(
        error_state(&fixture.fetch_challenge_bytes()),
        State::UnexpectedServiceResponse
    );

    fixture.add_fake_response(GET_CHALLENGE_DATA_URL, r#"{"challengeData": ""}"#);
    assert_eq!(
        error_state(&fixture.fetch_challenge_bytes()),
        State::UnexpectedServiceResponse
    );
}

#[test]
fn fetch_challenge_bytes_returns_an_error_for_base64_parsing_error() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        GET_CHALLENGE_DATA_URL,
        INVALID_BASE64_CHALLENGE_DATA_RESPONSE,
    );
    assert_eq!(
        error_state(&fixture.fetch_challenge_bytes()),
        State::UnexpectedServiceResponse
    );
}

#[test]
fn fetch_challenge_bytes_logs_metrics_for_malformed_responses() {
    let malformed_responses = [
        "",
        "{}",
        r#"{"challengeData": ""}"#,
        INVALID_BASE64_CHALLENGE_DATA_RESPONSE,
    ];
    for response in malformed_responses {
        let fixture = Fixture::new();
        fixture.add_fake_response(GET_CHALLENGE_DATA_URL, response);
        let _ = fixture.fetch_challenge_bytes();
        let sink = fixture.metrics();
        expect_bucket_count(&sink, CHALLENGE_BYTES_FETCH_RESULT, 0, 1);
        expect_bucket_count(
            &sink,
            CHALLENGE_BYTES_FAILURE_REASON,
            State::UnexpectedServiceResponse as i64,
            1,
        );
        expect_unique_time_sample(&sink, CHALLENGE_BYTES_FETCH_DURATION);
    }
}

#[test]
fn fetch_challenge_bytes_returns_challenge_bytes() {
    let fixture = Fixture::new();
    fixture.setup_challenge_bytes_request_interceptor();
    let result = fixture.fetch_challenge_bytes();
    assert!(is_ok_with_value(&result));
    let value = result.expect("challenge bytes");
    assert!(!value.0.is_empty());
}

#[test]
fn fetch_challenge_bytes_logs_metrics_for_success() {
    let fixture = Fixture::new();
    fixture.setup_challenge_bytes_request_interceptor();
    let _ = fixture.fetch_challenge_bytes();
    let sink = fixture.metrics();
    expect_bucket_count(&sink, CHALLENGE_BYTES_FETCH_RESULT, 1, 1);
    expect_bucket_count(&sink, CHALLENGE_BYTES_FAILURE_REASON, State::None as i64, 1);
    expect_unique_time_sample(&sink, CHALLENGE_BYTES_FETCH_DURATION);
}

#[test]
fn fetch_attestation_certificate_returns_a_transient_error_for_unspecified_failures() {
    let fixture = Fixture::new();
    fixture.set_unknown_attestation_error_expectation();
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Err(AttestationErrorType::TransientError)
    );
}

#[test]
fn fetch_attestation_certificate_returns_a_permanent_error_for_bad_requests() {
    let fixture = Fixture::new();
    fixture.set_bad_attestation_request_expectation();
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Err(AttestationErrorType::PermanentError)
    );
}

#[test]
fn fetch_attestation_certificate_returns_an_error_if_attestation_is_unavailable() {
    let mut fixture = Fixture::new();
    fixture.make_attestation_unavailable();
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Err(AttestationErrorType::PermanentError)
    );
}

#[test]
fn fetch_attestation_certificate_returns_a_certificate() {
    let fixture = Fixture::new();
    fixture.set_attestation_success_expectation();
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Ok(fixture.certificate.clone())
    );
}

#[test]
fn fetch_attestation_certificate_returns_an_ecc_certificate_if_available() {
    // Both ECC and RSA certificate keys are available, but ECC will be preferred.
    let mut fixture = Fixture::new();
    fixture.make_ecc_certificate_keys_available();
    fixture.make_rsa_certificate_keys_available();
    fixture.set_attestation_success_expectation_with_key_type(KeyType::Ecc);
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Ok(fixture.certificate.clone())
    );
}

#[test]
fn fetch_attestation_certificate_returns_an_rsa_certificate_if_ecc_keys_are_unavailable() {
    let mut fixture = Fixture::new();
    fixture.make_rsa_certificate_keys_available();
    fixture.make_ecc_certificate_keys_unavailable();
    fixture.set_attestation_success_expectation_with_key_type(KeyType::Rsa);
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Ok(fixture.certificate.clone())
    );
}

#[test]
fn fetch_attestation_certificate_returns_an_error_if_no_suitable_key_types_are_available() {
    let mut fixture = Fixture::new();
    fixture.make_rsa_certificate_keys_unavailable();
    fixture.make_ecc_certificate_keys_unavailable();
    assert_eq!(
        fixture.fetch_attestation_certificate(&fixture.fido_credential_id()),
        Err(AttestationErrorType::PermanentError)
    );
}

#[test]
fn fetch_attestation_certificate_logs_metrics_if_attestation_is_unavailable() {
    let mut fixture = Fixture::new();
    fixture.make_attestation_unavailable();
    let _ = fixture.fetch_attestation_certificate(&fixture.fido_credential_id());
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        ATTESTATION_CERTIFICATE_FAILURE_REASON,
        AttestationCertificateRequestErrorCode::AttestationNotSupportedOnDevice as i64,
        1,
    );
    expect_bucket_count(&sink, ATTESTATION_CERTIFICATE_FETCH_RESULT, 0, 1);
    expect_unique_time_sample(&sink, ATTESTATION_CERTIFICATE_FETCH_DURATION);
}

#[test]
fn fetch_attestation_certificate_logs_metrics_for_bad_requests() {
    let fixture = Fixture::new();
    fixture.set_bad_attestation_request_expectation();
    let _ = fixture.fetch_attestation_certificate(&fixture.fido_credential_id());
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        ATTESTATION_CERTIFICATE_FAILURE_REASON,
        AttestationCertificateRequestErrorCode::BadRequest as i64,
        1,
    );
    expect_bucket_count(&sink, ATTESTATION_CERTIFICATE_FETCH_RESULT, 0, 1);
    expect_unique_time_sample(&sink, ATTESTATION_CERTIFICATE_FETCH_DURATION);
}

#[test]
fn fetch_attestation_certificate_logs_metrics_for_unknown_errors() {
    let fixture = Fixture::new();
    fixture.set_unknown_attestation_error_expectation();
    let _ = fixture.fetch_attestation_certificate(&fixture.fido_credential_id());
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        ATTESTATION_CERTIFICATE_FAILURE_REASON,
        AttestationCertificateRequestErrorCode::UnknownError as i64,
        1,
    );
    expect_bucket_count(&sink, ATTESTATION_CERTIFICATE_FETCH_RESULT, 0, 1);
    expect_unique_time_sample(&sink, ATTESTATION_CERTIFICATE_FETCH_DURATION);
}

#[test]
fn fetch_attestation_certificate_logs_metrics_for_success() {
    let fixture = Fixture::new();
    fixture.set_attestation_success_expectation();
    let _ = fixture.fetch_attestation_certificate(&fixture.fido_credential_id());
    let sink = fixture.metrics();
    expect_bucket_count(&sink, ATTESTATION_CERTIFICATE_FETCH_RESULT, 1, 1);
    expect_unique_time_sample(&sink, ATTESTATION_CERTIFICATE_FETCH_DURATION);
}

#[test]
fn fetch_auth_code_returns_unknown_error_response_for_unknown_errors() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "UNKNOWN_SESSION_STATUS"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        AuthCodeResponse::UnknownError(AuthCodeUnknownErrorResponse)
    );
}

#[test]
fn fetch_auth_code_returns_rejection_response_for_request_rejections_by_server() {
    let fixture = Fixture::new();
    fixture.simulate_auth_error(START_SESSION_URL);
    assert!(matches!(
        fixture.fetch_auth_code_default(),
        AuthCodeResponse::Rejection(_)
    ));
}

/// If Gaia doesn't fully trust the Chromebook's Remote Attestation certificate,
/// they will consider it to be a "less_secure_device" and reject the request.
#[test]
fn fetch_auth_code_returns_rejection_response_for_less_secure_devices() {
    let fixture = Fixture::new();
    fixture.add_fake_rejection_response(Some(FAKE_EMAIL), Some("LESS_SECURE_DEVICE"));
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response(
            FAKE_EMAIL,
            AuthCodeRejectionResponseReason::LessSecureDevice
        )
    );
}

#[test]
fn fetch_auth_code_returns_rejection_response_for_federated_enterprise_accounts() {
    let fixture = Fixture::new();
    fixture.add_fake_rejection_response(
        Some(FAKE_EMAIL),
        Some("ACCOUNT_NOT_SUPPORTED_FEDERATED_DASHER"),
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response(
            FAKE_EMAIL,
            AuthCodeRejectionResponseReason::FederatedEnterpriseAccountNotSupported
        )
    );
}

/// A Unicorn account was used for QuickStart when QuickStart is disallowed for
/// the account.
#[test]
fn fetch_auth_code_returns_rejection_response_for_disabled_unicorn_accounts() {
    let fixture = Fixture::new();
    fixture.add_fake_rejection_response(Some(FAKE_EMAIL), Some("ACCOUNT_NOT_SUPPORTED_KID"));
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response(
            FAKE_EMAIL,
            AuthCodeRejectionResponseReason::UnicornAccountNotEnabled
        )
    );
}

#[test]
fn fetch_auth_code_returns_rejection_response_for_account_lookup_errors() {
    let fixture = Fixture::new();
    fixture.add_fake_rejection_response(Some(FAKE_EMAIL), Some("ACCOUNT_LOOKUP_ACCOUNT_NOT_FOUND"));
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response(FAKE_EMAIL, AuthCodeRejectionResponseReason::AccountNotFound)
    );

    fixture.add_fake_rejection_response(Some(FAKE_EMAIL), Some("ACCOUNT_LOOKUP_CAPTCHA_REQUIRED"));
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response(FAKE_EMAIL, AuthCodeRejectionResponseReason::CaptchaRequired)
    );
}

#[test]
fn fetch_auth_code_returns_rejection_response_with_unknown_reason_for_missing_rejection_reason() {
    // Do not provide a "rejectionReason".
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "REJECTED"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response("", AuthCodeRejectionResponseReason::UnknownReason)
    );
}

#[test]
fn fetch_auth_code_returns_rejection_response_with_unknown_reason_for_malformed_rejection_reason() {
    let fixture = Fixture::new();
    fixture.add_fake_rejection_response(None, Some("Malformed rejection reason"));
    assert_eq!(
        fixture.fetch_auth_code_default(),
        rejection_response("", AuthCodeRejectionResponseReason::UnknownReason)
    );
}

#[test]
fn fetch_auth_code_returns_additional_challenges_on_source_response_for_source_challenges() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "PENDING",
        "targetSessionIdentifier": "fake-target-session",
        "sourceDeviceFallbackUrl": "https://example.com",
        "email": "fake-user@example.com"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        AuthCodeResponse::AdditionalChallengesOnSource(
            AuthCodeAdditionalChallengesOnSourceResponse {
                email: "fake-user@example.com".to_string(),
                fallback_url: "https://example.com".to_string(),
                target_session_identifier: "fake-target-session".to_string(),
            }
        )
    );
}

#[test]
fn fetch_auth_code_returns_additional_challenges_on_target_response_for_target_challenges() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "CONTINUE_ON_TARGET",
        "targetFallbackUrl": "https://example.com",
        "email": "fake-user@example.com"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        AuthCodeResponse::AdditionalChallengesOnTarget(
            AuthCodeAdditionalChallengesOnTargetResponse {
                email: "fake-user@example.com".to_string(),
                fallback_url: "https://example.com".to_string(),
            }
        )
    );
}

/// `FetchAuthCode()` should return a success response even if the server does
/// not return a Gaia id.
#[test]
fn fetch_auth_code_returns_an_auth_code_even_when_gaia_id_is_not_returned() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "AUTHENTICATED",
        "credentialData": {
            "oauthToken": "fake-auth-code"
        },
        "email": "fake-user@example.com"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        success_response("fake-user@example.com", "fake-auth-code", "")
    );
}

#[test]
fn fetch_auth_code_returns_an_auth_code() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "AUTHENTICATED",
        "credentialData": {
            "oauthToken": "fake-auth-code"
        },
        "email": "fake-user@example.com",
        "obfuscatedGaiaId": "fake-gaia-id"
      }"#,
    );
    assert_eq!(
        fixture.fetch_auth_code_default(),
        success_response("fake-user@example.com", "fake-auth-code", "fake-gaia-id")
    );
}

#[test]
fn fetch_auth_code_sends_a_base64_encoded_cert_chain_to_gaia() {
    let fixture = Fixture::new();
    // Checks the validity of the incoming request for the auth code.
    fixture
        .loader
        .set_interceptor(Rc::new(|loader: &FakeLoader, request: &OutgoingRequest| {
            if spec_of(request) != START_SESSION_URL {
                return;
            }
            let bad_request = || loader.add_response(START_SESSION_URL, "", 400);
            let Some((body, _)) = &request.body else {
                return bad_request();
            };
            let Some(request_body) = read_dict(body) else {
                return bad_request();
            };
            let Some(target_device_info) = find_dict(&request_body, TARGET_DEVICE_INFO_KEY) else {
                return bad_request();
            };
            let Some(chromeos_device_info) =
                find_dict(target_device_info, CHROMEOS_DEVICE_INFO_KEY)
            else {
                return bad_request();
            };
            let Some(device_attestation_certificate) =
                find_str(chromeos_device_info, DEVICE_ATTESTATION_CERTIFICATE_KEY)
            else {
                return bad_request();
            };
            // The certificate must be Base64 encoded. If not, it is a bad request.
            if base64_decode(device_attestation_certificate).is_none() {
                return bad_request();
            }
            loader.add_response(
                START_SESSION_URL,
                r#"{
            "sessionStatus": "AUTHENTICATED",
            "credentialData": {
                "oauthToken": "fake-auth-code"
            },
            "email": "fake-user@example.com"
          }"#,
                200,
            );
        }));
    assert!(matches!(
        fixture.fetch_auth_code_default(),
        AuthCodeResponse::Success(_)
    ));
}

#[test]
fn fetch_auth_code_logs_metrics_for_unknown_errors() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "UNKNOWN_SESSION_STATUS"
      }"#,
    );
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(response, AuthCodeResponse::UnknownError(_)));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::UnknownError as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_success() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "AUTHENTICATED",
        "credentialData": {
            "oauthToken": "fake-auth-code"
        },
        "email": "fake-user@example.com"
      }"#,
    );
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(response, AuthCodeResponse::Success(_)));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::Success as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_parsing_errors() {
    let fixture = Fixture::new();
    // Add an invalid response.
    fixture.add_fake_response(START_SESSION_URL, "");
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(response, AuthCodeResponse::ParsingError(_)));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::ResponseParsingError as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_rejection_errors() {
    let fixture = Fixture::new();
    fixture.simulate_auth_error(START_SESSION_URL);
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(response, AuthCodeResponse::Rejection(_)));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::Rejection as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_additional_challenges_on_source_response() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "PENDING",
        "targetSessionIdentifier": "fake-target-session",
        "sourceDeviceFallbackUrl": "https://example.com",
        "email": "fake-user@example.com"
      }"#,
    );
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(
        response,
        AuthCodeResponse::AdditionalChallengesOnSource(_)
    ));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::AdditionalChallengesOnSource as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_additional_challenges_on_target_response() {
    let fixture = Fixture::new();
    fixture.add_fake_response(
        START_SESSION_URL,
        r#"{
        "sessionStatus": "CONTINUE_ON_TARGET",
        "targetFallbackUrl": "https://example.com",
        "email": "fake-user@example.com"
      }"#,
    );
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(
        response,
        AuthCodeResponse::AdditionalChallengesOnTarget(_)
    ));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::AdditionalChallengesOnTarget as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}

#[test]
fn fetch_auth_code_logs_metrics_for_network_timeouts() {
    let fixture = Fixture::new();
    fixture.simulate_http_gateway_timeout(START_SESSION_URL);
    let response = fixture.fetch_auth_code_default();
    assert!(matches!(response, AuthCodeResponse::ParsingError(_)));
    let sink = fixture.metrics();
    expect_bucket_count(
        &sink,
        GAIA_AUTHENTICATION_RESULT,
        GaiaAuthenticationResult::ResponseParsingError as i64,
        1,
    );
    expect_unique_time_sample(&sink, GAIA_AUTHENTICATION_DURATION);
}
