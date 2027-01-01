// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/service/gl/gpu_log_message_manager.{h,cc}`.
//!
//! The manager keeps the log messages of the GPU process until the GPU
//! service is initialized, then sends them to the browser through the
//! `GpuLogging` interface. That interface is in no crate, so it is the trait
//! [`GpuLogging`] here. The IO thread is the trait [`IoTaskRunner`].
//!
//! `logging::SetLogMessageHandler` has no counterpart in `chromium-base`, so
//! the logging system is the trait [`LogMessageHandlerSetter`] here, and the
//! install functions take it as a parameter.

use std::sync::{Arc, Mutex, OnceLock, TryLockError};

/// A log message handler, as `logging::SetLogMessageHandler` takes it. The
/// arguments are the severity, the offset where the header ends, and the whole
/// message. The handlers of this module do not use the file name or the line.
/// The return value `true` would stop the default output, and both handlers
/// return `false`.
pub type LogMessageHandler = fn(severity: i32, message_start: usize, message: &str) -> bool;

/// `logging::SetLogMessageHandler`: the logging system of the process.
pub trait LogMessageHandlerSetter {
    /// Installs `handler`, or removes the handler when it is `None`.
    fn set_log_message_handler(&self, handler: Option<LogMessageHandler>);
}

/// `mojom::GpuLogging`: the browser side of the log messages. It is bound on
/// the IO thread.
pub trait GpuLogging {
    /// `RecordLogMessage`.
    fn record_log_message(&mut self, severity: i32, header: String, message: String);
}

/// The IO thread, which is the task runner of the bound `GpuLogging`.
pub trait IoTaskRunner: Send + Sync {
    /// `BelongsToCurrentThread()`.
    fn belongs_to_current_thread(&self) -> bool;

    /// `PostTask`. Returns false when the thread has shut down.
    fn post(&self, task: Box<dyn FnOnce() + Send>) -> bool;
}

/// `GpuLogMessageManager::LogMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogMessage {
    pub severity: i32,
    pub header: String,
    pub message: String,
}

/// `viz::GpuLogMessageManager`: the singleton that forwards log messages.
pub struct GpuLogMessageManager {
    /// `message_lock_`, which guards `deferred_messages_`.
    deferred_messages: Mutex<Vec<LogMessage>>,
    /// `gpu_logging_`: the bound interface, if any.
    gpu_logging: Mutex<Option<Box<dyn GpuLogging + Send>>>,
    /// `io_task_runner_`: set when the interface is bound.
    io_task_runner: Mutex<Option<Arc<dyn IoTaskRunner>>>,
}

static INSTANCE: OnceLock<GpuLogMessageManager> = OnceLock::new();

impl GpuLogMessageManager {
    fn new() -> Self {
        Self {
            deferred_messages: Mutex::new(Vec::new()),
            gpu_logging: Mutex::new(None),
            io_task_runner: Mutex::new(None),
        }
    }

