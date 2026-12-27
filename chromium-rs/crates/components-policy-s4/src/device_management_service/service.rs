// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The service, its jobs and the scope queues of
//! `components/policy/core/common/cloud/device_management_service.cc`.
//!
//! The C++ `base::SequencedTaskRunner` is a [`TaskQueue`]. Timers are tasks
//! that are posted with a delay and cancelled with their [`TaskId`]. The
//! `WeakPtr`s of the C++ code are [`Weak`] pointers, and the epoch of
//! `Shutdown()` invalidates the ones of the service.
//!
//! The URL loader is the trait [`SharedUrlLoaderFactory`]. Its completion
//! callback is never run inside the call that starts the request.
//!
//! Borrows of the service state are never held while a job runs, since a job
//! can call back into the service.

use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use components_policy_s1::network_name_cache::NetworkNameCache;
use components_policy_s2::features::{
    DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT, QUEUE_CONTENDING_DM_SERVER_REQUESTS,
};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;

use super::Configuration;
use super::{
    get_config_retry_success_bucket, get_job_type_as_string, get_retry_delay,
    DMServerConfigRetryResult, DMServerRequestSuccess, JobConfiguration, JobRetryState, JobType,
    QueuePriority, RetryMethod,
};
use net_base_s2::net_error_list::OK;

/// The retry delay that a new service starts with (`g_retry_delay_ms`).
const DEFAULT_RETRY_DELAY_MS: i64 = 10_000;

/// What a `SimpleURLLoader` reports about the response (`ResponseInfo()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderResponseInfo {
    /// `proxy_chain.IsValid() && !proxy_chain.is_direct()`.
    pub was_fetched_via_proxy: bool,
    /// `mime_type`, as the bytes of the response header.
    pub mime_type: Vec<u8>,
    /// `headers->response_code()`. `None` if the response has no headers.
    pub response_code: Option<i32>,
}

/// What a `SimpleURLLoader` reports when the download is complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderResult {
    /// `NetError()`.
    pub net_error: i32,
    /// `ResponseInfo()`, or `None` if the request produced no response.
    pub response_info: Option<LoaderResponseInfo>,
    /// The body, or `None` if there is none (the C++ `std::optional` is empty).
    pub response_body: Option<Vec<u8>>,
}

/// The request for `SimpleURLLoader::Create` with the setters that the job calls.
pub struct LoaderRequest {
    /// The request built by the configuration (`GetResourceRequest`).
    pub resource_request: ResourceRequest,
    /// The annotation of the request (`GetTrafficAnnotationTag`).
    pub traffic_annotation: NetworkTrafficAnnotationTag,
    /// `AttachStringForUpload`: the body.
    pub payload: Vec<u8>,
    /// `AttachStringForUpload`: the content type of the body.
    pub content_type: String,
    /// `SetAllowHttpErrorResults(true)`.
    pub allow_http_error_results: bool,
    /// `SetTimeoutDuration`, if the configuration has a timeout.
    pub timeout: Option<TimeDelta>,
}

/// The URL loader of the service: `network::SharedURLLoaderFactory`, with the
/// `SimpleURLLoader` on top of it.
pub trait SharedUrlLoaderFactory {
    /// Starts the request. `on_complete` is called once, with the result, later
    /// than this call. Dropping the returned handle cancels the request, as
    /// destroying a `SimpleURLLoader` does.
    fn download_to_string(
        &self,
        request: LoaderRequest,
        on_complete: Box<dyn FnOnce(LoaderResult)>,
    ) -> LoaderHandle;
}

/// The download of one attempt. Dropping it cancels the download, as destroying
/// the `SimpleURLLoader` does.
pub struct LoaderHandle {
    cancel: Option<Box<dyn FnOnce()>>,
}

impl LoaderHandle {
    /// A handle whose drop runs `cancel`.
    pub fn new(cancel: impl FnOnce() + 'static) -> Self {
        Self {
            cancel: Some(Box::new(cancel)),
        }
    }
}

impl Drop for LoaderHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

/// `GetQueueSlotTimeout()`: the slot timeout of the feature
/// `kDMServerRequestQueueSlotTimeout`, or its default when the value is not
/// positive or is infinite. Pass the value of
/// [`components_policy_s2::features::DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT`].
pub fn get_queue_slot_timeout(configured: TimeDelta) -> TimeDelta {
    if configured.in_micros() > 0 && !configured.is_infinite() {
        configured
    } else {
        DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT.default
    }
}

/// `WeakPtr<DeviceManagementService>`: a weak reference that `Shutdown()`
/// invalidates.
#[derive(Clone)]
struct ServiceLink {
    weak: Weak<RefCell<ServiceState>>,
    epoch: u64,
}

