// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of `throttling_url_loader_unittest.cc`: a fake URL loader
//! factory, a fake URL loader, a fake client, a fake environment and a test
//! throttle. The fakes run on one [`TaskQueue`], as the C++ test runs on one
//! task environment.
//!
//! Three differences from the C++ fixture follow from the fakes:
//!
//! - The factory creates the loader at once, where mojo does it on the next
//!   task. `FlushForTesting()` is a `run_until_idle()`, which also runs the
//!   calls that the loader posted.
//! - The environment's redirect computation keeps the original site for
//!   cookies and sends no referrer: no test sets
//!   `update_first_party_url_on_redirect`, and no test checks the referrer.
//! - The test throttle remembers the delegate that the loader gave it at each
//!   call, since the loader's `set_delegate` is not visible from outside.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::{Clock, Time, TimeTicks};
use chromium_mojom::bindings::{
    DataPipeConsumer, NativeValue, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams as MojomHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority as MojomRequestPriority;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies as MojomSiteForCookies;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use net_extras_s1::redirect_info::{RedirectInfo, RedirectRequest};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use url_parse_s1::{gurl, Url as UrlDeps};
use url_s2::gurl::GURL;

use crate::throttling_url_loader::{
    ClientReceiverDelegate, LoaderClient, StartArgs, ThrottlingURLLoader, ThrottlingUrlLoaderEnv,
    ThrottlingUrlLoaderFactory,
};
use crate::url_loader_throttle::{
    RestartWithURLReset, URLLoaderThrottle, URLLoaderThrottleBase, UrlLoaderThrottleDelegate,
};

pub(super) use chromium_base::time::TimeDelta;
pub(super) use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_ACCESS_DENIED, ERR_INVALID_ARGUMENT, ERR_UNEXPECTED, OK,
};

/// `request_url` of the C++ test.
pub(super) fn request_url() -> GURL {
    gurl("http://example.org")
}

/// `redirect_url` of the C++ test.
pub(super) fn redirect_url() -> GURL {
    gurl("http://example.com")
}

/// `TRAFFIC_ANNOTATION_FOR_TESTS`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

/// Runs `run_loop` on `queue`. The C++ `Run()` would wait forever when nothing
/// is left to run, so that is a failure here.
pub(super) fn run(queue: &TaskQueue, run_loop: &RunLoop) {
    assert!(run_loop.run(queue), "the run loop has no task left to run");
}

/// Converts a mojom header update to the form of the loader's headers.
fn headers_from_mojom(
    headers: &chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders,
) -> HttpRequestHeaders {
    let mut result = HttpRequestHeaders::new();
    for pair in &headers.headers {
        result.set_header(pair.key.as_bytes(), &pair.value);
    }
    result
}

/// The environment of the loader: the clock, the redirect computation and
/// the histograms.
pub(super) struct FakeEnv {
    queue: TaskQueue,
}

impl Clock for FakeEnv {
    fn now(&self) -> Time {
        self.queue.now()
    }

    fn now_ticks(&self) -> TimeTicks {
        self.queue.now_ticks()
    }
}

