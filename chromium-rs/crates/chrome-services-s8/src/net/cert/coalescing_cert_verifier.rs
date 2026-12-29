// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/coalescing_cert_verifier.{h,cc}`.
//!
//! [`CoalescingCertVerifier`] joins a verification that is in flight to an
//! identical one, so that the underlying verifier runs once for both. A
//! configuration change, or a change reported by the underlying verifier,
//! stops later requests from joining the jobs that are already running.
//!
//! Differences from the C++:
//! - A `Job` and its `Request`s share state through `Arc<Mutex<_>>`, because
//!   `CertVerifier::Request` is `Send`. The completion callbacks stay with the
//!   verifier, and a request finds them by id.
//! - Observer notifications from the underlying verifier only bump a counter.
//!   The jobs move to the in-flight list the next time `verify` runs, or when
//!   `set_config` runs. No request can join a job in between, so the result is
//!   the same as in the C++.
//! - A `Request` that is dropped aborts its job at once when it was the last
//!   one. The job's own entry is removed by the next `verify` call, instead of
//!   at once. Only the entry is kept longer, and it cannot be joined.
//! - Net log events that close a job or a request are not emitted, because a
//!   `NetLogWithSource` borrows its `NetLog` and cannot be kept until the
//!   result arrives. The begin events, and the event that binds a request to
//!   its job, are emitted.
//! - Event parameters are not added to the job's begin event.
//! - The job latency histograms are recorded in milliseconds through
//!   `chromium_base::metrics::Histograms`. Use [`CoalescingCertVerifier::with_histograms`]
//!   to share them with a test.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_cert_s1::cert_verifier::{
    CertVerifier, Config, Observer, Request, RequestParams, VerifiedCertCallback,
};
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_ssl_s1::x509_certificate::X509Certificate;

/// The `CertVerifyResult` of one verification. The caller's result and the
/// job's result are both of this type, so an asynchronous result can be
/// written into the caller's storage.
pub type SharedVerifyResult = Rc<RefCell<CertVerifyResult>>;

/// `CertVerifierParams`: the key of the jobs that can be joined. It is the
/// `RequestParams` of `net_cert_s1`, which the verifier compares.
pub type CertVerifierParams = RequestParams;

/// A timing histogram, as `UMA_HISTOGRAM_CUSTOM_TIMES` declares it: the name,
/// the smallest and largest value in milliseconds, and the bucket count.
#[derive(Clone, Copy, Debug)]
pub struct TimesHistogram {
    pub name: &'static str,
    pub min_ms: i64,
    pub max_ms: i64,
    pub bucket_count: usize,
}

/// `Net.CertVerifier_Job_Latency`: `base::Milliseconds(1)` to
/// `base::Minutes(10)`, with 100 buckets.
const JOB_LATENCY: TimesHistogram = TimesHistogram {
    name: "Net.CertVerifier_Job_Latency",
    min_ms: 1,
    max_ms: 10 * 60 * 1000,
    bucket_count: 100,
};
/// `Net.CertVerifier_First_Job_Latency`, with the same range and buckets.
const FIRST_JOB_LATENCY: TimesHistogram = TimesHistogram {
    name: "Net.CertVerifier_First_Job_Latency",
    min_ms: 1,
    max_ms: 10 * 60 * 1000,
    bucket_count: 100,
};

/// Records `sample_ms` in `histogram`. The `Histograms` stand-in keeps only the
/// samples, so the range and the bucket count of `histogram` are not used here.
/// They are declared so that a recorder with buckets can apply them.
fn record_times(histograms: &Histograms, histogram: &TimesHistogram, sample_ms: i64) {
    histograms.record(histogram.name, sample_ms);
}

/// The observer that is registered with the underlying verifier. It only counts
/// the notifications, and the coalescing verifier reads the count.
#[derive(Debug, Default)]
struct GenerationObserver(AtomicU64);

