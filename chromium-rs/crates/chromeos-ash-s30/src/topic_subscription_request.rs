// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/carrier_lock/topic_subscription_request.{h,cc}`.
//!
//! [`TopicSubscriptionRequest`] builds a form request that subscribes a device
//! to an FCM topic, sends it with a `SimpleURLLoader`, and turns the reply into
//! a [`CarrierLockResult`]. The C++ `DownloadToStringOfUnboundedSizeUntilCrashAndDie`
//! callback is given to the loader as a closure that holds the state through a
//! `Weak`, so a reply that arrives after the request was dropped does nothing.
//!
//! The reply is read by [`TopicSubscriptionRequest::on_url_load_complete`],
//! which takes the net error, the body and the HTTP response code. The
//! tests call it with these values, since no network is in the crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s2::carrier_lock_common::{Callback, Result as CarrierLockResult};
use chromium_base::escape::escape_url_encoded_data;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use net_base_s2::net_error_list::{Error, OK as NET_OK};
use net_http_s1::http_request_headers::AUTHORIZATION;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `kTopicSubscriptionRequestContentType`.
const TOPIC_SUBSCRIPTION_REQUEST_CONTENT_TYPE: &[u8] = b"application/x-www-form-urlencoded";
/// `kFcmRegistrationUrl`.
const FCM_REGISTRATION_URL: &str = "https://android.clients.google.com/c2dm/register3";

// Request constants.
const APP_KEY: &str = "app";
const SENDER_KEY: &str = "sender";
const DEVICE_KEY: &str = "device";
const TOPIC_KEY: &str = "X-gcm.topic";
const DELETE_KEY: &str = "delete";
const LOGIN_HEADER: &str = "AidLogin";

// Response constants.
const ERROR_PREFIX: &[u8] = b"Error=";
const AUTHENTICATION_FAILED: &[u8] = b"AUTHENTICATION_FAILED";
const INVALID_SENDER: &[u8] = b"INVALID_SENDER";
const INVALID_PARAMETERS: &[u8] = b"INVALID_PARAMETERS";
const INTERNAL_SERVER_ERROR: &[u8] = b"InternalServerError";
const QUOTA_EXCEEDED: &[u8] = b"QUOTA_EXCEEDED";
const TOO_MANY_SUBSCRIBERS: &[u8] = b"TOO_MANY_SUBSCRIBERS";

/// `std::string::find` of `needle` in `haystack`.
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `GetStatusFromError`: the status for the error message `error`, which
/// starts with `Error=`. Returns the status and the message that C++ leaves in
/// `error`.
///
/// The C++ code strips `std::size(kErrorPrefix)` bytes, which is 7 for the
/// NUL-terminated `"Error="`. A message that ends right after `Error=` has no
/// bytes left, and gives an empty message here.
fn get_status_from_error(error: &[u8]) -> (CarrierLockResult, Vec<u8>) {
    let (status, message): (CarrierLockResult, &[u8]) =
        if find_bytes(error, AUTHENTICATION_FAILED).is_some() {
            (CarrierLockResult::InvalidInput, AUTHENTICATION_FAILED)
        } else if find_bytes(error, INVALID_SENDER).is_some() {
            (CarrierLockResult::InvalidInput, INVALID_SENDER)
        } else if find_bytes(error, INVALID_PARAMETERS).is_some() {
            (CarrierLockResult::InvalidInput, INVALID_PARAMETERS)
        } else if find_bytes(error, INTERNAL_SERVER_ERROR).is_some() {
            (
                CarrierLockResult::ServerInternalError,
                INTERNAL_SERVER_ERROR,
            )
        } else if find_bytes(error, QUOTA_EXCEEDED).is_some() {
            (CarrierLockResult::ServerInternalError, QUOTA_EXCEEDED)
        } else if find_bytes(error, TOO_MANY_SUBSCRIBERS).is_some() {
            (CarrierLockResult::ServerInternalError, TOO_MANY_SUBSCRIBERS)
        } else {
            // Handle unknown errors: the message without its prefix.
            let rest = error.get(ERROR_PREFIX.len() + 1..).unwrap_or_default();
            return (CarrierLockResult::RequestFailed, rest.to_vec());
        };
    (status, message.to_vec())
}

