// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/cert_verifier/cert_net_url_loader/cert_net_fetcher_url_loader.{h,cc}`.
//!
//! [`CertNetFetcherUrlLoader`] is a `CertNetFetcher` that issues its requests
//! through a `URLLoaderFactory`. It is created on a creation thread, which runs
//! a [`TaskQueue`]. The fetch methods are called from other threads: they post
//! the work to the creation thread and block until it is done.
//!
//! The C++ classes map as follows:
//! - `AsyncCertNetFetcherUrlLoader` is [`AsyncCertNetFetcherUrlLoader`]. It holds
//!   the `Rc` state, which is only used on the creation thread.
//! - `RequestCore` is [`RequestCore`]. It is shared between threads with `Arc`,
//!   and its completion is a `Mutex` with a `Condvar`.
//! - `Job` is [`Job`], which is kept in a `Rc<RefCell<_>>`.
//!
//! The C++ `impl_` pointer is kept in a thread-local table on the creation
//! thread, keyed by the id of the fetcher. A posted task finds the fetcher
//! through that id, so the task itself only holds `Send` data.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, ThreadId};

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::LOAD_SHOULD_BYPASS_HSTS;
use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_DISALLOWED_URL_SCHEME, ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_UNEXPECTED,
    OK,
};
use net_cert_s2::cert_net_fetcher::{
    CertNetFetcher, CertNetFetcherRequest, DEFAULT as CERT_NET_FETCHER_DEFAULT,
};
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_log_s1::network_traffic_annotation::{
    create_mutable_network_traffic_annotation_tag, define_network_traffic_annotation,
    StringLiteralToHash,
};
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

#[cfg(test)]
mod tests;

/// `kMaxResponseSizeInBytesForCrl`: the largest CRL response body.
const K_MAX_RESPONSE_SIZE_IN_BYTES_FOR_CRL: usize = 5 * 1024 * 1024;

/// `kMaxResponseSizeInBytesForAia`: the largest body of a caIssuers or OCSP
/// response.
const K_MAX_RESPONSE_SIZE_IN_BYTES_FOR_AIA: usize = 64 * 1024;

/// `kTimeoutSeconds`: the timeout of a fetch that gives no timeout.
const K_TIMEOUT_SECONDS: i64 = 15;

/// The ids of fetchers and jobs. Each is unique in the process.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, AtomicOrdering::Relaxed)
}

/// `HttpMethod`. The order is the C++ enum order, which the parameter
/// comparison uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HttpMethod {
    Get,
    Post,
}

/// `CertNetFetcherUrlLoader::RequestParams`. Two jobs are the same when these
/// are equal, which is decided by [`RequestParams::less_than`].
#[derive(Clone, Debug)]
pub struct RequestParams {
    pub url: GURL,
    pub http_method: HttpMethod,
    pub max_response_bytes: usize,
    /// A timeout of zero means no timeout.
    pub timeout: TimeDelta,
}

impl Default for RequestParams {
    fn default() -> Self {
        Self {
            url: GURL::default(),
            http_method: HttpMethod::Get,
            max_response_bytes: 0,
            timeout: TimeDelta::ZERO,
        }
    }
}

impl RequestParams {
    /// `RequestParams::operator<`: compares the URL spec, the method, the size
    /// limit and the timeout, in that order.
    pub fn less_than(&self, other: &Self) -> bool {
        (
            self.url.spec(),
            self.http_method,
            self.max_response_bytes,
            self.timeout,
        ) < (
            other.url.spec(),
            other.http_method,
            other.max_response_bytes,
            other.timeout,
        )
    }
}

/// `CertNetFetcherUrlLoader::GetTimeout`: the default timeout, or the given
/// milliseconds.
fn get_timeout(timeout_milliseconds: i32) -> TimeDelta {
    if timeout_milliseconds == CERT_NET_FETCHER_DEFAULT {
        return TimeDelta::from_millis(K_TIMEOUT_SECONDS * 1000);
    }
    TimeDelta::from_millis(i64::from(timeout_milliseconds))
}

