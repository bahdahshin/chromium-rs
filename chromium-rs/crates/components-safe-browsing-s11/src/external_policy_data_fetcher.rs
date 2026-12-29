// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/external_policy_data_fetcher.h`
//! and `.cc`.
//!
//! The C++ jobs run on a second sequence, the one of the caller of the
//! constructor of [`ExternalPolicyDataFetcher`]. Here the fetcher and the jobs
//! share one thread. The owner sequence is a [`SequencedTaskRunner`], and the job
//! sequence is a [`TaskQueue`], which [`SimpleURLLoader`] needs. Both are posted
//! to as in C++.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_CONNECTION_RESET, ERR_HTTP_RESPONSE_CODE_FAILURE,
    ERR_TEMPORARILY_THROTTLED, OK as NET_OK,
};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// The result of a fetch job. `ExternalPolicyDataFetcher::Result` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchResult {
    /// Successful fetch.
    Success,
    /// The connection was interrupted.
    ConnectionInterrupted,
    /// Another network error occurred.
    NetworkError,
    /// Problem at the server.
    ServerError,
    /// Client error.
    ClientError,
    /// Any other type of HTTP failure.
    HttpError,
    /// Received data exceeds maximum allowed size.
    MaxSizeExceeded,
}

/// The callback of a fetch job. If the fetch was successful, the result is
/// [`FetchResult::Success`] and the data is `Some`. Otherwise the data is `None`.
pub type FetchCallback = Box<dyn FnOnce(FetchResult, Option<Vec<u8>>)>;

/// Identifies a fetch job. It stands for the `Job*` of C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

/// The state that the jobs reach through a weak pointer.
#[derive(Default)]
struct FetcherState {
    jobs: BTreeMap<JobId, Rc<RefCell<Job>>>,
    next_job_id: u64,
}

/// Handles network fetch jobs for the external policy data updater by running
/// them on the job queue.
pub struct ExternalPolicyDataFetcher {
    state: Rc<RefCell<FetcherState>>,
    /// Task runner representing the sequence that `self` runs on.
    task_runner: Rc<dyn SequencedTaskRunner>,
    /// Task runner for running the fetch jobs.
    job_queue: TaskQueue,
    /// The information for the lazy creation of `cloned_url_loader_factory`.
    pending_url_loader_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>,
    /// The cloned factory, created on the first `start_job`.
    cloned_url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
}

impl ExternalPolicyDataFetcher {
    /// `task_runner` represents the sequence that `self` runs on. `job_queue` is
    /// the sequence of the fetch jobs; C++ takes it from the current default.
    /// `url_loader_factory` may be `None`, as in some tests of C++.
    pub fn new(
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_runner: Rc<dyn SequencedTaskRunner>,
        job_queue: TaskQueue,
    ) -> Self {
        let pending_url_loader_factory = url_loader_factory.map(|factory| factory.clone_pending());
        Self {
            state: Rc::new(RefCell::new(FetcherState::default())),
            task_runner,
            job_queue,
            pending_url_loader_factory,
            cloned_url_loader_factory: None,
        }
    }

    /// Fetches data from `url` and invokes `callback` with the result. If a fetch
    /// should be retried after an error, it is the caller's responsibility to
    /// call `start_job` again. Returns the identifier of the job. The job stays
    /// owned by `self`.
    ///
    /// # Panics
    ///
    /// Panics if `max_size` is negative (the C++ `DCHECK_GE`), or if the fetcher
    /// was created without a URL loader factory (the C++ `Create(nullptr)`
    /// fails).
    pub fn start_job(&mut self, url: &GURL, max_size: i64, callback: FetchCallback) -> JobId {
        assert!(max_size >= 0, "max_size must not be negative");
        if self.cloned_url_loader_factory.is_none() {
            let pending = self
                .pending_url_loader_factory
                .take()
                .expect("the fetcher has no URL loader factory");
            self.cloned_url_loader_factory = Some(pending.create_factory());
        }
        let cloned = self
            .cloned_url_loader_factory
            .as_ref()
            .expect("the cloned factory was created above");
        let pending_clone = cloned.clone_pending();

        let id = {
            let mut state = self.state.borrow_mut();
            let id = JobId(state.next_job_id);
            state.next_job_id += 1;
            id
        };
        let job = Job::new(
            id,
            self.job_queue.clone(),
            pending_clone,
            Rc::downgrade(&self.state),
            self.task_runner.clone(),
            callback,
            max_size,
        );
        self.state.borrow_mut().jobs.insert(id, job.clone());

        let url = url.clone();
        self.job_queue
            .post(move || Job::start(&job, &url, max_size));
        id
    }

    /// Cancels the fetch job `job`. The job is canceled silently, without
    /// invoking its callback. Unknown jobs are ignored.
    pub fn cancel_job(&mut self, job: JobId) {
        let removed = self.state.borrow_mut().jobs.remove(&job);
        debug_assert!(removed.is_some(), "CancelJob of an unknown job");
        if let Some(job) = removed {
            // The job is removed from the jobs at once. The loader is destroyed on
            // the job queue, and the job lives until then, as in C++.
            let keep_alive = job.clone();
            self.job_queue.post(move || {
                Job::cancel(&keep_alive);
                drop(keep_alive);
            });
        }
    }
}

