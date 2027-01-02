// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/essential_search/socs_cookie_fetcher.{h,cc}`.
//!
//! The C++ class sends a GET request with `network::SimpleURLLoader`. The
//! transport is the trait [`SocsCookieTransport`], which the caller provides.
//! The request, its query string and headers, and the handling of the response
//! are ported here. The Chrome version, which the C++ code reads from
//! `version_info::GetVersionNumber()`, is passed to [`SocsCookieFetcher::new`].

use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use net_base_s2::load_flags::LOAD_BYPASS_CACHE;
use net_base_s2::net_error_list::{Error, OK};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use url_s2::gurl::GURL;

/// `kChromeVersionKey`.
const CHROME_VERSION_KEY: &str = "chromeos_version";

/// `kEssentialSearchURL`, without the `key` parameter.
const ESSENTIAL_SEARCH_URL: &str =
    "https://chromeoscompliance-pa.googleapis.com/v1/essentialsearch/socscookieheader";

/// `kApiKeyParameter`.
const API_KEY_PARAMETER: &str = "key";

/// `kContentTypeJSON`.
const CONTENT_TYPE_JSON: &str = "application/json";

/// `kAcceptValue`.
const ACCEPT_VALUE: &str = "Accept=text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

/// `kMaxResponseSize`: the largest body that is read.
pub const MAX_RESPONSE_SIZE: usize = 5 * 1024;

/// `kCookieHeaderEntry`.
const COOKIE_HEADER_ENTRY: &str = "cookieHeader";

/// The number of retries on a network change, `kGetAuthCodeNetworkRetry`.
pub const GET_AUTH_CODE_NETWORK_RETRY: i32 = 1;

/// The status of a failed call. The values are persisted to logs, and must
/// match the UMA enum `ash/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// `kOk`.
    Ok = 0,
    /// `kRequestBodyNotSerialized`.
    RequestBodyNotSerialized = 1,
    /// `kServerError`.
    ServerError = 2,
    /// `kEmptyResponse`.
    EmptyResponse = 3,
    /// `kJsonParseFailure`.
    JsonParseFailure = 4,
    /// `kNotJsonDict`.
    NotJsonDict = 5,
    /// `kFetchNoCookie`.
    FetchNoCookie = 6,
    /// `kInvalidCookie`.
    InvalidCookie = 7,
    /// `kCookieInsertionFailure`.
    CookieInsertionFailure = 8,
}

impl Status {
    /// `kMaxValue`: the last status, which is the same as `CookieInsertionFailure`.
    pub const MAX_VALUE: Status = Status::CookieInsertionFailure;
}

/// `SocsCookieFetcher::Consumer`: gets the result of the fetch.
pub trait SocsCookieConsumer {
    /// `OnCookieFetched`.
    fn on_cookie_fetched(&self, cookie_header: &str);
    /// `OnApiCallFailed`.
    fn on_api_call_failed(&self, status: Status);
}

/// The request that `StartFetching` sends.
#[derive(Clone, Debug, PartialEq)]
pub struct SocsRequest {
    /// The URL, with the API key.
    pub url: GURL,
    /// `load_flags`: `LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE`.
    pub load_flags: i32,
    /// `credentials_mode`: the GAIA mode, which omits the credentials.
    pub credentials_mode: CredentialsMode,
    /// `method`: `GET`.
    pub method: &'static str,
    /// `headers`: the content type and the accept value.
    pub headers: Vec<(&'static str, &'static str)>,
    /// The number of retries on a network change.
    pub retries: i32,
    /// The largest body that is read.
    pub max_response_size: usize,
}

/// The callback that the transport calls with the body and the network error.
pub type OnComplete = Box<dyn FnOnce(Option<String>, Error)>;

/// The network of the fetcher. It sends the request, with HTTP error results
/// allowed, and calls `on_complete` once with the body (`None` if there is
/// none) and the network error (`OK` when the request succeeded).
pub trait SocsCookieTransport {
    /// Starts the request.
    fn send(&self, request: SocsRequest, on_complete: OnComplete);
}

/// The state of one fetcher, shared with the completion callback.
struct Inner {
    /// `consumer_`.
    consumer: Rc<dyn SocsCookieConsumer>,
    /// Whether a loader was created, as `simple_url_loader_` is non-null.
    fetch_started: bool,
}

