// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_request.cc`.
//!
//! The network request is taken as the trait [`LookupSingleLeakTransport`],
//! which sends the request and calls back with the response. The traffic
//! annotation of the C++ request is not ported: it is metadata for the network
//! stack and does not change the request.

use chromium_base::metrics::Histograms;
use chromium_proto::components::password_manager::core::browser::leak_detection::leak_detection_api::{
    LookupSingleLeakRequest, LookupSingleLeakRequest_ClientUseCase, LookupSingleLeakResponse,
};
use chromium_proto::wire::Message;
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::LeakDetectionError;
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;
use components_password_manager_s3::encryption_utils::USERNAME_HASH_PREFIX_LENGTH;
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    LeakDetectionRequestInterface, LookupSingleLeakCallback,
};
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;
use components_password_manager_s9::leak_detection_request_utils::LookupSingleLeakPayload;

/// `LeakDetectionRequest::LeakLookupResponseResult`. The values are recorded
/// in histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeakLookupResponseResult {
    Success = 0,
    FetchError = 1,
    ParseError = 2,
}

/// `LeakLookupResponseResult::kMaxValue`.
pub const LEAK_LOOKUP_RESPONSE_RESULT_MAX_VALUE: LeakLookupResponseResult =
    LeakLookupResponseResult::ParseError;

/// `LeakDetectionRequest::kLookupSingleLeakEndpoint`.
pub const LOOKUP_SINGLE_LEAK_ENDPOINT: &str =
    "https://passwordsleakcheck-pa.googleapis.com/v1/leaks:lookupSingle";

/// `LeakDetectionRequest::kRequestCriticalityHeader`. 174067345 is the
/// extension tag number of `frameworks.client.data.QosExtension`.
pub const REQUEST_CRITICALITY_HEADER: &str = "x-goog-ext-174067345-bin";

/// `LeakDetectionRequest::kRequestCriticalityCritical`: the base64 encoding of
/// `request_qos { criticality: CRITICAL }`.
pub const REQUEST_CRITICALITY_CRITICAL: &str = "CgIIAg==";

/// `LeakDetectionRequest::kRequestCriticalitySheddablePlus`: the base64
/// encoding of `request_qos { criticality: SHEDDABLE_PLUS }`.
pub const REQUEST_CRITICALITY_SHEDDABLE_PLUS: &str = "CgIIAQ==";

const AUTH_HEADER_API_KEY: &str = "x-goog-api-key";
const AUTH_HEADER_BEARER: &str = "Bearer ";
const AUTHORIZATION_HEADER: &str = "Authorization";
const POST_METHOD: &str = "POST";
const PROTOBUF_CONTENT_TYPE: &str = "application/x-protobuf";
const HTTP_TOO_MANY_REQUESTS: i32 = 429;

/// The HTTP request that the transport sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupSingleLeakHttpRequest {
    /// The URL, `kLookupSingleLeakEndpoint`.
    pub url: &'static str,
    /// The HTTP method, always POST.
    pub method: &'static str,
    /// The request headers, in the order they are set.
    pub headers: Vec<(String, String)>,
    /// The body: the serialized `LookupSingleLeakRequest`.
    pub body: Vec<u8>,
    /// The content type of the body.
    pub content_type: &'static str,
    /// `net::LOAD_DISABLE_CACHE` is set.
    pub disable_cache: bool,
    /// `network::mojom::CredentialsMode::kOmit`.
    pub omit_credentials: bool,
}

impl LookupSingleLeakHttpRequest {
    /// The value of the header `name`, if it is set.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// What the transport got back for one request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookupSingleLeakDownloadResult {
    /// The body of the response, `None` when the download failed.
    pub body: Option<Vec<u8>>,
    /// `ResponseInfo()->headers->response_code()`. `None` when there is no
    /// response info or no headers.
    pub response_code: Option<i32>,
    /// `NetError()`, the error of the network stack. It is not used by the
    /// logic, only by the debug log of the C++.
    pub net_error: i32,
}

