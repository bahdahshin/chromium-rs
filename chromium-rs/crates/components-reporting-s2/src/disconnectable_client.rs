// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/disconnectable_client.h` and `.cc`.
//!
//! The C++ class runs on one sequenced task runner. Here the runner is a
//! [`TaskQueue`], and the client is used on the thread of that queue.
//!
//! Each delegate is shared with an `Rc`, and its methods take `&self`. The
//! client never holds one of its own borrows while it calls a delegate, so a
//! delegate may call back into the client.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use components_reporting_s1::status::{error, Status};
use components_services_s2::reporting_errors::{
    UnavailableErrorReason, UMA_UNAVAILABLE_ERROR_REASON,
};

/// `disconnectable_client::kErrorServiceUnavailable`: the message of the
/// UNAVAILABLE status of a call.
pub const ERROR_SERVICE_UNAVAILABLE: &str = "Service is unavailable";

/// `DisconnectableClient::ReportingDelegateJobsLimitFeature()`: the feature
/// that controls the job limit. It is enabled by default, to be disabled as a
/// kill switch only: if it is disabled, all jobs are permitted to run, with no
/// limit.
pub static ENABLE_REPORTING_DELEGATE_JOBS_LIMIT: Feature = Feature {
    name: "EnableReportingDelegateJobsLimit",
    enabled_by_default: true,
};

/// `kMaxDelegatesRunningParamName`.
pub const MAX_DELEGATES_RUNNING_PARAM_NAME: &str = "max_running";

/// `kMaxDelegatesRunning`: the number of delegates that may run at once.
pub static MAX_DELEGATES_RUNNING: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_REPORTING_DELEGATE_JOBS_LIMIT,
    name: MAX_DELEGATES_RUNNING_PARAM_NAME,
    default: 10,
};

/// `DisconnectableClient::ReportingDelegateJobsLimitFeature()`.
pub fn reporting_delegate_jobs_limit_feature() -> &'static Feature {
    &ENABLE_REPORTING_DELEGATE_JOBS_LIMIT
}

/// `DisconnectableClient::MaxDelegatesRunningParamName()`.
pub fn max_delegates_running_param_name() -> &'static str {
    MAX_DELEGATES_RUNNING_PARAM_NAME
}

/// `DisconnectableClient::Delegate`: the interface to the actual connection
/// call.
pub trait Delegate {
    /// Makes the actual call to the service. `cb` must be run when the
    /// service responds, on the queue of the client.
    fn do_call(&self, cb: Box<dyn FnOnce()>);

    /// Processes the response received from the service (OK is successful).
    fn respond(&self, status: Status);
}

/// The state of a client. It is shared with the callbacks of the calls, which
/// hold a weak pointer to it.
struct State {
    /// The availability flag of the service.
    is_available: bool,
    /// The delegates that wait for a free place.
    delayed_delegates: VecDeque<Rc<dyn Delegate>>,
    /// The delegates that are running, by their unique ids. Every delegate
    /// fails with an error status if the service disconnects. `last_id` is
    /// used for the generation of these ids.
    outstanding_delegates: BTreeMap<u64, Rc<dyn Delegate>>,
    last_id: u64,
    /// The feature state that controls the job limit.
    features: FeatureList,
    /// The histograms that the unavailable errors are recorded into.
    histograms: Histograms,
}

impl State {
    /// `max_delegate_jobs_running()`.
    fn max_delegate_jobs_running(&self) -> usize {
        if !self
            .features
            .is_enabled(&ENABLE_REPORTING_DELEGATE_JOBS_LIMIT)
        {
            return usize::MAX;
        }
        MAX_DELEGATES_RUNNING.get(&self.features)
    }

    /// Records the unavailable error that the C++ records after each
    /// response of this kind.
    fn record_unavailable(&self) {
        self.histograms.record(
            UMA_UNAVAILABLE_ERROR_REASON,
            i64::from(UnavailableErrorReason::ClientNotConnectedToMissive as i32),
        );
    }
}

/// `DisconnectableClient`: a client connection that handles possible
/// disconnections. When the service is not available, calls are immediately
/// responded to with failure, including those started before the connection
/// was available.
pub struct DisconnectableClient {
    task_runner: TaskQueue,
    state: Rc<RefCell<State>>,
}

impl DisconnectableClient {
    /// Creates a client that is not available yet.
    pub fn new(task_runner: TaskQueue) -> Self {
        Self {
            task_runner,
            state: Rc::new(RefCell::new(State {
                is_available: false,
                delayed_delegates: VecDeque::new(),
                outstanding_delegates: BTreeMap::new(),
                last_id: 0,
                features: FeatureList::default(),
                histograms: Histograms::default(),
            })),
        }
    }

