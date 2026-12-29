// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/external_policy_data_updater_unittest.cc`.
//!
//! The C++ fixture fetches through `network::TestURLLoaderFactory` and the
//! real fetcher. Here the fetcher is [`FakeFetcher`], which keeps each request
//! until the test answers it, and answers a URL that has a stored response at
//! once, as the C++ factory does. The C++ tests pass HTTP statuses and network
//! errors to the factory. Each one is given here as the [`FetchResult`] that the
//! real fetcher makes from it, so the tests check the reaction of the updater.
//! The mapping of statuses and errors is tested in the fetcher's own crate.
//!
//! The task runner is [`TestTaskRunner`]. As in `TestSimpleTaskRunner`, a run
//! takes the tasks that are pending at the start of the run, including delayed
//! ones, and tasks that are posted during the run wait for the next run.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use components_safe_browsing_s11::external_policy_data_fetcher::{FetchCallback, FetchResult};
use crypto_s1::hash::sha256;
use crypto_s1::reference::ReferencePrimitives;
use url_s2::gurl::GURL;

use crate::external_policy_data_updater::{
    DelayedTaskRunner, ExternalPolicyDataUpdater, FetchSuccessCallback, FetcherBackend, Request,
};

const KEYS: [&str; 3] = [
    "external_policy_data_1",
    "external_policy_data_2",
    "external_policy_data_3",
];
const URLS: [&str; 3] = [
    "http://example.com/data_1",
    "http://example.com/data_2",
    "http://example.com/data_3",
];

const MAX_SIZE: i64 = 20;
const PAYLOAD: &[u8] = b"External policy data";
const OVERFLOW_PAYLOAD: &[u8] = b"External policy data+++++++";

/// The answer that the fake network gives to a URL.
#[derive(Clone)]
enum Answer {
    /// A response with this body. The fetcher reports a too large body.
    Body(Vec<u8>),
    /// A response that the fetcher reports as this result.
    Error(FetchResult),
}

/// `MockFetchSuccessCallbackListener`. Each call must match the next
/// expectation, which gives the result as `WillOnce(Return(...))` does.
#[derive(Default)]
struct CallbackListener {
    expectations: RefCell<VecDeque<(String, Vec<u8>, bool)>>,
}

impl CallbackListener {
    /// `EXPECT_CALL(OnFetchSuccess(key, data)).Times(1).WillOnce(Return(result))`.
    fn expect_on_fetch_success(&self, key: &str, data: &[u8], result: bool) {
        self.expectations
            .borrow_mut()
            .push_back((key.to_string(), data.to_vec(), result));
    }

    /// `OnFetchSuccess`.
    fn on_fetch_success(&self, key: &str, data: &[u8]) -> bool {
        let expected = self.expectations.borrow_mut().pop_front();
        match expected {
            Some((expected_key, expected_data, result)) => {
                assert_eq!(expected_key, key);
                assert_eq!(expected_data, data);
                result
            }
            None => panic!("OnFetchSuccess was not expected"),
        }
    }

    /// `Mock::VerifyAndClearExpectations`: every expected call was made.
    fn verify_and_clear(&self) {
        assert!(self.expectations.borrow().is_empty());
        self.expectations.borrow_mut().clear();
    }

    /// `CreateCallback(key)`.
    fn create_callback(self: &Rc<Self>, key: &str) -> FetchSuccessCallback {
        let listener = self.clone();
        let key = key.to_string();
        Rc::new(move |data: &[u8]| listener.on_fetch_success(&key, data))
    }
}

/// A task of [`TestTaskRunner`] with its delay.
type DelayedTask = (TimeDelta, Box<dyn FnOnce()>);

/// The task runner of the tests, `base::TestSimpleTaskRunner`.
#[derive(Default)]
struct TestTaskRunner {
    tasks: RefCell<VecDeque<DelayedTask>>,
}

impl TestTaskRunner {
    /// Posts a task that is due now.
    fn post(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back((TimeDelta::ZERO, task));
    }

    /// `RunPendingTasks()`: runs the tasks pending at the start of the call.
    fn run_pending_tasks(&self) {
        // Taken out first, so that a task can post to this runner.
        let tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        for (_delay, task) in tasks {
            task();
        }
    }

    /// `HasPendingTask()`.
    fn has_pending_task(&self) -> bool {
        !self.tasks.borrow().is_empty()
    }

    /// `NumPendingTasks()`.
    fn num_pending_tasks(&self) -> usize {
        self.tasks.borrow().len()
    }