/// `app_list::SocsCookieFetcher`.
pub struct SocsCookieFetcher {
    /// The network.
    transport: Rc<dyn SocsCookieTransport>,
    /// The shared state.
    inner: Rc<RefCell<Inner>>,
    /// The API key for the `key` parameter.
    api_key: String,
    /// The Chrome version, sent as `chromeos_version`.
    version: String,
}

impl SocsCookieFetcher {
    /// Creates the fetcher. `version` is the Chrome version number.
    #[must_use]
    pub fn new(
        transport: Rc<dyn SocsCookieTransport>,
        consumer: Rc<dyn SocsCookieConsumer>,
        api_key: &str,
        version: &str,
    ) -> Self {
        Self {
            transport,
            inner: Rc::new(RefCell::new(Inner {
                consumer,
                fetch_started: false,
            })),
            api_key: api_key.to_string(),
            version: version.to_string(),
        }
    }

    /// `StartFetching`: sends the request for the SOCS cookie.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if the fetch was started before.
    pub fn start_fetching(&self) {
        let mut request_data = Dict::new();
        request_data.insert(
            CHROME_VERSION_KEY.to_string(),
            Value::String(self.version.clone()),
        );
        let request_string = Value::Dict(request_data).to_json();
        if request_string.is_empty() {
            eprintln!("Not able to serialize token request body.");
            let consumer = Rc::clone(&self.inner.borrow().consumer);
            consumer.on_api_call_failed(Status::RequestBodyNotSerialized);
            return;
        }
        let url = net_base_s1::url_util::append_query_parameter(
            &url_parse_s1::Url::default(),
            &url_parse_s1::gurl(ESSENTIAL_SEARCH_URL),
            API_KEY_PARAMETER,
            &self.api_key,
        );
        let request = SocsRequest {
            url,
            load_flags: net_base_s2::load_flags::LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE,
            credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
            method: "GET",
            headers: vec![
                ("Content-Type", CONTENT_TYPE_JSON),
                ("Accept", ACCEPT_VALUE),
            ],
            retries: GET_AUTH_CODE_NETWORK_RETRY,
            max_response_size: MAX_RESPONSE_SIZE,
        };
        {
            let mut state = self.inner.borrow_mut();
            assert!(!state.fetch_started, "the fetch was started twice");
            state.fetch_started = true;
        }
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        self.transport.send(
            request,
            Box::new(move |body, net_error| {
                if let Some(inner) = weak.upgrade() {
                    on_simple_loader_complete(&inner, body, net_error);
                }
            }),
        );
    }
}

/// `OnSimpleLoaderComplete`: reads the response and reports the cookie, or the
/// reason why there is none.
fn on_simple_loader_complete(
    inner: &Rc<RefCell<Inner>>,
    json_response: Option<String>,
    net_error: Error,
) {
    let consumer = Rc::clone(&inner.borrow().consumer);
    if net_error != OK {
        consumer.on_api_call_failed(Status::ServerError);
        return;
    }
    let body = match json_response {
        Some(body) if !body.is_empty() => body,
        _ => {
            consumer.on_api_call_failed(Status::EmptyResponse);
            return;
        }
    };
    let Some(result) = Value::from_json_with(&body, JsonOptions::default()) else {
        consumer.on_api_call_failed(Status::JsonParseFailure);
        return;
    };
    let Value::Dict(dict) = result else {
        eprintln!("Response is not a JSON dictionary.");
        consumer.on_api_call_failed(Status::NotJsonDict);
        return;
    };
    process_valid_token_response(&*consumer, &dict);
}

