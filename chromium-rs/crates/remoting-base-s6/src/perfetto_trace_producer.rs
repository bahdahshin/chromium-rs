// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/perfetto_trace_producer.h` and `.cc`.
//!
//! The Perfetto SDK is a library that no crate has. Its calls that the
//! producer makes are the traits [`PerfettoBackend`] and
//! [`PerfettoTracingSession`], which the caller supplies. The state machine of
//! the producer is all here: recording, flushing, stopping and reading, the
//! duration timer, the read timeout and the error handling.
//!
//! The C++ runs the Perfetto callbacks on other threads and posts them to the
//! origin task runner. A backend calls the callbacks given to it, and the
//! producer posts their work to the origin `TaskQueue`, as the C++ does.
//!
//! The C++ `ActiveSessionImpl` is owned by the producer and is referenced by
//! its handle through a `WeakPtr`. Here it is an `Rc` held by the producer, and
//! the handle and the callbacks hold a `Weak`. `ClearActiveSession()` drops the
//! producer's `Rc`. The C++ `base::OneShotTimer` is a posted task whose id is
//! cancelled to stop it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::thread::{self, ThreadId};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use remoting_base_s3::perfetto_trace_config::PerfettoTraceConfig;

/// `kFlushTimeoutMs`.
const FLUSH_TIMEOUT_MS: u32 = 2000;

/// `kDefaultReadTimeout`.
const DEFAULT_READ_TIMEOUT: TimeDelta = TimeDelta::from_secs(2);

/// `perfetto::TracingError::ErrorCode`, as far as the producer tells the
/// codes apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TracingErrorCode {
    /// `kDisconnected`: the consumer is gone.
    Disconnected,
    /// Any other error code.
    Other,
}

/// `perfetto::TracingError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracingError {
    pub code: TracingErrorCode,
    pub message: String,
}

/// The calls of `perfetto::TracingSession` that the producer makes.
pub trait PerfettoTracingSession {
    /// `Setup(config)`. The backend builds the `perfetto::TraceConfig`.
    fn setup(&mut self, config: &PerfettoTraceConfig);

    /// `SetOnErrorCallback()`.
    fn set_on_error_callback(&mut self, callback: Box<dyn Fn(TracingError)>);

    /// `StartBlocking()`.
    fn start_blocking(&mut self);

    /// `Flush(callback, timeout_ms)`. The callback gets whether the flush
    /// succeeded.
    fn flush(&mut self, callback: Box<dyn FnOnce(bool)>, timeout_ms: u32);

    /// `SetOnStopCallback()`.
    fn set_on_stop_callback(&mut self, callback: Box<dyn FnOnce()>);

    /// `Stop()`.
    fn stop(&mut self);

    /// `ReadTrace(callback)`. The callback is called once per chunk, with the
    /// bytes of the chunk (empty if there are none) and whether more follow.
    fn read_trace(&mut self, callback: Box<dyn Fn(Vec<u8>, bool)>);
}

/// The calls of the Perfetto library and of `base::TrackEvent` that the
/// producer makes.
pub trait PerfettoBackend {
    /// `perfetto::Tracing::IsInitialized()`.
    fn is_initialized(&self) -> bool;

    /// `perfetto::Tracing::NewTrace(perfetto::kInProcessBackend)`.
    fn new_trace(&self) -> Box<dyn PerfettoTracingSession>;

    /// Whether the current sequence is `PerfettoPlatform::Get().task_runner()`.
    fn runs_on_platform_task_runner(&self) -> bool;

    /// `base::TrackEvent::Flush()`.
    fn flush_track_events(&self);
}

/// `PerfettoTraceProducer::Session`. Dropping a session that is still recording
/// cancels its trace (see [`PerfettoTraceProducer::start_tracing`]).
pub trait Session {
    /// `StopAndFlush()`: stops recording and reads the trace, which is given to
    /// the callback. Idempotent.
    fn stop_and_flush(&self);

    /// `Cancel()`: aborts the session and discards its data.
    fn cancel(&self);
}

/// The state of an active session, `ActiveSessionImpl::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Recording,
    Flushing,
    Stopping,
    Reading,
}

/// `TraceDataCallback`.
pub type TraceDataCallback = Box<dyn FnOnce(Vec<u8>)>;

/// The state of the producer that the sessions need.
struct ProducerShared {
    read_timeout: Cell<TimeDelta>,
    active_session: RefCell<Option<Rc<ActiveSessionImpl>>>,
}