    /// `NextPendingTaskDelay()`: the delay of the first pending task.
    fn next_pending_task_delay(&self) -> TimeDelta {
        self.tasks
            .borrow()
            .front()
            .map_or(TimeDelta::ZERO, |(delay, _)| *delay)
    }
}

impl DelayedTaskRunner for TestTaskRunner {
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back((delay, task));
    }
}

/// A fetch job of the fake network.
struct FakeJob {
    url: String,
    max_size: i64,
    /// Set once the job has an answer, which is delivered on the task runner.
    answered: bool,
    /// The callback. It is taken when the answer is delivered, or when the job
    /// is canceled.
    callback: Rc<RefCell<Option<FetchCallback>>>,
}

#[derive(Default)]
struct FetcherState {
    next_id: u64,
    jobs: BTreeMap<u64, FakeJob>,
    responses: BTreeMap<String, Answer>,
}

/// Sends the answer of a job. The result is computed as the fetcher computes
/// it: a body larger than the maximum size is `MaxSizeExceeded`.
fn answer_job(
    state: &Rc<RefCell<FetcherState>>,
    runner: &Rc<TestTaskRunner>,
    id: u64,
    answer: Answer,
) {
    let (max_size, callback) = {
        let mut st = state.borrow_mut();
        let Some(job) = st.jobs.get_mut(&id) else {
            return;
        };
        job.answered = true;
        (job.max_size, job.callback.clone())
    };
    let (result, data) = match answer {
        Answer::Body(body) => {
            if body.len() as i64 > max_size {
                (FetchResult::MaxSizeExceeded, None)
            } else {
                (FetchResult::Success, Some(body))
            }
        }
        Answer::Error(result) => (result, None),
    };
    let state = state.clone();
    // The answer is delivered as a task, as the C++ network delivers it.
    runner.post(Box::new(move || {
        state.borrow_mut().jobs.remove(&id);
        let callback = callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result, data);
        }
    }));
}

/// The fake fetcher. It implements [`FetcherBackend`] for the updater.
struct FakeFetcher {
    state: Rc<RefCell<FetcherState>>,
    runner: Rc<TestTaskRunner>,
}

impl FetcherBackend for FakeFetcher {
    type Job = u64;

    fn start_job(&mut self, url: &GURL, max_size: i64, callback: FetchCallback) -> u64 {
        let url = String::from_utf8(url.spec().to_vec()).unwrap_or_default();
        let (id, stored) = {
            let mut st = self.state.borrow_mut();
            st.next_id += 1;
            let id = st.next_id;
            st.jobs.insert(
                id,
                FakeJob {
                    url: url.clone(),
                    max_size,
                    answered: false,
                    callback: Rc::new(RefCell::new(Some(callback))),
                },
            );
            (id, st.responses.get(&url).cloned())
        };
        if let Some(answer) = stored {
            answer_job(&self.state, &self.runner, id, answer);
        }
        id
    }

    fn cancel_job(&mut self, job: u64) {
        let removed = self.state.borrow_mut().jobs.remove(&job);
        if let Some(removed) = removed {
            let callback = removed.callback.borrow_mut().take();
            drop(callback);
        }
    }
}

/// The test side of the fake network: `TestURLLoaderFactory`.
struct FakeNetwork {
    state: Rc<RefCell<FetcherState>>,
    runner: Rc<TestTaskRunner>,
}

impl FakeNetwork {
    /// `IsPending(url)`.
    fn is_pending(&self, url: &str) -> bool {
        self.state
            .borrow()
            .jobs
            .values()
            .any(|job| !job.answered && job.url == url)
    }

    /// `NumPending()`.
    fn num_pending(&self) -> usize {
        self.state
            .borrow()
            .jobs
            .values()
            .filter(|job| !job.answered)
            .count()
    }

    /// `AddResponse(url, ...)`: answers the pending requests for `url`, and
    /// stores the answer for later requests, until `clear_responses`.
    fn add_response(&self, url: &str, answer: Answer) {
        let pending: Vec<u64> = {
            let mut st = self.state.borrow_mut();
            st.responses.insert(url.to_string(), answer.clone());
            st.jobs
                .iter()
                .filter(|(_, job)| !job.answered && job.url == url)
                .map(|(id, _)| *id)
                .collect()
        };
        for id in pending {
            answer_job(&self.state, &self.runner, id, answer.clone());
        }
    }

    /// `ClearResponses()`.
    fn clear_responses(&self) {
        self.state.borrow_mut().responses.clear();
    }
}

/// The fixture of `ExternalPolicyDataUpdaterTest`.
struct Fixture {
    runner: Rc<TestTaskRunner>,
    network: FakeNetwork,
    listener: Rc<CallbackListener>,
    updater: Option<ExternalPolicyDataUpdater<FakeFetcher>>,
}

