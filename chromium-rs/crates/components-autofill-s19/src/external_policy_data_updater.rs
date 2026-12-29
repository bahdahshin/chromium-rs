// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/external_policy_data_updater.h`
//! and `.cc`.
//!
//! The C++ updater runs on a background sequence. Its jobs are owned by a map
//! keyed by the policy key, and they are queued and started in order, up to a
//! maximum number of parallel jobs. A failed job is rescheduled with an
//! exponential backoff, through a delayed task of the same sequence.
//!
//! Here the updater, its jobs and the fetcher share one thread. The fetcher is
//! a [`FetcherBackend`]: [`ExternalPolicyDataFetcher`] implements it, and the
//! tests use a fake. The job's back-pointers are weak, and the callbacks that
//! the C++ code binds with `base::Unretained` hold weak pointers here, so a
//! callback that runs after its job is gone does nothing.
//!
//! The C++ `FetchJob` destructor cancels a running fetch and reports the
//! failure. Here that is `discard_job`, which the erase paths call after the
//! map borrow is released.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_safe_browsing_s11::external_policy_data_fetcher::{
    ExternalPolicyDataFetcher, FetchCallback, FetchResult, JobId,
};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use url_s2::gurl::GURL;

/// `kRetrySoonPolicy`: for temporary errors (HTTP 500, RST, etc).
static RETRY_SOON_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 1000 * 15,
    multiply_factor: 2.0,
    jitter_factor: 0.20,
    maximum_backoff_ms: 1000 * 60 * 60 * 12,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `kRetryLaterPolicy`: for other errors (request failed, server errors).
static RETRY_LATER_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 1000 * 60,
    multiply_factor: 2.0,
    jitter_factor: 0.20,
    maximum_backoff_ms: 1000 * 60 * 60 * 12,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `kRetryMuchLaterPolicy`: when the data fails validation.
static RETRY_MUCH_LATER_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 1000 * 60 * 60 * 12,
    multiply_factor: 2.0,
    jitter_factor: 0.20,
    maximum_backoff_ms: 1000 * 60 * 60 * 12,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `kMaxLimitedRetries`: the retries for requests that are not likely to get a
/// different response.
const MAX_LIMITED_RETRIES: i32 = 3;

/// `ExternalPolicyDataUpdater::Request`: one external data fetch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// The URL to fetch the data from.
    pub url: String,
    /// The expected SHA-256 digest of the data, as the raw bytes of the digest.
    pub hash: Vec<u8>,
    /// The largest size of the data that is accepted, in bytes.
    pub max_size: i64,
}

impl Request {
    /// `Request(url, hash, max_size)`.
    pub fn new(url: &str, hash: Vec<u8>, max_size: i64) -> Self {
        Self {
            url: url.to_string(),
            hash,
            max_size,
        }
    }
}

/// `ExternalPolicyDataUpdater::FetchSuccessCallback`: called with the fetched
/// data once it has the expected size and hash. It returns true to accept the
/// data. It may be called several times, as the fetch is repeated.
pub type FetchSuccessCallback = Rc<dyn Fn(&[u8]) -> bool>;

/// The fetcher that the updater uses. `ExternalPolicyDataFetcher::StartJob` and
/// `CancelJob` are the calls. `Job` is the identifier of a fetch job, as the
/// C++ `Job*`. It is a type parameter because the identifiers are made by the
/// fetcher.
pub trait FetcherBackend: 'static {
    /// The identifier of one fetch job.
    type Job: Copy + Eq + Ord + 'static;

    /// Starts a job that fetches `url` and calls `callback` with the result.
    /// `max_size` is the largest size of the data. The callback is not run
    /// before this method returns: the updater holds its state borrowed while
    /// the job starts.
    fn start_job(&mut self, url: &GURL, max_size: i64, callback: FetchCallback) -> Self::Job;

    /// Cancels `job` without calling its callback.
    fn cancel_job(&mut self, job: Self::Job);
}

impl FetcherBackend for ExternalPolicyDataFetcher {
    type Job = JobId;

    fn start_job(&mut self, url: &GURL, max_size: i64, callback: FetchCallback) -> JobId {
        ExternalPolicyDataFetcher::start_job(self, url, max_size, callback)
    }

    fn cancel_job(&mut self, job: JobId) {
        ExternalPolicyDataFetcher::cancel_job(self, job);
    }
}

/// The task runner of the updater, which posts delayed tasks. The C++ class
/// uses `base::SequencedTaskRunner::PostDelayedTask`.
pub trait DelayedTaskRunner {
    /// Runs `task` once `delay` has passed.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
}