/// `GetMaxResponseBytes`. The C++ conversion of an `int` to `size_t` is kept:
/// a negative value other than the default gives a very large limit.
fn get_max_response_bytes(max_response_bytes: i32, default_max_response_bytes: usize) -> usize {
    if max_response_bytes == CERT_NET_FETCHER_DEFAULT {
        return default_max_response_bytes;
    }
    max_response_bytes as usize
}

/// `CanFetchUrl`: the policy for the initial URL and for each redirect. Only
/// `http` is allowed.
fn can_fetch_url(url: &GURL) -> Error {
    if !url.scheme_is(b"http") {
        return ERR_DISALLOWED_URL_SCHEME;
    }
    OK
}

/// Identifies a job from the fetcher and the job ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JobLink {
    fetcher_id: u64,
    job_id: u64,
}

#[derive(Default)]
struct CoreState {
    /// The job that executes the request, `job_`.
    job: Option<JobLink>,
    /// `error_`. Read by [`RequestCore::wait_for_result`].
    error: Error,
    /// `bytes_`: the body, or nothing.
    bytes: Vec<u8>,
    /// Whether `error` and `bytes` have been written, `completion_event_`.
    signaled: bool,
}

/// `CertNetFetcherUrlLoader::RequestCore`: the bridge between a caller thread
/// that waits and the creation thread that does the work.
pub struct RequestCore {
    /// The creation thread's queue, which tasks are posted to.
    task_runner: RemotePoster,
    /// The thread that the requests are worked on.
    creation_thread: ThreadId,
    state: Mutex<CoreState>,
    completed: Condvar,
}