impl Fixture {
    fn new() -> Self {
        let state = Rc::new(RefCell::new(FetcherState::default()));
        let runner = Rc::new(TestTaskRunner::default());
        Self {
            network: FakeNetwork {
                state,
                runner: runner.clone(),
            },
            runner,
            listener: Rc::new(CallbackListener::default()),
            updater: None,
        }
    }

    /// `CreateUpdater(max_parallel_fetches)`.
    fn create_updater(&mut self, max_parallel_fetches: usize) {
        let fetcher = FakeFetcher {
            state: self.network.state.clone(),
            runner: self.runner.clone(),
        };
        self.updater = Some(ExternalPolicyDataUpdater::new(
            self.runner.clone(),
            fetcher,
            max_parallel_fetches,
            Rc::new(ReferencePrimitives),
        ));
    }

    fn updater(&self) -> &ExternalPolicyDataUpdater<FakeFetcher> {
        match &self.updater {
            Some(updater) => updater,
            None => panic!("CreateUpdater was not called"),
        }
    }

    /// `CreateRequest(url)`.
    fn create_request(url: &str) -> Request {
        Request::new(
            url,
            sha256(&ReferencePrimitives, PAYLOAD).to_vec(),
            MAX_SIZE,
        )
    }

    /// `RequestExternalDataFetch(key_index, url_index)`.
    fn request_external_data_fetch(&self, key_index: usize, url_index: usize) {
        self.updater().fetch_external_data(
            KEYS[key_index],
            &Self::create_request(URLS[url_index]),
            self.listener.create_callback(KEYS[key_index]),
        );
    }

    /// `RequestExternalDataFetchAndWait(key_index, url_index)`.
    fn request_external_data_fetch_and_wait(&self, key_index: usize, url_index: usize) {
        self.request_external_data_fetch(key_index, url_index);
        self.runner.run_pending_tasks();
    }

    /// `RequestExternalDataFetchAndWait(index)`, with the same key and URL.
    fn request_external_data_fetch_and_wait_same(&self, index: usize) {
        self.request_external_data_fetch_and_wait(index, index);
    }

    /// `RequestExternalDataFetch(index)`, with the same key and URL.
    fn request_external_data_fetch_same(&self, index: usize) {
        self.request_external_data_fetch(index, index);
    }
}

#[test]
fn fetch_success() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert!(f.network.is_pending(URLS[0]));

    // Complete the first fetch.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the second fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn payload_size_exceeds_limit() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Complete the fetch with more data than allowed.
    f.network
        .add_response(URLS[0], Answer::Body(OVERFLOW_PAYLOAD.to_vec()));
    f.runner.run_pending_tasks();

    // Verify that first fetch is no longer running and the second fetch has been
    // started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that a retry has been scheduled for the first fetch.
    assert_eq!(1, f.runner.num_pending_tasks());
}

#[test]
fn fetch_failure() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the first fetch fail due to an interrupted connection.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ConnectionInterrupted));
    f.runner.run_pending_tasks();

    // Verify that the first fetch is no longer running and the second fetch has
    // been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that a retry has been scheduled for the first fetch.
    assert_eq!(1, f.runner.num_pending_tasks());
}

#[test]
fn server_failure() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the first fetch fail with a server error.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ServerError));
    f.runner.run_pending_tasks();

    // Verify that the first fetch is no longer running and the second fetch has
    // been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that a retry has been scheduled for the first fetch.
    assert_eq!(1, f.runner.num_pending_tasks());
}