    /// `GetInstance()`. The instance lives until the process exits.
    pub fn get_instance() -> &'static GpuLogMessageManager {
        INSTANCE.get_or_init(GpuLogMessageManager::new)
    }

    /// `AddDeferredMessage`: queues a message for later.
    pub fn add_deferred_message(&self, severity: i32, header: String, message: String) {
        lock(&self.deferred_messages).push(LogMessage {
            severity,
            header,
            message,
        });
    }

    /// `RouteMessage`: sends the message to the bound interface on the IO
    /// thread, and posts to that thread when called elsewhere. A message that
    /// arrives before the interface is bound is deferred.
    pub fn route_message(&'static self, severity: i32, header: String, message: String) {
        let Some(io_task_runner) = self.io_task_runner() else {
            panic!("CHECK failed: RouteMessage called before the log interface was bound");
        };
        if !io_task_runner.belongs_to_current_thread() {
            // The Rust closure holds `self`, which lives for the whole process.
            let posted = io_task_runner.post(Box::new(move || {
                self.route_message(severity, header, message);
            }));
            assert!(posted, "the IO thread is gone while routing a log message");
            return;
        }
        let mut gpu_logging = match self.gpu_logging.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                // The interface is already sending on this thread, so this
                // message was logged by that send. Queue it: the sending call
                // delivers it once the send returns. The C++ sends it at once,
                // inside the send, since its Remote can be used again there.
                lock(&self.deferred_messages).push(LogMessage {
                    severity,
                    header,
                    message,
                });
                return;
            }
        };
        match gpu_logging.as_mut() {
            Some(remote) => {
                remote.record_log_message(severity, header, message);
                self.send_deferred(remote.as_mut());
            }
            None => {
                // The bound interface may not exist yet. Cache the message
                // until the interface is bound.
                lock(&self.deferred_messages).push(LogMessage {
                    severity,
                    header,
                    message,
                });
            }
        }
    }

    /// `FlushMessages`: sends every deferred message, in order, and clears the
    /// queue. Messages that the interface logs while it sends are sent after
    /// the batch that caused them.
    pub fn flush_messages(&self, gpu_logging: &mut dyn GpuLogging) {
        self.send_deferred(gpu_logging);
    }

    /// Sends the deferred messages until the queue is empty. The queue lock is
    /// not held while a message is sent, so that a message logged during the
    /// send can be queued.
    fn send_deferred(&self, gpu_logging: &mut dyn GpuLogging) {
        loop {
            let pending: Vec<LogMessage> = lock(&self.deferred_messages).drain(..).collect();
            if pending.is_empty() {
                return;
            }
            for log in pending {
                gpu_logging.record_log_message(log.severity, log.header, log.message);
            }
        }
    }

    /// `Bind`: binds the interface on the IO thread, then delivers the
    /// deferred messages there. The IO thread must be another thread.
    pub fn bind(
        &'static self,
        pending_remote: Box<dyn GpuLogging + Send>,
        io_task_runner: Arc<dyn IoTaskRunner>,
    ) {
        debug_assert!(!io_task_runner.belongs_to_current_thread());
        *lock(&self.io_task_runner) = Some(Arc::clone(&io_task_runner));
        let posted = io_task_runner.post(Box::new(move || {
            self.bind_on_io_thread(pending_remote);
        }));
        assert!(
            posted,
            "the IO thread is gone while binding the log interface"
        );
    }

    /// `BindOnIOThread`: stores the interface, and flushes the deferred
    /// messages to it.
    fn bind_on_io_thread(&self, pending_remote: Box<dyn GpuLogging + Send>) {
        debug_assert!(self.on_io_thread());
        let mut gpu_logging = lock(&self.gpu_logging);
        debug_assert!(gpu_logging.is_none());
        let mut remote = pending_remote;
        self.flush_messages(remote.as_mut());
        *gpu_logging = Some(remote);
    }

    /// `ResetLoggingOnIOThread`: releases the interface.
    fn reset_logging_on_io_thread(&self) {
        debug_assert!(self.on_io_thread());
        *lock(&self.gpu_logging) = None;
    }

    /// `InstallPreInitializeLogHandler`: the handler defers the messages until
    /// the interface is bound.
    pub fn install_pre_initialize_log_handler(&self, logging: &dyn LogMessageHandlerSetter) {
        logging.set_log_message_handler(Some(pre_initialize_log_handler));
    }

    /// `InstallPostInitializeLogHandler`: binds the interface, then installs
    /// the handler that routes the messages to it.
    pub fn install_post_initialize_log_handler(
        &'static self,
        pending_remote: Box<dyn GpuLogging + Send>,
        io_task_runner: Arc<dyn IoTaskRunner>,
        logging: &dyn LogMessageHandlerSetter,
    ) {
        self.bind(pending_remote, io_task_runner);
        logging.set_log_message_handler(Some(post_initialize_log_handler));
    }

    /// `ShutdownLogging`, without the handler reset: the IO thread releases
    /// the interface, when it has one.
    pub fn shutdown_logging(&'static self) {
        let io_task_runner = self.io_task_runner();
        // The C++ code destroys the remote on the IO thread, and the manager
        // is a singleton, so the closure may hold `self`.
        if let Some(io_task_runner) = io_task_runner {
            let posted = io_task_runner.post(Box::new(move || {
                self.reset_logging_on_io_thread();
            }));
            assert!(posted, "the IO thread is gone while shutting down logging");
        }
    }

    /// `ShutdownLogging`: removes the log message handler, then does
    /// [`GpuLogMessageManager::shutdown_logging`].
    pub fn shutdown_logging_with(&'static self, logging: &dyn LogMessageHandlerSetter) {
        logging.set_log_message_handler(None);
        self.shutdown_logging();
    }

    /// `TerminateProcess`: ends the process with `exit_code`, on the IO
    /// thread. The calling thread waits, so it runs no more code.
    ///
    /// # Panics
    ///
    /// Panics when the log interface was never bound (`CHECK`).
    pub fn terminate_process(&'static self, exit_code: i32) {
        let Some(io_task_runner) = self.io_task_runner() else {
            panic!("CHECK failed: TerminateProcess called before the log interface was bound");
        };
        if io_task_runner.belongs_to_current_thread() {
            // Already on the IO thread, so there is nothing to wait for.
            terminate_process_on_io(exit_code);
        }
        let posted = io_task_runner.post(Box::new(move || {
            terminate_process_on_io(exit_code);
        }));
        if !posted {
            // The IO thread has shut down, so terminate here.
            terminate_process_on_io(exit_code);
        }
        // Wait until the process exits. The task on the IO thread ends it.
        loop {
            std::thread::park();
        }
    }

    /// The IO task runner that `bind` stored, if any.
    fn io_task_runner(&self) -> Option<Arc<dyn IoTaskRunner>> {
        lock(&self.io_task_runner).clone()
    }

    fn on_io_thread(&self) -> bool {
        self.io_task_runner()
            .is_some_and(|runner| runner.belongs_to_current_thread())
    }
}