impl ServiceLink {
    fn get(&self) -> Option<DeviceManagementService> {
        let state = self.weak.upgrade()?;
        let valid = state.borrow().epoch == self.epoch;
        valid.then_some(DeviceManagementService { state })
    }
}

/// The state of a service, shared with its jobs and its timers.
struct ServiceState {
    configuration: Box<dyn Configuration>,
    initialized: bool,
    /// Jobs that were created before `Initialize` (`queued_jobs_`).
    queued_jobs: Vec<Weak<RefCell<JobImpl>>>,
    /// The scope queues, by scope key.
    scope_queues: BTreeMap<String, ScopeQueue>,
    next_sequence_number: u64,
    next_lease_id: u64,
    next_job_id: u64,
    /// Changed by `Shutdown()`. A link with an older epoch is not valid.
    epoch: u64,
    /// `g_retry_delay_ms`. It is shared with the jobs, which read it at each retry.
    retry_delay_ms: Rc<Cell<i64>>,
    /// The feature list of the process. Passed to the service instead of read
    /// from a global.
    features: Rc<FeatureList>,
    task_queue: TaskQueue,
    histograms: Histograms,
    random: Rc<dyn Random>,
    network_name_cache: Option<NetworkNameCache>,
}

/// One request that is waiting for, or holds, the slot of its scope.
struct PendingQueueEntry {
    job: Weak<RefCell<JobImpl>>,
    job_id: u64,
    priority: QueuePriority,
    sequence_number: u64,
    enqueue_time: TimeTicks,
}

/// The state of one scope key (`ScopeQueue`).
struct ScopeQueue {
    task_queue: TaskQueue,
    /// The slot holder. Its lease ID is in `active_lease_id`.
    active_job: Option<Weak<RefCell<JobImpl>>>,
    /// 0 when no lease is active. Valid lease IDs start at 1.
    active_lease_id: u64,
    /// The watchdog timer of the slot holder.
    watchdog: Option<TaskId>,
    pending: Vec<PendingQueueEntry>,
}

impl ScopeQueue {
    fn new(task_queue: TaskQueue) -> Self {
        Self {
            task_queue,
            active_job: None,
            active_lease_id: 0,
            watchdog: None,
            pending: Vec::new(),
        }
    }

    /// `active_job` is set and its job still exists.
    fn has_live_active_job(&self) -> bool {
        self.active_job
            .as_ref()
            .is_some_and(|job| job.strong_count() > 0)
    }

    /// `watchdog_timer.Stop()`.
    fn stop_watchdog(&mut self) {
        if let Some(id) = self.watchdog.take() {
            self.task_queue.cancel(id);
        }
    }
}

impl Drop for ScopeQueue {
    /// Destroying the queue stops its timer, as destroying a `OneShotTimer` does.
    fn drop(&mut self) {
        self.stop_watchdog();
    }
}

/// `DeviceManagementService`: starts and queues the requests of the DM server.
/// The state is shared with the jobs and the timers, which hold weak references.
pub struct DeviceManagementService {
    state: Rc<RefCell<ServiceState>>,
}

/// The request of the caller (`DeviceManagementService::Job`). The caller owns
/// it. Dropping it cancels the request: a lease is released, and the job is
/// removed from its scope queue.
pub struct Job {
    job: Rc<RefCell<JobImpl>>,
}

/// `DeviceManagementService::JobForTesting`: a test handle on a job.
#[derive(Clone, Default)]
pub struct JobForTesting {
    job: Weak<RefCell<JobImpl>>,
}

impl JobForTesting {
    fn for_job(job: &Rc<RefCell<JobImpl>>) -> Self {
        Self {
            job: Rc::downgrade(job),
        }
    }

    /// `IsActive()`: the job still exists and has not been deactivated.
    pub fn is_active(&self) -> bool {
        self.job.strong_count() > 0
    }

    /// `Deactivate()`: forgets the job, without cancelling it.
    pub fn deactivate(&mut self) {
        self.job = Weak::new();
    }

    /// `GetConfigurationForTesting()`: gives the configuration of the job to
    /// `f`.
    ///
    /// # Panics
    ///
    /// Panics if the job is not active (`CHECK(IsActive())` in C++).
    pub fn with_configuration_for_testing<R>(
        &self,
        f: impl FnOnce(&mut dyn JobConfiguration) -> R,
    ) -> R {
        let job = match self.job.upgrade() {
            Some(job) => job,
            None => panic!("the job is not active"),
        };
        let mut job = job.borrow_mut();
        f(job.config.as_mut())
    }