impl Observer for GenerationObserver {
    fn on_cert_verifier_changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The part of a job that its requests can reach. It has only `Send` data.
#[derive(Default)]
struct JobShared {
    /// The underlying verifier's request. Dropping it cancels the verification.
    pending: Option<Box<dyn Request>>,
    /// The ids of the requests that are attached and not yet completed.
    attached: Vec<u64>,
    /// Set when the job is cancelled, or when it is torn down with its verifier.
    aborted: bool,
}

type SharedJob = Arc<Mutex<JobShared>>;

fn lock_shared(shared: &Mutex<JobShared>) -> MutexGuard<'_, JobShared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A request that waits for a job. Its callback and its result slot are kept
/// by the job, which is owned by the verifier.
struct Waiter {
    id: u64,
    callback: CompletionOnceCallback,
    verify_result: SharedVerifyResult,
}

/// `CoalescingCertVerifier::Job`.
struct Job {
    params: RequestParams,
    shared: SharedJob,
    /// The result that the underlying verifier writes.
    result: SharedVerifyResult,
    source: NetLogSource,
    start: TimeTicks,
    is_first_job: bool,
    /// The requests that wait for this job, in the order they were attached.
    waiters: RefCell<Vec<Waiter>>,
}

/// The state of a verifier, which lives as long as it.
struct Inner {
    verifier: Rc<dyn CertVerifier<VerifyResult = SharedVerifyResult>>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// `joinable_jobs_`: the jobs of the current configuration.
    joinable: BTreeMap<RequestParams, Rc<Job>>,
    /// `inflight_jobs_`: the jobs that cannot be joined any more.
    inflight: Vec<Rc<Job>>,
    requests: u64,
    inflight_joins: u64,
    next_request_id: u64,
    /// The last notification count that was applied to `joinable`.
    seen_generation: u64,
}

/// `CoalescingCertVerifier`.
pub struct CoalescingCertVerifier {
    inner: Rc<RefCell<Inner>>,
    generation: Arc<GenerationObserver>,
    observer: Arc<dyn Observer>,
}

/// `CoalescingCertVerifier::Request`: the handle that the caller owns.
struct CoalescedRequest {
    shared: SharedJob,
    id: u64,
}

impl Request for CoalescedRequest {}

impl Drop for CoalescedRequest {
    /// `Request::~Request`: detaches from the job, which is cancelled when this
    /// was its last request.
    fn drop(&mut self) {
        let pending = {
            let mut shared = lock_shared(&self.shared);
            let Some(position) = shared.attached.iter().position(|&id| id == self.id) else {
                return;
            };
            shared.attached.remove(position);
            if shared.attached.is_empty() {
                shared.aborted = true;
                shared.pending.take()
            } else {
                None
            }
        };
        // Drop the underlying request outside the lock.
        drop(pending);
    }
}

/// `CoalescingCertVerifier::Job::LogMetrics`.
fn log_metrics(histograms: &Histograms, job: &Job, now: TimeTicks) {
    let latency = (now - job.start).in_millis();
    record_times(histograms, &JOB_LATENCY, latency);
    if job.is_first_job {
        record_times(histograms, &FIRST_JOB_LATENCY, latency);
    }
}

/// A `SystemClock` for the production verifier.
#[derive(Debug)]
struct SystemClock {
    origin: std::time::Instant,
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = self.origin.elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// The completion of a job, which the underlying verifier calls. It holds
/// weak references, so that the underlying verifier does not keep the verifier
/// alive.
fn make_completion(inner: Weak<RefCell<Inner>>, job: Weak<Job>) -> CompletionOnceCallback {
    Box::new(move |result: i32| {
        if let (Some(inner), Some(job)) = (inner.upgrade(), job.upgrade()) {
            complete_job(&inner, &job, result);
        }
    })
}

/// `CoalescingCertVerifier::Job::OnVerifyComplete`.
fn complete_job(inner: &Rc<RefCell<Inner>>, job: &Rc<Job>, result: i32) {
    let (histograms, now) = {
        let inner = inner.borrow();
        (inner.histograms.clone(), inner.clock.now_ticks())
    };
    log_metrics(&histograms, job, now);
    // The underlying request is finished, so it is released as in the C++.
    let finished = lock_shared(&job.shared).pending.take();
    drop(finished);

    loop {
        if lock_shared(&job.shared).aborted {
            return;
        }
        let waiter = {
            let mut waiters = job.waiters.borrow_mut();
            if waiters.is_empty() {
                break;
            }
            waiters.remove(0)
        };
        // A request that was dropped is skipped. A request that is still
        // attached is detached before its callback runs.
        {
            let mut shared = lock_shared(&job.shared);
            match shared.attached.iter().position(|&id| id == waiter.id) {
                Some(position) => {
                    shared.attached.remove(position);
                }
                None => continue,
            }
        }
        *waiter.verify_result.borrow_mut() = job.result.borrow().clone();
        // The callback may drop other requests, or the verifier.
        (waiter.callback)(result);
    }

    if lock_shared(&job.shared).aborted {
        return;
    }
    remove_job(&mut inner.borrow_mut(), job);
}

/// `CoalescingCertVerifier::RemoveJob`.
fn remove_job(inner: &mut Inner, job: &Rc<Job>) {
    let is_joinable = inner
        .joinable
        .get(&job.params)
        .is_some_and(|existing| Rc::ptr_eq(existing, job));
    if is_joinable {
        inner.joinable.remove(&job.params);
        return;
    }
    let before = inner.inflight.len();
    inner.inflight.retain(|existing| !Rc::ptr_eq(existing, job));
    assert!(
        inner.inflight.len() < before,
        "a job that completes must be in one of the job lists"
    );
}

/// `CoalescingCertVerifier::IncrementGenerationAndMakeCurrentJobsUnjoinable`.
fn make_current_jobs_unjoinable(inner: &mut Inner) {
    let joinable = std::mem::take(&mut inner.joinable);
    inner.inflight.extend(joinable.into_values());
}

/// Applies the notifications of the underlying verifier, and drops the jobs
/// that were cancelled. It runs at the start of each `verify`.
fn sync_inner(inner: &mut Inner, generation: &GenerationObserver) {
    let current = generation.0.load(Ordering::SeqCst);
    if current != inner.seen_generation {
        inner.seen_generation = current;
        make_current_jobs_unjoinable(inner);
    }
    inner
        .joinable
        .retain(|_, job| !lock_shared(&job.shared).aborted);
    inner
        .inflight
        .retain(|job| !lock_shared(&job.shared).aborted);
}

/// Attaches a request to `job`, and returns the handle that the caller owns.
fn attach_request(
    inner: &RefCell<Inner>,
    job: &Rc<Job>,
    callback: CompletionOnceCallback,
    verify_result: &SharedVerifyResult,
    net_log: &NetLogWithSource<'_>,
) -> Box<dyn Request> {
    let id = {
        let mut inner = inner.borrow_mut();
        inner.next_request_id += 1;
        inner.next_request_id
    };
    // `CoalescingCertVerifier::Request` begins its event in the constructor.
    net_log.begin_event(NetLogEventType::CertVerifierRequest);
    net_log
        .add_event_referencing_source(NetLogEventType::CertVerifierRequestBoundToJob, &job.source);
    job.waiters.borrow_mut().push(Waiter {
        id,
        callback,
        verify_result: Rc::clone(verify_result),
    });
    lock_shared(&job.shared).attached.push(id);
    Box::new(CoalescedRequest {
        shared: Arc::clone(&job.shared),
        id,
    })
}

impl CoalescingCertVerifier {
    /// `CoalescingCertVerifier(std::unique_ptr<CertVerifier> verifier)`.
    pub fn new(verifier: Box<dyn CertVerifier<VerifyResult = SharedVerifyResult>>) -> Self {
        Self::with_parts(
            verifier,
            Rc::new(SystemClock {
                origin: std::time::Instant::now(),
            }),
            Histograms::default(),
        )
    }