#[test]
fn retry_limit() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    // Verify that client failures cause the fetch to be retried three times.
    for _ in 0..3 {
        // Verify that the fetch has been (re)started.
        assert_eq!(1, f.network.num_pending());
        assert!(f.network.is_pending(URLS[0]));

        // Make the fetch fail with a client error.
        f.network
            .add_response(URLS[0], Answer::Error(FetchResult::ClientError));
        f.runner.run_pending_tasks();
        f.network.clear_responses();

        // Verify that the fetch is no longer running.
        assert_eq!(0, f.network.num_pending());

        // Verify that a retry has been scheduled.
        assert_eq!(1, f.runner.num_pending_tasks());

        // Fast-forward time to the scheduled retry.
        f.runner.run_pending_tasks();
        assert!(!f.runner.has_pending_task());
    }

    // Verify that the fetch has been restarted.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the fetch fail once more.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ClientError));
    f.runner.run_pending_tasks();

    // Verify that the fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that no further retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn retry_with_backoff() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    let mut expected_delay = TimeDelta::from_secs(15);
    let delay_cap = TimeDelta::from_hours(12);

    // The backoff delay is capped at 12 hours, which is reached after 12 retries:
    // 15 * 2^12 == 61440 > 43200 == 12 * 60 * 60
    for i in 0..20 {
        // Verify that the fetch has been (re)started.
        assert_eq!(1, f.network.num_pending());
        assert!(f.network.is_pending(URLS[0]));

        // Make the fetch fail with a server error.
        f.network
            .add_response(URLS[0], Answer::Error(FetchResult::ServerError));
        f.runner.run_pending_tasks();
        f.network.clear_responses();

        // Verify that the fetch is no longer running.
        assert_eq!(0, f.network.num_pending());

        // Verify that a retry has been scheduled.
        assert_eq!(1, f.runner.num_pending_tasks());

        // Verify that the retry delay has been doubled, with random jitter from 80%
        // to 100%.
        let delay = f.runner.next_pending_task_delay();
        // 0.799 * expected_delay, in whole microseconds.
        let lower_bound = TimeDelta::from_micros(expected_delay.in_micros() * 799 / 1000);
        assert!(delay > lower_bound);
        assert!(delay <= expected_delay);

        if i < 12 {
            // The delay cap has not been reached yet.
            assert!(expected_delay < delay_cap);
            expected_delay = expected_delay + expected_delay;

            if i == 11 {
                // The last doubling reached the cap.
                assert!(expected_delay > delay_cap);
                expected_delay = delay_cap;
            }
        }

        // Fast-forward time to the scheduled retry.
        f.runner.run_pending_tasks();
        assert!(!f.runner.has_pending_task());
    }
}

#[test]
fn cancel_delayed_tsaks() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    // Verify that the fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the fetch fail with a server error.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ServerError));
    f.runner.run_pending_tasks();
    f.network.clear_responses();

    // Verify that the fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that a retry has been scheduled.
    assert_eq!(1, f.runner.num_pending_tasks());

    // Make second fetch request.
    f.request_external_data_fetch_same(0);

    // Verify that the fetch has been started and retry is still scheduled.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert_eq!(1, f.runner.num_pending_tasks());

    // Fast-forward time to the scheduled retry.
    f.runner.run_pending_tasks();

    // Verify that retry has been canceled and no additional requests started.
    assert!(!f.runner.has_pending_task());
    assert_eq!(1, f.network.num_pending());

    // Complete the fetch successfully.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that all tasks are completed.
    assert!(!f.runner.has_pending_task());
    assert_eq!(0, f.network.num_pending());
}

#[test]
fn hash_invalid() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the first fetch retrieve data whose hash does not match the expected
    // value.
    f.network
        .add_response(URLS[0], Answer::Body(b"Invalid data".to_vec()));
    f.runner.run_pending_tasks();

    // Verify that the first fetch is no longer running and the second fetch has
    // been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that a retry has been scheduled for the first fetch.
    assert_eq!(1, f.runner.num_pending_tasks());
}

#[test]
fn data_rejected_by_callback() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    // Verify that the fetch has been started.
    assert!(f.network.is_pending(URLS[0]));

    // Complete the fetch.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));

    // Reject the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, false);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that a retry has been scheduled.
    assert_eq!(1, f.runner.num_pending_tasks());

    // Fast-forward time to the scheduled retry.
    f.network.clear_responses();
    f.runner.run_pending_tasks();
    assert!(!f.runner.has_pending_task());

    // Verify that the fetch has been restarted.
    assert!(f.network.is_pending(URLS[0]));

    // Complete the fetch.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked this time.
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn url_changed() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    // Verify that the fetch has been started.
    assert!(f.network.is_pending(URLS[0]));

    // Make another fetch request with the same key but an updated URL.
    f.request_external_data_fetch_and_wait(0, 1);

    // Verify that the original fetch is no longer running and a new fetch has
    // been started with the updated URL.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn job_invalidated() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that only the first fetch has been started.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make another fetch request with the same key as the second request but an
    // updated URL.
    f.request_external_data_fetch_and_wait(1, 2);

    // Verify that the first fetch is still the only one running.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));

    // Make the first fetch fail with a server error.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ServerError));
    f.runner.run_pending_tasks();

    // Verify that the second fetch was invalidated and the third fetch has been
    // started instead.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[2]));
}