    /// Returns the task queue for all operations.
    pub fn task_runner(&self) -> TaskQueue {
        self.task_runner.clone()
    }

    /// The feature state that controls the job limit. Set the feature here,
    /// for example `set_param` of `max_running`, as the tests do with a
    /// `ScopedFeatureList`.
    pub fn set_features(&self, features: FeatureList) {
        self.state.borrow_mut().features = features;
    }

    /// The histograms that the client records into.
    pub fn histograms(&self) -> Histograms {
        self.state.borrow().histograms.clone()
    }

    /// `MaybeMakeCall`: makes a call, or delays it if there are too many
    /// ongoing calls already. Must be run on the task runner.
    pub fn maybe_make_call(&self, delegate: Rc<dyn Delegate>) {
        // Bail out, if the service is not available.
        let is_available = self.state.borrow().is_available;
        if !is_available {
            self.respond_unavailable(&delegate);
            return;
        }

        // Check whether there are too many delegates running already.
        let delay = {
            let st = self.state.borrow();
            st.outstanding_delegates.len() >= st.max_delegate_jobs_running()
        };
        if delay {
            // Delay.
            self.state
                .borrow_mut()
                .delayed_delegates
                .push_back(delegate);
            return;
        }

        // Otherwise call it.
        make_call(&self.state, delegate);
    }

    /// `SetAvailability`: sets the availability flag of the service.
    pub fn set_availability(&self, is_available: bool) {
        self.state.borrow_mut().is_available = is_available;
        if is_available {
            // Start delayed calls, if there are spots.
            loop {
                let next = {
                    let mut st = self.state.borrow_mut();
                    if st.delayed_delegates.is_empty()
                        || st.outstanding_delegates.len() >= st.max_delegate_jobs_running()
                    {
                        break;
                    }
                    st.delayed_delegates.pop_front()
                };
                if let Some(next) = next {
                    make_call(&self.state, next);
                }
            }
        } else {
            // Cancel all pending calls.
            loop {
                let next = {
                    let mut st = self.state.borrow_mut();
                    let Some(id) = st.outstanding_delegates.keys().next().copied() else {
                        break;
                    };
                    st.outstanding_delegates.remove(&id)
                };
                if let Some(delegate) = next {
                    self.respond_unavailable(&delegate);
                }
            }
            // Cancel all delayed calls.
            loop {
                let next = self.state.borrow_mut().delayed_delegates.pop_front();
                match next {
                    Some(delegate) => self.respond_unavailable(&delegate),
                    None => break,
                }
            }
        }
    }

    /// Responds to `delegate` with the UNAVAILABLE status, and records it.
    fn respond_unavailable(&self, delegate: &Rc<dyn Delegate>) {
        delegate.respond(Status::new(error::UNAVAILABLE, ERROR_SERVICE_UNAVAILABLE));
        self.state.borrow().record_unavailable();
    }
}

impl Drop for DisconnectableClient {
    /// The destructor drops the availability, which responds to all the calls
    /// that are still pending.
    fn drop(&mut self) {
        self.set_availability(false);
    }
}

/// `DisconnectableClient::MakeCall`.
fn make_call(state: &Rc<RefCell<State>>, delegate: Rc<dyn Delegate>) {
    // Bail out, if the service is not available.
    let id = {
        let mut st = state.borrow_mut();
        if !st.is_available {
            let histograms = st.histograms.clone();
            drop(st);
            delegate.respond(Status::new(error::UNAVAILABLE, ERROR_SERVICE_UNAVAILABLE));
            histograms.record(
                UMA_UNAVAILABLE_ERROR_REASON,
                i64::from(UnavailableErrorReason::ClientNotConnectedToMissive as i32),
            );
            return;
        }
        // Add the delegate to the map.
        st.last_id += 1;
        let id = st.last_id;
        st.outstanding_delegates.insert(id, Rc::clone(&delegate));
        id
    };
    // Make a call, resume on CallResponded, when response is received.
    let weak: Weak<RefCell<State>> = Rc::downgrade(state);
    delegate.do_call(Box::new(move || {
        if let Some(state) = weak.upgrade() {
            call_responded(&state, id);
        }
    }));
}