/// `PreInitializeLogHandler`: the log handler of the GPU process before the
/// service is initialized. It defers the message and returns false, so that
/// the default handler also runs. `message_start` is the length of the
/// header, and it is clamped to the message.
pub fn pre_initialize_log_handler(severity: i32, message_start: usize, message: &str) -> bool {
    let (header, body) = split_message(message, message_start);
    GpuLogMessageManager::get_instance().add_deferred_message(severity, header, body);
    false
}

/// `PostInitializeLogHandler`: the log handler once the service is
/// initialized. It routes the message to the browser and returns false.
/// `message_start` is clamped to the message, as in
/// [`pre_initialize_log_handler`].
pub fn post_initialize_log_handler(severity: i32, message_start: usize, message: &str) -> bool {
    let (header, body) = split_message(message, message_start);
    GpuLogMessageManager::get_instance().route_message(severity, header, body);
    false
}

/// `TerminateProcessOnIO`: ends the process at once, as
/// `base::Process::TerminateCurrentProcessImmediately`. It does not check the
/// thread: the callers run it on the IO thread.
pub fn terminate_process_on_io(exit_code: i32) -> ! {
    std::process::exit(exit_code)
}

/// Splits `message` into the header and the body, as
/// `message.substr(0, message_start)` and `message.substr(message_start)`.
fn split_message(message: &str, message_start: usize) -> (String, String) {
    let start = message_start.min(message.len());
    let (header, body) = message.split_at(floor_char_boundary(message, start));
    (header.to_string(), body.to_string())
}