/// `ProcessValidTokenResponse`: reports the cookie header of the response.
fn process_valid_token_response(consumer: &dyn SocsCookieConsumer, json_response: &Dict) {
    match json_response.get(COOKIE_HEADER_ENTRY) {
        Some(Value::String(cookie_header)) => consumer.on_cookie_fetched(cookie_header),
        _ => {
            eprintln!("Response does not contain cookie header.");
            consumer.on_api_call_failed(Status::FetchNoCookie);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Records the request and keeps the completion callback.
    #[derive(Default)]
    struct FakeTransport {
        requests: RefCell<Vec<SocsRequest>>,
        on_complete: RefCell<Option<OnComplete>>,
    }

    impl SocsCookieTransport for FakeTransport {
        fn send(&self, request: SocsRequest, on_complete: OnComplete) {
            self.requests.borrow_mut().push(request);
            *self.on_complete.borrow_mut() = Some(on_complete);
        }
    }

    impl FakeTransport {
        /// Completes the pending request.
        fn complete(&self, body: Option<&str>, net_error: Error) {
            let callback = self
                .on_complete
                .borrow_mut()
                .take()
                .expect("a pending request");
            callback(body.map(str::to_string), net_error);
        }
    }

    /// Records the cookie or the failure.
    #[derive(Default)]
    struct FakeConsumer {
        cookie: RefCell<Option<String>>,
        status: Cell<Option<Status>>,
    }

    impl SocsCookieConsumer for FakeConsumer {
        fn on_cookie_fetched(&self, cookie_header: &str) {
            *self.cookie.borrow_mut() = Some(cookie_header.to_string());
        }

        fn on_api_call_failed(&self, status: Status) {
            self.status.set(Some(status));
        }
    }

    const API_KEY: &str = "test-api-key";
    const VERSION: &str = "1.2.3";

    fn make_fetcher(
        transport: &Rc<FakeTransport>,
        consumer: &Rc<FakeConsumer>,
    ) -> SocsCookieFetcher {
        SocsCookieFetcher::new(
            Rc::clone(transport) as Rc<dyn SocsCookieTransport>,
            Rc::clone(consumer) as Rc<dyn SocsCookieConsumer>,
            API_KEY,
            VERSION,
        )
    }

    #[test]
    fn fetch_socs_cookie_succeed() {
        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        let valid_json_response = r#"
    {
        "cookieHeader": "SOCS=socs_cookie;"
    }"#;
        transport.complete(Some(valid_json_response), OK);
        assert_eq!(
            consumer.cookie.borrow().as_deref(),
            Some("SOCS=socs_cookie;")
        );
        assert_eq!(consumer.status.get(), None);
    }

    #[test]
    fn request_is_a_get_with_the_api_key_and_headers() {
        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.method, "GET");
        assert_eq!(
            request.load_flags,
            net_base_s2::load_flags::LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE
        );
        assert_eq!(request.retries, GET_AUTH_CODE_NETWORK_RETRY);
        assert_eq!(request.max_response_size, MAX_RESPONSE_SIZE);
        let spec = String::from_utf8_lossy(request.url.spec()).to_string();
        assert!(spec.starts_with(ESSENTIAL_SEARCH_URL), "{spec}");
        assert!(spec.contains("key=test-api-key"), "{spec}");
    }

    #[test]
    fn network_error_is_a_server_error() {
        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        transport.complete(Some("{}"), -1);
        assert_eq!(consumer.status.get(), Some(Status::ServerError));
    }

    #[test]
    fn empty_or_missing_body_is_an_empty_response() {
        for body in [None, Some("")] {
            let transport = Rc::new(FakeTransport::default());
            let consumer = Rc::new(FakeConsumer::default());
            let fetcher = make_fetcher(&transport, &consumer);
            fetcher.start_fetching();
            transport.complete(body, OK);
            assert_eq!(consumer.status.get(), Some(Status::EmptyResponse));
        }
    }

    #[test]
    fn invalid_json_and_non_dictionary_are_reported() {
        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        transport.complete(Some("{ not json"), OK);
        assert_eq!(consumer.status.get(), Some(Status::JsonParseFailure));

        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        transport.complete(Some("[1, 2]"), OK);
        assert_eq!(consumer.status.get(), Some(Status::NotJsonDict));
    }

    #[test]
    fn missing_cookie_header_is_reported() {
        let transport = Rc::new(FakeTransport::default());
        let consumer = Rc::new(FakeConsumer::default());
        let fetcher = make_fetcher(&transport, &consumer);
        fetcher.start_fetching();
        transport.complete(Some(r#"{"other": "x"}"#), OK);
        assert_eq!(consumer.status.get(), Some(Status::FetchNoCookie));
        assert!(consumer.cookie.borrow().is_none());
    }

    #[test]
    fn status_values_match_the_uma_enum() {
        assert_eq!(Status::Ok as i32, 0);
        assert_eq!(Status::RequestBodyNotSerialized as i32, 1);
        assert_eq!(Status::CookieInsertionFailure as i32, 8);
    }
}