    /// The same as [`CoalescingCertVerifier::new`], with the histograms and the
    /// clock given. Tests use this to read the samples.
    pub fn with_parts(
        verifier: Box<dyn CertVerifier<VerifyResult = SharedVerifyResult>>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let verifier: Rc<dyn CertVerifier<VerifyResult = SharedVerifyResult>> = Rc::from(verifier);
        let generation = Arc::new(GenerationObserver::default());
        let observer: Arc<dyn Observer> = generation.clone();
        verifier.add_observer(&observer);
        Self {
            inner: Rc::new(RefCell::new(Inner {
                verifier,
                clock,
                histograms,
                joinable: BTreeMap::new(),
                inflight: Vec::new(),
                requests: 0,
                inflight_joins: 0,
                next_request_id: 0,
                seen_generation: 0,
            })),
            generation,
            observer,
        }
    }

    /// `requests_for_testing()`.
    pub fn requests_for_testing(&self) -> u64 {
        self.inner.borrow().requests
    }

    /// `inflight_joins_for_testing()`.
    pub fn inflight_joins_for_testing(&self) -> u64 {
        self.inner.borrow().inflight_joins
    }

    /// `CoalescingCertVerifier::FindJob`: a joinable job for `params`.
    fn find_job(inner: &Inner, params: &RequestParams) -> Option<Rc<Job>> {
        inner.joinable.get(params).cloned()
    }
}

impl Drop for CoalescingCertVerifier {
    /// `~CoalescingCertVerifier`: the verifier stops observing, and every job
    /// is cancelled, so no callback runs after this.
    fn drop(&mut self) {
        let verifier = Rc::clone(&self.inner.borrow().verifier);
        verifier.remove_observer(&self.observer);
        let jobs: Vec<Rc<Job>> = {
            let mut inner = self.inner.borrow_mut();
            let mut jobs: Vec<Rc<Job>> =
                std::mem::take(&mut inner.joinable).into_values().collect();
            jobs.append(&mut inner.inflight);
            jobs
        };
        for job in &jobs {
            let pending = {
                let mut shared = lock_shared(&job.shared);
                shared.aborted = true;
                shared.attached.clear();
                shared.pending.take()
            };
            drop(pending);
        }
        drop(jobs);
    }
}

impl CertVerifier for CoalescingCertVerifier {
    type VerifyResult = SharedVerifyResult;