/// `BuildFormEncoding`: appends `key=value` to `out`, with a `&` before it
/// when `out` is not empty. The value is escaped with `+` for spaces.
fn build_form_encoding(key: &str, value: &str, out: &mut String) {
    if !out.is_empty() {
        out.push('&');
    }
    out.push_str(key);
    out.push('=');
    out.push_str(&escape_url_encoded_data(value.as_bytes(), true));
}

/// The traffic annotation of the request, `carrier_lock_manager_fcm_topic`.
fn traffic_annotation() -> MutableNetworkTrafficAnnotationTag {
    let tag: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
        StringLiteralToHash::new("carrier_lock_manager_fcm_topic"),
        r#"
        semantics {
          sender: "Carrier Lock manager"
          description:
            "Carrier Lock Manager subscribes to public topics on FCM"
            "to receive push notifications in case of lock changes."
          trigger: "This request happens once on every boot if the device"
                   "has carrier lock enabled."
          data:
            "The topic name and a registration token."
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
                email: "cros-cellular-core@google.com"
            }
          }
          user_data {
            type: ACCESS_TOKEN
          }
          last_reviewed: "2023-10-24"
        }
        policy {
          cookies_allowed: NO
          setting: "This feature cannot be disabled in settings."
          policy_exception_justification: "Carrier Lock is always enforced."
        }"#,
    );
    // The mojom field is unsigned, with the bits of the signed hash.
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// The parts of a finished load that the reply handler reads.
pub(crate) struct LoadResult {
    /// `NetError()`.
    pub(crate) net_error: Error,
    /// The body, when the download gave one.
    pub(crate) body: Option<Vec<u8>>,
    /// The HTTP response code, or `None` when the response has no headers.
    pub(crate) response_code: Option<i32>,
}

/// `TopicSubscriptionRequest::RequestInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestInfo {
    /// Android ID of the device.
    pub android_id: u64,
    /// Security token of the device.
    pub security_token: u64,
    /// FCM application id.
    pub app_id: String,
    /// FCM sender token.
    pub token: String,
    /// FCM topic name.
    pub topic: String,
    /// Set to true for unsubscription.
    pub unsubscribe: bool,
}

impl RequestInfo {
    /// The constructor. All parameters are mandatory: the C++ DCHECKs are
    /// `debug_assert!`s here.
    pub fn new(
        android_id: u64,
        security_token: u64,
        app_id: String,
        token: String,
        topic: String,
        unsubscribe: bool,
    ) -> Self {
        debug_assert!(android_id != 0);
        debug_assert!(security_token != 0);
        debug_assert!(!app_id.is_empty());
        debug_assert!(!token.is_empty());
        debug_assert!(!topic.is_empty());
        Self {
            android_id,
            security_token,
            app_id,
            token,
            topic,
            unsubscribe,
        }
    }
}

/// The state of the request that the reply handler uses. The completion
/// closure holds it through a `Weak`.
struct Inner {
    request_callback: RefCell<Option<Callback>>,
    url_loader: RefCell<Option<Rc<SimpleURLLoader>>>,
}