impl RequestCore {
    fn new(task_runner: RemotePoster, creation_thread: ThreadId) -> Self {
        Self {
            task_runner,
            creation_thread,
            state: Mutex::new(CoreState::default()),
            completed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn on_creation_thread(&self) -> bool {
        thread::current().id() == self.creation_thread
    }

    /// `AttachedToJob`: called on the creation thread.
    fn attached_to_job(&self, job: JobLink) {
        debug_assert!(self.on_creation_thread());
        let mut state = self.lock();
        debug_assert!(state.job.is_none());
        // Requests are not attached after they were signalled with a
        // cancellation error.
        debug_assert_ne!(state.error, ERR_ABORTED);
        state.job = Some(job);
    }

    /// `OnJobCompleted`: called on the creation thread by the job.
    fn on_job_completed(&self, job: JobLink, error: Error, response_body: Vec<u8>) {
        debug_assert!(self.on_creation_thread());
        let mut state = self.lock();
        debug_assert_eq!(state.job, Some(job));
        state.job = None;
        state.error = error;
        state.bytes = response_body;
        state.signaled = true;
        self.completed.notify_all();
    }

    /// `SignalImmediateError`: signals the request with `ERR_ABORTED` before it
    /// is attached to a job. Any thread may call it.
    fn signal_immediate_error(&self) {
        let mut state = self.lock();
        debug_assert!(state.job.is_none());
        state.error = ERR_ABORTED;
        state.bytes.clear();
        state.signaled = true;
        self.completed.notify_all();
    }

    /// `WaitForResult`: blocks until the request is signalled. The error is
    /// reset to `ERR_UNEXPECTED` after it is read, as in C++.
    fn wait_for_result(&self) -> (Error, Vec<u8>) {
        debug_assert!(!self.on_creation_thread());
        let mut state = self.lock();
        while !state.signaled {
            state = self
                .completed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        let bytes = std::mem::take(&mut state.bytes);
        let error = state.error;
        state.error = ERR_UNEXPECTED;
        (error, bytes)
    }

    /// `CancelJob`: detaches the request from its job, if any, and signals it
    /// with `ERR_ABORTED`. The work is done on the creation thread.
    fn cancel_job(self: &Arc<Self>) {
        debug_assert!(!self.on_creation_thread());
        let core = Arc::clone(self);
        // If the queue is gone, the request was already finished.
        let _posted = self
            .task_runner
            .post(move || core.cancel_job_on_task_runner());
    }

    /// `CancelJobOnTaskRunner`: runs on the creation thread.
    fn cancel_job_on_task_runner(self: Arc<Self>) {
        let link = self.lock().job.take();
        if let Some(link) = link {
            if let Some(job) = find_job_by_link(link) {
                detach_request(&job, &self);
            }
        }
        self.signal_immediate_error();
    }
}

/// `CertNetFetcherUrlLoader::RequestParams` of a job, with its own request.
struct Job {
    /// The id of this job, with [`JobLink`].
    id: u64,
    /// The id of the fetcher that owns the job.
    fetcher_id: u64,
    /// The fetcher. A job does not keep its fetcher alive.
    parent: Weak<AsyncCertNetFetcherUrlLoader>,
    /// The requests attached to the job.
    requests: Vec<Arc<RequestCore>>,
    /// The input parameters for starting the loader.
    request_params: RequestParams,
    /// The `SimpleURLLoader` of the request. Dropping it cancels the request.
    url_loader: Option<Rc<SimpleURLLoader>>,
}

impl Job {
    fn link(&self) -> JobLink {
        JobLink {
            fetcher_id: self.fetcher_id,
            job_id: self.id,
        }
    }

    /// `AttachRequest`.
    fn attach_request(&mut self, request: Arc<RequestCore>) {
        request.attached_to_job(self.link());
        self.requests.push(request);
    }
}

/// `DetachRequest`: removes `request` from the job. When no request is left,
/// the loader is dropped and the job is removed from its fetcher.
fn detach_request(job: &Rc<RefCell<Job>>, request: &Arc<RequestCore>) {
    let (now_empty, parent) = {
        let mut job = job.borrow_mut();
        let Some(position) = job.requests.iter().position(|r| Arc::ptr_eq(r, request)) else {
            panic!("CHECK failed: the request is not attached to the job");
        };
        job.requests.remove(position);
        (job.requests.is_empty(), job.parent.upgrade())
    };
    if !now_empty {
        return;
    }
    // Cancel the loader first, as the C++ `delete_this` does.
    let loader = job.borrow_mut().url_loader.take();
    drop(loader);
    if let Some(parent) = parent {
        let removed = parent.remove_job(job);
        drop(removed);
    }
}

/// Completes the requests of a job with the result, and clears them.
fn complete_and_clear_requests(job: &Rc<RefCell<Job>>, error: Error, body: Option<Vec<u8>>) {
    let (link, requests) = {
        let mut job = job.borrow_mut();
        (job.link(), std::mem::take(&mut job.requests))
    };
    let bytes = body.unwrap_or_default();
    for request in &requests {
        request.on_job_completed(link, error, bytes.clone());
    }
}

/// `Job::OnJobCompleted`: drops the loader, removes the job from its fetcher,
/// and then completes the requests. The job is dropped last.
fn job_completed(job: &Rc<RefCell<Job>>, error: Error, body: Option<Vec<u8>>) {
    let loader = job.borrow_mut().url_loader.take();
    drop(loader);
    let parent = job.borrow().parent.upgrade();
    let removed = parent.and_then(|parent| parent.remove_job(job));
    complete_and_clear_requests(job, error, body);
    drop(removed);
}

/// `Job::FailRequest`.
fn fail_request(job: &Rc<RefCell<Job>>, error: Error) {
    job_completed(job, error, None);
}

/// `Job::Cancel`: stops the loader, and completes the requests with
/// `ERR_ABORTED`. The job itself stays in its fetcher until the caller removes
/// it.
fn cancel_job(job: &Rc<RefCell<Job>>) {
    let loader = job.borrow_mut().url_loader.take();
    drop(loader);
    complete_and_clear_requests(job, ERR_ABORTED, None);
}

/// `Job::OnReceivedRedirect`: a redirect must also be allowed.
fn on_received_redirect(job: &Rc<RefCell<Job>>, redirect_info: &RedirectInfo) {
    let error = can_fetch_url(&redirect_info.new_url);
    if error != OK {
        fail_request(job, error);
    }
}

/// `Job::OnResponseStarted`: only a 200 response is a success.
fn on_response_started(job: &Rc<RefCell<Job>>, response_head: &URLResponseHead) {
    let is_ok = response_head
        .headers
        .as_ref()
        .is_some_and(|headers| response_code_of(&headers.headers) == 200);
    if !is_ok {
        fail_request(job, ERR_HTTP_RESPONSE_CODE_FAILURE);
    }
}

/// `Job::OnUrlLoaderCompleted`: the net error of the loader, with the body.
fn on_url_loader_completed(job: &Rc<RefCell<Job>>, response_body: Option<Vec<u8>>) {
    let loader = job.borrow().url_loader.clone();
    let error = loader.map_or(ERR_ABORTED, |loader| loader.net_error());
    job_completed(job, error, response_body);
}

/// The response code of a raw header block, which is -1 when it is malformed.
fn response_code_of(raw_headers: &[u8]) -> i32 {
    HttpResponseHeaders::new(&RawHeaderDeps, raw_headers).response_code()
}

/// The parts of the header parser that the fetcher does not need: they only
/// read dates and content types, which the response code does not depend on.
struct RawHeaderDeps;

impl net_http_s1::http_response_headers::ResponseHeadersDeps for RawHeaderDeps {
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
        _sample: net_http_s1::http_status_code::HttpStatusCode,
        _boundary: net_http_s1::http_status_code::HttpStatusCode,
    ) {
    }
}

/// `RemoteUrlLoaderFactory`: the `mojo::Remote` of the factory, as a
/// `URLLoaderFactory` that the loaders can use. Calls on a disconnected remote
/// are dropped, as `mojo::Remote` does.
struct RemoteUrlLoaderFactory(Remote<dyn URLLoaderFactory>);

impl URLLoaderFactory for RemoteUrlLoaderFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<
            dyn chromium_mojom::services::network::public::mojom::url_loader::URLLoader,
        >,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<
            dyn chromium_mojom::services::network::public::mojom::url_loader::URLLoaderClient,
        >,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.0.call(move |factory| {
            factory.create_loader_and_start(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
        });
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        self.0.call(move |remote| remote.clone(factory));
    }
}

/// `AsyncCertNetFetcherUrlLoader`: manages the loaders on the creation thread.
/// It de-duplicates requests, and owns the jobs.
pub struct AsyncCertNetFetcherUrlLoader {
    /// The id of the owning [`CertNetFetcherUrlLoader`].
    fetcher_id: u64,
    /// The creation thread's queue. Loaders and pipes are made with it.
    queue: TaskQueue,
    self_weak: Weak<Self>,
    /// The jobs in progress, sorted by request parameters, `jobs_`.
    jobs: RefCell<Vec<Rc<RefCell<Job>>>>,
    /// The factory, `factory_`. `None` when nothing is bound.
    factory: RefCell<Option<Rc<RemoteUrlLoaderFactory>>>,
    /// The callback that binds a new factory when the old one disconnects.
    bind_new_url_loader_factory_cb: Option<BindUrlLoaderFactoryCb>,
}

impl AsyncCertNetFetcherUrlLoader {
    /// Binds `factory` into a `Remote`, as the C++ constructor does.
    fn new(
        fetcher_id: u64,
        queue: TaskQueue,
        factory: PendingRemote<dyn URLLoaderFactory>,
        bind_new_url_loader_factory_cb: Option<BindUrlLoaderFactoryCb>,
    ) -> Rc<Self> {
        let bound = Rc::new(RemoteUrlLoaderFactory(factory.bind()));
        Rc::new_cyclic(|weak| Self {
            fetcher_id,
            queue,
            self_weak: weak.clone(),
            jobs: RefCell::new(Vec::new()),
            factory: RefCell::new(Some(bound)),
            bind_new_url_loader_factory_cb,
        })
    }