/// Sends a request and calls back with the result, like
/// `SimpleURLLoader::DownloadToString` on a `network::mojom::URLLoaderFactory`.
pub trait LookupSingleLeakTransport {
    /// `network::mojom::URLLoaderFactory`. It is only passed on, so the type is
    /// chosen by the implementation.
    type UrlLoaderFactory: ?Sized;

    fn download_to_string(
        &mut self,
        url_loader_factory: &Self::UrlLoaderFactory,
        request: LookupSingleLeakHttpRequest,
        on_complete: Box<dyn FnOnce(LookupSingleLeakDownloadResult)>,
    );
}

/// `password_manager::LeakDetectionRequest`.
pub struct LeakDetectionRequest<T> {
    transport: T,
    histograms: Histograms,
}

impl<T> LeakDetectionRequest<T> {
    /// `LeakDetectionRequest::LeakDetectionRequest()`, with the transport that
    /// sends the requests and the histograms that the results are recorded in.
    pub fn new(transport: T, histograms: Histograms) -> Self {
        Self {
            transport,
            histograms,
        }
    }
}

/// `RecordLookupResponseResult`.
fn record_lookup_response_result(histograms: &Histograms, result: LeakLookupResponseResult) {
    histograms.record(
        "PasswordManager.LeakDetection.LookupSingleLeakResponseResult",
        result as i64,
    );
}

/// `InitiatorToClientUseCase`.
fn initiator_to_client_use_case(
    initiator: LeakDetectionInitiator,
) -> LookupSingleLeakRequest_ClientUseCase {
    match initiator {
        LeakDetectionInitiator::SignInCheck => LookupSingleLeakRequest_ClientUseCase::CHROME_SIGN_IN_CHECK,
        LeakDetectionInitiator::BulkSyncedPasswordsCheck => {
            LookupSingleLeakRequest_ClientUseCase::CHROME_BULK_SYNCED_PASSWORDS_CHECK
        }
        LeakDetectionInitiator::EditCheck => LookupSingleLeakRequest_ClientUseCase::CHROME_EDIT_CHECK,
        LeakDetectionInitiator::IGABulkSyncedPasswordsCheck => {
            LookupSingleLeakRequest_ClientUseCase::IGA_BULK_SYNCED_PASSWORDS_CHECK
        }
        LeakDetectionInitiator::ClientUseCaseUnspecified => {
            LookupSingleLeakRequest_ClientUseCase::CLIENT_USE_CASE_UNSPECIFIED
        }
        LeakDetectionInitiator::DesktopProactivePasswordCheckup => {
            LookupSingleLeakRequest_ClientUseCase::CHROME_DESKTOP_SIGNED_IN_ON_DEVICE_PROACTIVE_PASSWORD_CHECKUP
        }
        LeakDetectionInitiator::IosProactivePasswordCheckup => {
            LookupSingleLeakRequest_ClientUseCase::CHROME_IOS_SIGNED_IN_ON_DEVICE_PROACTIVE_PASSWORD_CHECKUP
        }
        LeakDetectionInitiator::IOSWebViewSignInCheck => {
            LookupSingleLeakRequest_ClientUseCase::IOS_WEB_VIEW_SIGN_IN_CHECK
        }
    }
}

/// `InitiatorToRequestCriticality`.
fn initiator_to_request_criticality(initiator: LeakDetectionInitiator) -> &'static str {
    match initiator {
        LeakDetectionInitiator::SignInCheck
        | LeakDetectionInitiator::BulkSyncedPasswordsCheck
        | LeakDetectionInitiator::EditCheck
        | LeakDetectionInitiator::IGABulkSyncedPasswordsCheck
        | LeakDetectionInitiator::ClientUseCaseUnspecified
        | LeakDetectionInitiator::IOSWebViewSignInCheck => REQUEST_CRITICALITY_CRITICAL,
        LeakDetectionInitiator::DesktopProactivePasswordCheckup
        | LeakDetectionInitiator::IosProactivePasswordCheckup => REQUEST_CRITICALITY_SHEDDABLE_PLUS,
    }
}

