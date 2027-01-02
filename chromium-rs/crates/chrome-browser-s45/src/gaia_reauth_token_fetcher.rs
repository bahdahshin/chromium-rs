// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/gaia_reauth_token_fetcher.{h,cc}`.
//!
//! The C++ class sends a GET request with `network::SimpleURLLoader` through a
//! `network::SharedURLLoaderFactory`. The transport is the trait
//! [`ReauthTokenTransport`], which the caller provides. The request, the
//! query string, the parsing of the response and the completion logic are
//! ported here. The UMA histograms are the trait [`FetchMetrics`].

use chromium_base::time::TimeDelta;
use chromium_base::value::{JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Instant;
use url_s2::gurl::GURL;

/// `kApiKeyParameter`.
const API_KEY_PARAMETER: &str = "key";

/// `kWaitTimeout`.
pub const WAIT_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

/// `net::LOAD_DISABLE_CACHE`.
const LOAD_DISABLE_CACHE: i32 = 1 << 4;

/// `net::LOAD_DO_NOT_SAVE_COOKIES`.
const LOAD_DO_NOT_SAVE_COOKIES: i32 = 1 << 6;

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

/// The response code that is used when there is no response head, as in the
/// C++ code (`response_code = -1`).
pub const NO_RESPONSE_CODE: i32 = -1;

/// `GetFetchReauthTokenUrl()`: the URL with the API key added as the `key`
/// query parameter. The reauth token URL and the API key come from the caller,
/// as the C++ code takes them from the command line and the API key cache.
#[must_use]
pub fn get_fetch_reauth_token_url(reauth_token_url: &GURL, api_key: &str) -> GURL {
    net_base_s1::url_util::append_query_parameter(
        &url_parse_s1::Url::default(),
        reauth_token_url,
        API_KEY_PARAMETER,
        api_key,
    )
}

/// The request that `Fetch` sends.
#[derive(Clone, Debug)]
pub struct ReauthTokenRequest {
    /// The URL, with the API key.
    pub url: GURL,
    /// `load_flags`: `LOAD_DISABLE_CACHE | LOAD_DO_NOT_SAVE_COOKIES`.
    pub load_flags: i32,
    /// `credentials_mode`: the GAIA mode, which omits the credentials.
    pub credentials_mode: CredentialsMode,
    /// `method`.
    pub method: &'static str,
    /// The timeout of the request (`kWaitTimeout`).
    pub timeout: TimeDelta,
}

impl ReauthTokenRequest {
    /// Builds the request that `Fetch` sends for the URL.
    #[must_use]
    pub fn new(url: GURL) -> Self {
        Self {
            url,
            load_flags: LOAD_DISABLE_CACHE | LOAD_DO_NOT_SAVE_COOKIES,
            credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
            method: "GET",
            timeout: WAIT_TIMEOUT,
        }
    }
}

/// The callback that the transport calls with the body and the response code.
pub type OnComplete = Box<dyn FnOnce(Option<String>, i32)>;

/// The network of the fetcher. It sends the request, with HTTP error results
/// allowed, and calls `on_complete` once with the body (`None` if there is no
/// body) and the response code (`NO_RESPONSE_CODE` if there is no response
/// head). The call may be made later, on the same thread.
pub trait ReauthTokenTransport {
    /// Starts the request.
    fn send(&self, request: ReauthTokenRequest, on_complete: OnComplete);
}

/// The UMA histograms of the fetch, which get the time since `Fetch`.
pub trait FetchMetrics {
    /// `Login.ReauthToken.FetchDuration.Success`.
    fn record_success_duration(&self, elapsed: TimeDelta);
    /// `Login.ReauthToken.FetchDuration.Failure`.
    fn record_failure_duration(&self, elapsed: TimeDelta);
}

/// The logic of `OnSimpleLoaderComplete` that reads the token. Returns the
/// token when the response is HTTP 200, the body is a JSON dictionary and it
/// has a string field `encodedReauthRequestToken`.
#[must_use]
pub fn parse_reauth_token(response_code: i32, response_body: Option<&str>) -> Option<String> {
    if response_code != HTTP_OK {
        return None;
    }
    let body = response_body?;
    let message = Value::from_json_with(body, JsonOptions::CHROMIUM_EXTENSIONS)?;
    let dict = message.as_dict()?;
    match dict.get("encodedReauthRequestToken") {
        Some(Value::String(token)) => Some(token.clone()),
        _ => None,
    }
}

/// The state of one fetcher, shared with the completion callback.
struct Inner {
    /// `shared_url_loader_factory_`: the network.
    transport: Rc<dyn ReauthTokenTransport>,
    /// `callback_`: called once at the end of `Fetch`.
    callback: Option<Box<dyn FnOnce(String)>>,
    /// The metrics.
    metrics: Rc<dyn FetchMetrics>,
    /// Whether a loader was created, as `simple_url_loader_` is non-null.
    fetch_started: bool,
    /// `fetch_timer_`: the time at which `Fetch` started.
    fetch_started_at: Option<Instant>,
}

/// `ash::GaiaReauthTokenFetcher`.
pub struct GaiaReauthTokenFetcher {
    /// The shared state.
    inner: Rc<RefCell<Inner>>,
    /// The URL of the reauth token, from which the request URL is built.
    reauth_token_url: GURL,
    /// The API key for the `key` parameter.
    api_key: String,
}

impl GaiaReauthTokenFetcher {
    /// Creates the fetcher. `callback` gets the token, or an empty string when
    /// the fetch fails.
    #[must_use]
    pub fn new(
        transport: Rc<dyn ReauthTokenTransport>,
        metrics: Rc<dyn FetchMetrics>,
        reauth_token_url: GURL,
        api_key: &str,
        callback: Box<dyn FnOnce(String)>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                transport,
                callback: Some(callback),
                metrics,
                fetch_started: false,
                fetch_started_at: None,
            })),
            reauth_token_url,
            api_key: api_key.to_string(),
        }
    }

    /// `Fetch`: sends the request to the recovery service for the reauth
    /// token.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if `Fetch` was called before.
    pub fn fetch(&self) {
        let request = {
            let mut state = self.inner.borrow_mut();
            assert!(!state.fetch_started, "Fetch was called twice");
            state.fetch_started = true;
            state.fetch_started_at = Some(Instant::now());
            ReauthTokenRequest::new(get_fetch_reauth_token_url(
                &self.reauth_token_url,
                &self.api_key,
            ))
        };
        let transport = Rc::clone(&self.inner.borrow().transport);
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        // The borrow is over, so the transport may complete the request at once.
        transport.send(
            request,
            Box::new(move |body, response_code| {
                if let Some(inner) = weak.upgrade() {
                    on_simple_loader_complete(&inner, body, response_code);
                }
            }),
        );
    }
}

