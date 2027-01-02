// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/enterprise_companion/telemetry_logger/telemetry_logger.h`.
//!
//! The C++ class is a template that records application events and uploads
//! them to a remote endpoint, with a server-instructed cool-down between
//! uploads. Here the owning sequence is a [`TaskQueue`]. The posted closures
//! and the cool-down timer run on that queue, in the order of the C++ tasks.
//! The methods must be called from the thread of the queue.
//!
//! The C++ `RefCountedDeleteOnSequence` is an `Rc`: the logger is released
//! when the last handle and the pending tasks are gone, and a cool-down timer
//! holds a handle until it fires or is stopped, as in C++.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::chrome::enterprise_companion::telemetry_logger::proto::log_request::{
    ClientInfo, ClientInfo_ClientType, LogEvent, LogRequest, LogResponse,
};
use chromium_proto::wire::Message;

/// The callback of a request: the HTTP status code and the response body, if
/// the request got a response.
type UploadCallback = Box<dyn FnOnce(Option<i32>, Option<Vec<u8>>)>;

/// To be implemented by the embedders of [`TelemetryLogger`]. The methods are
/// invoked on the sequence that the logger runs on. Callbacks must be answered
/// on that sequence.
pub trait Delegate<T> {
    /// Stores the time when the next upload attempt may be made, as indicated
    /// by the server. `callback` is run once the value is stored.
    fn store_next_allowed_attempt_time(&self, time: Time, callback: Box<dyn FnOnce()>);

    /// Performs an HTTP POST request with `request_body`, and runs `callback`
    /// when it completes. `http_status` and `response_body` are `None` if the
    /// request fails. The delegate knows the target URL, attaches the logging
    /// cookie to the request and persists the value that the server sets.
    fn do_post_request(&self, request_body: &[u8], callback: UploadCallback);

    /// The unique numeric log identifier of the application.
    fn get_log_identifier(&self) -> i32;

    /// Bundles `events` into the application-defined top-level logging proto,
    /// and serializes it.
    fn aggregate_and_serialize_events(&self, events: &[T]) -> Vec<u8>;

    /// The minimum cool-down time before the next transmission.
    fn minimum_cooldown_time(&self) -> TimeDelta;
}

struct State<T> {
    is_transmitting: bool,
    events: Vec<T>,
    upload_queue: Vec<T>,
    /// The cool-down timer, as a task of the queue. It is running while the task
    /// is pending.
    cooldown: Option<TaskId>,
}

struct Shared<T> {
    queue: TaskQueue,
    delegate: Rc<dyn Delegate<T>>,
    auto_flush: bool,
    state: RefCell<State<T>>,
}

/// Records application events of type `T`, and transmits them to a remote
/// endpoint. Handles clone like `scoped_refptr`.
pub struct TelemetryLogger<T> {
    shared: Rc<Shared<T>>,
}

impl<T> Clone for TelemetryLogger<T> {
    fn clone(&self) -> Self {
        Self {
            shared: Rc::clone(&self.shared),
        }
    }
}

/// Whether the upload queue is deleted for an HTTP status. The 2xx and 4xx
/// families are deterministic results, and retrying them does not help.
fn should_delete_upload_queue(http_status: Option<i32>) -> bool {
    match http_status {
        None => false,
        Some(status) => (200..300).contains(&status) || (400..500).contains(&status),
    }
}