/// `base::OneShotTimer`: a posted task, which is cancelled to stop it.
struct OneShotTimer {
    queue: TaskQueue,
    id: Cell<Option<TaskId>>,
    delay: Cell<TimeDelta>,
    action: RefCell<Option<Rc<dyn Fn()>>>,
}

impl OneShotTimer {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            id: Cell::new(None),
            delay: Cell::new(TimeDelta::default()),
            action: RefCell::new(None),
        }
    }

    /// `Start(from_here, delay, user_task)`.
    fn start(&self, delay: TimeDelta, action: Rc<dyn Fn()>) {
        self.stop();
        self.delay.set(delay);
        *self.action.borrow_mut() = Some(action.clone());
        self.post(delay, action);
    }

    fn post(&self, delay: TimeDelta, action: Rc<dyn Fn()>) {
        let id = self.queue.post_delayed(delay, move || action());
        self.id.set(Some(id));
    }

    /// `Stop()`.
    fn stop(&self) {
        if let Some(id) = self.id.take() {
            self.queue.cancel(id);
        }
    }

    /// `IsRunning()`.
    fn is_running(&self) -> bool {
        self.id.get().is_some_and(|id| self.queue.is_pending(id))
    }

    /// `Reset()`: restarts the timer with the same delay and task.
    fn reset(&self) {
        self.stop();
        if let Some(action) = self.action.borrow().clone() {
            self.post(self.delay.get(), action);
        }
    }
}

/// `ActiveSessionImpl`.
struct ActiveSessionImpl {
    producer: Weak<ProducerShared>,
    backend: Rc<dyn PerfettoBackend>,
    config: PerfettoTraceConfig,
    origin_task_runner: TaskQueue,
    callback: RefCell<Option<TraceDataCallback>>,
    tracing_session: RefCell<Option<Box<dyn PerfettoTracingSession>>>,
    timer: OneShotTimer,
    state: Cell<State>,
    trace_bytes: RefCell<Vec<u8>>,
    thread_id: ThreadId,
    weak_self: Weak<ActiveSessionImpl>,
}