impl ThrottlingUrlLoaderEnv for FakeEnv {
    fn compute_redirect_info(&self, request: &RedirectRequest<'_>) -> RedirectInfo {
        // The method changes for 303 (not HEAD) and for POST with 301 or 302.
        let new_method = if (request.http_status_code == 303 && request.original_method != "HEAD")
            || ((request.http_status_code == 301 || request.http_status_code == 302)
                && request.original_method == "POST")
        {
            "GET".to_string()
        } else {
            request.original_method.to_string()
        };
        let mut new_url = request.new_location.clone();
        if request.original_url.is_valid()
            && request.original_url.has_ref()
            && !request.new_location.has_ref()
            && request.copy_fragment
        {
            let mut replacements = url_s1::url_canon::Replacements::default();
            replacements.set_ref_str(request.original_url.r#ref());
            new_url = request
                .new_location
                .replace_components(&UrlDeps::default(), &replacements);
        }
        let new_referrer_policy = match request.referrer_policy_header {
            Some(header) => net_extras_s1::referrer_policy::referrer_policy_from_header(header)
                .unwrap_or(request.original_referrer_policy),
            None => request.original_referrer_policy,
        };
        RedirectInfo {
            original_initiator: request.original_initiator.cloned(),
            status_code: request.http_status_code,
            new_method,
            new_url,
            new_site_for_cookies: self.site_for_cookies_to_mojom_from_original(request),
            new_referrer: Vec::new(),
            insecure_scheme_was_upgraded: request.insecure_scheme_was_upgraded,
            is_signed_exchange_fallback_redirect: request.is_signed_exchange_fallback_redirect,
            new_referrer_policy,
            critical_ch_restart_time: TimeTicks::default(),
        }
    }

    fn update_http_request(
        &self,
        _original_url: &GURL,
        original_method: &str,
        redirect_info: &RedirectInfo,
        request_headers: &mut HttpRequestHeaders,
    ) -> bool {
        // A changed method drops the body, and the headers that describe it.
        if redirect_info.new_method == original_method {
            return false;
        }
        request_headers.remove_header(b"Content-Length");
        request_headers.remove_header(b"Content-Type");
        true
    }

    fn site_for_cookies_to_mojom(
        &self,
        _site: &net_cookies_s2::site_for_cookies::SiteForCookies,
    ) -> MojomSiteForCookies {
        // The fake's sites for cookies are always empty, which is the value
        // that every test uses (see the module documentation).
        MojomSiteForCookies::default()
    }

    fn update_on_redirect(&self, request: &mut ResourceRequest, redirect_info: &RedirectInfo) {
        // The site for cookies stays as it was, see the module documentation.
        let site = request.site_for_cookies.clone();
        request.update_on_redirect(
            &UrlDeps::default(),
            &net_base_s1::registry_controlled_domain::RuleList::default(),
            redirect_info,
            site,
        );
    }

    fn response_headers_for_internal_redirect(
        &self,
        header_text: &str,
    ) -> MojomHttpResponseHeaders {
        // Each line is ended by a NUL byte, and the block by one more.
        let mut headers = Vec::new();
        for line in header_text.split('\n') {
            headers.extend_from_slice(line.as_bytes());
            headers.push(0);
        }
        headers.push(0);
        MojomHttpResponseHeaders { headers }
    }

    fn record_histogram_times(&self, _name: &str, _delta: TimeDelta) {}

    fn record_histogram_boolean(&self, _name: &str, _sample: bool) {}

    fn record_on_transfer_size_updated(&self) {}
}

impl FakeEnv {
    /// The site for cookies of the redirect. The fake keeps the empty site of
    /// the tests, as `site_for_cookies_to_mojom` does.
    fn site_for_cookies_to_mojom_from_original(
        &self,
        _request: &RedirectRequest<'_>,
    ) -> MojomSiteForCookies {
        MojomSiteForCookies::default()
    }
}

/// The state that the fake factory, its URL loader and the test share.
pub(super) struct FactoryState {
    pub(super) create_loader_and_start_called: Cell<usize>,
    url_loader_receiver: RefCell<Option<Receiver<dyn URLLoader>>>,
    pub(super) client_remote: RefCell<Option<Remote<dyn URLLoaderClient>>>,
    on_create_loader_and_start: RefCell<Option<CreateCallback>>,
    on_follow_redirect: RefCell<Option<SharedClosure>>,
    headers_removed_on_redirect: RefCell<Vec<String>>,
    headers_modified_on_redirect: RefCell<HttpRequestHeaders>,
    cors_exempt_headers_modified_on_redirect: RefCell<HttpRequestHeaders>,
}

/// The fake factory, which implements `ThrottlingUrlLoaderFactory`.
pub(super) struct FakeFactory {
    pub(super) state: Rc<FactoryState>,
}

/// The fake URL loader. It holds only a weak reference to the state, since
/// the receiver holds it.
struct FakeUrlLoader {
    state: Weak<FactoryState>,
}

impl ThrottlingUrlLoaderFactory for FakeFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: &ResourceRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
    ) {
        let state = &self.state;
        state
            .create_loader_and_start_called
            .set(state.create_loader_and_start_called.get() + 1);

        // Replace the loader and the client, as the C++ fake does.
        let old_receiver = state.url_loader_receiver.borrow_mut().take();
        drop(old_receiver);
        let receiver = loader.bind(Rc::new(FakeUrlLoader {
            state: Rc::downgrade(state),
        }));
        *state.url_loader_receiver.borrow_mut() = Some(receiver);
        let old_client = state.client_remote.borrow_mut().take();
        drop(old_client);
        *state.client_remote.borrow_mut() = Some(client.bind());

        let callback = state.on_create_loader_and_start.borrow().clone();
        if let Some(callback) = callback {
            callback(request);
        }
    }
}