    /// `CoalescingCertVerifier::Verify`.
    fn verify(
        &self,
        params: &RequestParams,
        verify_result: &mut SharedVerifyResult,
        callback: CompletionOnceCallback,
        out_req: &mut Option<Box<dyn Request>>,
        net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        *out_req = None;

        let (joinable, is_first_job, verifier) = {
            let mut inner = self.inner.borrow_mut();
            inner.requests += 1;
            sync_inner(&mut inner, &self.generation);
            let joinable = Self::find_job(&inner, params);
            if joinable.is_some() {
                inner.inflight_joins += 1;
            }
            (joinable, inner.requests == 1, Rc::clone(&inner.verifier))
        };

        if let Some(job) = joinable {
            // An identical request is in flight and can be joined.
            *out_req = Some(attach_request(
                &self.inner,
                &job,
                callback,
                verify_result,
                net_log,
            ));
            return ERR_IO_PENDING;
        }

        // No job can be used. Start a new one.
        let (clock, source) = {
            let inner = self.inner.borrow();
            let source =
                NetLogWithSource::make(net_log.net_log(), NetLogSourceType::CertVerifierJob);
            (Rc::clone(&inner.clock), source)
        };
        let start = clock.now_ticks();
        source.begin_event(NetLogEventType::CertVerifierJob);
        let job = Rc::new(Job {
            params: params.clone(),
            shared: Arc::new(Mutex::new(JobShared::default())),
            result: Rc::new(RefCell::new(CertVerifyResult::default())),
            source: *source.source(),
            start,
            is_first_job,
            waiters: RefCell::new(Vec::new()),
        });

        let mut underlying_request: Option<Box<dyn Request>> = None;
        let mut job_result = Rc::clone(&job.result);
        let completion = make_completion(Rc::downgrade(&self.inner), Rc::downgrade(&job));
        let result = verifier.verify(
            params,
            &mut job_result,
            completion,
            &mut underlying_request,
            &source,
        );

        if result != ERR_IO_PENDING {
            let now = clock.now_ticks();
            let histograms = self.inner.borrow().histograms.clone();
            log_metrics(&histograms, &job, now);
            source.end_event(NetLogEventType::CertVerifierJob);
            *verify_result.borrow_mut() = job.result.borrow().clone();
            return result;
        }

        lock_shared(&job.shared).pending = underlying_request;
        self.inner
            .borrow_mut()
            .joinable
            .insert(params.clone(), Rc::clone(&job));
        *out_req = Some(attach_request(
            &self.inner,
            &job,
            callback,
            verify_result,
            net_log,
        ));
        ERR_IO_PENDING
    }

    /// `CoalescingCertVerifier::Verify2QwacBinding`. It is not coalesced.
    fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn X509Certificate>,
        callback: VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    ) {
        let verifier = Rc::clone(&self.inner.borrow().verifier);
        verifier.verify_2qwac_binding(binding, hostname, tls_cert, callback, net_log);
    }

    /// `CoalescingCertVerifier::SetConfig`.
    fn set_config(&self, config: &Config) {
        let verifier = Rc::clone(&self.inner.borrow().verifier);
        verifier.set_config(config);
        make_current_jobs_unjoinable(&mut self.inner.borrow_mut());
    }

    /// `CoalescingCertVerifier::AddObserver`: forwarded.
    fn add_observer(&self, observer: &Arc<dyn Observer>) {
        let verifier = Rc::clone(&self.inner.borrow().verifier);
        verifier.add_observer(observer);
    }