/// `OnSimpleLoaderComplete`: reports the token, or an empty string on
/// failure, and records the time of the fetch.
fn on_simple_loader_complete(inner: &Rc<RefCell<Inner>>, body: Option<String>, response_code: i32) {
    let (token, elapsed, metrics, callback) = {
        let mut state = inner.borrow_mut();
        let elapsed = state.fetch_started_at.map_or(TimeDelta::ZERO, |started| {
            TimeDelta::from_micros(started.elapsed().as_micros() as i64)
        });
        let token = parse_reauth_token(response_code, body.as_deref());
        let metrics = Rc::clone(&state.metrics);
        let callback = state.callback.take();
        (token, elapsed, metrics, callback)
    };
    if token.is_some() {
        metrics.record_success_duration(elapsed);
    } else {
        metrics.record_failure_duration(elapsed);
    }
    if let Some(callback) = callback {
        callback(token.unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Records the requests and keeps the completion callback, so that the
    /// test can complete the request.
    #[derive(Default)]
    struct FakeTransport {
        requests: RefCell<Vec<ReauthTokenRequest>>,
        on_complete: RefCell<Option<OnComplete>>,
    }

    impl ReauthTokenTransport for FakeTransport {
        fn send(&self, request: ReauthTokenRequest, on_complete: OnComplete) {
            self.requests.borrow_mut().push(request);
            *self.on_complete.borrow_mut() = Some(on_complete);
        }
    }

    impl FakeTransport {
        /// Completes the pending request with a body and response code.
        fn complete(&self, body: Option<&str>, response_code: i32) {
            let callback = self
                .on_complete
                .borrow_mut()
                .take()
                .expect("a pending request");
            callback(body.map(str::to_string), response_code);
        }
    }

    #[derive(Default)]
    struct FakeMetrics {
        successes: Cell<usize>,
        failures: Cell<usize>,
    }

    impl FetchMetrics for FakeMetrics {
        fn record_success_duration(&self, _elapsed: TimeDelta) {
            self.successes.set(self.successes.get() + 1);
        }

        fn record_failure_duration(&self, _elapsed: TimeDelta) {
            self.failures.set(self.failures.get() + 1);
        }
    }

    const REAUTH_URL: &str = "https://example.com/reauth";

    fn reauth_url() -> GURL {
        url_parse_s1::gurl(REAUTH_URL)
    }

    /// Creates a fetcher whose callback records the token it receives.
    fn fetcher(
        transport: &Rc<FakeTransport>,
        metrics: &Rc<FakeMetrics>,
    ) -> (GaiaReauthTokenFetcher, Rc<RefCell<Vec<String>>>) {
        let tokens: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&tokens);
        let fetcher = GaiaReauthTokenFetcher::new(
            Rc::clone(transport) as Rc<dyn ReauthTokenTransport>,
            Rc::clone(metrics) as Rc<dyn FetchMetrics>,
            reauth_url(),
            "test-api-key",
            Box::new(move |token| sink.borrow_mut().push(token)),
        );
        (fetcher, tokens)
    }

    #[test]
    fn url_gets_the_api_key() {
        let url = get_fetch_reauth_token_url(&reauth_url(), "test-api-key");
        let spec = String::from_utf8_lossy(url.spec());
        assert!(spec.contains("key=test-api-key"), "{spec}");
    }

    #[test]
    fn request_uses_get_without_cache_or_cookies() {
        let transport = Rc::new(FakeTransport::default());
        let metrics = Rc::new(FakeMetrics::default());
        let (fetcher, _tokens) = fetcher(&transport, &metrics);
        fetcher.fetch();
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(
            requests[0].load_flags,
            LOAD_DISABLE_CACHE | LOAD_DO_NOT_SAVE_COOKIES
        );
        assert_eq!(requests[0].timeout, WAIT_TIMEOUT);
        assert_eq!(
            requests[0].credentials_mode,
            get_omit_credentials_mode_for_gaia_requests()
        );
    }

    #[test]
    fn valid_response_gives_the_token() {
        let transport = Rc::new(FakeTransport::default());
        let metrics = Rc::new(FakeMetrics::default());
        let (fetcher, tokens) = fetcher(&transport, &metrics);
        fetcher.fetch();
        transport.complete(
            Some(r#"{"encodedReauthRequestToken": "token-123"}"#),
            HTTP_OK,
        );
        assert_eq!(tokens.borrow().as_slice(), ["token-123".to_string()]);
        assert_eq!(metrics.successes.get(), 1);
        assert_eq!(metrics.failures.get(), 0);
    }

    #[test]
    fn http_error_gives_an_empty_token() {
        let transport = Rc::new(FakeTransport::default());
        let metrics = Rc::new(FakeMetrics::default());
        let (fetcher, tokens) = fetcher(&transport, &metrics);
        fetcher.fetch();
        transport.complete(Some(r#"{"encodedReauthRequestToken": "token-123"}"#), 500);
        assert_eq!(tokens.borrow().as_slice(), [String::new()]);
        assert_eq!(metrics.failures.get(), 1);
    }

    #[test]
    fn missing_field_or_bad_json_gives_an_empty_token() {
        for body in [Some(r#"{"other": "x"}"#), Some("not json"), None] {
            let transport = Rc::new(FakeTransport::default());
            let metrics = Rc::new(FakeMetrics::default());
            let (fetcher, tokens) = fetcher(&transport, &metrics);
            fetcher.fetch();
            transport.complete(body, HTTP_OK);
            assert_eq!(tokens.borrow().as_slice(), [String::new()], "body {body:?}");
            assert_eq!(metrics.failures.get(), 1);
        }
    }

    #[test]
    fn missing_response_head_gives_an_empty_token() {
        let transport = Rc::new(FakeTransport::default());
        let metrics = Rc::new(FakeMetrics::default());
        let (fetcher, tokens) = fetcher(&transport, &metrics);
        fetcher.fetch();
        transport.complete(None, NO_RESPONSE_CODE);
        assert_eq!(tokens.borrow().as_slice(), [String::new()]);
    }

    #[test]
    #[should_panic(expected = "Fetch was called twice")]
    fn second_fetch_is_refused() {
        let transport = Rc::new(FakeTransport::default());
        let metrics = Rc::new(FakeMetrics::default());
        let (fetcher, _tokens) = fetcher(&transport, &metrics);
        fetcher.fetch();
        fetcher.fetch();
    }
}