impl URLLoader for FakeUrlLoader {
    fn follow_redirect(
        &self,
        headers_update_params: MojomHeadersUpdateParams,
        _new_url: Option<MojomUrl>,
    ) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        *state.headers_removed_on_redirect.borrow_mut() = headers_update_params.removed_headers;
        *state.headers_modified_on_redirect.borrow_mut() =
            headers_from_mojom(&headers_update_params.modified_headers);
        *state.cors_exempt_headers_modified_on_redirect.borrow_mut() =
            headers_from_mojom(&headers_update_params.modified_cors_exempt_headers);
        let callback = state.on_follow_redirect.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn set_priority(&self, _priority: MojomRequestPriority, _intra_priority_value: i32) {}
}

impl FakeFactory {
    pub(super) fn new() -> Self {
        FakeFactory {
            state: Rc::new(FactoryState {
                create_loader_and_start_called: Cell::new(0),
                url_loader_receiver: RefCell::new(None),
                client_remote: RefCell::new(None),
                on_create_loader_and_start: RefCell::new(None),
                on_follow_redirect: RefCell::new(None),
                headers_removed_on_redirect: RefCell::new(Vec::new()),
                headers_modified_on_redirect: RefCell::new(HttpRequestHeaders::new()),
                cors_exempt_headers_modified_on_redirect: RefCell::new(HttpRequestHeaders::new()),
            }),
        }
    }
}

impl FactoryState {
    pub(super) fn create_loader_and_start_called(&self) -> usize {
        self.create_loader_and_start_called.get()
    }

    pub(super) fn headers_removed_on_redirect(&self) -> Vec<String> {
        self.headers_removed_on_redirect.borrow().clone()
    }

    pub(super) fn headers_modified_on_redirect(&self) -> HttpRequestHeaders {
        self.headers_modified_on_redirect.borrow().clone()
    }

    pub(super) fn cors_exempt_headers_modified_on_redirect(&self) -> HttpRequestHeaders {
        self.cors_exempt_headers_modified_on_redirect
            .borrow()
            .clone()
    }

    pub(super) fn set_on_create_loader_and_start(
        &self,
        callback: impl Fn(&ResourceRequest) + 'static,
    ) {
        *self.on_create_loader_and_start.borrow_mut() = Some(Rc::new(callback));
    }

    pub(super) fn set_on_follow_redirect(&self, callback: impl Fn() + 'static) {
        *self.on_follow_redirect.borrow_mut() = Some(Rc::new(callback));
    }

    /// `NotifyClientOnReceiveResponse()`.
    pub(super) fn notify_client_on_receive_response(&self) {
        if let Some(remote) = self.client_remote.borrow().as_ref() {
            remote
                .call(|client| client.on_receive_response(URLResponseHead::default(), None, None));
        }
    }

    /// `NotifyClientOnReceiveRedirect()`.
    pub(super) fn notify_client_on_receive_redirect(&self) {
        let info = RedirectInfo {
            new_url: redirect_url(),
            ..RedirectInfo::default()
        };
        if let Some(remote) = self.client_remote.borrow().as_ref() {
            remote.call(move |client| {
                client.on_receive_redirect(
                    URLRequestRedirectInfo {
                        native: NativeValue::new(info),
                    },
                    URLResponseHead::default(),
                )
            });
        }
    }

    /// `NotifyClientOnComplete(error_code)`.
    pub(super) fn notify_client_on_complete(&self, error_code: i32) {
        if let Some(remote) = self.client_remote.borrow().as_ref() {
            remote.call(move |client| {
                client.on_complete(URLLoaderCompletionStatus {
                    error_code,
                    ..URLLoaderCompletionStatus::default()
                })
            });
        }
    }