    /// `CoalescingCertVerifier::RemoveObserver`: forwarded.
    fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        let verifier = Rc::clone(&self.inner.borrow().verifier);
        verifier.remove_observer(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{ERR_CERT_REVOKED, ERR_FAILED, OK};
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use std::cell::Cell;
    use std::collections::VecDeque;
    use third_party_api::crypto::{Digest, HashKind};

    /// The digest of the tests. The key is the framed input itself, which is
    /// injective, so comparisons behave as with SHA-256.
    #[derive(Debug)]
    struct IdentityDigest;

    impl Digest for IdentityDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            Vec::new()
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate that holds only its buffer. The C++ tests import
    /// `ok_cert.pem`; the verifier compares certificates by their bytes only,
    /// so this stands in for it.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        subject: CertPrincipal,
        issuer: CertPrincipal,
    }

    impl FakeCert {
        fn create(bytes: &[u8]) -> Arc<dyn X509Certificate> {
            Arc::new(Self {
                buffers: vec![Arc::new(FakeBuffer(bytes.to_vec()))],
                subject: CertPrincipal::default(),
                issuer: CertPrincipal::default(),
            })
        }
    }

    impl X509Certificate for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.issuer
        }
        fn valid_start(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn valid_expiry(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffers[0]
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &self.buffers
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffer().bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffers()
                .iter()
                .map(|buffer| buffer.bytes())
                .eq(other.cert_buffers().iter().map(|buffer| buffer.bytes()))
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            true
        }
    }

    /// A verification that the mock completes later, as `PostTask` does.
    struct PendingVerification {
        cancelled: Arc<std::sync::atomic::AtomicBool>,
        verify_result: SharedVerifyResult,
        value: CertVerifyResult,
        code: i32,
        callback: CompletionOnceCallback,
    }

    /// The request of the mock. Dropping it cancels the verification.
    struct MockRequest {
        cancelled: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Request for MockRequest {}

    impl Drop for MockRequest {
        fn drop(&mut self) {
            self.cancelled.store(true, Ordering::SeqCst);
        }
    }

    #[derive(Default)]
    struct MockState {
        is_async: Cell<bool>,
        rules: RefCell<Vec<(Vec<u8>, CertVerifyResult, i32)>>,
        pending: RefCell<VecDeque<PendingVerification>>,
        observers: RefCell<Vec<std::sync::Weak<dyn Observer>>>,
        configs: RefCell<Vec<Config>>,
    }

    /// The mock underlying verifier. The test keeps a clone to drive it.
    #[derive(Clone)]
    struct MockCertVerifier(Rc<MockState>);

    impl MockCertVerifier {
        fn new() -> Self {
            let state = MockState::default();
            state.is_async.set(true);
            Self(Rc::new(state))
        }

        fn set_async(&self, is_async: bool) {
            self.0.is_async.set(is_async);
        }

        fn add_result_for_cert(
            &self,
            cert: &Arc<dyn X509Certificate>,
            result: CertVerifyResult,
            code: i32,
        ) {
            self.0
                .rules
                .borrow_mut()
                .push((cert.cert_buffer().bytes().to_vec(), result, code));
        }

        fn clear_rules(&self) {
            self.0.rules.borrow_mut().clear();
        }

        /// `SimulateOnCertVerifierChanged()`.
        fn simulate_on_cert_verifier_changed(&self) {
            let observers: Vec<Arc<dyn Observer>> = self
                .0
                .observers
                .borrow()
                .iter()
                .filter_map(|weak| weak.upgrade())
                .collect();
            for observer in observers {
                observer.on_cert_verifier_changed();
            }
        }

        /// `RunUntilIdle()`: completes the verifications that are not cancelled.
        fn run_until_idle(&self) {
            loop {
                let next = self.0.pending.borrow_mut().pop_front();
                let Some(pending) = next else {
                    break;
                };
                if pending.cancelled.load(Ordering::SeqCst) {
                    continue;
                }
                *pending.verify_result.borrow_mut() = pending.value;
                (pending.callback)(pending.code);
            }
        }

        fn configs(&self) -> Vec<Config> {
            self.0.configs.borrow().clone()
        }
    }

    impl CertVerifier for MockCertVerifier {
        type VerifyResult = SharedVerifyResult;

        fn verify(
            &self,
            params: &RequestParams,
            verify_result: &mut SharedVerifyResult,
            callback: CompletionOnceCallback,
            out_req: &mut Option<Box<dyn Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            *out_req = None;
            let key = params
                .certificate()
                .map(|cert| cert.cert_buffer().bytes().to_vec())
                .unwrap_or_default();
            let rule = self
                .0
                .rules
                .borrow()
                .iter()
                .find(|(bytes, _, _)| *bytes == key)
                .map(|(_, result, code)| (result.clone(), *code));
            let Some((value, code)) = rule else {
                return ERR_FAILED;
            };
            if !self.0.is_async.get() {
                *verify_result.borrow_mut() = value;
                return code;
            }
            let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.0.pending.borrow_mut().push_back(PendingVerification {
                cancelled: Arc::clone(&cancelled),
                verify_result: Rc::clone(verify_result),
                value,
                code,
                callback,
            });
            *out_req = Some(Box::new(MockRequest { cancelled }));
            ERR_IO_PENDING
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn X509Certificate>,
            callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            callback(None);
        }