/// `DisconnectableClient::CallResponded`.
fn call_responded(state: &Rc<RefCell<State>>, id: u64) {
    // Remove the delegate from `outstanding_delegates`. Nothing is done if it
    // has already been removed.
    let delegate = {
        let mut st = state.borrow_mut();
        match st.outstanding_delegates.remove(&id) {
            Some(delegate) => delegate,
            None => return,
        }
    };
    // Respond through the delegate.
    delegate.respond(Status::status_ok().clone());
    // If there are more delegates in the queue, run the first one or more.
    // The count is checked again in each round, since the maximum could have
    // changed.
    loop {
        let next = {
            let mut st = state.borrow_mut();
            if st.delayed_delegates.is_empty()
                || st.outstanding_delegates.len() >= st.max_delegate_jobs_running()
            {
                break;
            }
            st.delayed_delegates.pop_front()
        };
        if let Some(next) = next {
            make_call(state, next);
        }
    }
    drop(delegate);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use components_skills_s1::statusor::{ErrorStatus, StatusOr};

    /// The callback that receives the result of a call.
    type Completion = Box<dyn FnOnce(StatusOr<i64>)>;

    /// `test::TestEvent`: receives the result of a call, which is set once.
    struct TestEvent {
        queue: TaskQueue,
        result: Rc<RefCell<Option<StatusOr<i64>>>>,
    }

    impl TestEvent {
        fn new(queue: &TaskQueue) -> Self {
            Self {
                queue: queue.clone(),
                result: Rc::new(RefCell::new(None)),
            }
        }

        /// The callback that sets the result.
        fn cb(&self) -> Box<dyn FnOnce(StatusOr<i64>)> {
            let result = Rc::clone(&self.result);
            Box::new(move |value| {
                assert!(result.borrow().is_none(), "the result is set twice");
                *result.borrow_mut() = Some(value);
            })
        }

        /// Takes the result. It must be set. The tasks that are due run first,
        /// as the C++ run loop does.
        fn result(&self) -> StatusOr<i64> {
            self.queue.run_until_idle();
            self.result.borrow_mut().take().expect("no result")
        }

        fn no_result(&self) -> bool {
            self.result.borrow().is_none()
        }
    }

    /// `MockDelegate`: doubles its input, after a delay.
    struct MockDelegate {
        input: i64,
        delay: TimeDelta,
        queue: TaskQueue,
        completion: RefCell<Option<Completion>>,
    }

    impl MockDelegate {
        fn create(
            input: i64,
            delay: TimeDelta,
            queue: &TaskQueue,
            completion: Completion,
        ) -> Rc<dyn Delegate> {
            Rc::new(Self {
                input,
                delay,
                queue: queue.clone(),
                completion: RefCell::new(Some(completion)),
            })
        }
    }

    impl Delegate for MockDelegate {
        fn do_call(&self, cb: Box<dyn FnOnce()>) {
            self.queue.post_delayed(self.delay, cb);
        }

        fn respond(&self, status: Status) {
            let completion = self.completion.borrow_mut().take();
            let Some(completion) = completion else {
                panic!("respond is called twice");
            };
            if !status.ok() {
                completion(Err(ErrorStatus::new(status)));
                return;
            }
            completion(Ok(self.input * 2));
        }
    }

    /// `FailDelegate`: responds with a CANCELLED error, after a delay.
    struct FailDelegate {
        delay: TimeDelta,
        queue: TaskQueue,
        completion: RefCell<Option<Completion>>,
    }

    impl FailDelegate {
        fn create(delay: TimeDelta, queue: &TaskQueue, completion: Completion) -> Rc<dyn Delegate> {
            Rc::new(Self {
                delay,
                queue: queue.clone(),
                completion: RefCell::new(Some(completion)),
            })
        }
    }

    impl Delegate for FailDelegate {
        fn do_call(&self, cb: Box<dyn FnOnce()>) {
            self.queue.post_delayed(self.delay, cb);
        }

        fn respond(&self, status: Status) {
            let completion = self.completion.borrow_mut().take();
            let Some(completion) = completion else {
                panic!("respond is called twice");
            };
            if !status.ok() {
                completion(Err(ErrorStatus::new(status)));
                return;
            }
            completion(Err(ErrorStatus::new(Status::new(
                error::CANCELLED,
                "Failed in test",
            ))));
        }
    }

    /// The fixture: a client on a queue, run with mock time.
    struct Fixture {
        queue: TaskQueue,
        client: DisconnectableClient,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let client = DisconnectableClient::new(queue.clone());
            Self { queue, client }
        }

        fn mock(&self, input: i64, delay: TimeDelta, event: &TestEvent) -> Rc<dyn Delegate> {
            MockDelegate::create(input, delay, &self.queue, event.cb())
        }

        fn fail(&self, delay: TimeDelta, event: &TestEvent) -> Rc<dyn Delegate> {
            FailDelegate::create(delay, &self.queue, event.cb())
        }

        fn fast_forward(&self, seconds: i64) {
            self.queue.fast_forward_by(TimeDelta::from_secs(seconds));
        }
    }

    fn assert_error_code(result: StatusOr<i64>, code: i32) {
        match result {
            Ok(value) => panic!("expected an error, got {value}"),
            Err(status) => assert_eq!(code, status.code()),
        }
    }

    fn assert_value(result: StatusOr<i64>, value: i64) {
        match result {
            Ok(got) => assert_eq!(value, got),
            Err(status) => panic!("unexpected error {status:?}"),
        }
    }

    #[test]
    fn normal_connection() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::ZERO, &res1));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::ZERO, &res2));
        assert_value(res1.result(), 222);
        assert_value(res2.result(), 444);
    }

    #[test]
    fn no_connection() {
        let fixture = Fixture::new();
        let res = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::ZERO, &res));
        assert_error_code(res.result(), error::UNAVAILABLE);
    }

    #[test]
    fn failed_call_on_normal_connection() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        let res3 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(1), &res1));
        fixture
            .client
            .maybe_make_call(fixture.fail(TimeDelta::from_secs(2), &res2));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(3), &res3));

        fixture.fast_forward(1);
        assert_value(res1.result(), 222);

        fixture.fast_forward(1);
        assert_error_code(res2.result(), error::CANCELLED);

        fixture.fast_forward(1);
        assert_value(res3.result(), 444);
    }

    #[test]
    fn dropped_connection() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(1), &res1));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(2), &res2));

        fixture.fast_forward(1);
        assert_value(res1.result(), 222);

        fixture.client.set_availability(false);
        assert_error_code(res2.result(), error::UNAVAILABLE);
    }

    #[test]
    fn failed_call_on_dropped_connection() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        let res3 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(1), &res1));
        fixture
            .client
            .maybe_make_call(fixture.fail(TimeDelta::from_secs(2), &res2));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(3), &res3));

        fixture.fast_forward(1);
        assert_value(res1.result(), 222);

        fixture.client.set_availability(false);
        fixture.fast_forward(1);
        assert_error_code(res2.result(), error::UNAVAILABLE);
        assert_error_code(res3.result(), error::UNAVAILABLE);
    }

    #[test]
    fn connection_dropped_then_restored() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        let res3 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(1), &res1));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(2), &res2));

        fixture.fast_forward(1);
        assert_value(res1.result(), 222);

        fixture.client.set_availability(false);
        fixture.fast_forward(1);
        assert_error_code(res2.result(), error::UNAVAILABLE);

        fixture.client.set_availability(true);
        fixture
            .client
            .maybe_make_call(fixture.mock(333, TimeDelta::from_secs(1), &res3));
        fixture.fast_forward(1);
        assert_value(res3.result(), 666);
    }

    /// Sets the jobs limit to 2, as `ScopedFeatureList` does in the C++ test.
    fn limit_to_two(client: &DisconnectableClient) {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_REPORTING_DELEGATE_JOBS_LIMIT, true);
        features.set_param(
            &ENABLE_REPORTING_DELEGATE_JOBS_LIMIT,
            MAX_DELEGATES_RUNNING_PARAM_NAME,
            "2",
        );
        client.set_features(features);
    }

    #[test]
    fn normal_connection_beyond_limit() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        limit_to_two(&fixture.client);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        let res3 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(10), &res1));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(10), &res2));
        fixture
            .client
            .maybe_make_call(fixture.mock(333, TimeDelta::from_secs(5), &res3));

        // No result right after launch.
        assert!(res1.no_result());
        assert!(res2.no_result());
        assert!(res3.no_result());

        // Because of the limit, only the first two delegates would be finished,
        // even though the third one takes less time.
        fixture.fast_forward(10);
        assert_value(res1.result(), 222);
        assert_value(res2.result(), 444);
        assert!(res3.no_result());

        // Afterward the third delegate can finish.
        fixture.fast_forward(5);
        assert_value(res3.result(), 666);
    }

    #[test]
    fn connection_going_down_beyond_limit() {
        let fixture = Fixture::new();
        fixture.client.set_availability(true);
        limit_to_two(&fixture.client);
        let res1 = TestEvent::new(&fixture.queue);
        let res2 = TestEvent::new(&fixture.queue);
        let res3 = TestEvent::new(&fixture.queue);
        fixture
            .client
            .maybe_make_call(fixture.mock(111, TimeDelta::from_secs(10), &res1));
        fixture
            .client
            .maybe_make_call(fixture.mock(222, TimeDelta::from_secs(10), &res2));
        fixture
            .client
            .maybe_make_call(fixture.mock(333, TimeDelta::from_secs(5), &res3));

        // No result right after launch.
        assert!(res1.no_result());
        assert!(res2.no_result());
        assert!(res3.no_result());

        // Because of the limit, only the first two delegates would be finished,
        // even though the third one takes less time.
        fixture.fast_forward(10);
        assert_value(res1.result(), 222);
        assert_value(res2.result(), 444);
        assert!(res3.no_result());

        // Afterward the third delegate can start, but the connection is down.
        fixture.client.set_availability(false);
        fixture.fast_forward(5);
        assert_error_code(res3.result(), error::UNAVAILABLE);
    }
}