impl DelayedTaskRunner for TaskQueue {
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        let _task_id = self.post_delayed(delay, task);
    }
}

/// Which backoff entry of a job is used after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetryEntry {
    /// `retry_soon_entry_`: temporary errors.
    Soon,
    /// `retry_later_entry_`: other errors.
    Later,
    /// `retry_much_later_entry_`: data that fails validation.
    MuchLater,
}

/// `ExternalPolicyDataUpdater::FetchJob`.
struct FetchJob<J> {
    key: String,
    request: Request,
    callback: FetchSuccessCallback,
    /// Set while a fetch runs in the fetcher. The fetcher then calls back.
    fetch_job: Option<J>,
    /// Counts down the retries of client errors. They stop at zero.
    limited_retries_remaining: i32,
    /// Set while the job waits for its delayed reschedule. The job then does
    /// not fetch.
    is_reschedule_with_delay_running: bool,
    retry_soon_entry: BackoffEntry<'static>,
    retry_later_entry: BackoffEntry<'static>,
    retry_much_later_entry: BackoffEntry<'static>,
}

impl<J: Copy + Eq + Ord> FetchJob<J> {
    /// `FetchJob::FetchJob`.
    fn new(key: &str, request: Request, callback: FetchSuccessCallback) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            key: key.to_string(),
            request,
            callback,
            fetch_job: None,
            limited_retries_remaining: MAX_LIMITED_RETRIES,
            is_reschedule_with_delay_running: false,
            retry_soon_entry: BackoffEntry::new(&RETRY_SOON_POLICY),
            retry_later_entry: BackoffEntry::new(&RETRY_LATER_POLICY),
            retry_much_later_entry: BackoffEntry::new(&RETRY_MUCH_LATER_POLICY),
        }))
    }

    /// `FetchJob::key`.
    fn key(&self) -> &str {
        &self.key
    }

    /// `FetchJob::request`.
    fn request(&self) -> &Request {
        &self.request
    }

    /// `FetchJob::IsRescheduleWithDelayRunning`.
    fn is_reschedule_with_delay_running(&self) -> bool {
        self.is_reschedule_with_delay_running
    }

    /// `FetchJob::AsWeakPtr`.
    fn as_weak_ptr(job: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(job)
    }

    fn entry_mut(&mut self, which: RetryEntry) -> &mut BackoffEntry<'static> {
        match which {
            RetryEntry::Soon => &mut self.retry_soon_entry,
            RetryEntry::Later => &mut self.retry_later_entry,
            RetryEntry::MuchLater => &mut self.retry_much_later_entry,
        }
    }
}

/// The state of the updater that the jobs reach through a weak pointer.
struct Inner<F: FetcherBackend> {
    /// `true` once the destructor starts. No job is started during shutdown.
    shutting_down: bool,
    task_runner: Rc<dyn DelayedTaskRunner>,
    fetcher: F,
    primitives: Rc<dyn Primitives>,
    /// The maximum number of jobs to run in parallel.
    max_parallel_jobs: usize,
    /// The number of jobs currently running.
    running_jobs: usize,
    /// Jobs that wait to be run. A job that was replaced or canceled is
    /// skipped, because its weak pointer does not upgrade.
    job_queue: VecDeque<Weak<RefCell<FetchJob<F::Job>>>>,
    /// Owns every job, queued, running or waiting for a retry.
    job_map: BTreeMap<String, Rc<RefCell<FetchJob<F::Job>>>>,
}

/// Downloads external policy data. Given a [`Request`], the data is fetched
/// from the URL, checked against the size limit and the hash, and handed to
/// the callback, which decides whether the data is valid. A failed fetch is
/// retried with exponential backoff.
pub struct ExternalPolicyDataUpdater<F: FetcherBackend> {
    inner: Rc<RefCell<Inner<F>>>,
}