impl Drop for ExternalPolicyDataFetcher {
    fn drop(&mut self) {
        let ids: Vec<JobId> = self.state.borrow().jobs.keys().copied().collect();
        for id in ids {
            self.cancel_job(id);
        }
    }
}

/// `ExternalPolicyDataFetcher::OnJobFinished`: runs on the owner sequence. The
/// callback runs only if the job is still in the fetcher.
fn on_job_finished(
    state: Weak<RefCell<FetcherState>>,
    job_id: JobId,
    callback: FetchCallback,
    result: FetchResult,
    data: Option<Vec<u8>>,
) {
    // A dead fetcher is the case in which C++ drops the bound weak pointer.
    let Some(state) = state.upgrade() else {
        return;
    };
    if !state.borrow().jobs.contains_key(&job_id) {
        // The job was canceled, and it was removed before the reply arrived.
        return;
    }
    callback(result, data);
    // The job is deleted after the callback, as in C++.
    let removed = state.borrow_mut().jobs.remove(&job_id);
    drop(removed);
}

/// The network side of one fetch job. C++ `ExternalPolicyDataFetcher::Job`.
struct Job {
    id: JobId,
    /// The job sequence, where the loader is created and destroyed.
    queue: TaskQueue,
    /// The factory of the job, until the job starts.
    pending_url_loader_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>,
    fetcher: Weak<RefCell<FetcherState>>,
    fetcher_task_runner: Rc<dyn SequencedTaskRunner>,
    callback: Option<FetchCallback>,
    url_loader: Option<Rc<SimpleURLLoader>>,
    response_body: Vec<u8>,
    max_size: i64,
    self_weak: Weak<RefCell<Job>>,
}

impl Job {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: JobId,
        queue: TaskQueue,
        pending_url_loader_factory: Box<dyn PendingSharedURLLoaderFactory>,
        fetcher: Weak<RefCell<FetcherState>>,
        fetcher_task_runner: Rc<dyn SequencedTaskRunner>,
        callback: FetchCallback,
        max_size: i64,
    ) -> Rc<RefCell<Job>> {
        Rc::new_cyclic(|self_weak| {
            RefCell::new(Job {
                id,
                queue,
                pending_url_loader_factory: Some(pending_url_loader_factory),
                fetcher,
                fetcher_task_runner,
                callback: Some(callback),
                url_loader: None,
                response_body: Vec::new(),
                max_size,
                self_weak: self_weak.clone(),
            })
        })
    }

    /// `Job::Cancel`: runs on the job queue. Releases the URL loader, so that
    /// no further response is delivered. The loader is dropped after the
    /// borrow of the job ends.
    fn cancel(job: &Rc<RefCell<Job>>) {
        let loader = job.borrow_mut().url_loader.take();
        drop(loader);
    }

    /// `Job::Start`: runs on the job queue.
    fn start(job: &Rc<RefCell<Job>>, url: &GURL, max_size: i64) {
        let (queue, pending, self_weak) = {
            let mut this = job.borrow_mut();
            this.max_size = max_size;
            (
                this.queue.clone(),
                this.pending_url_loader_factory.take(),
                this.self_weak.clone(),
            )
        };

        let request = ResourceRequest {
            url: url.clone(),
            load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
            credentials_mode: CredentialsMode::kOmit,
            ..ResourceRequest::default()
        };

        let tag = define_network_traffic_annotation(
            StringLiteralToHash::new("external_policy_fetcher"),
            TRAFFIC_ANNOTATION_TEXT,
        );
        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: tag.unique_id_hash_code as u32,
        };

        let loader = Rc::new(SimpleURLLoader::create(
            queue,
            Box::new(request),
            annotation,
        ));
        loader.set_retry_options(3, SimpleURLLoader::RETRY_ON_NETWORK_CHANGE);
        let response_weak = self_weak.clone();
        loader.set_on_response_started_callback(Box::new(move |_final_url, response_head| {
            if let Some(job) = response_weak.upgrade() {
                Job::on_response_started(&job, response_head);
            }
        }));

        let Some(pending) = pending else {
            // The job was started without a factory: the C++ `Create(nullptr)` fails.
            panic!("the fetch job has no URL loader factory");
        };
        let factory: Rc<dyn SharedURLLoaderFactory> = pending.create_factory();
        let consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>> =
            Rc::new(RefCell::new(JobStreamConsumer { job: self_weak }));

        job.borrow_mut().url_loader = Some(loader.clone());
        // The request starts with the job borrow released, since the loader may
        // call back into the job at once.
        loader.download_as_stream(Some(factory), consumer);
    }

    /// `Job::OnResponseStarted`.
    fn on_response_started(job: &Rc<RefCell<Job>>, response_head: &URLResponseHead) {
        let max_size = job.borrow().max_size;
        if response_head.content_length != -1 && response_head.content_length > max_size {
            let loader = job.borrow_mut().url_loader.take();
            drop(loader);
            Job::report_finished(job, FetchResult::MaxSizeExceeded, None);
        }
    }

    /// `Job::OnDataReceived`.
    fn on_data_received(job: &Rc<RefCell<Job>>, data: &[u8], resume: Box<dyn FnOnce()>) {
        let exceeded = {
            let this = job.borrow();
            let total = this.response_body.len() as u64 + data.len() as u64;
            total > this.max_size as u64
        };
        if exceeded {
            let loader = job.borrow_mut().url_loader.take();
            drop(loader);
            Job::report_finished(job, FetchResult::MaxSizeExceeded, None);
            return;
        }
        job.borrow_mut().response_body.extend_from_slice(data);
        resume();
    }

    /// `Job::OnComplete`. The loader is taken out first, as in C++.
    fn on_complete(job: &Rc<RefCell<Job>>) {
        let Some(loader) = job.borrow_mut().url_loader.take() else {
            return;
        };

        let response_code = loader.with_response_info(|info| {
            info.and_then(|head| head.headers.as_ref())
                .map_or(0, |headers| response_code_of_headers(&headers.headers))
        });
        let net_error = loader.net_error();

        let (result, data) = if net_error == ERR_CONNECTION_RESET
            || net_error == ERR_TEMPORARILY_THROTTLED
            || net_error == ERR_CONNECTION_CLOSED
        {
            // The connection was interrupted.
            (FetchResult::ConnectionInterrupted, None)
        } else if net_error == ERR_HTTP_RESPONSE_CODE_FAILURE {
            // A non-2xx HTTP response has been received.
            if response_code >= 500 {
                (FetchResult::ServerError, None)
            } else if response_code >= 400 {
                (FetchResult::ClientError, None)
            } else {
                (FetchResult::HttpError, None)
            }
        } else if net_error != NET_OK {
            (FetchResult::NetworkError, None)
        } else {
            let body = std::mem::take(&mut job.borrow_mut().response_body);
            (FetchResult::Success, Some(body))
        };

        drop(loader);
        Job::report_finished(job, result, data);
    }

    /// `Job::OnRetry`.
    fn on_retry(job: &Rc<RefCell<Job>>, start_retry: Box<dyn FnOnce()>) {
        job.borrow_mut().response_body.clear();
        start_retry();
    }

    /// `Job::ReportFinished`: posts the result to the owner sequence.
    fn report_finished(job: &Rc<RefCell<Job>>, result: FetchResult, data: Option<Vec<u8>>) {
        let (runner, callback, id, fetcher) = {
            let mut this = job.borrow_mut();
            let Some(callback) = this.callback.take() else {
                return;
            };
            (
                this.fetcher_task_runner.clone(),
                callback,
                this.id,
                this.fetcher.clone(),
            )
        };
        runner.post_task(Box::new(move || {
            on_job_finished(fetcher, id, callback, result, data);
        }));
    }
}