    /// `NotifyClientOnTransferSizeUpdated()`.
    pub(super) fn notify_client_on_transfer_size_updated(&self, transfer_size_diff: i32) {
        if let Some(remote) = self.client_remote.borrow().as_ref() {
            remote.call(move |client| client.on_transfer_size_updated(transfer_size_diff));
        }
    }

    /// `CloseClientPipe()`.
    pub(super) fn close_client_pipe(&self) {
        let remote = self.client_remote.borrow_mut().take();
        drop(remote);
    }
}

/// The downstream client of the loader, which the test inspects.
#[derive(Default)]
pub(super) struct TestClient {
    on_received_response_called: Cell<usize>,
    on_received_redirect_called: Cell<usize>,
    on_complete_called: Cell<usize>,
    /// The messages that reached the client, in order: "response",
    /// "transfer:<diff>" and "complete".
    events: RefCell<Vec<String>>,
    on_received_redirect_callback: RefCell<Option<SharedClosure>>,
    on_received_response_callback: RefCell<Option<OnceClosure>>,
    on_complete_callback: RefCell<Option<OnceCompleteCallback>>,
}

impl TestClient {
    /// The messages that reached the client, in the order they arrived.
    pub(super) fn events(&self) -> Vec<String> {
        self.events.borrow().clone()
    }

    pub(super) fn on_received_response_called(&self) -> usize {
        self.on_received_response_called.get()
    }

    pub(super) fn on_received_redirect_called(&self) -> usize {
        self.on_received_redirect_called.get()
    }

    pub(super) fn on_complete_called(&self) -> usize {
        self.on_complete_called.get()
    }

    pub(super) fn set_on_received_redirect_callback(&self, callback: impl Fn() + 'static) {
        *self.on_received_redirect_callback.borrow_mut() = Some(Rc::new(callback));
    }

    pub(super) fn set_on_received_response_callback(&self, callback: impl FnOnce() + 'static) {
        *self.on_received_response_callback.borrow_mut() = Some(Box::new(callback));
    }

    pub(super) fn set_on_complete_callback(&self, callback: impl FnOnce(i32) + 'static) {
        *self.on_complete_callback.borrow_mut() = Some(Box::new(callback));
    }
}

impl URLLoaderClient for TestClient {
    fn on_receive_early_hints(&self, _early_hints: EarlyHints) {}

    fn on_receive_response(
        &self,
        _head: URLResponseHead,
        _body: Option<DataPipeConsumer>,
        _cached_metadata: Option<Vec<u8>>,
    ) {
        self.on_received_response_called
            .set(self.on_received_response_called.get() + 1);
        self.events.borrow_mut().push("response".to_string());
        let callback = self.on_received_response_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn on_receive_redirect(&self, _redirect_info: URLRequestRedirectInfo, _head: URLResponseHead) {
        self.on_received_redirect_called
            .set(self.on_received_redirect_called.get() + 1);
        let callback = self.on_received_redirect_callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn on_upload_progress(
        &self,
        _current_position: i64,
        _total_size: i64,
        _callback: Box<dyn FnOnce()>,
    ) {
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.events
            .borrow_mut()
            .push(format!("transfer:{transfer_size_diff}"));
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        self.on_complete_called
            .set(self.on_complete_called.get() + 1);
        self.events.borrow_mut().push("complete".to_string());
        let callback = self.on_complete_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(status.error_code);
        }
    }
}

/// A closure that runs on each call, shared.
pub(super) type SharedClosure = Rc<dyn Fn()>;

/// A closure that runs once.
pub(super) type OnceClosure = Box<dyn FnOnce()>;

/// The `OnComplete()` callback of the client, which gets the error code.
pub(super) type OnceCompleteCallback = Box<dyn FnOnce(i32)>;

/// The callback of the fake factory, which gets the request.
pub(super) type CreateCallback = Rc<dyn Fn(&ResourceRequest)>;

/// The delegate callback of a throttle, which gets the delegate and the
/// defer flag (`ThrottleCallback`).
pub(super) type ThrottleCallback = Rc<dyn Fn(&dyn UrlLoaderThrottleDelegate, &mut bool)>;

/// `ThrottleRedirectCallback`, a `OnceCallback`.
pub(super) type ThrottleRedirectCallback =
    Box<dyn FnOnce(&dyn UrlLoaderThrottleDelegate, &mut bool, &mut HttpRequestHeadersUpdateParams)>;

/// `BeforeThrottleCallback`.
pub(super) type BeforeThrottleCallback =
    Rc<dyn Fn(&dyn UrlLoaderThrottleDelegate, &mut RestartWithURLReset)>;

/// `BeforeThrottleRedirectCallback`, a `OnceCallback`.
pub(super) type BeforeThrottleRedirectCallback =
    Box<dyn FnOnce(&dyn UrlLoaderThrottleDelegate, &mut RestartWithURLReset)>;

/// The state of one test throttle, shared with the test.
#[derive(Default)]
pub(super) struct ThrottleState {
    will_start_request_called: Cell<usize>,
    will_redirect_request_called: Cell<usize>,
    will_process_response_called: Cell<usize>,
    before_will_process_response_called: Cell<usize>,
    before_will_redirect_request_called: Cell<usize>,
    response_url: RefCell<Option<GURL>>,
    will_start_request_callback: RefCell<Option<ThrottleCallback>>,
    will_redirect_request_callback: RefCell<Option<ThrottleRedirectCallback>>,
    will_process_response_callback: RefCell<Option<ThrottleCallback>>,
    before_will_process_response_callback: RefCell<Option<BeforeThrottleCallback>>,
    before_will_redirect_request_callback: RefCell<Option<BeforeThrottleRedirectCallback>>,
    modify_url_in_will_start: RefCell<GURL>,
    /// The delegate that the loader set, as the loader gave it at the last call.
    delegate: RefCell<Option<Weak<dyn UrlLoaderThrottleDelegate>>>,
}

impl ThrottleState {
    pub(super) fn will_start_request_called(&self) -> usize {
        self.will_start_request_called.get()
    }

