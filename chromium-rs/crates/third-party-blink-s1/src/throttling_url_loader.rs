// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/throttling_url_loader.h` and
//! `third_party/blink/common/loader/throttling_url_loader.cc`.
//!
//! [`ThrottlingURLLoader`] wraps a URL loader and a client. It applies a list
//! of [`URLLoaderThrottle`]s, which may defer, resume, restart or cancel the
//! load. If the mojo connection to the client fails, the load is canceled with
//! `net::ERR_ABORTED`.
//!
//! The handle owns the loader state through an `Rc`. The throttles, the client
//! receiver and the delegates hold weak references. After each throttle call
//! the loader checks whether its handle still exists, as the C++
//! `weak_factory_` checks do, and returns if the handle was dropped.
//!
//! The calls that this crate cannot make itself are in two traits:
//! [`ThrottlingUrlLoaderEnv`] (the clock, redirect computation and UMA
//! histograms) and [`ThrottlingUrlLoaderFactory`] (`CreateLoaderAndStart()` of
//! the shared URL loader factory). The caller implements them.

use std::cell::{Cell, RefCell, RefMut};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, NativeValue, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::mojo::public::mojom::base::big_buffer::BigBuffer;
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders as MojomHttpRequestHeaders,
    HttpRequestHeadersUpdateParams as MojomHttpRequestHeadersUpdateParams,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority as MojomRequestPriority;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies as MojomSiteForCookies;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use net_base_s2::net_error_list::ERR_ABORTED;
use net_base_s2::request_priority::RequestPriority;
use net_extras_s1::redirect_info::{FirstPartyURLPolicy, RedirectInfo, RedirectRequest};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use crate::url_loader_throttle::{
    RestartWithURLReset, URLLoaderThrottle, UrlLoaderThrottleDelegate,
};

/// `ThrottlingURLLoader::kFollowRedirectReason`: the reason used when the
/// loader is reset to follow a redirect.
///
/// The Rust mojo bindings do not send a disconnect reason, so the reason is
/// not sent to the peer. The loader still drops the URL loader at the same
/// point as the C++ `ResetWithReason()`.
pub const FOLLOW_REDIRECT_REASON: &str = "FollowRedirect";

/// `net::HTTP_TEMPORARY_REDIRECT`.
const HTTP_TEMPORARY_REDIRECT: i32 = 307;

/// `net::OK`.
const OK: i32 = 0;

/// `ThrottlingURLLoader::ClientReceiverDelegate`: overrides some of the
/// handling of the `URLLoaderClient` calls that the loader receives.
///
/// The stages that are not in this trait (`OnTransferSizeUpdated()`,
/// `OnReceiveEarlyHints()`, `OnUploadProgress()`) keep the default behaviour
/// of the loader.
pub trait ClientReceiverDelegate {
    /// Called at the end of `OnReceiveRedirect()`, instead of forwarding the
    /// redirect to the client.
    fn end_receive_redirect(
        &self,
        redirect_info: &RedirectInfo,
        response_head: Box<URLResponseHead>,
    );

    /// Called at the start of `OnReceiveResponse()`. It replaces the whole
    /// behaviour of that method.
    fn on_receive_response(
        &self,
        response_head: Box<URLResponseHead>,
        body: DataPipeConsumer,
        cached_metadata: Option<BigBuffer>,
    );

    /// Called at the start of `OnComplete()`. It replaces the whole behaviour
    /// of that method.
    fn on_complete(&self, status: &URLLoaderCompletionStatus);

    /// Called when a loading stage is canceled by throttles or by a mojo
    /// disconnection. `status` is built by the loader.
    fn cancel_with_status(&self, status: &URLLoaderCompletionStatus);
}

/// The calls that the loader makes on its environment, which this crate does
/// not provide. The caller implements them with the redirect code of
/// `net/url_request`, with its clock and with its UMA recorder.
pub trait ThrottlingUrlLoaderEnv: Clock {
    /// `net::RedirectInfo::ComputeRedirectInfo`.
    fn compute_redirect_info(&self, request: &RedirectRequest<'_>) -> RedirectInfo;

    /// `net::RedirectUtil::UpdateHttpRequest` with no removed or modified
    /// headers. It updates `request_headers` and returns `should_clear_upload`.
    fn update_http_request(
        &self,
        original_url: &GURL,
        original_method: &str,
        redirect_info: &RedirectInfo,
        request_headers: &mut HttpRequestHeaders,
    ) -> bool;

    /// The mojom form of the site for cookies of a request, for
    /// `compute_redirect_info`.
    fn site_for_cookies_to_mojom(
        &self,
        site: &net_cookies_s2::site_for_cookies::SiteForCookies,
    ) -> MojomSiteForCookies;

    /// `ResourceRequest::UpdateOnRedirect`.
    fn update_on_redirect(&self, request: &mut ResourceRequest, redirect_info: &RedirectInfo);

    /// The response headers of a synthesized redirect. `header_text` is the
    /// block that the C++ builds before `HttpUtil::AssembleRawHeaders`, with
    /// lines separated by `\n`.
    fn response_headers_for_internal_redirect(&self, header_text: &str)
        -> MojomHttpResponseHeaders;

    /// `base::UmaHistogramTimes`.
    fn record_histogram_times(&self, name: &str, delta: TimeDelta);

    /// `base::UmaHistogramBoolean`.
    fn record_histogram_boolean(&self, name: &str, sample: bool);

    /// `network::RecordOnTransferSizeUpdatedUMA` for the throttling loader.
    fn record_on_transfer_size_updated(&self);
}

/// The factory of the URL loader, which the loader calls with the
/// `CreateLoaderAndStart()` arguments. The caller implements it over its
/// `SharedURLLoaderFactory`, and converts `request` to the mojom form.
pub trait ThrottlingUrlLoaderFactory {
    /// `CreateLoaderAndStart()`.
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: &ResourceRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    );
}

/// `ThrottlingURLLoader::DeferredStage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferredStage {
    None,
    Start,
    Redirect,
    Response,
}

/// `ThrottlingURLLoader::StartInfo`: what the loader needs to start or restart
/// the request.
struct StartInfo {
    url_loader_factory: Rc<dyn ThrottlingUrlLoaderFactory>,
    request_id: i32,
    options: u32,
    url_request: ResourceRequest,
    task_runner: TaskQueue,
}

/// `ThrottlingURLLoader::ResponseInfo`: a response that is deferred.
struct ResponseInfo {
    response_head: Box<URLResponseHead>,
}

/// `ThrottlingURLLoader::RedirectInfo`: a redirect that is deferred.
struct DeferredRedirect {
    redirect_info: RedirectInfo,
    response_head: Box<URLResponseHead>,
}

/// `ThrottlingURLLoader::PriorityInfo`: a priority set while the request is
/// deferred.
#[derive(Clone, Copy)]
struct PriorityInfo {
    priority: RequestPriority,
    intra_priority_value: i32,
}

/// The messages of `URLLoaderClient` that the loader receives. They are held
/// while the receiver is paused.
enum ClientMessage {
    EarlyHints(EarlyHints),
    Response {
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    },
    Redirect {
        redirect_info: URLRequestRedirectInfo,
        head: URLResponseHead,
    },
    UploadProgress {
        current_position: i64,
        total_size: i64,
        ack_callback: Box<dyn FnOnce()>,
    },
    TransferSizeUpdated(i32),
    Complete(URLLoaderCompletionStatus),
}

impl ClientMessage {
    /// Calls the `URLLoaderClient` method of this message on `client`.
    fn deliver_to(self, client: &dyn URLLoaderClient) {
        match self {
            ClientMessage::EarlyHints(early_hints) => client.on_receive_early_hints(early_hints),
            ClientMessage::Response {
                head,
                body,
                cached_metadata,
            } => client.on_receive_response(head, body, cached_metadata),
            ClientMessage::Redirect {
                redirect_info,
                head,
            } => client.on_receive_redirect(redirect_info, head),
            ClientMessage::UploadProgress {
                current_position,
                total_size,
                ack_callback,
            } => client.on_upload_progress(current_position, total_size, ack_callback),
            ClientMessage::TransferSizeUpdated(diff) => client.on_transfer_size_updated(diff),
            ClientMessage::Complete(status) => client.on_complete(status),
        }
    }
}