impl<F: FetcherBackend> ExternalPolicyDataUpdater<F> {
    /// `ExternalPolicyDataUpdater(task_runner, external_policy_data_fetcher,
    /// max_parallel_fetches)`. `primitives` is the SHA-256 that the C++ code
    /// calls as `crypto::hash::Sha256`.
    pub fn new(
        task_runner: Rc<dyn DelayedTaskRunner>,
        fetcher: F,
        max_parallel_fetches: usize,
        primitives: Rc<dyn Primitives>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                shutting_down: false,
                task_runner,
                fetcher,
                primitives,
                max_parallel_jobs: max_parallel_fetches,
                running_jobs: 0,
                job_queue: VecDeque::new(),
                job_map: BTreeMap::new(),
            })),
        }
    }

    /// `FetchExternalData`. Fetches the data of `request`. If another request
    /// for `key` is pending, it is canceled and replaced, unless it is the same
    /// request and is not waiting for a reschedule.
    pub fn fetch_external_data(
        &self,
        key: &str,
        request: &Request,
        callback: FetchSuccessCallback,
    ) {
        let existing = self.inner.borrow().job_map.get(key).cloned();
        if let Some(existing) = existing {
            let (waiting, same) = {
                let job = existing.borrow();
                (
                    job.is_reschedule_with_delay_running(),
                    job.request() == request,
                )
            };
            if !waiting && same {
                // The job already handles this request.
                return;
            }
            // The job is obsolete. A queued job is skipped by start_next_jobs,
            // and a running one reports its failure at once.
            let removed = self.inner.borrow_mut().job_map.remove(key);
            if let Some(removed) = removed {
                discard_job(&self.inner, removed);
            }
        }

        let job = FetchJob::new(key, request.clone(), callback);
        self.inner
            .borrow_mut()
            .job_map
            .insert(key.to_string(), job.clone());
        schedule_job(&self.inner, job);
    }

    /// `CancelExternalDataFetch`. Cancels the pending request for `key`. If
    /// there is none, does nothing.
    pub fn cancel_external_data_fetch(&self, key: &str) {
        let removed = self.inner.borrow_mut().job_map.remove(key);
        if let Some(removed) = removed {
            discard_job(&self.inner, removed);
        }
    }
}

impl<F: FetcherBackend> Drop for ExternalPolicyDataUpdater<F> {
    /// `~ExternalPolicyDataUpdater`. Raises the shutdown flag, then discards
    /// every job, which cancels the running ones in the fetcher.
    fn drop(&mut self) {
        let jobs = {
            let mut inner = self.inner.borrow_mut();
            inner.shutting_down = true;
            std::mem::take(&mut inner.job_map)
        };
        for (_key, job) in jobs {
            discard_job(&self.inner, job);
        }
    }
}

/// `FetchJob::~FetchJob`, for a job that is removed from the map. A job that
/// has a fetch in the fetcher cancels it and reports the failure.
fn discard_job<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: Rc<RefCell<FetchJob<F::Job>>>,
) {
    let fetch_job = job.borrow_mut().fetch_job.take();
    if let Some(fetch_job) = fetch_job {
        inner.borrow_mut().fetcher.cancel_job(fetch_job);
        on_job_failed(inner);
    }
}

/// `ExternalPolicyDataUpdater::ScheduleJob`: appends the job to the queue and
/// starts jobs if there is room.
fn schedule_job<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: Rc<RefCell<FetchJob<F::Job>>>,
) {
    inner
        .borrow_mut()
        .job_queue
        .push_back(FetchJob::as_weak_ptr(&job));
    start_next_jobs(inner);
}

/// `ExternalPolicyDataUpdater::StartNextJobs`: starts queued jobs until the
/// maximum number of parallel jobs runs.
fn start_next_jobs<F: FetcherBackend>(inner: &Rc<RefCell<Inner<F>>>) {
    loop {
        let next = {
            let mut state = inner.borrow_mut();
            if state.shutting_down || state.running_jobs >= state.max_parallel_jobs {
                return;
            }
            match state.job_queue.pop_front() {
                Some(job) => job.upgrade(),
                None => return,
            }
        };
        // A job that was replaced or canceled has no pointer left.
        if let Some(job) = next {
            inner.borrow_mut().running_jobs += 1;
            start_fetch_job(inner, &job);
        }
    }
}

/// `FetchJob::Start`: starts the fetch of the job in the fetcher.
fn start_fetch_job<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: &Rc<RefCell<FetchJob<F::Job>>>,
) {
    let (url, max_size) = {
        let job = job.borrow();
        (job.request().url.clone(), job.request().max_size)
    };
    let weak_inner = Rc::downgrade(inner);
    let weak_job = Rc::downgrade(job);
    let callback: FetchCallback = Box::new(move |result, data| {
        if let (Some(inner), Some(job)) = (weak_inner.upgrade(), weak_job.upgrade()) {
            on_fetch_finished(&inner, &job, result, data);
        }
    });
    let gurl = url_parse_s1::gurl(&url);
    let fetch_job = inner
        .borrow_mut()
        .fetcher
        .start_job(&gurl, max_size, callback);
    job.borrow_mut().fetch_job = Some(fetch_job);
}