    fn is_connected(&self) -> bool {
        self.factory
            .borrow()
            .as_ref()
            .is_some_and(|factory| factory.0.is_connected())
    }

    /// `RebindURLLoaderFactory`: binds a new factory, and gives the other end
    /// to the callback. Nothing happens without a callback.
    fn rebind_url_loader_factory(&self) {
        let Some(cb) = self.bind_new_url_loader_factory_cb.clone() else {
            return;
        };
        let (remote, receiver) = pipe::<dyn URLLoaderFactory>(&self.queue);
        let old = self
            .factory
            .replace(Some(Rc::new(RemoteUrlLoaderFactory(remote.bind()))));
        drop(old);
        cb(receiver);
    }

    /// `DisconnectURLLoaderFactoryForTesting`: binds a pipe whose receiver is
    /// dropped at once, so the remote is disconnected.
    fn disconnect_url_loader_factory_for_testing(&self) {
        let (remote, receiver) = pipe::<dyn URLLoaderFactory>(&self.queue);
        drop(receiver);
        let old = self
            .factory
            .replace(Some(Rc::new(RemoteUrlLoaderFactory(remote.bind()))));
        drop(old);
    }

    /// `FindJob`: the job with equal parameters, if there is one.
    fn find_job(&self, params: &RequestParams) -> Option<Rc<RefCell<Job>>> {
        let jobs = self.jobs.borrow();
        let index = jobs.partition_point(|job| job.borrow().request_params.less_than(params));
        let job = jobs.get(index)?;
        if params.less_than(&job.borrow().request_params) {
            return None;
        }
        Some(Rc::clone(job))
    }