#[test]
fn fetch_canceled() {
    // Create an updater that runs one fetch at a time.
    let mut f = Fixture::new();
    f.create_updater(1);

    // Make a fetch request.
    f.request_external_data_fetch_and_wait_same(0);

    // Verify that the fetch has been started.
    assert!(f.network.is_pending(URLS[0]));

    // Cancel the fetch request.
    f.updater().cancel_external_data_fetch(KEYS[0]);
    f.runner.run_pending_tasks();

    // Verify that the fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn parallel_jobs() {
    // Create an updater that runs up to two fetches in parallel.
    let mut f = Fixture::new();
    f.create_updater(2);

    // Make three fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);
    f.request_external_data_fetch_and_wait_same(2);

    // Verify that only the first and second fetches have been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Complete the first fetch.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the second fetch is still running and the third has started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));
    assert!(f.network.is_pending(URLS[2]));

    // Complete the second fetch.
    f.network
        .add_response(URLS[1], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[1], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that only the third fetch is still running.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[2]));

    // Complete the third fetch.
    f.network
        .add_response(URLS[2], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[2], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the third fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn parallel_jobs_finishing_out_of_order() {
    // Create an updater that runs up to two fetches in parallel.
    let mut f = Fixture::new();
    f.create_updater(2);

    // Make three fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);
    f.request_external_data_fetch_and_wait_same(2);

    // Verify that only the first and second fetches have been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Complete the second fetch.
    f.network
        .add_response(URLS[1], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[1], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the first fetch is still running and the third has started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[2]));

    // Complete the first fetch.
    f.network
        .add_response(URLS[0], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[0], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that only the third fetch is still running.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[2]));

    // Complete the third fetch.
    f.network
        .add_response(URLS[2], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[2], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the third fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn parallel_jobs_with_retry() {
    // Create an updater that runs up to two fetches in parallel.
    let mut f = Fixture::new();
    f.create_updater(2);

    // Make three fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);
    f.request_external_data_fetch_and_wait_same(2);

    // Verify that only the first and second fetches have been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Make the first fetch fail with a client error.
    f.network
        .add_response(URLS[0], Answer::Error(FetchResult::ClientError));
    f.runner.run_pending_tasks();
    f.network.clear_responses();

    // Verify that the first fetch is no longer running and the third fetch has
    // been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));
    assert!(f.network.is_pending(URLS[2]));

    // Verify that a retry has been scheduled for the first fetch.
    assert_eq!(1, f.runner.num_pending_tasks());

    // Fast-forward time to the scheduled retry.
    f.runner.run_pending_tasks();
    assert!(!f.runner.has_pending_task());

    // Verify that the first fetch has not been restarted yet.
    assert_eq!(2, f.network.num_pending());

    // Complete the third fetch.
    f.network
        .add_response(URLS[2], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[2], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the second fetch is still running and the first fetch has been
    // restarted.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Verify that no further retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn parallel_jobs_with_cancel() {
    // Create an updater that runs up to two fetches in parallel.
    let mut f = Fixture::new();
    f.create_updater(2);

    // Make three fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);
    f.request_external_data_fetch_and_wait_same(2);

    // Verify that only the first and second fetches have been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Cancel the fetch request.
    f.updater().cancel_external_data_fetch(KEYS[0]);
    f.runner.run_pending_tasks();

    // Verify that the second fetch is still running and the third request has
    // been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[1]));
    assert!(f.network.is_pending(URLS[2]));

    // Complete the second fetch.
    f.network
        .add_response(URLS[1], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[1], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that only the third fetch is still running.
    assert_eq!(1, f.network.num_pending());
    assert!(f.network.is_pending(URLS[2]));

    // Complete the third fetch.
    f.network
        .add_response(URLS[2], Answer::Body(PAYLOAD.to_vec()));

    // Accept the data when the callback is invoked.
    f.listener.expect_on_fetch_success(KEYS[2], PAYLOAD, true);
    f.runner.run_pending_tasks();
    f.listener.verify_and_clear();

    // Verify that the third fetch is no longer running.
    assert_eq!(0, f.network.num_pending());

    // Verify that no retries have been scheduled.
    assert!(!f.runner.has_pending_task());
}

#[test]
fn parallel_jobs_with_invalidated_job() {
    // Create an updater that runs up to two fetches in parallel.
    let mut f = Fixture::new();
    f.create_updater(2);

    // Make two fetch requests.
    f.request_external_data_fetch_and_wait_same(0);
    f.request_external_data_fetch_and_wait_same(1);

    // Verify that the first and second fetches has been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[1]));

    // Make another fetch request with the same key as the second request but an
    // updated URL.
    f.request_external_data_fetch_and_wait(1, 2);

    // Verify that the first fetch is still running, the second has been canceled
    // and a third fetch has been started.
    assert_eq!(2, f.network.num_pending());
    assert!(f.network.is_pending(URLS[0]));
    assert!(f.network.is_pending(URLS[2]));
}