/// The stream consumer of a job. It holds the job weakly, as the loader is
/// owned by the job.
struct JobStreamConsumer {
    job: Weak<RefCell<Job>>,
}

impl SimpleURLLoaderStreamConsumer for JobStreamConsumer {
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        if let Some(job) = self.job.upgrade() {
            Job::on_data_received(&job, data, resume);
        }
    }

    fn on_complete(&mut self, _success: bool) {
        if let Some(job) = self.job.upgrade() {
            Job::on_complete(&job);
        }
    }

    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>) {
        if let Some(job) = self.job.upgrade() {
            Job::on_retry(&job, start_retry);
        }
    }
}

/// The traffic annotation text of the fetch jobs, as the C++ raw string of
/// `DefineNetworkTrafficAnnotation("external_policy_fetcher", ...)`, with the
/// string literal parts joined.
const TRAFFIC_ANNOTATION_TEXT: &str = r#"
        semantics {
          sender: "Cloud Policy"
          description:
            "Used to fetch policy for extensions, policy-controlled wallpaper, and custom terms of service."
          trigger:
            "Periodically loaded when a managed user is signed in to Chrome."
          data:
            "This request does not send any data. It loads external resources by a unique URL provided by the admin."
          destination: GOOGLE_OWNED_SERVICE
        }
        policy {
          cookies_allowed: NO
          setting:
            "This feature cannot be controlled by Chrome settings, but users can sign out of Chrome to disable it."
          policy_exception_justification:
            "Not implemented, considered not useful. This request is part of the policy fetcher itself."
        }"#;

/// The `response_code()` of a serialized header block. It is read with the
/// headers parser, as the C++ `HttpResponseHeaders` constructor does, and only
/// the status line matters here.
fn response_code_of_headers(raw_headers: &[u8]) -> i32 {
    HttpResponseHeaders::new(&StatusLineOnlyDeps, raw_headers).response_code()
}

/// The parts of `ResponseHeadersDeps` that the response code does not use. The
/// parsing of dates, content types and histograms is not needed here.
struct StatusLineOnlyDeps;

impl ResponseHeadersDeps for StatusLineOnlyDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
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