    /// `SetResponseForTesting()`: completes the job with the given response, as
    /// if the URL loader had finished. The job is not started again and its
    /// retry is not scheduled.
    ///
    /// # Panics
    ///
    /// Panics if the job is not active (`CHECK(IsActive())` in C++).
    pub fn set_response_for_testing(
        &self,
        net_error: i32,
        response_code: i32,
        response_body: &[u8],
        mime_type: &[u8],
        was_fetched_via_proxy: bool,
    ) -> RetryMethod {
        let job = match self.job.upgrade() {
            Some(job) => job,
            None => panic!("the job is not active"),
        };
        JobImpl::on_url_loader_complete_internal(
            &job,
            response_body,
            mime_type,
            net_error,
            response_code,
            was_fetched_via_proxy,
            true,
        )
    }
}

/// `DeviceManagementService::JobImpl`: one request, from creation to the end
/// of its retries.
struct JobImpl {
    job_id: u64,
    config: Box<dyn JobConfiguration>,
    retry: JobRetryState,
    service: ServiceLink,
    task_queue: TaskQueue,
    histograms: Histograms,
    retry_delay_ms: Rc<Cell<i64>>,
    random: Rc<dyn Random>,
    features: Rc<FeatureList>,
    weak_self: Weak<RefCell<JobImpl>>,
    /// Counts the URL loaders of this job. A completion of an older loader is
    /// ignored, as the C++ destroys the old loader.
    loader_generation: u64,
    /// The scope and the lease ID of the slot that this job holds
    /// (`active_lease_scope_`, `active_lease_id_`).
    active_lease: Option<(String, u64)>,
    /// The scope in which this job waits (`pending_queue_scope_`).
    pending_queue_scope: Option<String>,
    /// The URL loader of the current attempt (`url_loader_`). Replacing it
    /// cancels the previous download.
    url_loader: Option<LoaderHandle>,
}

impl Drop for JobImpl {
    /// `JobImpl::~JobImpl`: releases the lease, and leaves the scope queue.
    fn drop(&mut self) {
        release_queue_state(
            self.service.get(),
            self.active_lease.take(),
            self.pending_queue_scope.take(),
            self.config.get_type(),
            self.job_id,
        );
    }
}

/// Gives back the slot of a job and leaves its scope queue. Used when the job
/// is destroyed, or when the caller cancels it.
fn release_queue_state(
    service: Option<DeviceManagementService>,
    active_lease: Option<(String, u64)>,
    pending_queue_scope: Option<String>,
    job_type: JobType,
    job_id: u64,
) {
    if let Some((scope, lease_id)) = active_lease {
        if let Some(service) = &service {
            service.release_scope_lease(&scope, lease_id, job_type);
        }
    }
    if let Some(scope) = pending_queue_scope {
        if let Some(service) = &service {
            service.remove_pending_queued_job(&scope, job_id);
        }
    }
}

impl Drop for Job {
    /// `~Job()`: the request is cancelled now. If the job is running a callback
    /// at this moment, the cancellation is done when the job is destroyed.
    fn drop(&mut self) {
        let Ok(mut job) = self.job.try_borrow_mut() else {
            return;
        };
        let active_lease = job.active_lease.take();
        let pending_queue_scope = job.pending_queue_scope.take();
        let job_type = job.config.get_type();
        let job_id = job.job_id;
        let service = job.service.get();
        drop(job);
        release_queue_state(service, active_lease, pending_queue_scope, job_type, job_id);
    }
}

impl JobImpl {
    /// `JobImpl::Start()` and `CreateUrlLoader()`: starts one attempt.
    fn start(job: &Rc<RefCell<JobImpl>>) {
        let (factory, request, generation, weak) = {
            let mut j = job.borrow_mut();
            j.loader_generation += 1;
            let generation = j.loader_generation;
            let resource_request = j
                .config
                .get_resource_request(j.retry.bypass_proxy, j.retry.last_error);
            let request = LoaderRequest {
                resource_request,
                traffic_annotation: j.config.get_traffic_annotation_tag(),
                payload: j.config.get_payload(),
                content_type: j.config.get_content_type(),
                allow_http_error_results: true,
                timeout: j.config.get_timeout_duration(),
            };
            let factory = j.config.get_url_loader_factory();
            (factory, request, generation, j.weak_self.clone())
        };
        let handle = factory.download_to_string(
            request,
            Box::new(move |result: LoaderResult| {
                if let Some(job) = weak.upgrade() {
                    JobImpl::on_url_loader_complete(&job, generation, result);
                }
            }),
        );
        job.borrow_mut().url_loader = Some(handle);
    }