    /// `RemoveJob`: takes the job out of the fetcher. The caller owns it.
    fn remove_job(&self, job: &Rc<RefCell<Job>>) -> Option<Rc<RefCell<Job>>> {
        let mut jobs = self.jobs.borrow_mut();
        let Some(position) = jobs.iter().position(|j| Rc::ptr_eq(j, job)) else {
            panic!("CHECK failed: the job is not in progress");
        };
        Some(jobs.remove(position))
    }

    /// `Fetch`: attaches the request to a matching job, or starts a new job.
    fn fetch(&self, request_params: RequestParams, request: Arc<RequestCore>) {
        if let Some(job) = self.find_job(&request_params) {
            job.borrow_mut().attach_request(request);
            return;
        }
        if !self.is_connected() {
            self.rebind_url_loader_factory();
        }
        let job = Rc::new(RefCell::new(Job {
            id: next_id(),
            fetcher_id: self.fetcher_id,
            parent: self.self_weak.clone(),
            requests: Vec::new(),
            request_params,
            url_loader: None,
        }));
        {
            let mut jobs = self.jobs.borrow_mut();
            let index = jobs.partition_point(|other| {
                other
                    .borrow()
                    .request_params
                    .less_than(&job.borrow().request_params)
            });
            jobs.insert(index, Rc::clone(&job));
        }
        // Attach the request before starting the loader, so that the request is
        // signalled when the loader completes the job synchronously.
        job.borrow_mut().attach_request(request);
        self.start_url_loader(&job);
    }

    /// `Job::StartURLLoader`: creates and starts the `SimpleURLLoader`.
    fn start_url_loader(&self, job: &Rc<RefCell<Job>>) {
        let params = job.borrow().request_params.clone();
        let error = can_fetch_url(&params.url);
        if error != OK {
            fail_request(job, error);
            return;
        }

        let mut request = ResourceRequest {
            url: params.url.clone(),
            ..Default::default()
        };
        if params.http_method == HttpMethod::Post {
            request.method = b"POST".to_vec();
        }
        // Secure DNS is off for the hostname lookups of certificate fetches,
        // to prevent a deadlock.
        request.trusted_params = Some(TrustedParams {
            disable_secure_dns: true,
            ..TrustedParams::new()
        });
        request.credentials_mode = CredentialsMode::kOmit;
        // AIA, CRL and OCSP requests must be HTTP, so HSTS is bypassed.
        request.load_flags |= LOAD_SHOULD_BYPASS_HSTS;

        let annotation = create_mutable_network_traffic_annotation_tag(
            NETWORK_TRAFFIC_ANNOTATION.unique_id_hash_code,
        );
        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: annotation.unique_id_hash_code as u32,
        };