impl ActiveSessionImpl {
    fn new(
        producer: Weak<ProducerShared>,
        backend: Rc<dyn PerfettoBackend>,
        config: PerfettoTraceConfig,
        origin_task_runner: TaskQueue,
        callback: TraceDataCallback,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            producer,
            backend,
            config,
            timer: OneShotTimer::new(origin_task_runner.clone()),
            origin_task_runner,
            callback: RefCell::new(Some(callback)),
            tracing_session: RefCell::new(None),
            state: Cell::new(State::Recording),
            trace_bytes: RefCell::new(Vec::new()),
            thread_id: thread::current().id(),
            weak_self: weak.clone(),
        })
    }

    fn check_sequence(&self) {
        debug_assert_eq!(
            thread::current().id(),
            self.thread_id,
            "ActiveSessionImpl used on the wrong sequence"
        );
    }

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<ActiveSessionImpl> {
        self.weak_self.clone()
    }

    /// `Start()`: starts the underlying Perfetto session.
    fn start(self: &Rc<Self>) {
        self.check_sequence();
        // CHECK: the producer must not be started from the Perfetto platform
        // task runner.
        assert!(
            !self.backend.runs_on_platform_task_runner(),
            "StartTracing() cannot run on PerfettoPlatform's task runner."
        );

        let mut tracing_session = self.backend.new_trace();
        tracing_session.setup(&self.config);

        let error_origin = self.origin_task_runner.clone();
        let error_weak = self.weak_self.clone();
        tracing_session.set_on_error_callback(Box::new(move |error: TracingError| {
            let weak = error_weak.clone();
            error_origin.post(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_tracing_error(error.code, error.message);
                }
            });
        }));

        tracing_session.start_blocking();
        *self.tracing_session.borrow_mut() = Some(tracing_session);

        if self.config.duration > TimeDelta::default() {
            let weak = self.weak_self.clone();
            self.timer.start(
                self.config.duration,
                Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.stop_and_flush();
                    }
                }),
            );
        }
    }

    /// `StopAndFlush()`: stops recording and flushes the trace.
    fn stop_and_flush(self: &Rc<Self>) {
        self.check_sequence();
        if self.state.get() != State::Recording {
            return;
        }
        self.state.set(State::Flushing);
        self.timer.stop();

        self.backend.flush_track_events();

        let Some(session) = self.tracing_session.borrow_mut().take() else {
            return;
        };
        let mut session = session;
        let weak = self.weak_self.clone();
        let origin = self.origin_task_runner.clone();
        session.flush(
            Box::new(move |flush_succeeded: bool| {
                origin.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.on_flush_complete(flush_succeeded);
                    }
                });
            }),
            FLUSH_TIMEOUT_MS,
        );
        *self.tracing_session.borrow_mut() = Some(session);
    }

    /// `Cancel()`: aborts the session and discards its data.
    fn cancel(self: &Rc<Self>) {
        self.check_sequence();
        self.timer.stop();
        // Move the callback out, so that the destruction of its bound state
        // cannot destroy this session again before `clear_active_session()`.
        let discarded_callback = self.callback.borrow_mut().take();
        if let Some(producer) = self.producer.upgrade() {
            clear_active_session(&producer, self);
        }
        // The Perfetto session is destroyed here, which aborts it.
        let session = self.tracing_session.borrow_mut().take();
        drop(session);
        drop(discarded_callback);
    }

    /// `CancelIfRecording()`.
    fn cancel_if_recording(self: &Rc<Self>) {
        self.check_sequence();
        if self.state.get() == State::Recording {
            self.cancel();
        }
    }

    /// `OnTracingError(code, message)`.
    fn on_tracing_error(self: &Rc<Self>, code: TracingErrorCode, _message: String) {
        self.check_sequence();
        // LOG(WARNING) << "Perfetto tracing session error: " << message;
        if code == TracingErrorCode::Disconnected {
            // The consumer is gone, so nothing further can be read.
            self.finish_and_notify();
            return;
        }
        if self.state.get() == State::Reading {
            // A read is already in flight and is bounded by the read timeout.
            return;
        }
        // The session has stopped due to an error; make a best effort to read
        // whatever data remains buffered. Skip any pending flush/stop handshake.
        self.start_reading();
    }

    /// `OnFlushComplete(flush_succeeded)`.
    fn on_flush_complete(self: &Rc<Self>, _flush_succeeded: bool) {
        self.check_sequence();
        if self.state.get() != State::Flushing {
            return;
        }
        // A failed flush is a warning in the C++; the partial buffer is read.
        self.state.set(State::Stopping);

        let weak = self.weak_self.clone();
        let origin = self.origin_task_runner.clone();
        let Some(mut session) = self.tracing_session.borrow_mut().take() else {
            return;
        };
        session.set_on_stop_callback(Box::new(move || {
            origin.post(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_stop_complete();
                }
            });
        }));
        session.stop();
        *self.tracing_session.borrow_mut() = Some(session);
    }

    /// `OnStopComplete()`.
    fn on_stop_complete(self: &Rc<Self>) {
        self.check_sequence();
        if self.state.get() != State::Stopping {
            return;
        }
        self.start_reading();
    }

    /// `StartReading()`.
    fn start_reading(self: &Rc<Self>) {
        self.check_sequence();
        // Perfetto supports only one read at a time per session.
        debug_assert!(self.state.get() != State::Reading);
        self.state.set(State::Reading);
        self.timer.stop();

        let Some(producer) = self.producer.upgrade() else {
            return;
        };
        // Guard against a chunk never arriving. Re-armed as each chunk arrives.
        let read_timeout = producer.read_timeout.get();
        if read_timeout != TimeDelta::MAX {
            let weak = self.weak_self.clone();
            self.timer.start(
                read_timeout,
                Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.on_read_timed_out();
                    }
                }),
            );
        }
        drop(producer);

        let weak = self.weak_self.clone();
        let origin = self.origin_task_runner.clone();
        let Some(mut session) = self.tracing_session.borrow_mut().take() else {
            return;
        };
        session.read_trace(Box::new(move |chunk: Vec<u8>, has_more: bool| {
            let weak = weak.clone();
            origin.post(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_trace_chunk(chunk, has_more);
                }
            });
        }));
        *self.tracing_session.borrow_mut() = Some(session);
    }

    /// `OnTraceChunk(chunk, has_more)`.
    fn on_trace_chunk(self: &Rc<Self>, chunk: Vec<u8>, has_more: bool) {
        self.check_sequence();
        if self.state.get() != State::Reading {
            return;
        }
        if !chunk.is_empty() {
            self.trace_bytes.borrow_mut().extend_from_slice(&chunk);
        }
        if has_more {
            if self.timer.is_running() {
                self.timer.reset();
            }
            return;
        }
        self.finish_and_notify();
    }

    /// `OnReadTimedOut()`.
    fn on_read_timed_out(self: &Rc<Self>) {
        self.check_sequence();
        if self.state.get() != State::Reading {
            return;
        }
        // LOG(WARNING) << "Perfetto trace read timed out; ...";
        self.finish_and_notify();
    }

    /// `FinishAndNotify()`.
    fn finish_and_notify(self: &Rc<Self>) {
        self.check_sequence();
        self.timer.stop();

        // Release the producer's ownership before running the callback, so that
        // the callback can start a new session.
        let completed_bytes = std::mem::take(&mut *self.trace_bytes.borrow_mut());
        let completed_callback = self.callback.borrow_mut().take();
        if let Some(producer) = self.producer.upgrade() {
            clear_active_session(&producer, self);
        }
        if let Some(callback) = completed_callback {
            callback(completed_bytes);
        }
    }
}