    pub(super) fn will_redirect_request_called(&self) -> usize {
        self.will_redirect_request_called.get()
    }

    pub(super) fn will_process_response_called(&self) -> usize {
        self.will_process_response_called.get()
    }

    pub(super) fn before_will_process_response_called(&self) -> usize {
        self.before_will_process_response_called.get()
    }

    pub(super) fn before_will_redirect_request_called(&self) -> usize {
        self.before_will_redirect_request_called.get()
    }

    pub(super) fn observed_response_url(&self) -> GURL {
        self.response_url
            .borrow()
            .clone()
            .expect("the throttle saw a response")
    }

    pub(super) fn set_will_start_request_callback(
        &self,
        callback: impl Fn(&dyn UrlLoaderThrottleDelegate, &mut bool) + 'static,
    ) {
        *self.will_start_request_callback.borrow_mut() = Some(Rc::new(callback));
    }

    pub(super) fn set_will_redirect_request_callback(
        &self,
        callback: impl FnOnce(&dyn UrlLoaderThrottleDelegate, &mut bool, &mut HttpRequestHeadersUpdateParams)
            + 'static,
    ) {
        *self.will_redirect_request_callback.borrow_mut() = Some(Box::new(callback));
    }

    pub(super) fn set_will_process_response_callback(
        &self,
        callback: impl Fn(&dyn UrlLoaderThrottleDelegate, &mut bool) + 'static,
    ) {
        *self.will_process_response_callback.borrow_mut() = Some(Rc::new(callback));
    }

    pub(super) fn set_before_will_process_response_callback(
        &self,
        callback: Option<BeforeThrottleCallback>,
    ) {
        *self.before_will_process_response_callback.borrow_mut() = callback;
    }

    pub(super) fn set_before_will_redirect_request_callback(
        &self,
        callback: impl FnOnce(&dyn UrlLoaderThrottleDelegate, &mut RestartWithURLReset) + 'static,
    ) {
        *self.before_will_redirect_request_callback.borrow_mut() = Some(Box::new(callback));
    }

    pub(super) fn set_modify_url_in_will_start(&self, url: GURL) {
        *self.modify_url_in_will_start.borrow_mut() = url;
    }

    /// `delegate()`: the delegate of the loader. It exists after the first
    /// call of the throttle.
    pub(super) fn delegate(&self) -> Rc<dyn UrlLoaderThrottleDelegate> {
        self.delegate
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .expect("the loader sets the delegate before it calls the throttle")
    }