/// The target of the `mojo::Receiver<URLLoaderClient>` that the loader binds.
///
/// The chromium-mojom receiver cannot pause, so this target holds the messages
/// while it is paused, and delivers them in order on resume. After the
/// receiver is unbound, the target passes the messages on to the endpoint that
/// the caller took, so that the peer stays connected to that endpoint.
struct ClientTarget {
    loader: Weak<Inner>,
    state: RefCell<ClientTargetState>,
}

#[derive(Default)]
struct ClientTargetState {
    paused: bool,
    unbound: bool,
    held: VecDeque<ClientMessage>,
    forward: Option<Remote<dyn URLLoaderClient>>,
}

impl ClientTarget {
    fn new(loader: Weak<Inner>) -> Rc<Self> {
        Rc::new(ClientTarget {
            loader,
            state: RefCell::new(ClientTargetState::default()),
        })
    }

    /// Delivers `message`, or holds it while the receiver is paused. A message
    /// also waits behind the held ones after a resume, until they are delivered,
    /// so that the order of the messages is kept.
    fn deliver(&self, message: ClientMessage) {
        {
            let mut state = self.state.borrow_mut();
            if state.paused || !state.held.is_empty() {
                state.held.push_back(message);
                return;
            }
        }
        self.dispatch(message);
    }

    fn dispatch(&self, message: ClientMessage) {
        {
            let state = self.state.borrow();
            if let Some(forward) = state.forward.as_ref() {
                forward.call(move |client| message.deliver_to(client));
                return;
            }
        }
        let Some(loader) = self.loader.upgrade() else {
            return;
        };
        Inner::dispatch_client_message(&loader, message);
    }

    /// `mojo::Receiver::Pause()`.
    fn pause(&self) {
        self.state.borrow_mut().paused = true;
    }

    /// `mojo::Receiver::Resume()`. The held messages are dispatched later, in a
    /// task of the loader's queue, as mojo does. The caller has finished its
    /// own work by then, so a held `OnComplete()` comes after a response that
    /// the caller forwards.
    fn resume(this: &Rc<Self>) {
        let held = {
            let mut state = this.state.borrow_mut();
            state.paused = false;
            !state.held.is_empty()
        };
        if !held {
            return;
        }
        let Some(loader) = this.loader.upgrade() else {
            this.drain();
            return;
        };
        let target = Rc::clone(this);
        Inner::queue(&loader).post(move || target.drain());
    }

    /// Dispatches the held messages in order, and stops if one of them pauses
    /// the receiver.
    fn drain(&self) {
        loop {
            let message = {
                let mut state = self.state.borrow_mut();
                if state.paused {
                    break;
                }
                match state.held.pop_front() {
                    Some(message) => message,
                    None => break,
                }
            };
            self.dispatch(message);
        }
    }

    /// Passes the messages on to `forward` from now on.
    fn unbind(&self, forward: Remote<dyn URLLoaderClient>) {
        let mut state = self.state.borrow_mut();
        state.unbound = true;
        state.forward = Some(forward);
    }

    fn is_unbound(&self) -> bool {
        self.state.borrow().unbound
    }
}

impl URLLoaderClient for ClientTarget {
    fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        self.deliver(ClientMessage::EarlyHints(early_hints));
    }

    fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        self.deliver(ClientMessage::Response {
            head,
            body,
            cached_metadata,
        });
    }

    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        self.deliver(ClientMessage::Redirect {
            redirect_info,
            head,
        });
    }

    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        self.deliver(ClientMessage::UploadProgress {
            current_position,
            total_size,
            ack_callback: callback,
        });
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.deliver(ClientMessage::TransferSizeUpdated(transfer_size_diff));
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        self.deliver(ClientMessage::Complete(status));
    }
}

/// `ThrottlingURLLoader::ForwardingThrottleDelegate`: the delegate that one
/// throttle calls. It forwards the calls to the loader while the loader exists.
struct ForwardingThrottleDelegate {
    /// Cleared by `detach()`, as the C++ `loader_ = nullptr`.
    loader: RefCell<Option<Weak<Inner>>>,
    /// The index of the throttle in `Inner::throttles`.
    throttle_index: usize,
}

impl ForwardingThrottleDelegate {
    /// `Detach()`: the delegate stops forwarding to the loader.
    fn detach(&self) {
        let loader = self.loader.borrow_mut().take();
        drop(loader);
    }

    /// The loader, if it still exists and its handle is alive, for one
    /// delegate call.
    fn live_loader(&self) -> Option<DelegateCall> {
        let weak = self.loader.borrow().clone()?;
        weak.upgrade()
            .filter(|loader| loader.handle_alive.get())
            .map(DelegateCall::new)
    }
}

impl UrlLoaderThrottleDelegate for ForwardingThrottleDelegate {
    fn cancel_with_error(&self, error_code: i32, custom_reason: &str) {
        self.cancel_with_extended_error(error_code, 0, custom_reason);
    }

    fn cancel_with_extended_error(
        &self,
        error_code: i32,
        extended_reason_code: i32,
        custom_reason: &str,
    ) {
        if let Some(call) = self.live_loader() {
            Inner::cancel_with_extended_error(
                call.loader(),
                error_code,
                extended_reason_code,
                custom_reason,
            );
        }
    }

    fn resume(&self) {
        if let Some(call) = self.live_loader() {
            Inner::stop_deferring_for_throttle(call.loader(), self.throttle_index);
        }
    }

    fn update_deferred_response_head(
        &self,
        new_response_head: Box<URLResponseHead>,
        body: DataPipeConsumer,
    ) {
        if let Some(call) = self.live_loader() {
            Inner::update_deferred_response_head(call.loader(), new_response_head, body);
        }
    }

    fn intercept_response(
        &self,
        new_loader: PendingRemote<dyn URLLoader>,
        new_client_receiver: PendingReceiver<dyn URLLoaderClient>,
        original_loader: &mut Option<PendingRemote<dyn URLLoader>>,
        original_client_receiver: &mut Option<PendingReceiver<dyn URLLoaderClient>>,
        body: &mut Option<DataPipeConsumer>,
    ) {
        if let Some(call) = self.live_loader() {
            Inner::intercept_response(
                call.loader(),
                new_loader,
                new_client_receiver,
                original_loader,
                original_client_receiver,
                body,
            );
        }
    }

    fn did_restart_for_critical_client_hint(&self) {
        if let Some(call) = self.live_loader() {
            let ticks = call.loader().env.now_ticks();
            call.loader().st().critical_ch_restart_time = ticks;
        }
    }
}

/// One throttle and its delegate (`ThrottlingURLLoader::ThrottleEntry`).
struct ThrottleEntry {
    throttle: Rc<RefCell<Box<dyn URLLoaderThrottle>>>,
    /// Owned here, as the C++ `unique_ptr` owns it. The throttle refers to it
    /// by a weak reference.
    delegate: Rc<ForwardingThrottleDelegate>,
}

impl Drop for ThrottleEntry {
    fn drop(&mut self) {
        let _ = &self.delegate;
        // The throttle must not use the delegate after this. A throttle that
        // is running now cannot be borrowed, and it is not released here.
        if let Ok(mut throttle) = self.throttle.try_borrow_mut() {
            throttle.base_mut().set_delegate(None);
        }
    }
}