/// `PerfettoTraceProducer::ClearActiveSession()`.
fn clear_active_session(producer: &ProducerShared, session: &ActiveSessionImpl) {
    let removed = {
        let mut active = producer.active_session.borrow_mut();
        let is_session = active
            .as_ref()
            .is_some_and(|active| std::ptr::eq(Rc::as_ptr(active), session));
        if is_session {
            active.take()
        } else {
            None
        }
    };
    drop(removed);
}

/// `PerfettoTraceProducer::SessionHandle`.
struct SessionHandle {
    impl_: Weak<ActiveSessionImpl>,
}

impl Session for SessionHandle {
    fn stop_and_flush(&self) {
        if let Some(impl_) = self.impl_.upgrade() {
            impl_.stop_and_flush();
        }
    }

    fn cancel(&self) {
        if let Some(impl_) = self.impl_.upgrade() {
            impl_.cancel();
        }
    }
}

impl Drop for SessionHandle {
    /// Destroying a handle while the session records cancels the trace.
    fn drop(&mut self) {
        if let Some(impl_) = self.impl_.upgrade() {
            impl_.cancel_if_recording();
        }
    }
}

/// `remoting::PerfettoTraceProducer`.
pub struct PerfettoTraceProducer {
    backend: Rc<dyn PerfettoBackend>,
    shared: Rc<ProducerShared>,
    thread_id: ThreadId,
}

impl PerfettoTraceProducer {
    /// The constructor, `read_timeout_(kDefaultReadTimeout)`.
    pub fn new(backend: Rc<dyn PerfettoBackend>) -> Self {
        Self {
            backend,
            shared: Rc::new(ProducerShared {
                read_timeout: Cell::new(DEFAULT_READ_TIMEOUT),
                active_session: RefCell::new(None),
            }),
            thread_id: thread::current().id(),
        }
    }

    fn check_sequence(&self) {
        debug_assert_eq!(
            thread::current().id(),
            self.thread_id,
            "PerfettoTraceProducer used on the wrong sequence"
        );
    }

    /// `StartTracing(config, callback)`. Returns `None` if Perfetto has not
    /// been initialized, if a session is already active, or if `config` is
    /// invalid. `origin` is the task runner of the caller, which is the current
    /// default sequence in the C++. The callback is called on it.
    ///
    /// Panics if called from the Perfetto platform task runner, as the C++ CHECK.
    pub fn start_tracing(
        &self,
        config: &PerfettoTraceConfig,
        callback: TraceDataCallback,
        origin: TaskQueue,
    ) -> Option<Box<dyn Session>> {
        self.check_sequence();
        if !self.backend.is_initialized() {
            // LOG(ERROR) << "Cannot start Perfetto trace before InitPerfettoTracing().";
            return None;
        }
        if self.shared.active_session.borrow().is_some() || !config.is_valid() {
            return None;
        }

        let active = ActiveSessionImpl::new(
            Rc::downgrade(&self.shared),
            self.backend.clone(),
            config.clone(),
            origin,
            callback,
        );
        *self.shared.active_session.borrow_mut() = Some(active.clone());
        active.start();
        Some(Box::new(SessionHandle {
            impl_: active.get_weak_ptr(),
        }))
    }

    /// `IsTracing()`: whether a session is recording or flushing.
    pub fn is_tracing(&self) -> bool {
        self.check_sequence();
        self.shared.active_session.borrow().is_some()
    }