impl Inner {
    /// `ReturnResult`: runs the callback with `result`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already run. A `OnceCallback` runs once.
    fn return_result(&self, result: CarrierLockResult) {
        let callback = self.request_callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the topic subscription callback was already run");
        };
        callback(result);
    }

    /// `TopicSubscriptionRequest::OnUrlLoadComplete`.
    fn on_url_load_complete(&self, load: LoadResult) {
        if load.net_error != NET_OK {
            self.return_result(CarrierLockResult::ConnectionError);
            return;
        }
        let Some(body) = load.body else {
            self.return_result(CarrierLockResult::ConnectionError);
            return;
        };
        // If we are able to parse a meaningful known error, let's do so. Some
        // errors have an HTTP_OK response code.
        if let Some(error_pos) = find_bytes(&body, ERROR_PREFIX) {
            let error = body.get(error_pos..).unwrap_or_default();
            let (status, _message) = get_status_from_error(error);
            self.return_result(status);
            return;
        }
        // Without a response code, the response has no headers.
        let Some(response_code) = load.response_code else {
            self.return_result(CarrierLockResult::InvalidResponse);
            return;
        };
        // If we cannot tell what the error is, but at least we know the
        // response code was not OK.
        if response_code != HttpStatusCode::HTTP_OK.0 {
            self.return_result(CarrierLockResult::InvalidResponse);
            return;
        }
        self.return_result(CarrierLockResult::Success);
    }
}

/// `TopicSubscriptionRequest`: subscribes to an FCM topic.
pub struct TopicSubscriptionRequest {
    /// The sequence of the loader. C++ takes it from the current sequence.
    queue: TaskQueue,
    request_info: RequestInfo,
    topic_subscription_url: GURL,
    url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    inner: Rc<Inner>,
}

impl TopicSubscriptionRequest {
    /// The constructor. `queue` is the sequence of the loader, which the C++
    /// code takes from the current sequence.
    pub fn new(
        queue: TaskQueue,
        request_info: RequestInfo,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        callback: Callback,
    ) -> Self {
        Self {
            queue,
            request_info,
            topic_subscription_url: gurl(FCM_REGISTRATION_URL),
            url_loader_factory,
            inner: Rc::new(Inner {
                request_callback: RefCell::new(Some(callback)),
                url_loader: RefCell::new(None),
            }),
        }
    }

    /// The request that `Start` sends, and its form body: the method, the
    /// URL, the authorization header and the body.
    pub(crate) fn build_request(&self) -> (ResourceRequest, Vec<u8>) {
        let mut request = ResourceRequest {
            url: self.topic_subscription_url.clone(),
            method: b"POST".to_vec(),
            credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
            ..Default::default()
        };
        let authorization = format!(
            "{} {}:{}",
            LOGIN_HEADER, self.request_info.android_id, self.request_info.security_token
        );
        request
            .headers
            .set_header(AUTHORIZATION, authorization.as_bytes());

        let mut body = String::new();
        build_form_encoding(
            DEVICE_KEY,
            &self.request_info.android_id.to_string(),
            &mut body,
        );
        build_form_encoding(APP_KEY, &self.request_info.app_id, &mut body);
        build_form_encoding(SENDER_KEY, &self.request_info.token, &mut body);
        build_form_encoding(TOPIC_KEY, &self.request_info.topic, &mut body);
        if self.request_info.unsubscribe {
            build_form_encoding(DELETE_KEY, "true", &mut body);
        }
        (request, body.into_bytes())
    }

    /// `Start`: sends the request. The reply runs `on_url_load_complete`.
    ///
    /// # Panics
    ///
    /// Panics when the request was already started, or when its callback was
    /// already run.
    pub fn start(&self) {
        assert!(
            self.inner.request_callback.borrow().is_some(),
            "the topic subscription request has no callback"
        );
        assert!(
            self.inner.url_loader.borrow().is_none(),
            "the topic subscription request was already started"
        );
        let Some(factory) = self.url_loader_factory.clone() else {
            // The C++ code has no check for a missing factory. Here the request
            // reports an initialization failure instead.
            self.inner
                .return_result(CarrierLockResult::InitializationFailed);
            return;
        };
        let (request, body) = self.build_request();
        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            Box::new(request),
            traffic_annotation(),
        ));
        // The loader is kept until the reply, as the C++ member `url_loader_`.
        *self.inner.url_loader.borrow_mut() = Some(Rc::clone(&loader));
        loader.attach_string_for_upload(body, Some(TOPIC_SUBSCRIPTION_REQUEST_CONTENT_TYPE));
        loader.set_allow_http_error_results(true);

        let weak_inner: Weak<Inner> = Rc::downgrade(&self.inner);
        let weak_loader: Weak<SimpleURLLoader> = Rc::downgrade(&loader);
        let on_complete = Box::new(move |body: Option<Vec<u8>>| {
            let (Some(inner), Some(source)) = (weak_inner.upgrade(), weak_loader.upgrade()) else {
                return;
            };
            let load = read_load(&source, body);
            inner.on_url_load_complete(load);
        });
        loader.download_to_string_of_unbounded_size(
            Some(factory as Rc<dyn URLLoaderFactory>),
            on_complete,
        );
    }
}