/// `MakeLookupSingleLeakRequest`.
fn make_lookup_single_leak_request(payload: LookupSingleLeakPayload) -> LookupSingleLeakRequest {
    LookupSingleLeakRequest {
        client_use_case: initiator_to_client_use_case(payload.initiator),
        username_hash_prefix: payload.username_hash_prefix,
        username_hash_prefix_length: USERNAME_HASH_PREFIX_LENGTH as u32,
        encrypted_lookup_hash: payload.encrypted_payload,
        ..Default::default()
    }
}

/// `LeakDetectionRequest::OnLookupSingleLeakResponse`.
fn on_lookup_single_leak_response(
    histograms: &Histograms,
    result: LookupSingleLeakDownloadResult,
    callback: LookupSingleLeakCallback,
) {
    let Some(body) = result.body else {
        record_lookup_response_result(histograms, LeakLookupResponseResult::FetchError);
        // Without response info or headers, the response code is -1 and the
        // error is a network error.
        let response_code = result.response_code.unwrap_or(-1);
        let error = match result.response_code {
            None => LeakDetectionError::NetworkError,
            Some(HTTP_TOO_MANY_REQUESTS) => LeakDetectionError::QuotaLimit,
            Some(_) => LeakDetectionError::InvalidServerResponse,
        };
        histograms.record(
            "PasswordManager.LeakDetection.HttpResponseCode",
            i64::from(response_code),
        );
        callback(None, Some(error));
        return;
    };

    histograms.record(
        "PasswordManager.LeakDetection.SingleLeakResponseSize",
        body.len() as i64,
    );

    let Ok(leak_response) = LookupSingleLeakResponse::decode(&body) else {
        record_lookup_response_result(histograms, LeakLookupResponseResult::ParseError);
        callback(None, Some(LeakDetectionError::InvalidServerResponse));
        return;
    };

    record_lookup_response_result(histograms, LeakLookupResponseResult::Success);
    let single_lookup_response = SingleLookupResponse {
        encrypted_leak_match_prefixes: leak_response.encrypted_leak_match_prefix,
        reencrypted_lookup_hash: leak_response.reencrypted_lookup_hash,
    };
    histograms.record(
        "PasswordManager.LeakDetection.SingleLeakResponsePrefixes",
        single_lookup_response.encrypted_leak_match_prefixes.len() as i64,
    );
    callback(Some(Box::new(single_lookup_response)), None);
}

impl<T: LookupSingleLeakTransport> LeakDetectionRequestInterface for LeakDetectionRequest<T> {
    type UrlLoaderFactory = T::UrlLoaderFactory;
    type Payload = LookupSingleLeakPayload;