/// `FetchJob::OnFetchFinished`: decides how the job goes on after its fetch.
fn on_fetch_finished<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: &Rc<RefCell<FetchJob<F::Job>>>,
    result: FetchResult,
    data: Option<Vec<u8>>,
) {
    // The fetch job in the fetcher is finished.
    job.borrow_mut().fetch_job = None;

    match result {
        FetchResult::ConnectionInterrupted => {
            // The connection was interrupted. Try again soon.
            on_failed(inner, job, Some(RetryEntry::Soon));
            return;
        }
        FetchResult::NetworkError => {
            // Another network error occurred. Try again later.
            on_failed(inner, job, Some(RetryEntry::Later));
            return;
        }
        FetchResult::ServerError => {
            // Problem at the server. Try again soon.
            on_failed(inner, job, Some(RetryEntry::Soon));
            return;
        }
        FetchResult::ClientError => {
            // This is unlikely to go away. Try again later, and give up after
            // the limited number of attempts.
            let remaining = job.borrow().limited_retries_remaining;
            let entry = (remaining != 0).then_some(RetryEntry::Later);
            on_failed(inner, job, entry);
            if remaining != 0 {
                job.borrow_mut().limited_retries_remaining -= 1;
            }
            return;
        }
        FetchResult::HttpError => {
            // Any other type of HTTP failure. Try again later.
            on_failed(inner, job, Some(RetryEntry::Later));
            return;
        }
        FetchResult::MaxSizeExceeded => {
            // The data may be stale. Try again much later.
            on_failed(inner, job, Some(RetryEntry::MuchLater));
            return;
        }
        FetchResult::Success => {}
    }

    // The fetcher gives the data with every success.
    let data = data.unwrap_or_default();
    let (primitives, callback) = {
        let state = inner.borrow();
        (state.primitives.clone(), job.borrow().callback.clone())
    };
    let digest = sha256(primitives.as_ref(), &data);
    if digest.as_slice() != job.borrow().request().hash.as_slice() {
        // The data does not match the expected hash. It may be stale.
        on_failed(inner, job, Some(RetryEntry::MuchLater));
        return;
    }

    // If the callback rejects the data, try again much later.
    if !(*callback)(&data) {
        on_failed(inner, job, Some(RetryEntry::MuchLater));
        return;
    }

    // Signal success.
    on_job_succeeded(inner, job);
}

/// `FetchJob::OnFailed`: if `entry` is set, reschedules the job after the
/// backoff of that entry, then reports the failure to the updater.
fn on_failed<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: &Rc<RefCell<FetchJob<F::Job>>>,
    entry: Option<RetryEntry>,
) {
    if let Some(entry) = entry {
        let delay = {
            let mut state = job.borrow_mut();
            let backoff = state.entry_mut(entry);
            backoff.inform_of_request(false);
            let delay = backoff.get_time_until_release();
            state.is_reschedule_with_delay_running = true;
            delay
        };
        let task_runner = inner.borrow().task_runner.clone();
        // If the job is replaced in the meantime, its weak pointer does not
        // upgrade, and the task does nothing.
        let weak_inner = Rc::downgrade(inner);
        let weak_job = Rc::downgrade(job);
        task_runner.post_delayed_task(
            delay,
            Box::new(move || {
                if let (Some(inner), Some(job)) = (weak_inner.upgrade(), weak_job.upgrade()) {
                    reschedule(&inner, &job);
                }
            }),
        );
    }
    on_job_failed(inner);
}

/// `FetchJob::Reschedule`: the delay is over, so the job is queued again.
fn reschedule<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: &Rc<RefCell<FetchJob<F::Job>>>,
) {
    job.borrow_mut().is_reschedule_with_delay_running = false;
    schedule_job(inner, job.clone());
}

/// `ExternalPolicyDataUpdater::OnJobSucceeded`: removes the job from the map.
fn on_job_succeeded<F: FetcherBackend>(
    inner: &Rc<RefCell<Inner<F>>>,
    job: &Rc<RefCell<FetchJob<F::Job>>>,
) {
    let key = job.borrow().key().to_string();
    let removed = {
        let mut state = inner.borrow_mut();
        state.running_jobs = state.running_jobs.saturating_sub(1);
        // The key may have been given to another job while the callback ran.
        // That job is kept.
        let is_current = state
            .job_map
            .get(&key)
            .is_some_and(|current| Rc::ptr_eq(current, job));
        if is_current {
            state.job_map.remove(&key)
        } else {
            None
        }
    };
    drop(removed);
    start_next_jobs(inner);
}

/// `ExternalPolicyDataUpdater::OnJobFailed`: a job stopped running. The job
/// stays in the map, because it may have been scheduled for a retry.
fn on_job_failed<F: FetcherBackend>(inner: &Rc<RefCell<Inner<F>>>) {
    {
        let mut state = inner.borrow_mut();
        state.running_jobs = state.running_jobs.saturating_sub(1);
    }
    start_next_jobs(inner);
}