/// The state of a loader that changes while it runs.
struct State {
    deferred_stage: DeferredStage,
    loader_completed: bool,
    /// The throttles that defer the request, with the time each started to.
    deferring_throttles: BTreeMap<usize, Time>,
    url_loader: Option<Remote<dyn URLLoader>>,
    client_receiver: Option<Receiver<dyn URLLoaderClient>>,
    client_target: Option<Rc<ClientTarget>>,
    /// Receivers that were unbound. They stay alive, because the target passes
    /// their messages on to the endpoint that the caller took.
    retired_client_receivers: Vec<Receiver<dyn URLLoaderClient>>,
    start_info: Option<Box<StartInfo>>,
    response_info: Option<Box<ResponseInfo>>,
    body: Option<DataPipeConsumer>,
    cached_metadata: Option<Vec<u8>>,
    redirect_info: Option<Box<DeferredRedirect>>,
    priority_info: Option<PriorityInfo>,
    /// Set if a throttle changed the URL in `WillStartRequest()`, or if
    /// `RestartWithURLReset` was requested. Empty when unset.
    throttle_will_start_redirect_url: GURL,
    /// Set if a throttle changed the URL in `WillRedirectRequest()`. Empty when
    /// unset.
    throttle_will_redirect_redirect_url: GURL,
    /// The first URL seen by the throttles.
    original_url: GURL,
    /// The latest request URL, from which a response is expected.
    response_url: GURL,
    /// Whether the response was forwarded to the client. It is forwarded at
    /// most once.
    has_forwarded_response: bool,
    headers_update_params: HttpRequestHeadersUpdateParams,
    critical_ch_restart_time: TimeTicks,
}

/// The shared state of one [`ThrottlingURLLoader`].
struct Inner {
    env: Rc<dyn ThrottlingUrlLoaderEnv>,
    /// Set to false when the handle is dropped.
    handle_alive: Cell<bool>,
    /// How many delegate calls of the throttles are running, as the C++
    /// `inside_delegate_calls_`.
    delegate_calls: Cell<u32>,
    /// The throttles. The list does not change after the loader is created.
    throttles: Vec<ThrottleEntry>,
    /// The client that the loader forwards to. The caller keeps it alive.
    forwarding_client: Weak<dyn URLLoaderClient>,
    client_receiver_delegate: Option<Weak<dyn ClientReceiverDelegate>>,
    traffic_annotation: NetworkTrafficAnnotationTag,
    state: RefCell<State>,
}

/// What the loader takes from its client when it is created.
pub struct LoaderClient<'a> {
    /// The client. The caller keeps it alive while the loader exists.
    pub client: Weak<dyn URLLoaderClient>,
    /// The delegate that replaces parts of the client handling, if any.
    pub client_receiver_delegate: Option<Weak<dyn ClientReceiverDelegate>>,
    /// The traffic annotation of the request.
    pub traffic_annotation: &'a NetworkTrafficAnnotationTag,
}

/// The arguments of `Start()` that the loader keeps for the request.
pub struct StartArgs {
    /// The factory that creates the URL loader.
    pub factory: Rc<dyn ThrottlingUrlLoaderFactory>,
    /// `request_id` of `CreateLoaderAndStart()`.
    pub request_id: i32,
    /// `options` of `CreateLoaderAndStart()`.
    pub options: u32,
    /// The sequence that the pipes are bound on.
    pub task_runner: TaskQueue,
    /// The header names that are exempt from CORS, if the browser sent them.
    /// The C++ class reads them only in a `DCHECK_IS_ON()` check, which is not
    /// ported.
    pub cors_exempt_header_list: Option<Vec<String>>,
}

/// `ThrottlingURLLoader`: a URL loader that applies throttles.
///
/// The handle owns the loader. Dropping it closes the URL loader and the client
/// receiver, as the C++ destructor does. The throttles are released when the
/// last reference to the loader state is released, which is at the end of a
/// call that is still running, if the handle is dropped during that call.
pub struct ThrottlingURLLoader {
    inner: Rc<Inner>,
}

/// An endpoint for a pipe that is not connected, as an invalid C++ handle.
fn closed_pending_remote<T: ?Sized + 'static>(queue: &TaskQueue) -> PendingRemote<T> {
    let (remote, receiver) = bindings::pipe::<T>(queue);
    drop(receiver);
    remote
}

/// A receiver of a pipe whose peer is closed, as an invalid C++ handle.
fn closed_pending_receiver<T: ?Sized + 'static>(queue: &TaskQueue) -> PendingReceiver<T> {
    let (remote, receiver) = bindings::pipe::<T>(queue);
    drop(remote);
    receiver
}

/// A data pipe with no producer, which reads as closed. The C++ passes an
/// invalid handle where the body is absent.
fn closed_body() -> DataPipeConsumer {
    let (producer, consumer) = bindings::data_pipe(1);
    drop(producer);
    consumer
}

/// Converts the header update to the mojom form. `None` if a name or a value
/// cannot be a mojom string. The C++ mojo serialization rejects such a message.
fn to_mojom_header_update(
    params: &HttpRequestHeadersUpdateParams,
) -> Option<MojomHttpRequestHeadersUpdateParams> {
    let mut removed_headers = Vec::with_capacity(params.removed_headers.len());
    for name in &params.removed_headers {
        removed_headers.push(String::from_utf8(name.clone()).ok()?);
    }
    Some(MojomHttpRequestHeadersUpdateParams {
        removed_headers,
        modified_headers: to_mojom_headers(&params.modified_headers)?,
        modified_cors_exempt_headers: to_mojom_headers(&params.modified_cors_exempt_headers)?,
    })
}

fn to_mojom_headers(headers: &HttpRequestHeaders) -> Option<MojomHttpRequestHeaders> {
    let mut pairs = Vec::with_capacity(headers.get_header_vector().len());
    for pair in headers.get_header_vector() {
        pairs.push(HttpRequestHeaderKeyValuePair {
            key: String::from_utf8(pair.key.clone()).ok()?,
            value: pair.value.clone(),
        });
    }
    Some(MojomHttpRequestHeaders { headers: pairs })
}

fn to_mojom_priority(priority: RequestPriority) -> MojomRequestPriority {
    match priority {
        RequestPriority::Throttled => MojomRequestPriority::kThrottled,
        RequestPriority::Idle => MojomRequestPriority::kIdle,
        RequestPriority::Lowest => MojomRequestPriority::kLowest,
        RequestPriority::Low => MojomRequestPriority::kLow,
        RequestPriority::Medium => MojomRequestPriority::kMedium,
        RequestPriority::Highest => MojomRequestPriority::kHighest,
    }
}

fn to_mojom_url(url: &GURL) -> Option<MojomUrl> {
    let spec = std::str::from_utf8(url.spec()).ok()?;
    Some(MojomUrl {
        url: spec.to_owned(),
    })
}