    fn remember_delegate(&self, delegate: Option<Rc<dyn UrlLoaderThrottleDelegate>>) {
        *self.delegate.borrow_mut() = delegate.as_ref().map(Rc::downgrade);
    }
}

/// `TestURLLoaderThrottle`. The loader owns it, and the test holds its state.
pub(super) struct TestThrottle {
    base: URLLoaderThrottleBase,
    state: Rc<ThrottleState>,
}

impl TestThrottle {
    /// Makes a throttle and gives back its state, which the test keeps.
    pub(super) fn make() -> (Box<dyn URLLoaderThrottle>, Rc<ThrottleState>) {
        let state = Rc::new(ThrottleState::default());
        let throttle = TestThrottle {
            base: URLLoaderThrottleBase::new(),
            state: Rc::clone(&state),
        };
        (Box::new(throttle), state)
    }
}

impl URLLoaderThrottle for TestThrottle {
    fn base(&self) -> &URLLoaderThrottleBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut URLLoaderThrottleBase {
        &mut self.base
    }

    fn will_start_request(&mut self, request: &mut ResourceRequest, defer: &mut bool) {
        let state = Rc::clone(&self.state);
        state.remember_delegate(self.base.delegate());
        state
            .will_start_request_called
            .set(state.will_start_request_called.get() + 1);
        let modified = state.modify_url_in_will_start.borrow().clone();
        if !modified.is_empty() {
            request.url = modified;
        }
        let callback = state.will_start_request_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(&*state.delegate(), defer);
        }
    }

    fn will_redirect_request(
        &mut self,
        _redirect_info: &mut RedirectInfo,
        _response_head: &URLResponseHead,
        defer: &mut bool,
        headers_update_params: &mut HttpRequestHeadersUpdateParams,
    ) {
        let state = Rc::clone(&self.state);
        state.remember_delegate(self.base.delegate());
        state
            .will_redirect_request_called
            .set(state.will_redirect_request_called.get() + 1);
        let callback = state.will_redirect_request_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(&*state.delegate(), defer, headers_update_params);
        }
    }

    fn will_process_response(
        &mut self,
        response_url: &GURL,
        _response_head: &mut URLResponseHead,
        defer: &mut bool,
    ) {
        let state = Rc::clone(&self.state);
        state.remember_delegate(self.base.delegate());
        state
            .will_process_response_called
            .set(state.will_process_response_called.get() + 1);
        *state.response_url.borrow_mut() = Some(response_url.clone());
        let callback = state.will_process_response_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(&*state.delegate(), defer);
        }
    }

    fn before_will_process_response(
        &mut self,
        _response_url: &GURL,
        _response_head: &URLResponseHead,
        restart_with_url_reset: &mut RestartWithURLReset,
    ) {
        let state = Rc::clone(&self.state);
        state.remember_delegate(self.base.delegate());
        state
            .before_will_process_response_called
            .set(state.before_will_process_response_called.get() + 1);
        let callback = state.before_will_process_response_callback.borrow().clone();
        if let Some(callback) = callback {
            callback(&*state.delegate(), restart_with_url_reset);
        }
    }

    fn before_will_redirect_request(
        &mut self,
        _redirect_info: &RedirectInfo,
        _response_head: &URLResponseHead,
        restart_with_url_reset: &mut RestartWithURLReset,
    ) {
        let state = Rc::clone(&self.state);
        state.remember_delegate(self.base.delegate());
        state
            .before_will_redirect_request_called
            .set(state.before_will_redirect_request_called.get() + 1);
        let callback = state
            .before_will_redirect_request_callback
            .borrow_mut()
            .take();
        if let Some(callback) = callback {
            callback(&*state.delegate(), restart_with_url_reset);
        }
    }
}

/// The objects that the test and the callbacks of the test share: the loader
/// (`loader_`) and the throttle (`throttle_`, which is null once the loader is
/// reset).
#[derive(Default)]
pub(super) struct Shared {
    pub(super) loader: RefCell<Option<Rc<ThrottlingURLLoader>>>,
    pub(super) throttle: RefCell<Option<Weak<ThrottleState>>>,
}