        fn set_config(&self, config: &Config) {
            self.0.configs.borrow_mut().push(config.clone());
        }

        fn add_observer(&self, observer: &Arc<dyn Observer>) {
            self.0.observers.borrow_mut().push(Arc::downgrade(observer));
        }

        fn remove_observer(&self, observer: &Arc<dyn Observer>) {
            self.0.observers.borrow_mut().retain(|weak| {
                weak.upgrade()
                    .is_some_and(|existing| !Arc::ptr_eq(&existing, observer))
            });
        }
    }

    /// `TestCompletionCallback`.
    #[derive(Clone, Default)]
    struct TestCompletion(Rc<Cell<Option<i32>>>);

    impl TestCompletion {
        fn callback(&self) -> CompletionOnceCallback {
            let slot = Rc::clone(&self.0);
            Box::new(move |code| slot.set(Some(code)))
        }

        fn have_result(&self) -> bool {
            self.0.get().is_some()
        }

        fn result(&self) -> Option<i32> {
            self.0.get()
        }
    }

    /// `CertVerifierObserverCounter`.
    #[derive(Default)]
    struct ObserverCounter(AtomicU64);

    impl Observer for ObserverCounter {
        fn on_cert_verifier_changed(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Fixture {
        mock: MockCertVerifier,
        cert: Arc<dyn X509Certificate>,
        params: RequestParams,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            let cert = FakeCert::create(b"ok_cert");
            let params = RequestParams::new(
                &IdentityDigest,
                Arc::clone(&cert),
                "www.example.com",
                0,
                &[],
                &[],
            );
            Self {
                mock: MockCertVerifier::new(),
                cert,
                params,
                histograms: Histograms::default(),
            }
        }

        /// The result of a rule: the certificate, which the caller checks.
        fn result(&self) -> CertVerifyResult {
            CertVerifyResult {
                verified_cert: Some(Arc::clone(&self.cert)),
                ..CertVerifyResult::default()
            }
        }

        fn verifier(&self) -> CoalescingCertVerifier {
            CoalescingCertVerifier::with_parts(
                Box::new(self.mock.clone()),
                Rc::new(SystemClock {
                    origin: std::time::Instant::now(),
                }),
                self.histograms.clone(),
            )
        }
    }

    fn fresh_result() -> SharedVerifyResult {
        Rc::new(RefCell::new(CertVerifyResult::default()))
    }

    fn verify(
        verifier: &CoalescingCertVerifier,
        params: &RequestParams,
        callback: CompletionOnceCallback,
        out: &mut Option<Box<dyn Request>>,
        result: &SharedVerifyResult,
    ) -> i32 {
        verifier.verify(
            params,
            &mut Rc::clone(result),
            callback,
            out,
            &NetLogWithSource::default(),
        )
    }

    #[test]
    fn sync_completion() {
        let fixture = Fixture::new();
        let fake = fixture.result();
        fixture.mock.set_async(false);
        fixture.mock.add_result_for_cert(&fixture.cert, fake, OK);
        let verifier = fixture.verifier();
        let result = fresh_result();
        let completion = TestCompletion::default();
        let mut request = None;
        let error = verify(
            &verifier,
            &fixture.params,
            completion.callback(),
            &mut request,
            &result,
        );
        assert_eq!(error, OK);
        assert!(request.is_none());
        assert!(result.borrow().verified_cert.is_some());
    }