        let queue = self.queue.clone();
        let loader = SimpleURLLoader::create(queue, Box::new(request), annotation);
        // The callbacks hold a `Weak` to the job, so they do nothing once the
        // job is gone, as the C++ loader is destroyed with its job.
        let weak_job = Rc::downgrade(job);
        loader.set_redirect_callback(Rc::new(move |_url_before_redirect, redirect_info, _, _| {
            if let Some(job) = weak_job.upgrade() {
                on_received_redirect(&job, redirect_info);
            }
        }));
        let weak_job = Rc::downgrade(job);
        loader.set_on_response_started_callback(Box::new(move |_final_url, response_head| {
            if let Some(job) = weak_job.upgrade() {
                on_response_started(&job, response_head);
            }
        }));
        loader.set_timeout_duration(params.timeout);

        let loader = Rc::new(loader);
        job.borrow_mut().url_loader = Some(Rc::clone(&loader));

        let factory = self
            .factory
            .borrow()
            .clone()
            .map(|factory| factory as Rc<dyn URLLoaderFactory>);
        let weak_job = Rc::downgrade(job);
        loader.download_to_string(
            factory,
            Box::new(move |response_body: Option<Vec<u8>>| {
                if let Some(job) = weak_job.upgrade() {
                    on_url_loader_completed(&job, response_body);
                }
            }),
            params.max_response_bytes,
        );
    }

    /// `Shutdown`: cancels the jobs, and drops the factory.
    fn shutdown(&self) {
        let jobs = std::mem::take(&mut *self.jobs.borrow_mut());
        for job in &jobs {
            cancel_job(job);
        }
        drop(jobs);
        let factory = self.factory.replace(None);
        drop(factory);
    }
}

/// The traffic annotation of the requests of this fetcher.
const NETWORK_TRAFFIC_ANNOTATION:
    net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("certificate_verifier_url_loader"),
        "The annotation of the certificate verifier's URL loader.",
    );

/// The creation-thread state of one fetcher, stored in [`SLOTS`].
struct Slot {
    queue: TaskQueue,
    fetcher: Option<Rc<AsyncCertNetFetcherUrlLoader>>,
    /// Lives as long as the slot. The fetchers of this thread hold a `Weak` to
    /// it: once the thread has ended, posting to the queue must fail.
    _token: Arc<()>,
}

thread_local! {
    /// The fetchers that were created on this thread, by id. A fetcher is in
    /// this table only on the thread that created it.
    static SLOTS: RefCell<HashMap<u64, Slot>> = RefCell::new(HashMap::new());
}

/// Finds the job of a link on the creation thread.
fn find_job_by_link(link: JobLink) -> Option<Rc<RefCell<Job>>> {
    let fetcher = SLOTS.with(|slots| {
        slots
            .borrow()
            .get(&link.fetcher_id)
            .and_then(|slot| slot.fetcher.clone())
    })?;
    let jobs = fetcher.jobs.borrow();
    jobs.iter()
        .find(|job| job.borrow().id == link.job_id)
        .map(Rc::clone)
}

/// Runs on the creation thread: `DoFetchOnTaskRunner`.
fn do_fetch_on_task_runner(
    fetcher_id: u64,
    request_params: RequestParams,
    request: Arc<RequestCore>,
) {
    let fetcher = SLOTS.with(|slots| {
        slots
            .borrow()
            .get(&fetcher_id)
            .and_then(|slot| slot.fetcher.clone())
    });
    match fetcher {
        Some(fetcher) => fetcher.fetch(request_params, request),
        // The fetcher was not bound yet, or it was shut down after this task was
        // posted.
        None => request.signal_immediate_error(),
    }
}

/// `CertNetFetcherRequestImpl`: the request that a caller waits on.
struct CertNetFetcherRequestImpl {
    core: Option<Arc<RequestCore>>,
}

impl CertNetFetcherRequest for CertNetFetcherRequestImpl {
    fn wait_for_result(&mut self) -> (Error, Vec<u8>) {
        let Some(core) = self.core.take() else {
            debug_assert!(false, "WaitForResult should only be called once");
            return (ERR_UNEXPECTED, Vec::new());
        };
        core.wait_for_result()
    }
}

impl Drop for CertNetFetcherRequestImpl {
    fn drop(&mut self) {
        if let Some(core) = self.core.take() {
            core.cancel_job();
        }
    }
}