fn to_mojom_traffic_annotation(
    tag: &NetworkTrafficAnnotationTag,
) -> MutableNetworkTrafficAnnotationTag {
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// The endpoints that are dropped when the loader is reset. They are released
/// after the state borrow ends, since dropping them can run code.
struct Released {
    url_loader: Option<Remote<dyn URLLoader>>,
    client_receiver: Option<Receiver<dyn URLLoaderClient>>,
    client_target: Option<Rc<ClientTarget>>,
}

impl Inner {
    fn st(&self) -> RefMut<'_, State> {
        self.state.borrow_mut()
    }

    /// Whether the handle still exists. The loader stops after a call that
    /// destroyed it.
    fn is_alive(this: &Rc<Self>) -> bool {
        this.handle_alive.get()
    }

    fn queue(this: &Rc<Self>) -> TaskQueue {
        match this.st().start_info.as_ref() {
            Some(start_info) => start_info.task_runner.clone(),
            None => TaskQueue::default(),
        }
    }

    /// Takes the endpoints of the loader out of its state.
    fn take_endpoints(this: &Rc<Self>) -> Released {
        let mut st = this.st();
        Released {
            url_loader: st.url_loader.take(),
            client_receiver: st.client_receiver.take(),
            client_target: st.client_target.take(),
        }
    }

    /// Binds the client receiver to `target` and sets its disconnect handler.
    fn bind_client_receiver(
        this: &Rc<Self>,
        receiver: Receiver<dyn URLLoaderClient>,
        target: Rc<ClientTarget>,
    ) {
        let target_weak = Rc::downgrade(&target);
        let loader_weak = Rc::downgrade(this);
        receiver.set_disconnect_handler(move || {
            // A receiver that was unbound has no disconnect handler in C++.
            let unbound = match target_weak.upgrade() {
                Some(target) => target.is_unbound(),
                None => false,
            };
            if unbound {
                return;
            }
            if let Some(loader) = loader_weak.upgrade() {
                Inner::on_client_connection_error(&loader);
            }
        });
        let mut st = this.st();
        st.client_target = Some(target);
        st.client_receiver = Some(receiver);
    }

    /// `Start()`: runs the throttles on the request, and starts it if none
    /// defers it.
    fn start(
        this: &Rc<Self>,
        factory: Rc<dyn ThrottlingUrlLoaderFactory>,
        request_id: i32,
        options: u32,
        url_request: &mut ResourceRequest,
        task_runner: TaskQueue,
    ) {
        let mut deferred = false;
        if !this.throttles.is_empty() {
            this.st().original_url = url_request.url.clone();
            for index in 0..this.throttles.len() {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                let mut throttle_deferred = false;
                let start = this.env.now();
                throttle
                    .borrow_mut()
                    .will_start_request(url_request, &mut throttle_deferred);
                if !Self::is_alive(this) {
                    return;
                }
                Self::record_execution_time(this, "WillStartRequest", start);

                let original_url = this.st().original_url.clone();
                if original_url != url_request.url {
                    debug_assert!(
                        this.st().throttle_will_start_redirect_url.is_empty(),
                        "ThrottlingURLLoader doesn't support multiple throttles changing the URL."
                    );
                    if original_url.scheme_is_http_or_https()
                        && !url_request.url.scheme_is_http_or_https()
                    {
                        panic!(
                            "A URLLoaderThrottle can't redirect from http(s) to a non http(s) scheme."
                        );
                    }
                    this.st().throttle_will_start_redirect_url = url_request.url.clone();
                    // Restore the original URL, so that all throttles see the
                    // same original URL.
                    url_request.url = original_url;
                }
                if !Self::handle_throttle_result(
                    this,
                    index,
                    throttle_deferred,
                    Some(&mut deferred),
                ) {
                    return;
                }
            }
        }

        let url_request_copy = url_request.copy_with(&task_runner);
        this.st().start_info = Some(Box::new(StartInfo {
            url_loader_factory: factory,
            request_id,
            options,
            url_request: url_request_copy,
            task_runner,
        }));

        if deferred {
            this.st().deferred_stage = DeferredStage::Start;
        } else {
            Self::start_now(this);
        }
    }

    /// `StartNow()`: starts the request. If a throttle set a new URL, the
    /// request starts with a synthesized redirect to that URL.
    fn start_now(this: &Rc<Self>) {
        let redirect_url = this.st().throttle_will_start_redirect_url.clone();
        if !redirect_url.is_empty() {
            Self::start_synthesized_redirect(this, &redirect_url);
            return;
        }

        let (factory, request_id, options, task_runner, request) = {
            let mut st = this.st();
            let Some(start_info) = st.start_info.as_mut() else {
                return;
            };
            let queue = start_info.task_runner.clone();
            let request = start_info.url_request.copy_with(&queue);
            (
                Rc::clone(&start_info.url_loader_factory),
                start_info.request_id,
                start_info.options,
                queue,
                request,
            )
        };
        if request.keepalive {
            this.env
                .record_histogram_boolean("FetchKeepAlive.Renderer.Total.Started", true);
        }

        let (url_pending_remote, url_pending_receiver) =
            bindings::pipe::<dyn URLLoader>(&task_runner);
        let (client_pending_remote, client_pending_receiver) =
            bindings::pipe::<dyn URLLoaderClient>(&task_runner);
        let target = ClientTarget::new(Rc::downgrade(this));
        let target_dyn: Rc<dyn URLLoaderClient> = Rc::clone(&target) as Rc<dyn URLLoaderClient>;
        let client_receiver = client_pending_receiver.bind(target_dyn);
        {
            let mut st = this.st();
            st.url_loader = Some(url_pending_remote.bind());
        }
        Self::bind_client_receiver(this, client_receiver, target);

        factory.create_loader_and_start(
            url_pending_receiver,
            request_id,
            options,
            &request,
            client_pending_remote,
            to_mojom_traffic_annotation(&this.traffic_annotation),
        );

        // The priority set while the request was deferred is sent now.
        let priority_info = this.st().priority_info.take();
        if let Some(priority_info) = priority_info {
            Self::send_priority(
                this,
                priority_info.priority,
                priority_info.intra_priority_value,
            );
        }

        // Initialize with the request URL. It may change on redirects.
        this.st().response_url = request.url.clone();
    }

    /// The synthesized redirect for a URL that a throttle set. Nothing is sent
    /// to the network, and the redirect is delivered to the loader in a task.
    fn start_synthesized_redirect(this: &Rc<Self>, redirect_url: &GURL) {
        let (
            method,
            url,
            site_for_cookies,
            policy,
            referrer_policy,
            referrer,
            initiator,
            task_runner,
        ) = {
            let st = this.st();
            let Some(start_info) = st.start_info.as_ref() else {
                return;
            };
            let request = &start_info.url_request;
            let policy = if request.update_first_party_url_on_redirect {
                FirstPartyURLPolicy::UpdateUrlOnRedirect
            } else {
                FirstPartyURLPolicy::NeverChangeUrl
            };
            (
                request.method.clone(),
                request.url.clone(),
                request.site_for_cookies.clone(),
                policy,
                request.referrer_policy,
                request.referrer.spec().to_vec(),
                request.request_initiator.clone(),
                start_info.task_runner.clone(),
            )
        };
        let Ok(method) = String::from_utf8(method) else {
            Self::cancel_with_extended_error(this, ERR_ABORTED, 0, "");
            return;
        };

        let mojom_site_for_cookies = this.env.site_for_cookies_to_mojom(&site_for_cookies);
        let request = RedirectRequest {
            original_method: &method,
            original_url: &url,
            original_site_for_cookies: &mojom_site_for_cookies,
            original_first_party_url_policy: policy,
            original_referrer_policy: referrer_policy,
            original_referrer: &referrer,
            original_initiator: initiator.as_ref(),
            // Status 307 keeps the method, so POST requests work.
            http_status_code: HTTP_TEMPORARY_REDIRECT,
            new_location: redirect_url,
            referrer_policy_header: None,
            insecure_scheme_was_upgraded: false,
            copy_fragment: false,
            is_signed_exchange_fallback_redirect: false,
        };
        let mut redirect_info = this.env.compute_redirect_info(&request);

        // Set the Critical-CH restart information, and clear it for the next
        // redirect.
        {
            let mut st = this.st();
            redirect_info.critical_ch_restart_time = st.critical_ch_restart_time;
            st.critical_ch_restart_time = TimeTicks::default();
        }

        let mut headers = match this.st().start_info.as_ref() {
            Some(start_info) => start_info.url_request.headers.clone(),
            None => return,
        };
        let should_clear_upload =
            this.env
                .update_http_request(&url, &method, &redirect_info, &mut headers);
        {
            let mut st = this.st();
            let Some(start_info) = st.start_info.as_mut() else {
                return;
            };
            start_info.url_request.headers = headers;
            if should_clear_upload {
                start_info.url_request.request_body = None;
            }
            // Set the new URL in the request, so that it is the URL that is
            // requested.
            start_info.url_request.url = redirect_url.clone();
        }

        let Ok(spec) = std::str::from_utf8(redirect_url.spec()) else {
            Self::cancel_with_extended_error(this, ERR_ABORTED, 0, "");
            return;
        };
        let header_text = format!(
            "HTTP/1.1 {} Internal Redirect\nLocation: {}",
            HTTP_TEMPORARY_REDIRECT, spec
        );
        let response_head = URLResponseHead {
            headers: Some(
                this.env
                    .response_headers_for_internal_redirect(&header_text),
            ),
            encoded_data_length: header_text.len() as i64,
            ..URLResponseHead::default()
        };

        let weak = Rc::downgrade(this);
        let _ = task_runner.post(move || {
            if let Some(loader) = weak.upgrade() {
                Inner::on_receive_redirect(&loader, redirect_info, response_head);
            }
        });
    }

    /// `RestartWithURLResetNow()`: drops the URL loader and the client receiver,
    /// and starts the request again with the original URL.
    fn restart_with_url_reset_now(this: &Rc<Self>) {
        let released = Self::take_endpoints(this);
        drop(released);
        {
            let mut st = this.st();
            st.throttle_will_start_redirect_url = st.original_url.clone();
        }
        Self::start_now(this);
    }

    fn record_execution_time(this: &Rc<Self>, stage: &str, start: Time) {
        Self::record_histogram(this, stage, start, "ExecutionTime");
    }

    fn record_histogram(this: &Rc<Self>, stage: &str, start: Time, metric_type: &str) {
        let delta = this.env.now() - start;
        this.env.record_histogram_times(
            &format!("Net.URLLoaderThrottle{metric_type}.{stage}"),
            delta,
        );
    }

    /// `RecordDeferTimeHistogram()`: the defer time of the stage, and the defer
    /// time of the throttle, if it has a name.
    fn record_defer_time(this: &Rc<Self>, stage: &str, start: Time, throttle_name: Option<&str>) {
        Self::record_histogram(this, stage, start, "DeferTime");
        if let Some(throttle_name) = throttle_name {
            let name = format!("{stage}.{throttle_name}");
            Self::record_histogram(this, &name, start, "DeferTime");
        }
    }

    /// `GetStageNameForHistogram()`.
    fn stage_name(stage: DeferredStage) -> &'static str {
        match stage {
            DeferredStage::Start => "WillStartRequest",
            DeferredStage::Redirect => "WillRedirectRequest",
            DeferredStage::Response => "WillProcessResponse",
            DeferredStage::None => {
                panic!("GetStageNameForHistogram(DEFERRED_NONE) is NOTREACHED()")
            }
        }
    }

    /// `HandleThrottleResult()`: returns `false` if the loader was completed.
    /// If the throttle deferred the request, records it and sets
    /// `should_defer`.
    fn handle_throttle_result(
        this: &Rc<Self>,
        index: usize,
        throttle_deferred: bool,
        should_defer: Option<&mut bool>,
    ) -> bool {
        let now = this.env.now();
        let mut st = this.st();
        if st.loader_completed {
            return false;
        }
        if throttle_deferred {
            if let Some(should_defer) = should_defer {
                *should_defer = true;
            }
            st.deferring_throttles.insert(index, now);
        }
        true
    }

    /// `StopDeferringForThrottle()`: resumes the request once no throttle
    /// defers it.
    fn stop_deferring_for_throttle(this: &Rc<Self>, index: usize) {
        let (start, stage) = {
            let st = this.st();
            match st.deferring_throttles.get(&index) {
                Some(start) => (*start, st.deferred_stage),
                None => return,
            }
        };
        if stage != DeferredStage::None {
            // A throttle that is running cannot be borrowed here. Its name is
            // then left out of the histogram.
            let throttle = Rc::clone(&this.throttles[index].throttle);
            let name = match stage {
                DeferredStage::Start => throttle
                    .try_borrow()
                    .ok()
                    .and_then(|t| t.name_for_logging_will_start_request()),
                DeferredStage::Response => throttle
                    .try_borrow()
                    .ok()
                    .and_then(|t| t.name_for_logging_will_process_response()),
                DeferredStage::Redirect | DeferredStage::None => None,
            };
            Self::record_defer_time(this, Self::stage_name(stage), start, name);
        }
        let empty = {
            let mut st = this.st();
            st.deferring_throttles.remove(&index);
            st.deferring_throttles.is_empty()
        };
        let completed = this.st().loader_completed;
        if empty && !completed {
            Self::resume(this);
        }
    }

    /// `OnReceiveEarlyHints()`.
    fn on_receive_early_hints(this: &Rc<Self>, early_hints: EarlyHints) {
        debug_assert!(this.st().deferred_stage == DeferredStage::None);
        debug_assert!(!this.st().loader_completed);
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_receive_early_hints(early_hints);
        }
    }

    /// `OnReceiveResponse()`.
    fn on_receive_response(
        this: &Rc<Self>,
        head: URLResponseHead,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
            debug_assert!(st.deferring_throttles.is_empty());
        }
        if let Some(delegate) = this
            .client_receiver_delegate
            .as_ref()
            .and_then(Weak::upgrade)
        {
            delegate.on_receive_response(
                Box::new(head),
                body.unwrap_or_else(closed_body),
                cached_metadata.map(BigBuffer::Bytes),
            );
            return;
        }

        let keepalive = this
            .st()
            .start_info
            .as_ref()
            .is_some_and(|start_info| start_info.url_request.keepalive);
        if keepalive {
            this.env
                .record_histogram_boolean("FetchKeepAlive.Renderer.Total.ReceivedResponse", true);
        }
        let timer_start = this.env.now();
        let mut response_head = Box::new(head);
        {
            let mut st = this.st();
            st.body = body;
            st.cached_metadata = cached_metadata;
        }

        // Dispatch BeforeWillProcessResponse().
        let count = this.throttles.len();
        if count > 0 {
            let mut has_pending_restart = RestartWithURLReset(false);
            for index in 0..count {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                let start = this.env.now();
                let response_url = this.st().response_url.clone();
                throttle.borrow_mut().before_will_process_response(
                    &response_url,
                    &response_head,
                    &mut has_pending_restart,
                );
                if !Self::is_alive(this) {
                    return;
                }
                Self::record_execution_time(this, "BeforeWillProcessResponse", start);
                if !Self::handle_throttle_result(this, index, false, None) {
                    return;
                }
            }

            if has_pending_restart.0 {
                Self::restart_with_url_reset_now(this);
                return;
            }
        }

        // Dispatch WillProcessResponse().
        if count > 0 {
            let mut deferred = false;
            for index in 0..count {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                let mut throttle_deferred = false;
                let start = this.env.now();
                let response_url = this.st().response_url.clone();
                throttle.borrow_mut().will_process_response(
                    &response_url,
                    &mut response_head,
                    &mut throttle_deferred,
                );
                if !Self::is_alive(this) {
                    return;
                }
                Self::record_execution_time(this, Self::stage_name(DeferredStage::Response), start);
                if !Self::handle_throttle_result(
                    this,
                    index,
                    throttle_deferred,
                    Some(&mut deferred),
                ) {
                    return;
                }
            }

            if deferred {
                let target = {
                    let mut st = this.st();
                    st.deferred_stage = DeferredStage::Response;
                    st.response_info = Some(Box::new(ResponseInfo { response_head }));
                    st.client_target.clone()
                };
                if let Some(target) = target {
                    target.pause();
                }
                return;
            }
        }

        let (body, cached_metadata) = {
            let mut st = this.st();
            (st.body.take(), st.cached_metadata.take())
        };
        Self::forward_response_to_client(this, response_head, body, cached_metadata);
        let elapsed = this.env.now() - timer_start;
        this.env
            .record_histogram_times("Net.URLLoaderThrottle.OnReceiveResponseTime", elapsed);
    }

    /// `OnReceiveRedirect()`. The redirect is the net form, which the client
    /// receiver converts from the mojom form.
    fn on_receive_redirect(
        this: &Rc<Self>,
        redirect_info: RedirectInfo,
        response_head: URLResponseHead,
    ) {
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
            debug_assert!(st.deferring_throttles.is_empty());
        }
        let keepalive = this
            .st()
            .start_info
            .as_ref()
            .is_some_and(|start_info| start_info.url_request.keepalive);
        if keepalive {
            this.env
                .record_histogram_boolean("FetchKeepAlive.Renderer.Total.Redirected", true);
        }

        let response_head = Box::new(response_head);
        let count = this.throttles.len();
        if count > 0 {
            let mut has_pending_restart = RestartWithURLReset(false);
            for index in 0..count {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                throttle.borrow_mut().before_will_redirect_request(
                    &redirect_info,
                    &response_head,
                    &mut has_pending_restart,
                );
                if !Self::is_alive(this) {
                    return;
                }
            }

            if has_pending_restart.0 {
                Self::restart_with_url_reset_now(this);
                return;
            }

            let mut deferred = false;
            for index in 0..count {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                let mut throttle_deferred = false;
                let mut headers_update_params = HttpRequestHeadersUpdateParams::default();
                let mut redirect_info_copy = redirect_info.clone();
                let start = this.env.now();
                throttle.borrow_mut().will_redirect_request(
                    &mut redirect_info_copy,
                    &response_head,
                    &mut throttle_deferred,
                    &mut headers_update_params,
                );
                if !Self::is_alive(this) {
                    return;
                }
                Self::record_execution_time(this, Self::stage_name(DeferredStage::Redirect), start);

                if redirect_info_copy.new_url != redirect_info.new_url {
                    let mut st = this.st();
                    debug_assert!(
                        st.throttle_will_redirect_redirect_url.is_empty(),
                        "ThrottlingURLLoader doesn't support multiple throttles changing the URL."
                    );
                    st.throttle_will_redirect_redirect_url = redirect_info_copy.new_url.clone();
                }

                if !Self::handle_throttle_result(
                    this,
                    index,
                    throttle_deferred,
                    Some(&mut deferred),
                ) {
                    return;
                }
                Self::merge_request_headers(this, headers_update_params);
            }

            if deferred {
                let target = {
                    let mut st = this.st();
                    st.deferred_stage = DeferredStage::Redirect;
                    st.redirect_info = Some(Box::new(DeferredRedirect {
                        redirect_info,
                        response_head,
                    }));
                    st.client_target.clone()
                };
                // The client receiver may be unbound if the redirect came from a
                // throttle.
                if let Some(target) = target {
                    target.pause();
                }
                return;
            }
        }

        // Update the request, in case FollowRedirectForcingRestart() is called
        // and needs the request that was updated for the redirect.
        {
            let mut st = this.st();
            if let Some(start_info) = st.start_info.as_mut() {
                this.env
                    .update_on_redirect(&mut start_info.url_request, &redirect_info);
            }
            // Note: at this point it is not known whether the
            // redirect is committed. FollowRedirect would be a more suitable place
            // to set this URL, but the data is not there.
            st.response_url = redirect_info.new_url.clone();
        }
        Self::forward_redirect_to_client(this, redirect_info, *response_head);
    }

    /// The part of `OnReceiveRedirect()` that is after the throttles: the
    /// client delegate, or the forwarding client.
    fn forward_redirect_to_client(
        this: &Rc<Self>,
        redirect_info: RedirectInfo,
        response_head: URLResponseHead,
    ) {
        if let Some(delegate) = this
            .client_receiver_delegate
            .as_ref()
            .and_then(Weak::upgrade)
        {
            delegate.end_receive_redirect(&redirect_info, Box::new(response_head));
            return;
        }
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_receive_redirect(
                URLRequestRedirectInfo {
                    native: NativeValue::new(redirect_info),
                },
                response_head,
            );
        }
    }

    /// `OnUploadProgress()`.
    fn on_upload_progress(
        this: &Rc<Self>,
        current_position: i64,
        total_size: i64,
        ack_callback: Box<dyn FnOnce()>,
    ) {
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
        }
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_upload_progress(current_position, total_size, ack_callback);
        }
    }

    /// `OnTransferSizeUpdated()`.
    fn on_transfer_size_updated(this: &Rc<Self>, transfer_size_diff: i32) {
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
        }
        this.env.record_on_transfer_size_updated();
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_transfer_size_updated(transfer_size_diff);
        }
    }

    /// `OnComplete()`.
    fn on_complete(this: &Rc<Self>, status: URLLoaderCompletionStatus) {
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
        }
        if let Some(delegate) = this
            .client_receiver_delegate
            .as_ref()
            .and_then(Weak::upgrade)
        {
            delegate.on_complete(&status);
            return;
        }

        // Only WillOnCompleteWithError() is dispatched if the status is not OK.
        if !this.throttles.is_empty() && status.error_code != OK {
            for index in 0..this.throttles.len() {
                let throttle = Rc::clone(&this.throttles[index].throttle);
                let start = this.env.now();
                throttle.borrow_mut().will_on_complete_with_error(&status);
                if !Self::is_alive(this) {
                    return;
                }
                Self::record_execution_time(this, "WillOnCompleteWithError", start);
                if !Self::handle_throttle_result(this, index, false, None) {
                    return;
                }
            }
        }

        // This is the last expected message. A pipe closure before it is an error
        // (see on_client_connection_error). After it, a closure is expected.
        this.st().loader_completed = true;
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_complete(status);
        }
    }

    /// `OnClientConnectionError()`.
    fn on_client_connection_error(this: &Rc<Self>) {
        Self::cancel_with_extended_error(this, ERR_ABORTED, 0, "");
    }

    /// `CancelWithExtendedError()`.
    fn cancel_with_extended_error(
        this: &Rc<Self>,
        error_code: i32,
        extended_reason_code: i32,
        custom_reason: &str,
    ) {
        if this.st().loader_completed {
            return;
        }
        let completion_time = this.env.now_ticks();
        let status = URLLoaderCompletionStatus {
            error_code,
            completion_time,
            extended_error_code: extended_reason_code,
            ..URLLoaderCompletionStatus::default()
        };

        this.st().deferred_stage = DeferredStage::None;
        Self::disconnect_client(this, custom_reason);
        if let Some(delegate) = this
            .client_receiver_delegate
            .as_ref()
            .and_then(Weak::upgrade)
        {
            delegate.cancel_with_status(&status);
            return;
        }
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_complete(status);
        }
    }

    /// `Resume()`: continues the stage that was deferred.
    fn resume(this: &Rc<Self>) {
        let prev = {
            let mut st = this.st();
            if st.loader_completed || st.deferred_stage == DeferredStage::None {
                return;
            }
            let prev = st.deferred_stage;
            st.deferred_stage = DeferredStage::None;
            prev
        };
        match prev {
            DeferredStage::Start => Self::start_now(this),
            DeferredStage::Redirect => {
                // The client receiver may be unbound if the redirect came from a
                // throttle.
                let target = this.st().client_target.clone();
                if let Some(target) = target {
                    ClientTarget::resume(&target);
                }
                let redirect = this.st().redirect_info.take();
                let Some(redirect) = redirect else {
                    return;
                };
                let DeferredRedirect {
                    redirect_info,
                    response_head,
                } = *redirect;
                // Note: see on_receive_redirect().
                this.st().response_url = redirect_info.new_url.clone();
                // Unlike OnReceiveRedirect(), Resume() forwards to the client
                // directly, and does not call the client receiver delegate.
                if let Some(client) = this.forwarding_client.upgrade() {
                    client.on_receive_redirect(
                        URLRequestRedirectInfo {
                            native: NativeValue::new(redirect_info),
                        },
                        *response_head,
                    );
                }
            }
            DeferredStage::Response => {
                let target = this.st().client_target.clone();
                if let Some(target) = target {
                    ClientTarget::resume(&target);
                }
                let (response_info, body, cached_metadata) = {
                    let mut st = this.st();
                    (
                        st.response_info.take(),
                        st.body.take(),
                        st.cached_metadata.take(),
                    )
                };
                let Some(response_info) = response_info else {
                    return;
                };
                Self::forward_response_to_client(
                    this,
                    response_info.response_head,
                    body,
                    cached_metadata,
                );
            }
            DeferredStage::None => panic!("ThrottlingURLLoader::Resume() reached DEFERRED_NONE"),
        }
    }

    /// `SetPriority()`, for the URL loader once it exists.
    fn send_priority(this: &Rc<Self>, priority: RequestPriority, intra_priority_value: i32) {
        let st = this.st();
        if let Some(url_loader) = st.url_loader.as_ref() {
            url_loader.call(move |loader| {
                loader.set_priority(to_mojom_priority(priority), intra_priority_value);
            });
        }
    }

    /// `MergeRequestHeaders()`.
    fn merge_request_headers(this: &Rc<Self>, params: HttpRequestHeadersUpdateParams) {
        let mut st = this.st();
        st.headers_update_params
            .modified_headers
            .remove_header(b"Accept-Language");
        st.headers_update_params.merge_from(params);
    }

    /// `UpdateRequestHeaders()`, for the request that the loader holds.
    fn update_start_request_headers(this: &Rc<Self>) {
        let mut guard = this.st();
        let st = &mut *guard;
        if let Some(start_info) = st.start_info.as_mut() {
            st.headers_update_params.apply(
                &mut start_info.url_request.headers,
                &mut start_info.url_request.cors_exempt_headers,
            );
        }
    }

    /// `UpdateDeferredResponseHead()`.
    fn update_deferred_response_head(
        this: &Rc<Self>,
        new_response_head: Box<URLResponseHead>,
        body: DataPipeConsumer,
    ) {
        let mut st = this.st();
        debug_assert!(st.deferred_stage == DeferredStage::Response);
        debug_assert!(st.body.is_none());
        let Some(response_info) = st.response_info.as_mut() else {
            panic!("UpdateDeferredResponseHead() without a deferred response");
        };
        response_info.response_head = new_response_head;
        st.body = Some(body);
    }

    /// `InterceptResponse()`.
    fn intercept_response(
        this: &Rc<Self>,
        new_loader: PendingRemote<dyn URLLoader>,
        new_client_receiver: PendingReceiver<dyn URLLoaderClient>,
        original_loader: &mut Option<PendingRemote<dyn URLLoader>>,
        original_client_receiver: &mut Option<PendingReceiver<dyn URLLoaderClient>>,
        body: &mut Option<DataPipeConsumer>,
    ) {
        let queue = Self::queue(this);
        let mut dropped_receiver = None;
        let mut dropped_loader = None;
        {
            let mut st = this.st();
            std::mem::swap(body, &mut st.body);

            if let Some(slot) = original_loader.as_mut() {
                *slot = match st.url_loader.take() {
                    Some(remote) => remote.unbind(),
                    None => closed_pending_remote(&queue),
                };
            } else {
                dropped_loader = st.url_loader.take();
            }
            st.url_loader = Some(new_loader.bind());

            let old_receiver = st.client_receiver.take();
            let old_target = st.client_target.take();
            match (original_client_receiver.as_mut(), old_receiver, old_target) {
                (Some(slot), Some(receiver), Some(target)) => {
                    let (remote, pending) = bindings::pipe::<dyn URLLoaderClient>(&queue);
                    target.unbind(remote.bind());
                    *slot = pending;
                    st.retired_client_receivers.push(receiver);
                }
                (Some(slot), _, _) => {
                    *slot = closed_pending_receiver(&queue);
                }
                (None, receiver, target) => {
                    dropped_receiver = receiver;
                    drop(target);
                }
            }
        }
        drop(dropped_loader);
        drop(dropped_receiver);

        let target = ClientTarget::new(Rc::downgrade(this));
        let target_dyn: Rc<dyn URLLoaderClient> = Rc::clone(&target) as Rc<dyn URLLoaderClient>;
        let receiver = new_client_receiver.bind(target_dyn);
        Self::bind_client_receiver(this, receiver, target);
    }

    /// `DisconnectClient()`: closes the client receiver and the URL loader.
    fn disconnect_client(this: &Rc<Self>, _custom_reason: &str) {
        let released = Self::take_endpoints(this);
        this.st().loader_completed = true;
        drop(released);
    }

    /// `ForwardResponseToClient()`.
    fn forward_response_to_client(
        this: &Rc<Self>,
        head: Box<URLResponseHead>,
        body: Option<DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        {
            let mut st = this.st();
            // OnReceiveResponse() is called at most once.
            assert!(!st.has_forwarded_response);
            st.has_forwarded_response = true;
        }
        if let Some(client) = this.forwarding_client.upgrade() {
            client.on_receive_response(*head, body, cached_metadata);
        }
    }

    /// Dispatches a message of the client receiver, with the types of the
    /// loader.
    fn dispatch_client_message(this: &Rc<Self>, message: ClientMessage) {
        match message {
            ClientMessage::EarlyHints(early_hints) => {
                Self::on_receive_early_hints(this, early_hints)
            }
            ClientMessage::Response {
                head,
                body,
                cached_metadata,
            } => Self::on_receive_response(this, head, body, cached_metadata),
            ClientMessage::Redirect {
                redirect_info,
                head,
            } => match redirect_info.native.get::<RedirectInfo>() {
                Some(info) => {
                    let info = info.clone();
                    Self::on_receive_redirect(this, info, head);
                }
                // A redirect that the mojom form cannot convert is rejected, and
                // the pipe closes.
                None => Self::on_client_connection_error(this),
            },
            ClientMessage::UploadProgress {
                current_position,
                total_size,
                ack_callback,
            } => Self::on_upload_progress(this, current_position, total_size, ack_callback),
            ClientMessage::TransferSizeUpdated(diff) => Self::on_transfer_size_updated(this, diff),
            ClientMessage::Complete(status) => Self::on_complete(this, status),
        }
    }
}