    #[test]
    fn inflight_join() {
        let fixture = Fixture::new();
        let fake = fixture.result();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fake.clone(), OK);
        let verifier = fixture.verifier();
        let (result1, result2) = (fresh_result(), fresh_result());
        let (completion1, completion2) = (TestCompletion::default(), TestCompletion::default());
        let (mut request1, mut request2) = (None, None);
        let error = verify(
            &verifier,
            &fixture.params,
            completion1.callback(),
            &mut request1,
            &result1,
        );
        assert_eq!(error, ERR_IO_PENDING);
        assert!(request1.is_some());
        fixture.mock.clear_rules();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fake, ERR_CERT_REVOKED);
        let error = verify(
            &verifier,
            &fixture.params,
            completion2.callback(),
            &mut request2,
            &result2,
        );
        assert_eq!(error, ERR_IO_PENDING);
        assert!(request2.is_some());
        assert_eq!(verifier.requests_for_testing(), 2);
        assert_eq!(verifier.inflight_joins_for_testing(), 1);
        fixture.mock.run_until_idle();
        assert_eq!(completion1.result(), Some(OK));
        assert_eq!(completion2.result(), Some(OK));
        assert_eq!(fixture.histograms.total(JOB_LATENCY.name), 1);
        assert_eq!(fixture.histograms.total(FIRST_JOB_LATENCY.name), 1);
    }