/// `CertNetFetcherUrlLoader`: a `CertNetFetcher` that loads URLs through a
/// `URLLoaderFactory`. It is created and shut down on the creation thread. Its
/// fetch methods run on other threads, and block until the result is there.
/// Binds a new `URLLoaderFactory` receiver, as the reconnector of the C++ fetcher does.
pub type BindUrlLoaderFactoryCb = Rc<dyn Fn(PendingReceiver<dyn URLLoaderFactory>)>;

pub struct CertNetFetcherUrlLoader {
    /// The id of the fetcher in [`SLOTS`].
    id: u64,
    /// The creation thread's queue, `task_runner_`.
    task_runner: RemotePoster,
    /// The thread that created the fetcher.
    creation_thread: ThreadId,
    /// Upgrades while the creation thread's slot exists.
    creation_token: std::sync::Weak<()>,
}

impl CertNetFetcherUrlLoader {
    /// `CertNetFetcherUrlLoader()`: the creation thread is the thread that
    /// runs `queue`. The fetcher fails every request until
    /// [`Self::set_url_loader_factory_and_reconnector`] is called.
    pub fn new(queue: &TaskQueue) -> Self {
        let id = next_id();
        let token = Arc::new(());
        let creation_token = Arc::downgrade(&token);
        SLOTS.with(|slots| {
            slots.borrow_mut().insert(
                id,
                Slot {
                    queue: queue.clone(),
                    fetcher: None,
                    _token: token,
                },
            );
        });
        Self {
            id,
            task_runner: queue.remote_poster(),
            creation_thread: thread::current().id(),
            creation_token,
        }
    }

    /// `SetURLLoaderFactoryAndReconnector`. Enables the fetcher to load URLs
    /// with `factory`. If the factory disconnects, a new one is bound through
    /// `bind_new_url_loader_factory_cb`. This can be called once, before any
    /// fetch, on the creation thread.
    ///
    /// # Panics
    ///
    /// Panics when it is called on another thread, or a second time.
    pub fn set_url_loader_factory_and_reconnector(
        &self,
        factory: PendingRemote<dyn URLLoaderFactory>,
        bind_new_url_loader_factory_cb: Option<BindUrlLoaderFactoryCb>,
    ) {
        assert_eq!(
            thread::current().id(),
            self.creation_thread,
            "SetURLLoaderFactoryAndReconnector runs on the creation thread"
        );
        let queue = SLOTS.with(|slots| {
            slots
                .borrow()
                .get(&self.id)
                .map(|slot| (slot.queue.clone(), slot.fetcher.is_some()))
        });
        let Some((queue, already_set)) = queue else {
            panic!("CHECK failed: the fetcher is not on this thread");
        };
        assert!(
            !already_set,
            "CHECK failed: SetURLLoaderFactoryAndReconnector was called"
        );
        let fetcher = AsyncCertNetFetcherUrlLoader::new(
            self.id,
            queue,
            factory,
            bind_new_url_loader_factory_cb,
        );
        SLOTS.with(|slots| {
            if let Some(slot) = slots.borrow_mut().get_mut(&self.id) {
                slot.fetcher = Some(fetcher);
            }
        });
    }

    /// `GetDefaultTimeoutForTesting`: the timeout that a default fetch uses.
    pub fn get_default_timeout_for_testing() -> TimeDelta {
        get_timeout(CERT_NET_FETCHER_DEFAULT)
    }

    /// `DisconnectURLLoaderFactoryForTesting`: runs on the creation thread.
    pub fn disconnect_url_loader_factory_for_testing(&self) {
        let fetcher = fetcher_of(self.id);
        let Some(fetcher) = fetcher else {
            panic!("CHECK failed: the fetcher is not bound");
        };
        fetcher.disconnect_url_loader_factory_for_testing();
    }