/// `ThrottlingURLLoaderTest`.
pub(super) struct Fixture {
    pub(super) queue: TaskQueue,
    pub(super) env: Rc<FakeEnv>,
    pub(super) factory: Rc<FakeFactory>,
    pub(super) client: Rc<TestClient>,
    /// The throttles that the next loader takes (`throttles_`).
    pub(super) throttles: Vec<Box<dyn URLLoaderThrottle>>,
    pub(super) shared: Rc<Shared>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let queue = TaskQueue::default();
        let (throttle, state) = TestThrottle::make();
        let shared = Rc::new(Shared::default());
        *shared.throttle.borrow_mut() = Some(Rc::downgrade(&state));
        Fixture {
            env: Rc::new(FakeEnv {
                queue: queue.clone(),
            }),
            factory: Rc::new(FakeFactory::new()),
            client: Rc::new(TestClient::default()),
            throttles: vec![throttle],
            shared,
            queue,
        }
    }

    /// `throttle_`: the first throttle, which must still exist.
    pub(super) fn throttle(&self) -> Rc<ThrottleState> {
        self.shared
            .throttle
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .expect("the throttle exists")
    }

    /// `loader_`.
    pub(super) fn loader(&self) -> Rc<ThrottlingURLLoader> {
        self.shared
            .loader
            .borrow()
            .clone()
            .expect("the loader exists")
    }

    /// `CreateLoaderAndStart()`, with trusted params if any, then a flush.
    pub(super) fn create_loader_and_start(&mut self, trusted_params: Option<TrustedParams>) {
        let mut request = ResourceRequest {
            url: request_url(),
            trusted_params,
            ..ResourceRequest::default()
        };
        self.create_loader_and_start_request(&mut request);
        self.factory_flush();
    }

    /// `ThrottlingURLLoader::CreateLoaderAndStart()` with `request`, without a
    /// flush.
    pub(super) fn create_loader_and_start_request(&mut self, request: &mut ResourceRequest) {
        let throttles = std::mem::take(&mut self.throttles);
        let annotation = traffic_annotation();
        let loader = ThrottlingURLLoader::create_loader_and_start(
            self.env.clone() as Rc<dyn ThrottlingUrlLoaderEnv>,
            throttles,
            LoaderClient {
                client: Rc::downgrade(&self.client) as Weak<dyn URLLoaderClient>,
                client_receiver_delegate: None::<Weak<dyn ClientReceiverDelegate>>,
                traffic_annotation: &annotation,
            },
            StartArgs {
                factory: self.factory.clone() as Rc<dyn ThrottlingUrlLoaderFactory>,
                request_id: 0,
                options: 0,
                task_runner: self.queue.clone(),
                cors_exempt_header_list: None,
            },
            request,
        );
        *self.shared.loader.borrow_mut() = Some(Rc::new(loader));
    }

    /// `factory_.factory_remote().FlushForTesting()`.
    pub(super) fn factory_flush(&self) {
        self.queue.run_until_idle();
    }
}

/// `ResetLoader()` for a callback, which has the shared state only.
pub(super) fn reset_loader(shared: &Shared) {
    *shared.throttle.borrow_mut() = None;
    let loader = shared.loader.borrow_mut().take();
    drop(loader);
}

/// A throttle that the test keeps the state of, for the tests with several.
pub(super) fn add_throttle(fixture: &mut Fixture) -> Rc<ThrottleState> {
    let (throttle, state) = TestThrottle::make();
    fixture.throttles.push(throttle);
    state
}

/// Whether `throttle_` is not null.
pub(super) fn throttle_alive(shared: &Shared) -> bool {
    shared
        .throttle
        .borrow()
        .as_ref()
        .is_some_and(|weak| weak.strong_count() > 0)
}

/// `loader_.reset()`, which leaves `throttle_` as it is.
pub(super) fn destroy_loader(shared: &Shared) {
    let loader = shared.loader.borrow_mut().take();
    drop(loader);
}

/// A `BeforeThrottleCallback` for a callback that is set with `Some`.
pub(super) fn before_callback(
    callback: impl Fn(&dyn UrlLoaderThrottleDelegate, &mut RestartWithURLReset) + 'static,
) -> Option<BeforeThrottleCallback> {
    Some(Rc::new(callback))
}