impl<T: Clone + 'static> TelemetryLogger<T> {
    /// `TelemetryLogger(task_runner, delegate, auto_flush)`: the logger runs on
    /// `queue`. If `auto_flush` is set, the logger transmits its events when
    /// the cool-down ends. Otherwise, the caller calls [`Self::flush`].
    pub fn new(queue: TaskQueue, delegate: Box<dyn Delegate<T>>, auto_flush: bool) -> Self {
        Self {
            shared: Rc::new(Shared {
                queue,
                delegate: Rc::from(delegate),
                auto_flush,
                state: RefCell::new(State {
                    is_transmitting: false,
                    events: Vec::new(),
                    upload_queue: Vec::new(),
                    cooldown: None,
                }),
            }),
        }
    }

    /// `Create()`: makes the logger on `queue`. If `first_allowed_attempt_time`
    /// is set, no upload is made before it. The C++ creates a sequence of the
    /// thread pool for this; here the caller gives the queue.
    pub fn create(
        queue: TaskQueue,
        delegate: Box<dyn Delegate<T>>,
        first_allowed_attempt_time: Option<Time>,
        auto_flush: bool,
    ) -> Self {
        let logger = Self::new(queue, delegate, auto_flush);
        let for_task = logger.clone();
        logger
            .shared
            .queue
            .post(move || for_task.set_initial_cooldown_if_exists(first_allowed_attempt_time));
        logger
    }

    /// Records `event` to be transmitted. The event is cached, and a transmission
    /// is scheduled in the future, respecting the cool-downs of the server.
    /// [`Self::flush`] transmits at once if the client is not cooling down.
    pub fn log(&self, event: T) {
        let logger = self.clone();
        self.shared.queue.post(move || logger.do_log(event));
    }

    /// Transmits the cached events if the client is not cooling down. `callback`
    /// runs on the queue, once the transmission has finished or was skipped.
    /// While a delayed upload is scheduled, the cool-down timer holds a handle to
    /// the logger until it fires.
    pub fn flush(&self, callback: impl FnOnce() + 'static) {
        let logger = self.clone();
        self.shared
            .queue
            .post(move || logger.transmit(Box::new(callback)));
    }

    /// Stops the cool-down timer, so that the logger can be released once the
    /// external handles are gone.
    /// `owning_task_runner()`: the queue that the logger runs on.
    pub fn owning_task_runner(&self) -> TaskQueue {
        self.shared.queue.clone()
    }

    pub fn cancel_cooldown_timer(&self) {
        let logger = self.clone();
        self.shared.queue.post(move || logger.stop_cooldown_timer());
    }

    fn do_log(&self, event: T) {
        self.shared.state.borrow_mut().events.push(event);
    }

    fn cooldown_running(&self) -> bool {
        let id = self.shared.state.borrow().cooldown;
        id.is_some_and(|id| self.shared.queue.is_pending(id))
    }

    fn build_request_string(&self, events: &[T]) -> Vec<u8> {
        let now_ms = (self.shared.queue.now() - Time::UNIX_EPOCH).in_millis();
        let mut request = LogRequest {
            request_time_ms: now_ms,
            ..LogRequest::default()
        };
        request.client_info = Some(ClientInfo {
            client_type: ClientInfo_ClientType::CHROME_ENTERPRISE_COMPANION,
            ..ClientInfo::default()
        });
        request.log_source = self.shared.delegate.get_log_identifier();
        let log_event = LogEvent {
            event_time_ms: now_ms,
            source_extension: self.shared.delegate.aggregate_and_serialize_events(events),
            ..LogEvent::default()
        };
        request.log_event.push(log_event);
        request.encode()
    }

    fn transmit(&self, callback: Box<dyn FnOnce()>) {
        // Nothing is called while the state is borrowed: the callback and the
        // delegate may call back into the logger.
        let upload = {
            let mut state = self.shared.state.borrow_mut();
            let cooling_down = state
                .cooldown
                .is_some_and(|id| self.shared.queue.is_pending(id));
            if state.is_transmitting
                || cooling_down
                || (state.events.is_empty() && state.upload_queue.is_empty())
            {
                None
            } else {
                // Move all events to the upload queue. The upload queue is kept
                // until the upload transaction is completed deterministically.
                let moved = std::mem::take(&mut state.events);
                state.upload_queue.extend(moved);
                state.is_transmitting = true;
                Some(state.upload_queue.clone())
            }
        };
        let Some(events) = upload else {
            callback();
            return;
        };

        let body = self.build_request_string(&events);
        let logger = self.clone();
        self.shared.delegate.do_post_request(
            &body,
            Box::new(move |http_status, response_body| {
                logger.on_response_received(http_status, response_body);
                callback();
            }),
        );
    }

    fn on_response_received(&self, http_status: Option<i32>, response_body: Option<Vec<u8>>) {
        let cleared = {
            let mut state = self.shared.state.borrow_mut();
            state.is_transmitting = false;
            if should_delete_upload_queue(http_status) {
                std::mem::take(&mut state.upload_queue)
            } else {
                Vec::new()
            }
        };
        drop(cleared);

        let response = response_body.and_then(|body| LogResponse::decode(&body).ok());
        let Some(response) = response else {
            let minimum = self.shared.delegate.minimum_cooldown_time();
            self.set_cooldown(minimum);
            return;
        };

        let minimum = self.shared.delegate.minimum_cooldown_time();
        let cooldown_time = TimeDelta::from_millis(response.next_request_wait_millis).max(minimum);
        self.set_cooldown(cooldown_time);
        self.shared.delegate.store_next_allowed_attempt_time(
            self.shared.queue.now() + cooldown_time,
            Box::new(|| {}),
        );
    }

    fn set_cooldown(&self, cooldown_time: TimeDelta) {
        assert!(
            !self.cooldown_running(),
            "the cool-down timer must not be running"
        );
        if cooldown_time < TimeDelta::ZERO {
            return;
        }
        // With auto flush, the timer holds a handle to the logger until it
        // fires, as the C++ timer does. Without it, the C++ timer runs
        // `DoNothing()` and holds no handle, so the logger is not kept alive.
        let id = if self.shared.auto_flush {
            let logger = self.clone();
            self.shared.queue.post_delayed(cooldown_time, move || {
                logger.on_cooldown_elapsed();
            })
        } else {
            self.shared.queue.post_delayed(cooldown_time, || {})
        };
        self.shared.state.borrow_mut().cooldown = Some(id);
    }

    /// The end of the cool-down: with auto flush, the events are transmitted.
    fn on_cooldown_elapsed(&self) {
        if self.shared.auto_flush {
            self.transmit(Box::new(|| {}));
        }
    }

    fn stop_cooldown_timer(&self) {
        let id = self.shared.state.borrow_mut().cooldown.take();
        if let Some(id) = id {
            self.shared.queue.cancel(id);
        }
    }

    fn set_initial_cooldown_if_exists(&self, first_allowed_attempt_time: Option<Time>) {
        assert!(
            !self.cooldown_running(),
            "the cool-down timer must not be running"
        );
        let Some(first_allowed_attempt_time) = first_allowed_attempt_time else {
            return;
        };
        self.set_cooldown(first_allowed_attempt_time - self.shared.queue.now());
    }
}