    /// `DoFetch`: posts the request to the creation thread, and returns the
    /// handle that waits for it.
    fn do_fetch(&self, request_params: RequestParams) -> Box<dyn CertNetFetcherRequest> {
        // The caller thread cannot be the creation thread: a wait there would
        // never end.
        debug_assert_ne!(thread::current().id(), self.creation_thread);
        let request_core = Arc::new(RequestCore::new(
            self.task_runner.clone(),
            self.creation_thread,
        ));
        // A thread that has ended cannot run the request: it fails here, as
        // PostTask does on a task runner that is gone.
        if self.creation_token.upgrade().is_none() {
            request_core.signal_immediate_error();
            return Box::new(CertNetFetcherRequestImpl {
                core: Some(request_core),
            });
        }
        let id = self.id;
        let core_for_task = Arc::clone(&request_core);
        // If the queue is gone, the request is signalled with an error here. A
        // fetcher that is shut down before the task runs signals it there.
        let posted = self.task_runner.post(move || {
            do_fetch_on_task_runner(id, request_params, core_for_task);
        });
        if !posted {
            request_core.signal_immediate_error();
        }
        Box::new(CertNetFetcherRequestImpl {
            core: Some(request_core),
        })
    }
}

/// The async fetcher of an id, on this thread.
fn fetcher_of(id: u64) -> Option<Rc<AsyncCertNetFetcherUrlLoader>> {
    SLOTS.with(|slots| {
        slots
            .borrow()
            .get(&id)
            .and_then(|slot| slot.fetcher.clone())
    })
}

/// Removes the fetcher of `id` from this thread, and shuts it down.
fn remove_slot(id: u64) {
    let slot = SLOTS.with(|slots| slots.borrow_mut().remove(&id));
    if let Some(fetcher) = slot.and_then(|slot| slot.fetcher) {
        fetcher.shutdown();
    }
}

impl CertNetFetcher for CertNetFetcherUrlLoader {
    /// `Shutdown`: runs on the creation thread. It cancels the requests and
    /// drops the loaders. From another thread the work is posted.
    fn shutdown(&self) {
        let id = self.id;
        if thread::current().id() == self.creation_thread {
            let fetcher = SLOTS.with(|slots| {
                slots
                    .borrow_mut()
                    .get_mut(&id)
                    .and_then(|slot| slot.fetcher.take())
            });
            if let Some(fetcher) = fetcher {
                fetcher.shutdown();
            }
            return;
        }
        let _posted = self.task_runner.post(move || {
            let fetcher = SLOTS.with(|slots| {
                slots
                    .borrow_mut()
                    .get_mut(&id)
                    .and_then(|slot| slot.fetcher.take())
            });
            if let Some(fetcher) = fetcher {
                fetcher.shutdown();
            }
        });
    }

    fn fetch_ca_issuers(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest> {
        self.do_fetch(RequestParams {
            url: url.clone(),
            http_method: HttpMethod::Get,
            max_response_bytes: get_max_response_bytes(
                max_response_bytes,
                K_MAX_RESPONSE_SIZE_IN_BYTES_FOR_AIA,
            ),
            timeout: get_timeout(timeout_milliseconds),
        })
    }

    fn fetch_crl(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest> {
        self.do_fetch(RequestParams {
            url: url.clone(),
            http_method: HttpMethod::Get,
            max_response_bytes: get_max_response_bytes(
                max_response_bytes,
                K_MAX_RESPONSE_SIZE_IN_BYTES_FOR_CRL,
            ),
            timeout: get_timeout(timeout_milliseconds),
        })
    }

    fn fetch_ocsp(
        &self,
        url: &GURL,
        timeout_milliseconds: i32,
        max_response_bytes: i32,
    ) -> Box<dyn CertNetFetcherRequest> {
        self.do_fetch(RequestParams {
            url: url.clone(),
            http_method: HttpMethod::Get,
            max_response_bytes: get_max_response_bytes(
                max_response_bytes,
                K_MAX_RESPONSE_SIZE_IN_BYTES_FOR_AIA,
            ),
            timeout: get_timeout(timeout_milliseconds),
        })
    }
}

impl Drop for CertNetFetcherUrlLoader {
    /// The C++ destructor needs `Shutdown()` first. Here the shutdown is done
    /// too, so that the waiting callers are signalled.
    fn drop(&mut self) {
        let id = self.id;
        if thread::current().id() == self.creation_thread {
            remove_slot(id);
        } else {
            let _posted = self.task_runner.post(move || remove_slot(id));
        }
    }
}