    /// `OnURLLoaderComplete(response_body)`: reads the response of the loader
    /// and passes it on.
    fn on_url_loader_complete(job: &Rc<RefCell<JobImpl>>, generation: u64, result: LoaderResult) {
        if job.borrow().loader_generation != generation {
            return;
        }
        let (response_code, was_fetched_via_proxy, mime_type) = match &result.response_info {
            Some(info) => (
                info.response_code.unwrap_or(0),
                info.was_fetched_via_proxy,
                info.mime_type.clone(),
            ),
            None => (0, false, Vec::new()),
        };
        let body = result.response_body.unwrap_or_default();
        JobImpl::on_url_loader_complete_internal(
            job,
            &body,
            &mime_type,
            result.net_error,
            response_code,
            was_fetched_via_proxy,
            false,
        );
    }

    /// `OnURLLoaderCompleteInternal`: decides on a retry, or hands the response
    /// to the configuration.
    fn on_url_loader_complete_internal(
        job: &Rc<RefCell<JobImpl>>,
        response_body: &[u8],
        mime_type: &[u8],
        net_error: i32,
        response_code: i32,
        was_fetched_via_proxy: bool,
        is_test: bool,
    ) -> RetryMethod {
        let retry_method = job.borrow_mut().should_retry(
            response_body,
            mime_type,
            response_code,
            net_error,
            was_fetched_via_proxy,
        );

        if retry_method == RetryMethod::NoRetry {
            // Release the slot before the callback, so that a job started from
            // the callback does not see this job as still holding the lease.
            JobImpl::release_lease_if_held(job);
            JobImpl::handle_response_data(job, response_body, net_error, response_code);
            return retry_method;
        }

        let retry_delay = {
            let mut j = job.borrow_mut();
            j.config.on_before_retry(response_code, response_body);
            get_retry_delay(
                retry_method,
                j.retry.total_retries(),
                j.retry_delay_ms.get(),
                j.random.as_ref(),
            )
        };

        if !is_test {
            if retry_method == RetryMethod::RetryWithDelay {
                // Release the slot during the backoff, so that waiting jobs can
                // go on. Immediate retries keep their lease.
                JobImpl::release_lease_if_held(job);
            }
            let (queued, task_queue, weak) = {
                let j = job.borrow();
                let queued = j.config.get_queueing_info().is_some()
                    && j.features.is_enabled(&QUEUE_CONTENDING_DM_SERVER_REQUESTS);
                (queued, j.task_queue.clone(), j.weak_self.clone())
            };
            if queued {
                task_queue.post_delayed(retry_delay, move || {
                    if let Some(job) = weak.upgrade() {
                        JobImpl::on_retry_timer_fired(&job);
                    }
                });
            } else {
                task_queue.post_delayed(retry_delay, move || {
                    if let Some(job) = weak.upgrade() {
                        JobImpl::start(&job);
                    }
                });
            }
        }
        retry_method
    }

    /// `JobImpl::ShouldRetry`: the retry for a finished attempt, with the UMA
    /// record of the response code of a configuration retry.
    fn should_retry(
        &mut self,
        response_body: &[u8],
        mime_type: &[u8],
        response_code: i32,
        net_error: i32,
        was_fetched_via_proxy: bool,
    ) -> RetryMethod {
        let before = self.retry.config_retries_count;
        let retry_method = self.retry.should_retry(
            self.config.as_mut(),
            response_body,
            mime_type,
            response_code,
            net_error,
            was_fetched_via_proxy,
        );
        if self.retry.config_retries_count > before
            && self.config.should_record_uma()
            && net_error == OK
            && response_code != 0
        {
            let name = format!(
                "Enterprise.DMServerRetryResponseCode.{}",
                get_job_type_as_string(self.config.get_type())
            );
            self.histograms.record(&name, i64::from(response_code));
        }
        retry_method
    }

    /// `HandleResponseData`: records the outcome, and hands the response to the
    /// configuration.
    fn handle_response_data(
        job: &Rc<RefCell<JobImpl>>,
        response_body: &[u8],
        net_error: i32,
        response_code: i32,
    ) {
        let mut j = job.borrow_mut();
        let uma_name = if j.config.should_record_uma() {
            Some(j.config.get_uma_name())
        } else {
            None
        };
        let type_name = get_job_type_as_string(j.config.get_type());

        if net_error != OK {
            if let Some(name) = uma_name {
                j.histograms.record(
                    &name,
                    i64::from(DMServerRequestSuccess::RequestFailed as i32),
                );
                j.record_config_retry_result(false);
            }
            j.config.on_url_load_complete(net_error, response_code, &[]);
            return;
        }

        if response_code != DeviceManagementService::SUCCESS {
            if let Some(name) = uma_name {
                j.histograms.record(
                    &name,
                    i64::from(DMServerRequestSuccess::RequestError as i32),
                );
                j.histograms.record(
                    &format!("Enterprise.DMServerResponseCode.{type_name}"),
                    i64::from(response_code),
                );
                j.record_config_retry_result(false);
            }
        } else {
            // Success after total_retries() retries.
            let retries = j.retry.total_retries();
            if let Some(name) = uma_name {
                j.histograms.record(&name, i64::from(retries));
                j.record_config_retry_result(true);
            }
        }

        j.config
            .on_url_load_complete(net_error, response_code, response_body);
    }