/// The largest character boundary that is at most `index`.
fn floor_char_boundary(text: &str, index: usize) -> usize {
    (0..=index)
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

/// Locks a mutex. A poisoned lock still holds the data, and the messages are
/// not changed by a panic elsewhere.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Records the calls, for inspection after they are made.
    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<LogMessage>>>);

    impl GpuLogging for Recorder {
        fn record_log_message(&mut self, severity: i32, header: String, message: String) {
            lock(&self.0).push(LogMessage {
                severity,
                header,
                message,
            });
        }
    }

    /// An IO thread that runs the posted tasks at once, on this thread. It
    /// reports that it is the current thread when `on_io` is set.
    struct FakeIo {
        on_io: AtomicBool,
    }

    impl IoTaskRunner for FakeIo {
        fn belongs_to_current_thread(&self) -> bool {
            self.on_io.load(Ordering::SeqCst)
        }

        fn post(&self, task: Box<dyn FnOnce() + Send>) -> bool {
            let was_on_io = self.on_io.swap(true, Ordering::SeqCst);
            task();
            self.on_io.store(was_on_io, Ordering::SeqCst);
            true
        }
    }

    fn message(severity: i32, header: &str, body: &str) -> LogMessage {
        LogMessage {
            severity,
            header: header.to_string(),
            message: body.to_string(),
        }
    }

    #[test]
    fn deferred_messages_are_flushed_in_order() {
        let manager = GpuLogMessageManager::new();
        manager.add_deferred_message(0, "[1:2]".to_string(), "first".to_string());
        manager.add_deferred_message(2, "[1:2]".to_string(), "second".to_string());

        let recorder = Recorder::default();
        let mut sink = recorder.clone();
        manager.flush_messages(&mut sink);

        assert_eq!(
            *lock(&recorder.0),
            vec![message(0, "[1:2]", "first"), message(2, "[1:2]", "second")]
        );
        // The queue is empty after the flush.
        let again = Recorder::default();
        let mut sink = again.clone();
        manager.flush_messages(&mut sink);
        assert!(lock(&again.0).is_empty());
    }

    #[test]
    fn split_message_uses_the_header_length() {
        assert_eq!(
            split_message("[1:2] hello", 6),
            ("[1:2] ".to_string(), "hello".to_string())
        );
        // A start past the end takes the whole message as the header.
        assert_eq!(split_message("abc", 10), ("abc".to_string(), String::new()));
    }

    #[test]
    fn bind_delivers_deferred_messages_and_routes_new_ones() {
        let manager: &'static GpuLogMessageManager =
            Box::leak(Box::new(GpuLogMessageManager::new()));
        manager.add_deferred_message(1, "h".to_string(), "deferred".to_string());

        let recorder = Recorder::default();
        let io = Arc::new(FakeIo {
            on_io: AtomicBool::new(false),
        });
        manager.bind(Box::new(recorder.clone()), io);
        assert_eq!(*lock(&recorder.0), vec![message(1, "h", "deferred")]);

        // From the IO thread, the message goes straight to the interface.
        manager.route_message(2, "h".to_string(), "routed".to_string());
        assert_eq!(
            *lock(&recorder.0),
            vec![message(1, "h", "deferred"), message(2, "h", "routed")]
        );
    }

    /// Records whether a handler is installed after each call.
    #[derive(Default)]
    struct Setter {
        installed: Mutex<Vec<bool>>,
    }

    impl LogMessageHandlerSetter for Setter {
        fn set_log_message_handler(&self, handler: Option<LogMessageHandler>) {
            lock(&self.installed).push(handler.is_some());
        }
    }

    #[test]
    fn install_and_shutdown_set_and_remove_the_handler() {
        let setter = Setter::default();
        let manager: &'static GpuLogMessageManager =
            Box::leak(Box::new(GpuLogMessageManager::new()));

        manager.install_pre_initialize_log_handler(&setter);
        assert_eq!(vec![true], *lock(&setter.installed));

        manager.add_deferred_message(0, "h".to_string(), "before bind".to_string());
        let recorder = Recorder::default();
        let io = Arc::new(FakeIo {
            on_io: AtomicBool::new(false),
        });
        manager.install_post_initialize_log_handler(Box::new(recorder.clone()), io, &setter);
        // The deferred message is delivered when the interface is bound, and
        // the post-initialize handler is installed after the bind.
        assert_eq!(*lock(&recorder.0), vec![message(0, "h", "before bind")]);
        assert_eq!(vec![true, true], *lock(&setter.installed));
        assert!(lock(&manager.gpu_logging).is_some());

        manager.shutdown_logging_with(&setter);
        assert_eq!(vec![true, true, false], *lock(&setter.installed));
        // The IO thread releases the interface.
        assert!(lock(&manager.gpu_logging).is_none());
    }

    /// Logs a second message from inside `record_log_message`, as a LOG inside
    /// the send of the interface would.
    struct Reentrant {
        manager: &'static GpuLogMessageManager,
        log: Arc<Mutex<Vec<LogMessage>>>,
    }

    impl GpuLogging for Reentrant {
        fn record_log_message(&mut self, severity: i32, header: String, message: String) {
            let logs_again = message == "outer";
            lock(&self.log).push(LogMessage {
                severity,
                header: header.clone(),
                message: message.clone(),
            });
            if logs_again {
                self.manager
                    .route_message(severity, header, "inner".to_string());
            }
        }
    }

    #[test]
    fn message_logged_while_the_interface_sends_is_delivered_after_it() {
        let manager: &'static GpuLogMessageManager =
            Box::leak(Box::new(GpuLogMessageManager::new()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let io = Arc::new(FakeIo {
            on_io: AtomicBool::new(false),
        });
        manager.bind(
            Box::new(Reentrant {
                manager,
                log: Arc::clone(&log),
            }),
            io,
        );

        // Without the queue this would deadlock on the lock of the interface.
        manager.route_message(1, "h".to_string(), "outer".to_string());
        assert_eq!(
            *lock(&log),
            vec![message(1, "h", "outer"), message(1, "h", "inner")]
        );
    }

    #[test]
    fn route_from_another_thread_posts_to_io() {
        let manager: &'static GpuLogMessageManager =
            Box::leak(Box::new(GpuLogMessageManager::new()));
        let recorder = Recorder::default();
        let io = Arc::new(FakeIo {
            on_io: AtomicBool::new(false),
        });
        manager.bind(Box::new(recorder.clone()), io.clone());

        io.on_io.store(false, Ordering::SeqCst);
        manager.route_message(3, "x".to_string(), "posted".to_string());
        assert_eq!(*lock(&recorder.0), vec![message(3, "x", "posted")]);
    }
}