    /// `LeakDetectionRequest::LookupSingleLeak`. `access_token` authenticates
    /// signed-in users and `api_key` signed-out users.
    fn lookup_single_leak(
        &mut self,
        url_loader_factory: &T::UrlLoaderFactory,
        access_token: Option<&str>,
        api_key: Option<&str>,
        payload: LookupSingleLeakPayload,
        callback: LookupSingleLeakCallback,
    ) {
        let mut headers = Vec::new();
        if let Some(access_token) = access_token {
            headers.push((
                AUTHORIZATION_HEADER.to_string(),
                format!("{AUTH_HEADER_BEARER}{access_token}"),
            ));
        }
        if let Some(api_key) = api_key {
            headers.push((AUTH_HEADER_API_KEY.to_string(), api_key.to_string()));
        }
        headers.push((
            REQUEST_CRITICALITY_HEADER.to_string(),
            initiator_to_request_criticality(payload.initiator).to_string(),
        ));

        let body = Message::encode(&make_lookup_single_leak_request(payload));
        let request = LookupSingleLeakHttpRequest {
            url: LOOKUP_SINGLE_LEAK_ENDPOINT,
            method: POST_METHOD,
            headers,
            body,
            content_type: PROTOBUF_CONTENT_TYPE,
            disable_cache: true,
            omit_credentials: true,
        };

        let histograms = self.histograms.clone();
        self.transport.download_to_string(
            url_loader_factory,
            request,
            Box::new(move |result| on_lookup_single_leak_response(&histograms, result, callback)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const ACCESS_TOKEN: &str = "access_token";
    const API_KEY: &str = "api_key";
    const USERNAME_HASH: &[u8] = b"ABC";
    const ENCRYPTED_PAYLOAD: &[u8] = b"dfughidsgfr56";

    /// The completion of one request, as the transport holds it until the test
    /// lets it finish.
    type PendingDownload = (
        LookupSingleLeakHttpRequest,
        Box<dyn FnOnce(LookupSingleLeakDownloadResult)>,
    );

    /// Stands in for `network::TestURLLoaderFactory`: requests wait in a queue
    /// until the test completes them.
    #[derive(Clone, Default)]
    struct FakeTransport {
        pending: Rc<RefCell<Vec<PendingDownload>>>,
    }

    impl LookupSingleLeakTransport for FakeTransport {
        type UrlLoaderFactory = ();

        fn download_to_string(
            &mut self,
            _url_loader_factory: &(),
            request: LookupSingleLeakHttpRequest,
            on_complete: Box<dyn FnOnce(LookupSingleLeakDownloadResult)>,
        ) {
            self.pending.borrow_mut().push((request, on_complete));
        }
    }

    impl FakeTransport {
        /// Completes the oldest request with `result`. Returns its HTTP request.
        fn complete(&self, result: LookupSingleLeakDownloadResult) -> LookupSingleLeakHttpRequest {
            let (request, on_complete) = self.pending.borrow_mut().remove(0);
            on_complete(result);
            request
        }
    }

    /// The result of a callback: the response and the error.
    type Outcome = Rc<RefCell<Option<(Option<SingleLookupResponse>, Option<LeakDetectionError>)>>>;

    fn callback_recording(outcome: &Outcome) -> LookupSingleLeakCallback {
        let outcome = Rc::clone(outcome);
        Box::new(move |response, error| {
            *outcome.borrow_mut() = Some((response.map(|r| *r), error));
        })
    }

    fn payload(initiator: LeakDetectionInitiator) -> LookupSingleLeakPayload {
        LookupSingleLeakPayload {
            initiator,
            username_hash_prefix: USERNAME_HASH.to_vec(),
            encrypted_payload: ENCRYPTED_PAYLOAD.to_vec(),
        }
    }

    fn new_request() -> (
        LeakDetectionRequest<FakeTransport>,
        FakeTransport,
        Histograms,
    ) {
        let transport = FakeTransport::default();
        let histograms = Histograms::default();
        let request = LeakDetectionRequest::new(transport.clone(), histograms.clone());
        (request, transport, histograms)
    }

    fn lookup(
        request: &mut LeakDetectionRequest<FakeTransport>,
        access_token: Option<&str>,
        api_key: Option<&str>,
        initiator: LeakDetectionInitiator,
        outcome: &Outcome,
    ) {
        request.lookup_single_leak(
            &(),
            access_token,
            api_key,
            payload(initiator),
            callback_recording(outcome),
        );
    }

    fn new_outcome() -> Outcome {
        Rc::new(RefCell::new(None))
    }

    fn body_result(body: &[u8]) -> LookupSingleLeakDownloadResult {
        LookupSingleLeakDownloadResult {
            body: Some(body.to_vec()),
            response_code: Some(200),
            net_error: 0,
        }
    }

    const ALL_INITIATORS: [LeakDetectionInitiator; 8] = [
        LeakDetectionInitiator::SignInCheck,
        LeakDetectionInitiator::BulkSyncedPasswordsCheck,
        LeakDetectionInitiator::EditCheck,
        LeakDetectionInitiator::IGABulkSyncedPasswordsCheck,
        LeakDetectionInitiator::ClientUseCaseUnspecified,
        LeakDetectionInitiator::IOSWebViewSignInCheck,
        LeakDetectionInitiator::DesktopProactivePasswordCheckup,
        LeakDetectionInitiator::IosProactivePasswordCheckup,
    ];

    #[test]
    fn server_error() {
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(LookupSingleLeakDownloadResult {
            body: None,
            response_code: Some(500),
            net_error: 0,
        });

        assert_eq!(
            *outcome.borrow(),
            Some((None, Some(LeakDetectionError::InvalidServerResponse)))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.LookupSingleLeakResponseResult"),
            vec![LeakLookupResponseResult::FetchError as i64]
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.HttpResponseCode"),
            vec![500]
        );
    }

    #[test]
    fn quota_limit() {
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(LookupSingleLeakDownloadResult {
            body: None,
            response_code: Some(HTTP_TOO_MANY_REQUESTS),
            net_error: 0,
        });

        assert_eq!(
            *outcome.borrow(),
            Some((None, Some(LeakDetectionError::QuotaLimit)))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.LookupSingleLeakResponseResult"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.HttpResponseCode"),
            vec![429]
        );
    }

    #[test]
    fn download_without_response_info_is_network_error() {
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(LookupSingleLeakDownloadResult {
            body: None,
            response_code: None,
            net_error: -7,
        });

        assert_eq!(
            *outcome.borrow(),
            Some((None, Some(LeakDetectionError::NetworkError)))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.HttpResponseCode"),
            vec![-1]
        );
    }

    #[test]
    fn malformed_server_response() {
        let malformed: &[u8] = b"\x01\x02\x03";
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(body_result(malformed));

        assert_eq!(
            *outcome.borrow(),
            Some((None, Some(LeakDetectionError::InvalidServerResponse)))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.LookupSingleLeakResponseResult"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.SingleLeakResponseSize"),
            vec![malformed.len() as i64]
        );
    }

    #[test]
    fn wellformed_server_response() {
        let response_bytes = LookupSingleLeakResponse::default().encode();
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(body_result(&response_bytes));

        assert_eq!(
            *outcome.borrow(),
            Some((Some(SingleLookupResponse::default()), None))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.LookupSingleLeakResponseResult"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.SingleLeakResponseSize"),
            vec![response_bytes.len() as i64]
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.SingleLeakResponsePrefixes"),
            vec![0]
        );
    }