    /// `RecordConfigRetryResultUma`: the outcome of a job that was retried by
    /// its configuration.
    fn record_config_retry_result(&self, succeeded: bool) {
        if self.retry.config_retries_count == 0 {
            return;
        }
        let result = if succeeded {
            // Not recorded if the count is not 1 to 3, where C++ calls NOTREACHED.
            match get_config_retry_success_bucket(self.retry.config_retries_count) {
                Some(bucket) => bucket as i64,
                None => return,
            }
        } else {
            DMServerConfigRetryResult::Failed as i64
        };
        self.histograms.record(
            &format!(
                "Enterprise.DMServerConfigRetryResult.{}",
                get_job_type_as_string(self.config.get_type())
            ),
            result,
        );
    }

    /// `ReleaseLeaseIfHeld()`.
    fn release_lease_if_held(job: &Rc<RefCell<JobImpl>>) {
        let (lease, service, job_type) = {
            let mut j = job.borrow_mut();
            let job_type = j.config.get_type();
            (j.active_lease.take(), j.service.get(), job_type)
        };
        if let (Some((scope, lease_id)), Some(service)) = (lease, service) {
            service.release_scope_lease(&scope, lease_id, job_type);
        }
    }

    /// `OnRetryTimerFired()`.
    fn on_retry_timer_fired(job: &Rc<RefCell<JobImpl>>) {
        let (service, holds_lease) = {
            let j = job.borrow();
            (j.service.get(), j.active_lease.is_some())
        };
        let Some(service) = service else {
            return;
        };
        if holds_lease {
            JobImpl::start(job);
        } else {
            service.on_job_retry_ready(job);
        }
    }
}

