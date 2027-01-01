// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/url_loader_throttle.h`, with
//! the default bodies of `third_party/blink/common/loader/url_loader_throttle.cc`.

use chromium_mojom::bindings::{DataPipeConsumer, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;
use services_network_s6::resource_request::ResourceRequest;
use std::rc::Weak;
use url_s2::gurl::GURL;

/// `URLLoaderThrottle::Delegate`: lets a throttle resume or cancel the load.
///
/// The methods may run inside the throttle's own notification methods, or
/// later. The C++ keeps the delegate by raw pointer and guarantees that
/// throttles calling it are not destroyed synchronously. Here the delegate is
/// held by a [`Weak`], so the methods take `&self` and the implementation
/// keeps its state behind interior mutability.
pub trait UrlLoaderThrottleDelegate {
    /// Cancels the load with `error_code` and an optional reason.
    fn cancel_with_error(&self, error_code: i32, custom_reason: &str);

    /// Cancels the load with an error code and an extended reason code.
    fn cancel_with_extended_error(
        &self,
        error_code: i32,
        extended_reason_code: i32,
        custom_reason: &str,
    ) {
        let _ = (error_code, extended_reason_code, custom_reason);
    }

    /// Resumes a deferred load. A no-op if the load is not deferred or has
    /// already been canceled.
    fn resume(&self);

    /// Replaces the response head that is deferred to be sent.
    fn update_deferred_response_head(
        &self,
        new_response_head: Box<URLResponseHead>,
        body: DataPipeConsumer,
    ) {
        let _ = (new_response_head, body);
    }

    /// Replaces the URLLoader and URLLoaderClient endpoints of the loader.
    ///
    /// The C++ default logs NOTIMPLEMENTED() and does nothing.
    fn intercept_response(
        &self,
        new_loader: PendingRemote<dyn URLLoader>,
        new_client_receiver: PendingReceiver<dyn URLLoaderClient>,
        original_loader: &mut Option<PendingRemote<dyn URLLoader>>,
        original_client_receiver: &mut Option<PendingReceiver<dyn URLLoaderClient>>,
        body: &mut Option<DataPipeConsumer>,
    ) {
        let _ = (
            new_loader,
            new_client_receiver,
            original_loader,
            original_client_receiver,
            body,
        );
    }

    /// Called when the load restarted because of a Critical-CH header.
    fn did_restart_for_critical_client_hint(&self) {}
}

/// `URLLoaderThrottle::RestartWithURLReset`: a `bool` that the C++ wraps in a
/// `base::StrongAlias`. It is false by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestartWithURLReset(pub bool);

/// The state that every throttle has: the delegate (`URLLoaderThrottle::delegate_`).
#[derive(Default)]
pub struct URLLoaderThrottleBase {
    delegate: Option<Weak<dyn UrlLoaderThrottleDelegate>>,
}

impl URLLoaderThrottleBase {
    /// `URLLoaderThrottle()`, the protected constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `URLLoaderThrottle::set_delegate`. The delegate is held without
    /// ownership; `None` clears it.
    pub fn set_delegate(&mut self, delegate: Option<Weak<dyn UrlLoaderThrottleDelegate>>) {
        self.delegate = delegate;
    }

    /// The delegate, if it is set and still alive.
    pub fn delegate(&self) -> Option<std::rc::Rc<dyn UrlLoaderThrottleDelegate>> {
        self.delegate.as_ref().and_then(Weak::upgrade)
    }
}

/// `blink::URLLoaderThrottle`: a throttle that can defer or change a request.
///
/// Implementations implement [`base`](Self::base) and
/// [`base_mut`](Self::base_mut). Every other method has the default body of
/// the C++ class.
pub trait URLLoaderThrottle {
    /// The state of the throttle.
    fn base(&self) -> &URLLoaderThrottleBase;

    /// The state of the throttle, for updates.
    fn base_mut(&mut self) -> &mut URLLoaderThrottleBase;

    /// `DetachFromCurrentSequence()`. The C++ base class reaches NOTREACHED()
    /// here, so a throttle that is moved must override it.
    ///
    /// # Panics
    ///
    /// Panics in the default body, as the C++ NOTREACHED() ends the process.
    fn detach_from_current_sequence(&mut self) {
        panic!("URLLoaderThrottle::DetachFromCurrentSequence is not supported by this throttle");
    }

    /// `WillStartRequest()`: called once, before the request starts. The
    /// request may be changed here, but not later in the callback.
    fn will_start_request(&mut self, request: &mut ResourceRequest, defer: &mut bool) {
        let _ = (request, defer);
    }

    /// `NameForLoggingWillStartRequest()`: the histogram name for a deferral in
    /// `WillStartRequest()`, if there is one.
    fn name_for_logging_will_start_request(&self) -> Option<&'static str> {
        None
    }

    /// `WillRedirectRequest()`: called when the request was redirected.
    fn will_redirect_request(
        &mut self,
        redirect_info: &mut RedirectInfo,
        response_head: &URLResponseHead,
        defer: &mut bool,
        headers_update_params: &mut HttpRequestHeadersUpdateParams,
    ) {
        let _ = (redirect_info, response_head, defer, headers_update_params);
    }

    /// `WillProcessResponse()`: called when the response headers are available.
    fn will_process_response(
        &mut self,
        response_url: &GURL,
        response_head: &mut URLResponseHead,
        defer: &mut bool,
    ) {
        let _ = (response_url, response_head, defer);
    }

    /// `NameForLoggingWillProcessResponse()`.
    fn name_for_logging_will_process_response(&self) -> Option<&'static str> {
        None
    }

    /// `BeforeWillProcessResponse()`: may ask for a restart with the original
    /// URL before `WillProcessResponse()` runs.
    fn before_will_process_response(
        &mut self,
        response_url: &GURL,
        response_head: &URLResponseHead,
        restart_with_url_reset: &mut RestartWithURLReset,
    ) {
        let _ = (response_url, response_head, restart_with_url_reset);
    }

    /// `BeforeWillRedirectRequest()`: may ask for a restart with the original
    /// URL before `WillRedirectRequest()` runs.
    fn before_will_redirect_request(
        &mut self,
        redirect_info: &RedirectInfo,
        response_head: &URLResponseHead,
        restart_with_url_reset: &mut RestartWithURLReset,
    ) {
        let _ = (redirect_info, response_head, restart_with_url_reset);
    }

    /// `WillOnCompleteWithError()`: called when the status has a non-OK error.
    fn will_on_complete_with_error(&mut self, status: &URLLoaderCompletionStatus) {
        let _ = status;
    }
}