    #[test]
    fn response_with_prefixes_and_hash() {
        let response = LookupSingleLeakResponse {
            encrypted_leak_match_prefix: vec![vec![1, 2], vec![3]],
            reencrypted_lookup_hash: vec![9, 8, 7],
            ..Default::default()
        };
        let response_bytes = response.encode();
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        transport.complete(body_result(&response_bytes));

        assert_eq!(
            *outcome.borrow(),
            Some((
                Some(SingleLookupResponse {
                    encrypted_leak_match_prefixes: vec![vec![1, 2], vec![3]],
                    reencrypted_lookup_hash: vec![9, 8, 7],
                }),
                None
            ))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.SingleLeakResponsePrefixes"),
            vec![2]
        );
    }

    #[test]
    fn returns_successful_response_for_unauthenticated_request() {
        let response_bytes = LookupSingleLeakResponse::default().encode();
        let (mut request, transport, histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            None,
            Some(API_KEY),
            LeakDetectionInitiator::SignInCheck,
            &outcome,
        );

        let sent = transport.complete(body_result(&response_bytes));

        assert_eq!(sent.header("Authorization"), None);
        assert_eq!(sent.header(AUTH_HEADER_API_KEY), Some(API_KEY));
        assert_eq!(
            *outcome.borrow(),
            Some((Some(SingleLookupResponse::default()), None))
        );
        assert_eq!(
            histograms.samples("PasswordManager.LeakDetection.LookupSingleLeakResponseResult"),
            vec![0]
        );
    }