impl DeviceManagementService {
    /// `DeviceManagementService(configuration)`. The task queue is the one of the
    /// caller (`SequencedTaskRunner::GetCurrentDefault()` in C++). `features` is
    /// the feature list of the process.
    ///
    /// # Panics
    ///
    /// The C++ `DCHECK(configuration_)` does not apply, since the configuration
    /// is not optional here.
    pub fn new(
        configuration: Box<dyn Configuration>,
        task_queue: TaskQueue,
        features: FeatureList,
        histograms: Histograms,
        random: Rc<dyn Random>,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(ServiceState {
                configuration,
                initialized: false,
                queued_jobs: Vec::new(),
                scope_queues: BTreeMap::new(),
                next_sequence_number: 0,
                next_lease_id: 0,
                next_job_id: 0,
                epoch: 0,
                retry_delay_ms: Rc::new(Cell::new(DEFAULT_RETRY_DELAY_MS)),
                features: Rc::new(features),
                task_queue,
                histograms,
                random,
                network_name_cache: None,
            })),
        }
    }

    fn link(&self) -> ServiceLink {
        let epoch = self.state.borrow().epoch;
        ServiceLink {
            weak: Rc::downgrade(&self.state),
            epoch,
        }
    }

    fn task_queue(&self) -> TaskQueue {
        self.state.borrow().task_queue.clone()
    }

    /// Posts `task` to run on the service, unless the service was shut down in
    /// the meantime.
    fn post_task(&self, task: impl FnOnce(&DeviceManagementService) + 'static) {
        let link = self.link();
        self.task_queue().post(move || {
            if let Some(service) = link.get() {
                task(&service);
            }
        });
    }

    /// `configuration()`.
    pub fn configuration(&self) -> Ref<'_, dyn Configuration> {
        Ref::map(self.state.borrow(), |state| state.configuration.as_ref())
    }

    /// `network_name_cache()`: the cache, or `None` if none was set.
    pub fn network_name_cache(&self) -> Option<Ref<'_, NetworkNameCache>> {
        Ref::filter_map(self.state.borrow(), |state| {
            state.network_name_cache.as_ref()
        })
        .ok()
    }

    /// `SetNetworkNameCache()`.
    pub fn set_network_name_cache(&self, network_name_cache: NetworkNameCache) {
        self.state.borrow_mut().network_name_cache = Some(network_name_cache);
    }

    /// `SetRetryDelayForTesting()`: sets the base retry delay of this service and
    /// of the jobs that it makes.
    ///
    /// # Panics
    ///
    /// Panics if the delay is negative (`CHECK_GE` in C++).
    pub fn set_retry_delay_for_testing(&self, retry_delay_ms: i64) {
        assert!(retry_delay_ms >= 0, "the retry delay must not be negative");
        let state = self.state.borrow();
        state.retry_delay_ms.set(retry_delay_ms);
    }

    /// `CreateJob(config)`: creates a job, and starts it or queues it.
    pub fn create_job(&self, config: Box<dyn JobConfiguration>) -> Job {
        let job = self.new_job(config);
        self.add_job(&job);
        Job { job }
    }

    /// `CreateJobForTesting(config)`: creates a job without starting it.
    pub fn create_job_for_testing(
        &self,
        config: Box<dyn JobConfiguration>,
    ) -> (Job, JobForTesting) {
        let job = self.new_job(config);
        let handle = JobForTesting::for_job(&job);
        (Job { job }, handle)
    }

    /// `GetTaskRunnerForTesting()`.
    pub fn get_task_runner_for_testing(&self) -> TaskQueue {
        self.task_queue()
    }

    fn new_job(&self, config: Box<dyn JobConfiguration>) -> Rc<RefCell<JobImpl>> {
        let (job_id, service, task_queue, histograms, retry_delay_ms, random, features) = {
            let mut state = self.state.borrow_mut();
            state.next_job_id += 1;
            let link = ServiceLink {
                weak: Rc::downgrade(&self.state),
                epoch: state.epoch,
            };
            (
                state.next_job_id,
                link,
                state.task_queue.clone(),
                state.histograms.clone(),
                state.retry_delay_ms.clone(),
                state.random.clone(),
                state.features.clone(),
            )
        };
        Rc::new_cyclic(|weak| {
            RefCell::new(JobImpl {
                job_id,
                config,
                retry: JobRetryState::default(),
                service,
                task_queue,
                histograms,
                retry_delay_ms,
                random,
                features,
                weak_self: weak.clone(),
                loader_generation: 0,
                active_lease: None,
                pending_queue_scope: None,
                url_loader: None,
            })
        })
    }

    /// `AddJob(job)`: starts the job if the service is initialized, and queues it
    /// otherwise.
    fn add_job(&self, job: &Rc<RefCell<JobImpl>>) {
        let initialized = self.state.borrow().initialized;
        if initialized {
            self.enqueue_or_start_job(job);
        } else {
            self.state.borrow_mut().queued_jobs.push(Rc::downgrade(job));
        }
    }

    /// `ScheduleInitialization(delay_milliseconds)`.
    pub fn schedule_initialization(&self, delay_milliseconds: i64) {
        if self.state.borrow().initialized {
            return;
        }
        self.post_delayed_task(TimeDelta::from_millis(delay_milliseconds), |service| {
            service.initialize();
        });
    }

    fn post_delayed_task(
        &self,
        delay: TimeDelta,
        task: impl FnOnce(&DeviceManagementService) + 'static,
    ) -> TaskId {
        let link = self.link();
        self.task_queue().post_delayed(delay, move || {
            if let Some(service) = link.get() {
                task(&service);
            }
        })
    }

    /// `Initialize()`: starts the queued jobs, once.
    fn initialize(&self) {
        {
            let mut state = self.state.borrow_mut();
            if state.initialized {
                return;
            }
            state.initialized = true;
        }
        self.start_queued_jobs();
    }

    /// `Shutdown()`: the weak pointers of the service become invalid, the queued
    /// jobs are dropped, and the scope queues are cleared.
    pub fn shutdown(&self) {
        let mut state = self.state.borrow_mut();
        state.epoch += 1;
        state.queued_jobs.clear();
        state.scope_queues.clear();
    }

    /// `StartQueuedJobs()`: starts the jobs that were queued before
    /// initialization. Jobs with a queueing scope are sorted by priority first,
    /// if the queue feature is on and there are at least two jobs.
    fn start_queued_jobs(&self) {
        let mut jobs = std::mem::take(&mut self.state.borrow_mut().queued_jobs);

        let has_queueing_info = |job: &Weak<RefCell<JobImpl>>| -> bool {
            match job.upgrade() {
                Some(job) => {
                    let queued = job.borrow().config.get_queueing_info().is_some();
                    queued
                }
                None => false,
            }
        };
        // The feature is read only when it is needed, as in the C++ code, so that
        // a service without scoped jobs does not activate the feature.
        let any_queued = jobs.iter().any(has_queueing_info);
        if jobs.len() >= 2 && any_queued && self.queue_feature_enabled() {
            let priority_rank = |job: &Weak<RefCell<JobImpl>>| -> i32 {
                let Some(job) = job.upgrade() else {
                    return i32::MAX;
                };
                let info = job.borrow().config.get_queueing_info();
                match info {
                    None => -1,
                    Some(info) => info.priority as i32,
                }
            };
            jobs.sort_by_key(priority_rank);
        }

        for job in jobs {
            if let Some(job) = job.upgrade() {
                self.enqueue_or_start_job(&job);
            }
        }
    }

    fn queue_feature_enabled(&self) -> bool {
        let state = self.state.borrow();
        state
            .features
            .is_enabled(&QUEUE_CONTENDING_DM_SERVER_REQUESTS)
    }

    /// `EnqueueOrStartJob(job)`: starts the job if its scope is idle, and
    /// otherwise waits in the scope queue.
    fn enqueue_or_start_job(&self, job: &Rc<RefCell<JobImpl>>) {
        let info = job.borrow().config.get_queueing_info();
        let info = match info {
            Some(info) if self.queue_feature_enabled() => info,
            _ => {
                JobImpl::start(job);
                return;
            }
        };

        let (idle, task_queue) = {
            let mut state = self.state.borrow_mut();
            let task_queue = state.task_queue.clone();
            let queue = state
                .scope_queues
                .entry(info.scope_key.clone())
                .or_insert_with(|| ScopeQueue::new(task_queue.clone()));
            let idle = !queue.has_live_active_job() && queue.pending.is_empty();
            (idle, task_queue)
        };
        // Start at once only if the scope is idle and nothing waits in it, so
        // that a job that arrives before a posted pump cannot pass the others.
        if idle {
            self.grant_scope_lease_and_start(&info.scope_key, job, TimeDelta::ZERO);
            return;
        }

        let job_id = job.borrow().job_id;
        job.borrow_mut().pending_queue_scope = Some(info.scope_key.clone());
        let needs_pump = {
            let mut state = self.state.borrow_mut();
            state.next_sequence_number += 1;
            let sequence_number = state.next_sequence_number;
            let now = state.task_queue.now_ticks();
            let queue = state
                .scope_queues
                .entry(info.scope_key.clone())
                .or_insert_with(|| ScopeQueue::new(task_queue.clone()));
            queue.pending.push(PendingQueueEntry {
                job: Rc::downgrade(job),
                job_id,
                priority: info.priority,
                sequence_number,
                enqueue_time: now,
            });
            !queue.has_live_active_job()
        };
        if needs_pump {
            let scope_key = info.scope_key.clone();
            self.post_task(move |service| service.pump_scope_queue(&scope_key));
        }
    }

    /// `OnJobRetryReady(job)`: a job whose retry timer fired re-enters its scope
    /// queue.
    ///
    /// # Panics
    ///
    /// Panics if the service is not initialized (`CHECK(initialized_)`).
    fn on_job_retry_ready(&self, job: &Rc<RefCell<JobImpl>>) {
        assert!(
            self.state.borrow().initialized,
            "the service must be initialized"
        );
        self.enqueue_or_start_job(job);
    }

    /// `GrantScopeLeaseAndStart`: the job gets the slot of the scope, a watchdog
    /// starts, and the job starts.
    fn grant_scope_lease_and_start(
        &self,
        scope_key: &str,
        job: &Rc<RefCell<JobImpl>>,
        wait_time: TimeDelta,
    ) {
        let job_type = job.borrow().config.get_type();
        let (lease_id, task_queue, histograms, timeout) = {
            let mut state = self.state.borrow_mut();
            state.next_lease_id += 1;
            let timeout =
                get_queue_slot_timeout(DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT.get(&state.features));
            (
                state.next_lease_id,
                state.task_queue.clone(),
                state.histograms.clone(),
                timeout,
            )
        };
        if job_type != JobType::Invalid {
            histograms.record(
                &format!(
                    "Enterprise.DMServerRequestQueueWaitTime.{}",
                    get_job_type_as_string(job_type)
                ),
                wait_time.in_millis(),
            );
        }

        let link = self.link();
        let watchdog_scope = scope_key.to_owned();
        let watchdog = task_queue.post_delayed(timeout, move || {
            if let Some(service) = link.get() {
                service.on_scope_watchdog_timeout(&watchdog_scope, lease_id);
            }
        });
        {
            let mut state = self.state.borrow_mut();
            let task_queue = state.task_queue.clone();
            let queue = state
                .scope_queues
                .entry(scope_key.to_owned())
                .or_insert_with(|| ScopeQueue::new(task_queue));
            queue.active_job = Some(Rc::downgrade(job));
            queue.active_lease_id = lease_id;
            if let Some(old) = queue.watchdog.replace(watchdog) {
                queue.task_queue.cancel(old);
            }
        }
        job.borrow_mut().active_lease = Some((scope_key.to_owned(), lease_id));
        JobImpl::start(job);
    }

    /// `ReleaseScopeLease(scope_key, lease_id, job_type)`: the slot is free, and
    /// the next job of the scope is started later.
    fn release_scope_lease(&self, scope_key: &str, lease_id: u64, job_type: JobType) {
        let (needs_pump, histograms) = {
            let mut state = self.state.borrow_mut();
            let histograms = state.histograms.clone();
            let Some(queue) = state.scope_queues.get_mut(scope_key) else {
                return;
            };
            // Ignore a release for a lease that is no longer active, since the
            // watchdog already evicted it.
            if queue.active_lease_id != lease_id {
                return;
            }
            queue.stop_watchdog();
            queue.active_job = None;
            queue.active_lease_id = 0;
            let empty = queue.pending.is_empty();
            if empty {
                state.scope_queues.remove(scope_key);
            }
            (!empty, histograms)
        };

        if job_type != JobType::Invalid {
            histograms.record(
                &format!(
                    "Enterprise.DMServerRequestQueueWatchdogEvicted.{}",
                    get_job_type_as_string(job_type)
                ),
                0,
            );
        }
        if needs_pump {
            // Post rather than start now, so that the completion of the job does
            // not start another job inside its own callback.
            let scope_key = scope_key.to_owned();
            self.post_task(move |service| service.pump_scope_queue(&scope_key));
        }
    }

    /// `RemovePendingQueuedJob(scope_key, job)`: drops a job that is waiting in a
    /// scope, and the entries of jobs that no longer exist.
    fn remove_pending_queued_job(&self, scope_key: &str, job_id: u64) {
        let mut state = self.state.borrow_mut();
        let Some(queue) = state.scope_queues.get_mut(scope_key) else {
            return;
        };
        queue
            .pending
            .retain(|entry| entry.job.strong_count() > 0 && entry.job_id != job_id);
        let idle = !queue.has_live_active_job() && queue.pending.is_empty();
        if idle {
            state.scope_queues.remove(scope_key);
        }
    }

    /// `OnScopeWatchdogTimeout(scope_key, lease_id)`: the slot holder took too
    /// long. Its lease is evicted, but its request is not cancelled.
    fn on_scope_watchdog_timeout(&self, scope_key: &str, lease_id: u64) {
        let (evicted, histograms) = {
            let mut state = self.state.borrow_mut();
            let histograms = state.histograms.clone();
            let Some(queue) = state.scope_queues.get_mut(scope_key) else {
                return;
            };
            if queue.active_lease_id != lease_id {
                return;
            }
            // The timer has fired, so there is nothing to stop.
            queue.watchdog = None;
            let evicted = queue.active_job.as_ref().and_then(Weak::upgrade);
            queue.active_job = None;
            queue.active_lease_id = 0;
            (evicted, histograms)
        };

        if let Some(job) = evicted {
            let job_type = job.borrow().config.get_type();
            if job_type != JobType::Invalid {
                histograms.record(
                    &format!(
                        "Enterprise.DMServerRequestQueueWatchdogEvicted.{}",
                        get_job_type_as_string(job_type)
                    ),
                    1,
                );
            }
            job.borrow_mut().active_lease = None;
        }
        self.pump_scope_queue(scope_key);
    }

    /// `PumpScopeQueue(scope_key)`: starts the best waiting job of the scope, if
    /// the slot is free.
    fn pump_scope_queue(&self, scope_key: &str) {
        let next = {
            let mut state = self.state.borrow_mut();
            let now = state.task_queue.now_ticks();
            let Some(queue) = state.scope_queues.get_mut(scope_key) else {
                return;
            };
            if queue.has_live_active_job() {
                return;
            }
            queue.pending.retain(|entry| entry.job.strong_count() > 0);
            if queue.pending.is_empty() {
                state.scope_queues.remove(scope_key);
                return;
            }

            // The highest priority first. Within a priority, the first one in.
            let best = queue
                .pending
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| (entry.priority, entry.sequence_number))
                .map(|(index, _)| index);
            let Some(best) = best else {
                return;
            };
            let entry = queue.pending.remove(best);
            let wait_time = now - entry.enqueue_time;
            entry.job.upgrade().map(|job| (job, wait_time))
        };

        if let Some((job, wait_time)) = next {
            job.borrow_mut().pending_queue_scope = None;
            self.grant_scope_lease_and_start(scope_key, &job, wait_time);
        }
    }
}