/// Reads the net error, the body and the response code of a finished loader.
fn read_load(loader: &SimpleURLLoader, body: Option<Vec<u8>>) -> LoadResult {
    let response_code = loader.with_response_info(|head| {
        head.and_then(|head| head.headers.as_ref())
            .map(|raw| HttpResponseHeaders::new(&HeaderParseDeps, &raw.headers).response_code())
    });
    LoadResult {
        net_error: loader.net_error(),
        body,
        response_code,
    }
}

/// The dependencies of the header parser that the reply reads. Only the
/// response code is used, so the other functions give nothing.
struct HeaderParseDeps;

impl ResponseHeadersDeps for HeaderParseDeps {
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

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_FAILED;
    use std::cell::Cell;

    const ANDROID_ID: u64 = 12345678;
    const SECURITY_TOKEN: u64 = 12345678;
    const APP_ID: &str = "TestAppId";
    const TOKEN: &str = "TestFCMToken";
    const TOPIC: &str = "/topics/testtopic";
    const TOPIC_SUBSCRIPTION_URL: &str = "https://android.clients.google.com/c2dm/register3";

    /// The result of a request, as the callback gets it.
    type Outcome = Rc<Cell<Option<CarrierLockResult>>>;

    fn new_request(unsubscribe: bool, outcome: &Outcome) -> TopicSubscriptionRequest {
        let info = RequestInfo::new(
            ANDROID_ID,
            SECURITY_TOKEN,
            APP_ID.to_string(),
            TOKEN.to_string(),
            TOPIC.to_string(),
            unsubscribe,
        );
        let sink = outcome.clone();
        TopicSubscriptionRequest::new(
            TaskQueue::default(),
            info,
            None,
            Box::new(move |result| sink.set(Some(result))),
        )
    }

    /// The reply of a finished load, with the code and no error.
    fn reply(request: &TopicSubscriptionRequest, net_error: Error, body: &str, code: i32) {
        request.inner.on_url_load_complete(LoadResult {
            net_error,
            body: Some(body.as_bytes().to_vec()),
            response_code: Some(code),
        });
    }

    /// The form pairs of the body, as the C++ test tokenizes them.
    fn form_pairs(body: &[u8]) -> Vec<(String, String)> {
        let text = String::from_utf8(body.to_vec()).expect("the form is UTF-8");
        text.split('&')
            .map(|pair| {
                let (key, value) = pair.split_once('=').expect("every pair has a value");
                (key.to_string(), value.to_string())
            })
            .collect()
    }

    fn expected_pairs(unsubscribe: bool) -> Vec<(String, String)> {
        let mut pairs = vec![
            ("device".to_string(), ANDROID_ID.to_string()),
            ("app".to_string(), APP_ID.to_string()),
            ("sender".to_string(), TOKEN.to_string()),
            ("X-gcm.topic".to_string(), TOPIC.to_string()),
        ];
        if unsubscribe {
            pairs.push(("delete".to_string(), "true".to_string()));
        }
        pairs
    }

    fn sorted(mut pairs: Vec<(String, String)>) -> Vec<(String, String)> {
        pairs.sort();
        pairs
    }