    /// `SetReadTimeoutForTesting(timeout)`.
    pub fn set_read_timeout_for_testing(&self, timeout: TimeDelta) {
        self.check_sequence();
        self.shared.read_timeout.set(timeout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type ErrorHook = Rc<RefCell<Option<Box<dyn Fn(TracingError)>>>>;

    /// A backend whose sessions finish each step at once, and report the
    /// trace `payload`. With `never_read`, a session never returns a chunk.
    struct FakeBackend {
        initialized: bool,
        on_platform_runner: bool,
        never_read: bool,
        payload: Vec<u8>,
        error_hook: ErrorHook,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                initialized: true,
                on_platform_runner: false,
                never_read: false,
                payload: b"trace".to_vec(),
                error_hook: Rc::new(RefCell::new(None)),
            }
        }
    }

    struct FakeSession {
        payload: Vec<u8>,
        never_read: bool,
        error_hook: ErrorHook,
        flush_cb: Option<Box<dyn FnOnce(bool)>>,
        stop_cb: Option<Box<dyn FnOnce()>>,
    }

    impl PerfettoTracingSession for FakeSession {
        fn setup(&mut self, _config: &PerfettoTraceConfig) {}

        fn set_on_error_callback(&mut self, callback: Box<dyn Fn(TracingError)>) {
            *self.error_hook.borrow_mut() = Some(callback);
        }

        fn start_blocking(&mut self) {}

        fn flush(&mut self, callback: Box<dyn FnOnce(bool)>, _timeout_ms: u32) {
            self.flush_cb = Some(callback);
            if let Some(cb) = self.flush_cb.take() {
                cb(true);
            }
        }

        fn set_on_stop_callback(&mut self, callback: Box<dyn FnOnce()>) {
            self.stop_cb = Some(callback);
        }

        fn stop(&mut self) {
            if let Some(cb) = self.stop_cb.take() {
                cb();
            }
        }

        fn read_trace(&mut self, callback: Box<dyn Fn(Vec<u8>, bool)>) {
            if !self.never_read {
                callback(self.payload.clone(), false);
            }
        }
    }

    impl PerfettoBackend for FakeBackend {
        fn is_initialized(&self) -> bool {
            self.initialized
        }

        fn new_trace(&self) -> Box<dyn PerfettoTracingSession> {
            Box::new(FakeSession {
                payload: self.payload.clone(),
                never_read: self.never_read,
                error_hook: self.error_hook.clone(),
                flush_cb: None,
                stop_cb: None,
            })
        }

        fn runs_on_platform_task_runner(&self) -> bool {
            self.on_platform_runner
        }

        fn flush_track_events(&self) {}
    }

    fn valid_config() -> PerfettoTraceConfig {
        PerfettoTraceConfig {
            enabled_categories: vec!["remoting".to_string()],
            ..PerfettoTraceConfig::default()
        }
    }

    fn observer() -> (Rc<RefCell<Option<Vec<u8>>>>, TraceDataCallback) {
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        (
            result,
            Box::new(move |bytes: Vec<u8>| {
                *sink.borrow_mut() = Some(bytes);
            }),
        )
    }

    #[test]
    fn stop_and_flush_delivers_the_trace() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");
        assert!(producer.is_tracing());

        session.stop_and_flush();
        queue.run_until_idle();