    #[test]
    fn does_not_join_after_config_change() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let config1 = Config::default();
        verifier.set_config(&config1);
        let (result1, result2) = (fresh_result(), fresh_result());
        let (completion1, completion2) = (TestCompletion::default(), TestCompletion::default());
        let (mut request1, mut request2) = (None, None);
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion1.callback(),
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        let config2 = Config {
            enable_rev_checking: !config1.enable_rev_checking,
            ..Config::default()
        };
        verifier.set_config(&config2);
        fixture.mock.clear_rules();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), ERR_CERT_REVOKED);
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion2.callback(),
                &mut request2,
                &result2
            ),
            ERR_IO_PENDING
        );
        assert!(request2.is_some());
        assert_eq!(verifier.requests_for_testing(), 2);
        assert_eq!(verifier.inflight_joins_for_testing(), 0);
        assert_eq!(fixture.mock.configs().len(), 2);
        fixture.mock.run_until_idle();
        assert_eq!(completion1.result(), Some(OK));
        assert_eq!(completion2.result(), Some(ERR_CERT_REVOKED));
        assert_eq!(fixture.histograms.total(JOB_LATENCY.name), 2);
        assert_eq!(fixture.histograms.total(FIRST_JOB_LATENCY.name), 1);
    }

    #[test]
    fn does_not_join_after_underlying_verifier_change() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        fixture.mock.simulate_on_cert_verifier_changed();
        let (result1, result2) = (fresh_result(), fresh_result());
        let (completion1, completion2) = (TestCompletion::default(), TestCompletion::default());
        let (mut request1, mut request2) = (None, None);
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion1.callback(),
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        fixture.mock.simulate_on_cert_verifier_changed();
        fixture.mock.clear_rules();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), ERR_CERT_REVOKED);
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion2.callback(),
                &mut request2,
                &result2
            ),
            ERR_IO_PENDING
        );
        assert!(request2.is_some());
        assert_eq!(verifier.requests_for_testing(), 2);
        assert_eq!(verifier.inflight_joins_for_testing(), 0);
        fixture.mock.run_until_idle();
        assert_eq!(completion1.result(), Some(OK));
        assert_eq!(completion2.result(), Some(ERR_CERT_REVOKED));
        assert_eq!(fixture.histograms.total(JOB_LATENCY.name), 2);
        assert_eq!(fixture.histograms.total(FIRST_JOB_LATENCY.name), 1);
    }

    #[test]
    fn observer_is_forwarded() {
        let fixture = Fixture::new();
        let verifier = fixture.verifier();
        let counter = Arc::new(ObserverCounter::default());
        let counter_dyn: Arc<dyn Observer> = counter.clone();
        verifier.add_observer(&counter_dyn);
        assert_eq!(counter.0.load(Ordering::SeqCst), 0);
        fixture.mock.simulate_on_cert_verifier_changed();
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn delete_second_request_during_first_completion() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let (result1, result2) = (fresh_result(), fresh_result());
        let completion2 = TestCompletion::default();
        let request2_slot: Rc<RefCell<Option<Box<dyn Request>>>> = Rc::new(RefCell::new(None));
        let first_done = TestCompletion::default();
        let first_done_slot = first_done.clone();
        let slot = Rc::clone(&request2_slot);
        let first_callback: CompletionOnceCallback = Box::new(move |code| {
            slot.borrow_mut().take();
            first_done_slot.0.set(Some(code));
        });
        let mut request1 = None;
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                first_callback,
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        let mut request2 = None;
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion2.callback(),
                &mut request2,
                &result2
            ),
            ERR_IO_PENDING
        );
        *request2_slot.borrow_mut() = request2.take();
        assert!(request2_slot.borrow().is_some());
        assert_eq!(verifier.requests_for_testing(), 2);
        assert_eq!(verifier.inflight_joins_for_testing(), 1);
        fixture.mock.run_until_idle();
        assert_eq!(first_done.result(), Some(OK));
        assert!(!completion2.have_result());
        assert!(request2_slot.borrow().is_none());
        fixture.mock.run_until_idle();
        assert!(!completion2.have_result());
    }

    #[test]
    fn delete_verifier_during_completion() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = Rc::new(RefCell::new(Some(fixture.verifier())));
        let (result1, result2) = (fresh_result(), fresh_result());
        let completion2 = TestCompletion::default();
        let first_done = TestCompletion::default();
        let first_done_slot = first_done.clone();
        let verifier_slot = Rc::clone(&verifier);
        let first_callback: CompletionOnceCallback = Box::new(move |code| {
            let taken = verifier_slot.borrow_mut().take();
            drop(taken);
            first_done_slot.0.set(Some(code));
        });
        let mut request1 = None;
        let borrowed = verifier.borrow();
        let v = borrowed.as_ref().expect("the verifier is alive");
        assert_eq!(
            verify(v, &fixture.params, first_callback, &mut request1, &result1),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        let mut request2 = None;
        assert_eq!(
            verify(
                v,
                &fixture.params,
                completion2.callback(),
                &mut request2,
                &result2
            ),
            ERR_IO_PENDING
        );
        assert!(request2.is_some());
        assert_eq!(v.requests_for_testing(), 2);
        assert_eq!(v.inflight_joins_for_testing(), 1);
        drop(borrowed);
        fixture.mock.run_until_idle();
        assert_eq!(first_done.result(), Some(OK));
        assert!(!completion2.have_result());
        assert!(verifier.borrow().is_none());
        assert!(request2.is_some());
        fixture.mock.run_until_idle();
        assert!(!completion2.have_result());
    }

    #[test]
    fn delete_request_before_completion() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let result1 = fresh_result();
        let completion1 = TestCompletion::default();
        let mut request1 = None;
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion1.callback(),
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        drop(request1.take());
        assert!(!completion1.have_result());
        fixture.mock.run_until_idle();
        assert!(!completion1.have_result());
    }

    #[test]
    fn delete_first_request_before_completion_still_completes_second_request() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let (result1, result2) = (fresh_result(), fresh_result());
        let (completion1, completion2) = (TestCompletion::default(), TestCompletion::default());
        let (mut request1, mut request2) = (None, None);
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion1.callback(),
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion2.callback(),
                &mut request2,
                &result2
            ),
            ERR_IO_PENDING
        );
        assert!(request2.is_some());
        assert_eq!(verifier.requests_for_testing(), 2);
        assert_eq!(verifier.inflight_joins_for_testing(), 1);
        drop(request1.take());
        fixture.mock.run_until_idle();
        assert_eq!(completion2.result(), Some(OK));
        assert!(!completion1.have_result());
        drop(request2.take());
        fixture.mock.run_until_idle();
        assert!(!completion1.have_result());
    }

    #[test]
    fn delete_request_during_completion() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let result1 = fresh_result();
        let request1_slot: Rc<RefCell<Option<Box<dyn Request>>>> = Rc::new(RefCell::new(None));
        let completion1 = TestCompletion::default();
        let completion_slot = completion1.clone();
        let slot = Rc::clone(&request1_slot);
        let callback: CompletionOnceCallback = Box::new(move |code| {
            slot.borrow_mut().take();
            completion_slot.0.set(Some(code));
        });
        let mut request1 = None;
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                callback,
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        *request1_slot.borrow_mut() = request1.take();
        fixture.mock.run_until_idle();
        assert_eq!(completion1.result(), Some(OK));
    }

    #[test]
    fn delete_verifier_before_request() {
        let fixture = Fixture::new();
        fixture
            .mock
            .add_result_for_cert(&fixture.cert, fixture.result(), OK);
        let verifier = fixture.verifier();
        let result1 = fresh_result();
        let completion1 = TestCompletion::default();
        let mut request1 = None;
        assert_eq!(
            verify(
                &verifier,
                &fixture.params,
                completion1.callback(),
                &mut request1,
                &result1
            ),
            ERR_IO_PENDING
        );
        assert!(request1.is_some());
        drop(verifier);
        fixture.mock.run_until_idle();
        assert!(!completion1.have_result());
        drop(request1.take());
        assert_eq!(fixture.histograms.total(JOB_LATENCY.name), 0);
        assert_eq!(fixture.histograms.total(FIRST_JOB_LATENCY.name), 0);
    }
}