    /// `RequestSuccessful`.
    #[test]
    fn request_successful() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "{}", HttpStatusCode::HTTP_OK.0);
        assert_eq!(outcome.get(), Some(CarrierLockResult::Success));
    }

    /// `RequestSubscriptionData`: the URL, the authorization header and the
    /// form pairs.
    #[test]
    fn request_subscription_data() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        let (built, body) = request.build_request();
        assert_eq!(built.url.spec(), TOPIC_SUBSCRIPTION_URL.as_bytes());
        assert_eq!(built.method, b"POST");
        let auth = built
            .headers
            .get_header(AUTHORIZATION)
            .expect("the request has an authorization header");
        assert_eq!(auth, b"AidLogin 12345678:12345678");
        assert_eq!(sorted(form_pairs(&body)), sorted(expected_pairs(false)));
    }

    /// `RequestUnsubscriptionData`: the form has `delete=true` too.
    #[test]
    fn request_unsubscription_data() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(true, &outcome);
        let (built, body) = request.build_request();
        assert_eq!(built.url.spec(), TOPIC_SUBSCRIPTION_URL.as_bytes());
        let auth = built
            .headers
            .get_header(AUTHORIZATION)
            .expect("the request has an authorization header");
        assert_eq!(auth, b"AidLogin 12345678:12345678");
        assert_eq!(sorted(form_pairs(&body)), sorted(expected_pairs(true)));
    }

    /// `ResponseNetError`: a net error is a connection error.
    #[test]
    fn response_net_error() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, ERR_FAILED, "", HttpStatusCode::HTTP_OK.0);
        assert_eq!(outcome.get(), Some(CarrierLockResult::ConnectionError));
    }

    /// `ResponseHttpNotOK`.
    #[test]
    fn response_http_not_ok() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "", 504);
        assert_eq!(outcome.get(), Some(CarrierLockResult::InvalidResponse));
    }

    /// `ResponseAuthenticationFailed`: the error text wins over the code.
    #[test]
    fn response_authentication_failed() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=AUTHENTICATION_FAILED", 401);
        assert_eq!(outcome.get(), Some(CarrierLockResult::InvalidInput));
    }

    /// `ResponseInternalFailure`.
    #[test]
    fn response_internal_failure() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=InternalServerError", 500);
        assert_eq!(outcome.get(), Some(CarrierLockResult::ServerInternalError));
    }

    /// `ResponseTooManySubscribers`.
    #[test]
    fn response_too_many_subscribers() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=TOO_MANY_SUBSCRIBERS", 200);
        assert_eq!(outcome.get(), Some(CarrierLockResult::ServerInternalError));
    }

    /// `ResponseInvalidSender`.
    #[test]
    fn response_invalid_sender() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=INVALID_SENDER", 200);
        assert_eq!(outcome.get(), Some(CarrierLockResult::InvalidInput));
    }

    /// `ResponseInvalidParameters`.
    #[test]
    fn response_invalid_parameters() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=INVALID_PARAMETERS", 200);
        assert_eq!(outcome.get(), Some(CarrierLockResult::InvalidInput));
    }

    /// `ResponseQuotaExceeded`.
    #[test]
    fn response_quota_exceeded() {
        let outcome: Outcome = Rc::new(Cell::new(None));
        let request = new_request(false, &outcome);
        reply(&request, NET_OK, "Error=QUOTA_EXCEEDED", 503);
        assert_eq!(outcome.get(), Some(CarrierLockResult::ServerInternalError));
    }

    /// An unknown error text is a request failure, and the text after the
    /// prefix is kept for the log.
    #[test]
    fn unknown_error_is_request_failed() {
        let (status, rest) = get_status_from_error(b"Error=SOMETHING");
        assert_eq!(status, CarrierLockResult::RequestFailed);
        assert_eq!(rest, b"OMETHING");
    }

    /// A message that ends right after the prefix has no bytes after it. C++
    /// `substr` throws there, and the port keeps an empty message.
    #[test]
    fn error_prefix_at_end_has_empty_message() {
        let (status, rest) = get_status_from_error(b"Error=");
        assert_eq!(status, CarrierLockResult::RequestFailed);
        assert!(rest.is_empty());
    }
}