        assert_eq!(result.borrow().as_deref(), Some(&b"trace"[..]));
        assert!(!producer.is_tracing());
    }

    #[test]
    fn uninitialized_backend_gives_no_session() {
        let queue = TaskQueue::default();
        let mut backend = FakeBackend::new();
        backend.initialized = false;
        let producer = PerfettoTraceProducer::new(Rc::new(backend));
        let (_, callback) = observer();
        let refused = producer.start_tracing(&valid_config(), callback, queue);
        assert!(refused.is_none());
        assert!(!producer.is_tracing());
    }

    #[test]
    fn invalid_config_gives_no_session() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let (_, callback) = observer();
        let config = PerfettoTraceConfig::default();
        let refused = producer.start_tracing(&config, callback, queue);
        assert!(refused.is_none());
    }

    #[test]
    fn second_session_is_refused_while_one_is_active() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let (_, first) = observer();
        let _session = producer
            .start_tracing(&valid_config(), first, queue.clone())
            .expect("first session");
        let (_, second) = observer();
        let refused = producer.start_tracing(&valid_config(), second, queue);
        assert!(refused.is_none());
    }

    #[test]
    fn dropping_a_recording_handle_discards_the_trace() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");
        drop(session);
        queue.run_until_idle();

        assert!(result.borrow().is_none());
        assert!(!producer.is_tracing());
    }

    #[test]
    fn read_timeout_completes_with_the_data_received_so_far() {
        let queue = TaskQueue::default();
        let mut backend = FakeBackend::new();
        backend.never_read = true;
        let producer = PerfettoTraceProducer::new(Rc::new(backend));
        producer.set_read_timeout_for_testing(TimeDelta::from_secs(1));
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");

        session.stop_and_flush();
        queue.run_until_idle();
        assert!(result.borrow().is_none());

        queue.fast_forward_by(TimeDelta::from_secs(2));
        queue.run_until_idle();
        assert_eq!(result.borrow().as_deref(), Some(&b""[..]));
        assert!(!producer.is_tracing());
    }

    #[test]
    fn disconnected_error_completes_the_session() {
        let queue = TaskQueue::default();
        let backend = FakeBackend::new();
        let hook = backend.error_hook.clone();
        let producer = PerfettoTraceProducer::new(Rc::new(backend));
        let (result, callback) = observer();
        let _session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");

        if let Some(report) = hook.borrow().as_ref() {
            report(TracingError {
                code: TracingErrorCode::Disconnected,
                message: "consumer gone".to_string(),
            });
        }
        queue.run_until_idle();

        assert_eq!(result.borrow().as_deref(), Some(&b""[..]));
        assert!(!producer.is_tracing());
    }

    #[test]
    #[should_panic(expected = "PerfettoPlatform")]
    fn starting_on_the_platform_task_runner_panics() {
        let queue = TaskQueue::default();
        let mut backend = FakeBackend::new();
        backend.on_platform_runner = true;
        let producer = PerfettoTraceProducer::new(Rc::new(backend));
        let (_, callback) = observer();
        let _ = producer.start_tracing(&valid_config(), callback, queue);
    }

    /// `DurationTimerAutoStopsAndFlushes`, with the fake clock of the queue.
    #[test]
    fn duration_timer_auto_stops_and_flushes() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        // As in the C++ test, the read watchdog is disabled.
        producer.set_read_timeout_for_testing(TimeDelta::MAX);
        let mut config = valid_config();
        config.duration = TimeDelta::from_secs(30);
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&config, callback, queue.clone())
            .expect("session");
        assert!(producer.is_tracing());

        queue.fast_forward_by(TimeDelta::from_secs(29));
        assert!(result.borrow().is_none());

        // The timer expires here. Dropping the handle afterwards must not cancel
        // the flush that the timer started.
        queue.fast_forward_by(TimeDelta::from_secs(1));
        drop(session);
        queue.run_until_idle();

        assert_eq!(result.borrow().as_deref(), Some(&b"trace"[..]));
        assert!(!producer.is_tracing());
    }

    /// `EarlyStopAndFlushSupportsImmediateReArm`: the callback starts a new
    /// session while the first one is being completed.
    #[test]
    fn early_stop_and_flush_supports_immediate_re_arm() {
        let queue = TaskQueue::default();
        let producer = Rc::new(PerfettoTraceProducer::new(Rc::new(FakeBackend::new())));
        let first_bytes: Rc<RefCell<Option<Vec<u8>>>> = Rc::new(RefCell::new(None));
        let rearmed: Rc<RefCell<Option<Box<dyn Session>>>> = Rc::new(RefCell::new(None));
        let (second_result, second_callback) = observer();

        let first_sink = first_bytes.clone();
        let rearm_producer = producer.clone();
        let rearm_queue = queue.clone();
        let rearm_slot = rearmed.clone();
        let first_session = producer
            .start_tracing(
                &valid_config(),
                Box::new(move |bytes: Vec<u8>| {
                    assert!(!rearm_producer.is_tracing());
                    *first_sink.borrow_mut() = Some(bytes);
                    let second =
                        rearm_producer.start_tracing(&valid_config(), second_callback, rearm_queue);
                    *rearm_slot.borrow_mut() = second;
                }),
                queue.clone(),
            )
            .expect("first session");

        // A concurrent session must fail while the first one is active.
        let refused = producer.start_tracing(&valid_config(), Box::new(|_| {}), queue.clone());
        assert!(refused.is_none());

        // Stopping and dropping the handle must still complete the flush.
        first_session.stop_and_flush();
        drop(first_session);
        queue.run_until_idle();

        assert_eq!(first_bytes.borrow().as_deref(), Some(&b"trace"[..]));
        assert!(producer.is_tracing());
        let second = rearmed.borrow_mut().take().expect("rearmed session");
        second.stop_and_flush();
        queue.run_until_idle();

        assert_eq!(second_result.borrow().as_deref(), Some(&b"trace"[..]));
        assert!(!producer.is_tracing());
    }

    /// `DroppingSessionHandleCancelsAndDiscards`: the callback of a dropped
    /// session never runs, and the producer accepts a new session at once.
    #[test]
    fn dropped_session_callback_never_runs() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let callback_called = Rc::new(Cell::new(false));
        let flag = callback_called.clone();
        let session = producer
            .start_tracing(
                &valid_config(),
                Box::new(move |_| flag.set(true)),
                queue.clone(),
            )
            .expect("session");
        drop(session);
        assert!(!producer.is_tracing());

        let (next_result, next_callback) = observer();
        let next = producer
            .start_tracing(&valid_config(), next_callback, queue.clone())
            .expect("next session");
        next.stop_and_flush();
        queue.run_until_idle();

        assert!(!callback_called.get());
        assert_eq!(next_result.borrow().as_deref(), Some(&b"trace"[..]));
    }

    /// `CancelDuringFlushDiscardsAndAllowsNewSession`: the flush that is in
    /// flight when the session is cancelled completes nothing.
    #[test]
    fn cancel_during_flush_discards_and_allows_a_new_session() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        let (first_result, first_callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), first_callback, queue.clone())
            .expect("session");

        session.stop_and_flush();
        assert!(producer.is_tracing());
        session.cancel();
        assert!(!producer.is_tracing());

        let (next_result, next_callback) = observer();
        let next = producer
            .start_tracing(&valid_config(), next_callback, queue.clone())
            .expect("next session");
        next.stop_and_flush();
        queue.run_until_idle();

        assert!(first_result.borrow().is_none());
        assert_eq!(next_result.borrow().as_deref(), Some(&b"trace"[..]));
    }

    /// `ExpiredReadTimeoutStillCompletesSession`: with a zero read timeout the
    /// trace is empty, and the session still completes.
    #[test]
    fn expired_read_timeout_still_completes_the_session() {
        let queue = TaskQueue::default();
        let producer = PerfettoTraceProducer::new(Rc::new(FakeBackend::new()));
        producer.set_read_timeout_for_testing(TimeDelta::default());
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");
        session.stop_and_flush();
        queue.run_until_idle();

        assert_eq!(result.borrow().as_deref(), Some(&b""[..]));
        assert!(!producer.is_tracing());

        // The producer accepts a new session afterwards.
        producer.set_read_timeout_for_testing(TimeDelta::from_secs(30));
        let (next_result, next_callback) = observer();
        let next = producer
            .start_tracing(&valid_config(), next_callback, queue.clone())
            .expect("next session");
        next.stop_and_flush();
        queue.run_until_idle();
        assert_eq!(next_result.borrow().as_deref(), Some(&b"trace"[..]));
    }

    /// `SessionErrorInvokesCallback`: an error from Perfetto while the session
    /// is active completes it with the data that is left, here none, and the
    /// handle is then a no-op.
    #[test]
    fn session_error_completes_with_the_data_left() {
        let queue = TaskQueue::default();
        let mut backend = FakeBackend::new();
        backend.payload = Vec::new();
        let hook = backend.error_hook.clone();
        let producer = PerfettoTraceProducer::new(Rc::new(backend));
        let (result, callback) = observer();
        let session = producer
            .start_tracing(&valid_config(), callback, queue.clone())
            .expect("session");
        assert!(producer.is_tracing());

        if let Some(report) = hook.borrow().as_ref() {
            report(TracingError {
                code: TracingErrorCode::Other,
                message: "preempted".to_string(),
            });
        }
        queue.run_until_idle();

        assert_eq!(result.borrow().as_deref(), Some(&b""[..]));
        assert!(!producer.is_tracing());

        session.stop_and_flush();
        session.cancel();
        drop(session);
        queue.run_until_idle();
        assert!(!producer.is_tracing());
    }
}