impl ThrottlingURLLoader {
    /// `CreateLoader()`: creates a loader that has not started.
    ///
    /// `env` and `client_receiver_delegate` are the caller's; see the traits.
    pub fn create_loader(
        env: Rc<dyn ThrottlingUrlLoaderEnv>,
        throttles: Vec<Box<dyn URLLoaderThrottle>>,
        client: LoaderClient<'_>,
    ) -> Self {
        let LoaderClient {
            client,
            client_receiver_delegate,
            traffic_annotation,
        } = client;
        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let entries = throttles
                .into_iter()
                .enumerate()
                .map(|(index, throttle)| {
                    let delegate = Rc::new(ForwardingThrottleDelegate {
                        loader: RefCell::new(Some(weak.clone())),
                        throttle_index: index,
                    });
                    let mut throttle = throttle;
                    let delegate_dyn: Rc<dyn UrlLoaderThrottleDelegate> = delegate.clone();
                    throttle
                        .base_mut()
                        .set_delegate(Some(Rc::downgrade(&delegate_dyn)));
                    ThrottleEntry {
                        throttle: Rc::new(RefCell::new(throttle)),
                        delegate,
                    }
                })
                .collect();
            Inner {
                env,
                handle_alive: Cell::new(true),
                delegate_calls: Cell::new(0),
                throttles: entries,
                forwarding_client: client,
                client_receiver_delegate,
                traffic_annotation: *traffic_annotation,
                state: RefCell::new(State {
                    deferred_stage: DeferredStage::None,
                    loader_completed: false,
                    deferring_throttles: BTreeMap::new(),
                    url_loader: None,
                    client_receiver: None,
                    client_target: None,
                    retired_client_receivers: Vec::new(),
                    start_info: None,
                    response_info: None,
                    body: None,
                    cached_metadata: None,
                    redirect_info: None,
                    priority_info: None,
                    throttle_will_start_redirect_url: GURL::default(),
                    throttle_will_redirect_redirect_url: GURL::default(),
                    original_url: GURL::default(),
                    response_url: GURL::default(),
                    has_forwarded_response: false,
                    headers_update_params: HttpRequestHeadersUpdateParams::default(),
                    critical_ch_restart_time: TimeTicks::default(),
                }),
            }
        });
        ThrottlingURLLoader { inner }
    }

    /// `CreateLoaderAndStart()`: creates a loader and starts it. The request
    /// may be deferred by the throttles.
    pub fn create_loader_and_start(
        env: Rc<dyn ThrottlingUrlLoaderEnv>,
        throttles: Vec<Box<dyn URLLoaderThrottle>>,
        client: LoaderClient<'_>,
        start: StartArgs,
        url_request: &mut ResourceRequest,
    ) -> Self {
        let loader = Self::create_loader(env, throttles, client);
        loader.start(start, url_request);
        loader
    }

    /// `Start()`.
    pub fn start(&self, start: StartArgs, url_request: &mut ResourceRequest) {
        let StartArgs {
            factory,
            request_id,
            options,
            task_runner,
            // Only the `DCHECK_IS_ON()` check of the C++ class reads the list.
            cors_exempt_header_list: _,
        } = start;
        let this = Rc::clone(&self.inner);
        {
            let st = this.st();
            debug_assert!(st.deferred_stage == DeferredStage::None);
            debug_assert!(!st.loader_completed);
        }
        Inner::start(
            &this,
            factory,
            request_id,
            options,
            url_request,
            task_runner,
        );
    }

    /// `FollowRedirectForcingRestart()`: follows a redirect by creating the URL
    /// loader again.
    pub fn follow_redirect_forcing_restart(&self) {
        let this = Rc::clone(&self.inner);
        let released = Inner::take_endpoints(&this);
        drop(released.url_loader);
        drop(released.client_receiver);
        {
            let st = this.st();
            assert!(st.throttle_will_redirect_redirect_url.is_empty());
        }
        Inner::update_start_request_headers(&this);
        this.st().headers_update_params.clear();
        Inner::start_now(&this);
    }

    /// `ResetForFollowRedirect()`: prepares the loader to be recreated to
    /// follow a redirect.
    pub fn reset_for_follow_redirect(
        &self,
        resource_request: &mut ResourceRequest,
        headers_update_params: HttpRequestHeadersUpdateParams,
    ) {
        let this = Rc::clone(&self.inner);
        Inner::merge_request_headers(&this, headers_update_params);
        // Call UpdateRequestHeaders() after the headers are merged.
        {
            let st = this.st();
            st.headers_update_params.apply(
                &mut resource_request.headers,
                &mut resource_request.cors_exempt_headers,
            );
        }
        let released = Inner::take_endpoints(&this);
        drop(released.url_loader);
    }

    /// `FollowRedirect()`: follows a redirect with the current URL loader.
    pub fn follow_redirect(
        &self,
        headers_update_params: HttpRequestHeadersUpdateParams,
        resource_request_to_update: Option<&mut ResourceRequest>,
    ) {
        let this = Rc::clone(&self.inner);
        Inner::merge_request_headers(&this, headers_update_params);

        // The merged updates are applied after the headers are merged. The
        // request that the loader holds is not changed, because a restart uses
        // the original URL and the original request headers.
        if let Some(resource_request) = resource_request_to_update {
            let st = this.st();
            st.headers_update_params.apply(
                &mut resource_request.headers,
                &mut resource_request.cors_exempt_headers,
            );
        }

        let synthesized = !this.st().throttle_will_start_redirect_url.is_empty();
        if synthesized {
            this.st().throttle_will_start_redirect_url = GURL::default();
            // This is a synthesized redirect, so the URL loader is not told.
            Inner::update_start_request_headers(&this);
            // The updates are applied to the request that is started, so they
            // are not sent again on the next redirect.
            this.st().headers_update_params.clear();
            Inner::start_now(&this);
            return;
        }

        let send = {
            let mut st = this.st();
            if st.url_loader.is_some() {
                let new_url = if st.throttle_will_redirect_redirect_url.is_empty() {
                    None
                } else {
                    Some(st.throttle_will_redirect_redirect_url.clone())
                };
                st.throttle_will_redirect_redirect_url = GURL::default();
                let params = std::mem::take(&mut st.headers_update_params);
                Some((params, new_url))
            } else {
                None
            }
        };
        if let Some((params, new_url)) = send {
            let converted = to_mojom_header_update(&params);
            let converted_url = match new_url.as_ref() {
                Some(url) => to_mojom_url(url).map(Some),
                None => Some(None),
            };
            match (converted, converted_url) {
                (Some(params), Some(new_url)) => {
                    let st = this.st();
                    if let Some(url_loader) = st.url_loader.as_ref() {
                        url_loader.call(move |loader| loader.follow_redirect(params, new_url));
                    }
                }
                // A value that the mojom form cannot carry closes the pipe, as the
                // C++ serialization does.
                _ => {
                    let released = Inner::take_endpoints(&this);
                    drop(released.url_loader);
                }
            }
        }

        this.st().headers_update_params.clear();
    }

    /// `SetPriority()`.
    pub fn set_priority(&self, priority: RequestPriority, intra_priority_value: i32) {
        let this = Rc::clone(&self.inner);
        let has_url_loader = this.st().url_loader.is_some();
        if !has_url_loader {
            let mut st = this.st();
            if !st.loader_completed {
                // Only check the deferred stage if the resource has not been
                // redirected by a throttle.
                if st.throttle_will_start_redirect_url.is_empty()
                    && st.throttle_will_redirect_redirect_url.is_empty()
                {
                    debug_assert!(st.deferred_stage == DeferredStage::Start);
                }
                st.priority_info = Some(PriorityInfo {
                    priority,
                    intra_priority_value,
                });
            }
            return;
        }
        Inner::send_priority(&this, priority, intra_priority_value);
    }

    /// `Unbind()`: disconnects the forwarding client and the URL loader, and
    /// returns their endpoints.
    pub fn unbind(&self) -> URLLoaderClientEndpoints {
        let this = Rc::clone(&self.inner);
        let queue = Inner::queue(&this);
        let (url_loader, url_loader_client) = {
            let mut st = this.st();
            let url_loader = match st.url_loader.take() {
                Some(remote) => remote.unbind(),
                None => closed_pending_remote(&queue),
            };
            let url_loader_client = match st.client_receiver.take() {
                Some(receiver) => {
                    let (remote, pending) = bindings::pipe::<dyn URLLoaderClient>(&queue);
                    if let Some(target) = st.client_target.as_ref() {
                        target.unbind(remote.bind());
                    }
                    st.retired_client_receivers.push(receiver);
                    pending
                }
                None => closed_pending_receiver(&queue),
            };
            (url_loader, url_loader_client)
        };
        URLLoaderClientEndpoints {
            url_loader,
            url_loader_client,
        }
    }

    /// `CancelWithError()`.
    pub fn cancel_with_error(&self, error_code: i32, custom_reason: &str) {
        self.cancel_with_extended_error(error_code, 0, custom_reason);
    }

    /// `CancelWithExtendedError()`.
    pub fn cancel_with_extended_error(
        &self,
        error_code: i32,
        extended_reason_code: i32,
        custom_reason: &str,
    ) {
        let this = Rc::clone(&self.inner);
        Inner::cancel_with_extended_error(&this, error_code, extended_reason_code, custom_reason);
    }

    /// `SetPriority(priority)`: the private overload of the C++ class, which
    /// sets the priority with intra priority value -1. The C++ class never calls
    /// it. It is public here, because a private function that is not used fails
    /// the build.
    pub fn set_priority_with_default_intra_value(&self, priority: RequestPriority) {
        let this = Rc::clone(&self.inner);
        Inner::send_priority(&this, priority, -1);
    }

    /// `DidRestartForCriticalClientHint()`: records that the request restarted
    /// because of a Critical-CH header.
    pub fn did_restart_for_critical_client_hint(&self) {
        let now = self.inner.env.now_ticks();
        self.inner.st().critical_ch_restart_time = now;
    }
}