    #[test]
    fn request_has_bearer_token_and_protobuf_body() {
        let response_bytes = LookupSingleLeakResponse::default().encode();
        let (mut request, transport, _histograms) = new_request();
        let outcome = new_outcome();
        lookup(
            &mut request,
            Some(ACCESS_TOKEN),
            None,
            LeakDetectionInitiator::EditCheck,
            &outcome,
        );

        let sent = transport.complete(body_result(&response_bytes));

        assert_eq!(sent.url, LOOKUP_SINGLE_LEAK_ENDPOINT);
        assert_eq!(sent.method, "POST");
        assert_eq!(sent.content_type, "application/x-protobuf");
        assert!(sent.disable_cache);
        assert!(sent.omit_credentials);
        assert_eq!(sent.header("Authorization"), Some("Bearer access_token"));
        assert_eq!(sent.header(AUTH_HEADER_API_KEY), None);

        let body = LookupSingleLeakRequest::decode(&sent.body).expect("valid request body");
        assert_eq!(body.username_hash_prefix, USERNAME_HASH.to_vec());
        assert_eq!(body.username_hash_prefix_length, 26);
        assert_eq!(body.encrypted_lookup_hash, ENCRYPTED_PAYLOAD.to_vec());
        assert_eq!(
            body.client_use_case,
            LookupSingleLeakRequest_ClientUseCase::CHROME_EDIT_CHECK
        );
    }

    #[test]
    fn request_criticality_header_has_expected_value() {
        for initiator in ALL_INITIATORS {
            let expected = match initiator {
                LeakDetectionInitiator::DesktopProactivePasswordCheckup
                | LeakDetectionInitiator::IosProactivePasswordCheckup => {
                    REQUEST_CRITICALITY_SHEDDABLE_PLUS
                }
                _ => REQUEST_CRITICALITY_CRITICAL,
            };
            let (mut request, transport, _histograms) = new_request();
            let outcome = new_outcome();
            lookup(&mut request, Some(ACCESS_TOKEN), None, initiator, &outcome);

            let sent = transport.complete(body_result(&[]));

            assert_eq!(
                sent.header(REQUEST_CRITICALITY_HEADER),
                Some(expected),
                "{initiator:?}"
            );
        }
    }

    #[test]
    fn client_use_case_per_initiator() {
        let expected = [
            LookupSingleLeakRequest_ClientUseCase::CHROME_SIGN_IN_CHECK,
            LookupSingleLeakRequest_ClientUseCase::CHROME_BULK_SYNCED_PASSWORDS_CHECK,
            LookupSingleLeakRequest_ClientUseCase::CHROME_EDIT_CHECK,
            LookupSingleLeakRequest_ClientUseCase::IGA_BULK_SYNCED_PASSWORDS_CHECK,
            LookupSingleLeakRequest_ClientUseCase::CLIENT_USE_CASE_UNSPECIFIED,
            LookupSingleLeakRequest_ClientUseCase::IOS_WEB_VIEW_SIGN_IN_CHECK,
            LookupSingleLeakRequest_ClientUseCase::CHROME_DESKTOP_SIGNED_IN_ON_DEVICE_PROACTIVE_PASSWORD_CHECKUP,
            LookupSingleLeakRequest_ClientUseCase::CHROME_IOS_SIGNED_IN_ON_DEVICE_PROACTIVE_PASSWORD_CHECKUP,
        ];
        for (initiator, expected) in ALL_INITIATORS.into_iter().zip(expected) {
            assert_eq!(
                initiator_to_client_use_case(initiator),
                expected,
                "{initiator:?}"
            );
        }
    }
}