#[cfg(test)]
mod tests {
    use super::UploadCallback;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::task::{RunLoop, TaskQueue};
    use chromium_base::time::{Clock, Time, TimeDelta};
    use chromium_proto::chrome::enterprise_companion::telemetry_logger::proto::log_request::{
        ClientInfo_ClientType, LogRequest, LogResponse,
    };
    use chromium_proto::wire::Message;
    use net_http_s1::http_status_code::HttpStatusCode;

    use super::{Delegate, TelemetryLogger};

    #[derive(Clone, Debug, PartialEq)]
    struct TestEvent {
        event_type: i32,
        code: i32,
        description: String,
    }

    impl TestEvent {
        fn new(event_type: i32, code: i32, description: &str) -> Self {
            Self {
                event_type,
                code,
                description: description.to_string(),
            }
        }
    }

    fn serialize_events(events: &[TestEvent]) -> String {
        events
            .iter()
            .map(|event| {
                format!(
                    "Event: type={}, code={}, description=[{}]",
                    event.event_type, event.code, event.description
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    struct MockServer {
        expected_requests: VecDeque<String>,
        responses: VecDeque<(HttpStatusCode, Vec<u8>)>,
        quit: Box<dyn Fn()>,
    }

    impl MockServer {
        fn new(quit: impl Fn() + 'static) -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self {
                expected_requests: VecDeque::new(),
                responses: VecDeque::new(),
                quit: Box::new(quit),
            }))
        }

        fn expect_request(
            &mut self,
            expected_request: String,
            response: (HttpStatusCode, Vec<u8>),
        ) {
            self.expected_requests.push_back(expected_request);
            self.responses.push_back(response);
        }

        fn has_unmet_requests(&self) -> bool {
            !self.expected_requests.is_empty()
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            (self.quit)();
            if !std::thread::panicking() {
                assert!(
                    self.expected_requests.is_empty(),
                    "expected requests not received: {:?}",
                    self.expected_requests
                );
            }
        }
    }

    fn handle_request(
        server: &Rc<RefCell<MockServer>>,
        request_body: &[u8],
        callback: UploadCallback,
    ) {
        let (expected, status, body) = {
            let server = server.borrow();
            assert!(
                !server.expected_requests.is_empty(),
                "request not expected: {request_body:?}"
            );
            let expected = server
                .expected_requests
                .front()
                .cloned()
                .unwrap_or_default();
            let (status, body) = server
                .responses
                .front()
                .cloned()
                .unwrap_or((HttpStatusCode(0), Vec::new()));
            (expected, status, body)
        };

        let request = LogRequest::decode(request_body).expect("cannot parse request");
        assert!(request.has_client_info());
        assert_eq!(
            request.client_info().client_type,
            ClientInfo_ClientType::CHROME_ENTERPRISE_COMPANION
        );
        assert_eq!(request.log_source, 1234);
        assert_eq!(request.log_event.len(), 1);
        assert_eq!(request.log_event[0].source_extension, expected.as_bytes());

        callback(Some(status.0), Some(body));

        let mut server = server.borrow_mut();
        server.expected_requests.pop_front();
        server.responses.pop_front();
    }

    struct TestDelegate {
        server: Rc<RefCell<MockServer>>,
        queue: TaskQueue,
        next_allowed_attempt_time: Cell<Option<Time>>,
    }

    impl TestDelegate {
        fn new(server: Rc<RefCell<MockServer>>, queue: TaskQueue) -> Box<Self> {
            Box::new(Self {
                server,
                queue,
                next_allowed_attempt_time: Cell::new(None),
            })
        }
    }

    impl Delegate<TestEvent> for TestDelegate {
        fn store_next_allowed_attempt_time(&self, time: Time, callback: Box<dyn FnOnce()>) {
            self.next_allowed_attempt_time.set(Some(time));
            self.queue.post(callback);
        }

        fn do_post_request(&self, request_body: &[u8], callback: UploadCallback) {
            handle_request(&self.server, request_body, callback);
        }

        fn get_log_identifier(&self) -> i32 {
            1234
        }

        fn aggregate_and_serialize_events(&self, events: &[TestEvent]) -> Vec<u8> {
            serialize_events(events).into_bytes()
        }

        fn minimum_cooldown_time(&self) -> TimeDelta {
            TimeDelta::from_secs(0)
        }
    }

    fn has_unmet(server: &Rc<RefCell<MockServer>>) -> bool {
        server.borrow().has_unmet_requests()
    }

    /// `WaitForExpectedRequests`. The C++ waits in real time for the posted
    /// tasks. Here every task runs on the queue, so moving time forward is
    /// enough. The number of steps is bounded, so that a missing request fails
    /// the test.
    fn wait_for_expected_requests(
        queue: &TaskQueue,
        server: &Rc<RefCell<MockServer>>,
        fast_forward_interval: TimeDelta,
    ) {
        for _ in 0..100 {
            if !has_unmet(server) {
                return;
            }
            queue.fast_forward_by(fast_forward_interval);
        }
        assert!(!has_unmet(server), "expected requests were not received");
    }

    fn wait_for_expected_requests_default(queue: &TaskQueue, server: &Rc<RefCell<MockServer>>) {
        wait_for_expected_requests(queue, server, TimeDelta::from_secs(1));
    }

    fn flush_sync(queue: &TaskQueue, logger: &TelemetryLogger<TestEvent>) {
        // If it should expire, make sure that the cool-down timer is no longer
        // running.
        queue.run_until_idle();
        let run_loop = RunLoop::default();
        logger.flush(run_loop.quit_closure());
        assert!(run_loop.run(queue));
    }

    fn make_logger(
        queue: &TaskQueue,
        server: &Rc<RefCell<MockServer>>,
        first_allowed_attempt_time: Option<Time>,
        auto_flush: bool,
    ) -> TelemetryLogger<TestEvent> {
        TelemetryLogger::create(
            queue.clone(),
            TestDelegate::new(server.clone(), queue.clone()),
            first_allowed_attempt_time,
            auto_flush,
        )
    }

    fn ok_response() -> (HttpStatusCode, Vec<u8>) {
        (HttpStatusCode::HTTP_OK, Vec::new())
    }

    fn response_with_wait(next_request_wait_millis: i64) -> (HttpStatusCode, Vec<u8>) {
        let response = LogResponse {
            next_request_wait_millis,
            ..LogResponse::default()
        };
        (HttpStatusCode::HTTP_OK, response.encode())
    }

    #[test]
    fn upload() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);
            let events = [
                TestEvent::new(1, 2, "event 1"),
                TestEvent::new(2, 2, "event 2"),
            ];
            logger.log(events[0].clone());
            logger.log(events[1].clone());
            server
                .borrow_mut()
                .expect_request(serialize_events(&events), ok_response());
            flush_sync(&queue, &logger);
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn logs_retained_on_retriable_http_errors() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);

            let events = [TestEvent::new(1, 2, "event 1")];
            let events_str = serialize_events(&events);
            logger.log(events[0].clone());
            for http_status in [
                HttpStatusCode::HTTP_TEMPORARY_REDIRECT,
                HttpStatusCode::HTTP_USE_PROXY,
                HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR,
                HttpStatusCode::HTTP_NOT_IMPLEMENTED,
                HttpStatusCode::HTTP_BAD_GATEWAY,
                HttpStatusCode::HTTP_SERVICE_UNAVAILABLE,
                HttpStatusCode::HTTP_NETWORK_AUTHENTICATION_REQUIRED,
                HttpStatusCode::HTTP_OK,
            ] {
                server
                    .borrow_mut()
                    .expect_request(events_str.clone(), (http_status, Vec::new()));
                flush_sync(&queue, &logger);
                wait_for_expected_requests_default(&queue, &server);
            }
            logger.cancel_cooldown_timer();
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn logs_cleared_on_deterministic_http_result() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);

            let events = [TestEvent::new(1, 2, "event 1")];
            let events_str = serialize_events(&events);
            for http_status in [
                HttpStatusCode::HTTP_OK,
                HttpStatusCode::HTTP_NOT_FOUND,
                HttpStatusCode::HTTP_NON_AUTHORITATIVE_INFORMATION,
                HttpStatusCode::HTTP_ALREADY_REPORTED,
                HttpStatusCode::HTTP_BAD_REQUEST,
                HttpStatusCode::HTTP_UNAUTHORIZED,
                HttpStatusCode::HTTP_FORBIDDEN,
                HttpStatusCode::HTTP_METHOD_NOT_ALLOWED,
                HttpStatusCode::HTTP_NOT_ACCEPTABLE,
                HttpStatusCode::HTTP_REQUEST_TIMEOUT,
                HttpStatusCode::HTTP_CONFLICT,
                HttpStatusCode::HTTP_GONE,
                HttpStatusCode::HTTP_EXPECTATION_FAILED,
                HttpStatusCode::HTTP_TOO_EARLY,
                HttpStatusCode::HTTP_TOO_MANY_REQUESTS,
            ] {
                logger.log(events[0].clone());
                server
                    .borrow_mut()
                    .expect_request(events_str.clone(), (http_status, Vec::new()));
                flush_sync(&queue, &logger);
                wait_for_expected_requests_default(&queue, &server);
                queue.fast_forward_by(TimeDelta::from_secs(10));
            }
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn upload_combines_previous_events() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);
            let events = [
                TestEvent::new(1, 3, "1st event"),
                TestEvent::new(2, 2, "event happened after failed upload."),
                TestEvent::new(3, 1, "more event happened after failed upload."),
            ];

            logger.log(events[0].clone());
            server.borrow_mut().expect_request(
                serialize_events(&events[..1]),
                (HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR, Vec::new()),
            );
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            logger.log(events[1].clone());
            server.borrow_mut().expect_request(
                serialize_events(&events[..2]),
                (HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR, Vec::new()),
            );
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            logger.log(events[2].clone());
            server.borrow_mut().expect_request(
                serialize_events(&events),
                (HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR, Vec::new()),
            );
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            server
                .borrow_mut()
                .expect_request(serialize_events(&events), ok_response());
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            // Successfully uploaded logs should not be retransmitted.
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);
            logger.cancel_cooldown_timer();
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn delayed_upload() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);

            let event_batch1 = [TestEvent::new(1, 0, "e1")];
            server
                .borrow_mut()
                .expect_request(serialize_events(&event_batch1), response_with_wait(20000));
            logger.log(event_batch1[0].clone());
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            let event_batch2 = [
                TestEvent::new(1, 2, "event 1"),
                TestEvent::new(2, 2, "event 2"),
            ];
            server
                .borrow_mut()
                .expect_request(serialize_events(&event_batch2), response_with_wait(20000));
            logger.log(event_batch2[0].clone());
            logger.log(event_batch2[1].clone());
            flush_sync(&queue, &logger);

            assert!(has_unmet(&server));
            queue.fast_forward_by(TimeDelta::from_secs(20));
            flush_sync(&queue, &logger);
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn cooldown_time() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);

            let event_batch1 = [TestEvent::new(1, 0, "e1")];
            server
                .borrow_mut()
                .expect_request(serialize_events(&event_batch1), response_with_wait(5000));
            logger.log(event_batch1[0].clone());
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            // Upload won't happen during cool down period.
            let event_batch2 = [
                TestEvent::new(2, 0, "e2"),
                TestEvent::new(333, 20, "an event with a long description."),
            ];
            logger.log(event_batch2[0].clone());
            logger.log(event_batch2[1].clone());
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            // Advance the clock but still in cool down period.
            queue.fast_forward_by(TimeDelta::from_millis(400));
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            // Cooldown time exhausted, events are uploaded.
            server
                .borrow_mut()
                .expect_request(serialize_events(&event_batch2), response_with_wait(5000));
            queue.fast_forward_by(TimeDelta::from_millis(12000));
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);

            // Cooldown time exhausted, but nothing to upload.
            queue.fast_forward_by(TimeDelta::from_millis(5500));
            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn initial_cooldown_time_from_previous_run() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let first_allowed = queue.now() + TimeDelta::from_secs(60);
            let logger = make_logger(&queue, &server, Some(first_allowed), false);

            let events = [
                TestEvent::new(1, 0, "initial event"),
                TestEvent::new(2, 10, "event happened after some time."),
            ];
            server
                .borrow_mut()
                .expect_request(serialize_events(&events), ok_response());

            logger.log(events[0].clone());

            // No upload during the initial cool period.
            flush_sync(&queue, &logger);
            assert!(has_unmet(&server));

            queue.fast_forward_by(TimeDelta::from_secs(30));
            flush_sync(&queue, &logger);
            assert!(has_unmet(&server));

            // Events are uploaded after the initial cool down period.
            logger.log(events[1].clone());
            queue.fast_forward_by(TimeDelta::from_secs(30));
            flush_sync(&queue, &logger);
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn flush_callback_is_called_on_caller_sequence() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, false);

            // Callback is called without upload.
            {
                let called = Rc::new(Cell::new(false));
                let inner_run_loop = RunLoop::default();
                let quit = inner_run_loop.quit_closure();
                let flag = Rc::clone(&called);
                logger.flush(move || {
                    flag.set(true);
                    quit();
                });
                assert!(inner_run_loop.run(&queue));
                assert!(called.get());
            }

            // Callback is called after upload.
            let events = [TestEvent::new(1, 0, "any event")];
            logger.log(events[0].clone());
            server
                .borrow_mut()
                .expect_request(serialize_events(&events), ok_response());
            {
                let called = Rc::new(Cell::new(false));
                let inner_run_loop = RunLoop::default();
                let quit = inner_run_loop.quit_closure();
                let flag = Rc::clone(&called);
                logger.flush(move || {
                    flag.set(true);
                    quit();
                });
                assert!(inner_run_loop.run(&queue));
                assert!(called.get());
            }
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn auto_flush() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let first_allowed = queue.now() + TimeDelta::from_secs(10);
            let logger = make_logger(&queue, &server, Some(first_allowed), true);
            let events = [
                TestEvent::new(1, 2, "event 1"),
                TestEvent::new(2, 2, "event 2"),
            ];
            logger.log(events[0].clone());
            logger.log(events[1].clone());
            server
                .borrow_mut()
                .expect_request(serialize_events(&events), ok_response());
            queue.fast_forward_by(TimeDelta::from_secs(20));
            wait_for_expected_requests_default(&queue, &server);
        }
        assert!(run_loop.run(&queue));
    }

    #[test]
    fn auto_flush_retries_http_errors() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        {
            let server = MockServer::new(run_loop.quit_closure());
            let logger = make_logger(&queue, &server, None, true);

            let events = [TestEvent::new(1, 2, "event 1")];
            let events_str = serialize_events(&events);
            logger.log(events[0].clone());
            for http_status in [
                HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR,
                HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR,
                HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR,
                HttpStatusCode::HTTP_OK,
            ] {
                server
                    .borrow_mut()
                    .expect_request(events_str.clone(), (http_status, Vec::new()));
            }

            flush_sync(&queue, &logger);
            wait_for_expected_requests_default(&queue, &server);
        }
        assert!(run_loop.run(&queue));
    }

    /// Forwards to a delegate, and records when it is dropped.
    struct DropNotifier {
        inner: Box<dyn Delegate<TestEvent>>,
        dropped: Rc<Cell<bool>>,
    }

    impl Drop for DropNotifier {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    impl Delegate<TestEvent> for DropNotifier {
        fn store_next_allowed_attempt_time(&self, time: Time, callback: Box<dyn FnOnce()>) {
            self.inner.store_next_allowed_attempt_time(time, callback);
        }

        fn do_post_request(&self, request_body: &[u8], callback: UploadCallback) {
            self.inner.do_post_request(request_body, callback);
        }

        fn get_log_identifier(&self) -> i32 {
            self.inner.get_log_identifier()
        }

        fn aggregate_and_serialize_events(&self, events: &[TestEvent]) -> Vec<u8> {
            self.inner.aggregate_and_serialize_events(events)
        }

        fn minimum_cooldown_time(&self) -> TimeDelta {
            self.inner.minimum_cooldown_time()
        }
    }

    /// Without auto flush, the cool-down timer holds no handle to the logger, as
    /// the C++ timer runs `DoNothing()`. The logger is released with its last
    /// external handle, even while the cool-down is running.
    #[test]
    fn cooldown_timer_holds_no_handle_without_auto_flush() {
        let queue = TaskQueue::default();
        let server = MockServer::new(|| {});
        let dropped = Rc::new(Cell::new(false));
        let delegate = DropNotifier {
            inner: TestDelegate::new(server.clone(), queue.clone()),
            dropped: Rc::clone(&dropped),
        };
        let logger = TelemetryLogger::new(queue.clone(), Box::new(delegate), false);

        let event = TestEvent::new(1, 0, "e1");
        server.borrow_mut().expect_request(
            serialize_events(std::slice::from_ref(&event)),
            response_with_wait(5000),
        );
        logger.log(event);
        flush_sync(&queue, &logger);
        wait_for_expected_requests_default(&queue, &server);

        // The cool-down of 5 seconds is running.
        assert!(logger.cooldown_running());
        drop(logger);
        assert!(dropped.get());
    }
}