impl Drop for ThrottlingURLLoader {
    fn drop(&mut self) {
        // The C++ destructor. The URL loader and the client receiver close now.
        self.inner.handle_alive.set(false);
        for entry in &self.inner.throttles {
            entry.delegate.detach();
        }
        if self.inner.delegate_calls.get() > 0 {
            // A throttle is calling into this object. The throttles are kept
            // alive until the task queue runs the posted release, as the C++
            // `DeleteSoon()` does, so that a throttle need not expect its
            // delegate to destroy it synchronously.
            let throttles: Vec<_> = self
                .inner
                .throttles
                .iter()
                .map(|entry| Rc::clone(&entry.throttle))
                .collect();
            Inner::queue(&self.inner).post(move || drop(throttles));
        }
        let released = Inner::take_endpoints(&self.inner);
        drop(released.url_loader);
        drop(released.client_receiver);
        drop(released.client_target);
    }
}

/// Counts one running delegate call of the loader, as the C++
/// `ScopedDelegateCall`.
struct DelegateCall(Rc<Inner>);

impl DelegateCall {
    fn new(loader: Rc<Inner>) -> Self {
        loader.delegate_calls.set(loader.delegate_calls.get() + 1);
        DelegateCall(loader)
    }

    /// The loader that the call runs in.
    fn loader(&self) -> &Rc<Inner> {
        &self.0
    }
}

impl Drop for DelegateCall {
    fn drop(&mut self) {
        self.0.delegate_calls.set(self.0.delegate_calls.get() - 1);
    }
}
