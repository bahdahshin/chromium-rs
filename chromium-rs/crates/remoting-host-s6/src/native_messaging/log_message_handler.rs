// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Delivers log messages to one thread, in a format for sending over a native
//! messaging channel. Ports `remoting/host/native_messaging/log_message_handler.{h,cc}`.
//!
//! The C++ class also registers itself with `logging::SetLogMessageHandler`, a
//! process-wide hook. That registration is not ported: the caller forwards each
//! log message to [`LogMessageHandler::on_log_message`].

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::value::{Dict, Value};

/// `logging::LogSeverity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSeverity {
    Info = 0,
    Warning = 1,
    Error = 2,
    Fatal = 3,
}

/// The task runner of the thread that the handler delivers to, which is
/// `base::SingleThreadTaskRunner`.
pub trait CallerTaskRunner {
    /// Whether the caller is on the thread of this runner.
    fn belongs_to_current_thread(&self) -> bool;

    /// Runs `task` later on the thread of this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// The function that receives each message. It is the `Delegate`, which is a
/// `base::RepeatingCallback<void(base::DictValue)>`.
pub type Delegate = Rc<dyn Fn(Dict)>;

/// The `type` value of debug log messages, `kDebugMessageTypeName`.
pub const DEBUG_MESSAGE_TYPE_NAME: &str = "_debug_log";

/// Helper for delivering log messages to a consistent thread in a thread-safe way.
pub struct LogMessageHandler {
    inner: Rc<Inner>,
}

struct Inner {
    delegate: Delegate,
    suppress_logging: Cell<bool>,
    log_synchronously_if_possible: Cell<bool>,
    caller_task_runner: Rc<dyn CallerTaskRunner>,
}

impl LogMessageHandler {
    /// Creates the handler. Messages go to `delegate` on the thread of
    /// `caller_task_runner`, which is the thread that creates the handler.
    pub fn new(delegate: Delegate, caller_task_runner: Rc<dyn CallerTaskRunner>) -> Self {
        Self {
            inner: Rc::new(Inner {
                delegate,
                suppress_logging: Cell::new(false),
                log_synchronously_if_possible: Cell::new(false),
                caller_task_runner,
            }),
        }
    }

    /// When set to true, if a message is logged on the caller thread, the message
    /// is synchronously sent to the delegate; otherwise a task is always posted
    /// to the caller thread to handle the message. Defaults to false.
    pub fn set_log_synchronously_if_possible(&self, log_synchronously_if_possible: bool) {
        self.inner
            .log_synchronously_if_possible
            .set(log_synchronously_if_possible);
    }

    /// Handles a log message, as `OnLogMessage` does. `message_start` is the byte
    /// offset in `text` where the message starts.
    ///
    /// Returns false, so that the logging system keeps handling the message,
    /// as the C++ function does.
    pub fn on_log_message(
        &self,
        severity: LogSeverity,
        file: &str,
        line: i32,
        message_start: usize,
        text: &str,
    ) -> bool {
        self.post_log_message_to_correct_thread(severity, file, line, message_start, text);
        false
    }

    fn post_log_message_to_correct_thread(
        &self,
        severity: LogSeverity,
        file: &str,
        line: i32,
        message_start: usize,
        text: &str,
    ) {
        let inner = &self.inner;
        if inner.caller_task_runner.belongs_to_current_thread() {
            // Don't process this message if we're already logging and on the caller
            // thread. This guards against an infinite loop if any code called by this
            // class logs something.
            if inner.suppress_logging.get() {
                return;
            }
            if inner.log_synchronously_if_possible.get() {
                send_log_message_to_client(
                    &Rc::downgrade(inner),
                    severity,
                    file,
                    line,
                    message_start,
                    text,
                );
                return;
            }
        }
        // The message is always posted to the caller thread, unless it is handled
        // synchronously above, so that the logging lock can be released quickly.
        // A message is lost if the handler is destroyed before the task runs.
        let weak = Rc::downgrade(inner);
        let file = file.to_string();
        let text = text.to_string();
        inner.caller_task_runner.post_task(Box::new(move || {
            send_log_message_to_client(&weak, severity, &file, line, message_start, &text);
        }));
    }
}

/// `LogMessageHandler::SendLogMessageToClient`. The handler may be dropped by the
/// delegate, so the state is reached through a weak pointer.
fn send_log_message_to_client(
    weak: &Weak<Inner>,
    severity: LogSeverity,
    file: &str,
    line: i32,
    message_start: usize,
    text: &str,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    inner.suppress_logging.set(true);
    let severity_string = match severity {
        LogSeverity::Warning => "warn",
        LogSeverity::Error | LogSeverity::Fatal => "error",
        LogSeverity::Info => "log",
    };
    // `str.substr(message_start)`. The offset is in bytes and may be out of range.
    let rest = text.as_bytes().get(message_start..).unwrap_or(&[]);
    let message = trim_ascii_whitespace(&String::from_utf8_lossy(rest)).to_string();
    let mut dictionary = Dict::new();
    dictionary.insert("type".to_string(), Value::from(DEBUG_MESSAGE_TYPE_NAME));
    dictionary.insert("severity".to_string(), Value::from(severity_string));
    dictionary.insert("message".to_string(), Value::from(message));
    dictionary.insert("file".to_string(), Value::from(file));
    dictionary.insert("line".to_string(), Value::from(line));
    // Protect against this instance being torn down after the delegate is run.
    let delegate = Rc::clone(&inner.delegate);
    drop(inner);
    delegate(dictionary);
    if let Some(inner) = weak.upgrade() {
        inner.suppress_logging.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A caller thread that runs posted tasks only when asked.
    struct FakeRunner {
        on_caller_thread: bool,
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl CallerTaskRunner for FakeRunner {
        fn belongs_to_current_thread(&self) -> bool {
            self.on_caller_thread
        }
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl FakeRunner {
        fn run_tasks(&self) {
            let tasks: Vec<_> = self.tasks.borrow_mut().drain(..).collect();
            for task in tasks {
                task();
            }
        }
    }

    fn handler_with(
        on_caller_thread: bool,
    ) -> (LogMessageHandler, Rc<FakeRunner>, Rc<RefCell<Vec<Dict>>>) {
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&received);
        let delegate: Delegate = Rc::new(move |message| sink.borrow_mut().push(message));
        let runner = Rc::new(FakeRunner {
            on_caller_thread,
            tasks: RefCell::new(Vec::new()),
        });
        let handler =
            LogMessageHandler::new(delegate, Rc::clone(&runner) as Rc<dyn CallerTaskRunner>);
        (handler, runner, received)
    }

    #[test]
    fn message_is_posted_and_trimmed() {
        let (handler, runner, received) = handler_with(true);
        handler.on_log_message(LogSeverity::Warning, "a.cc", 12, 4, "[1] \t hello  \n");
        assert!(received.borrow().is_empty());
        runner.run_tasks();
        let messages = received.borrow();
        assert_eq!(messages.len(), 1);
        let message = messages.first().cloned().unwrap_or_default();
        assert_eq!(message.get("type"), Some(&Value::from("_debug_log")));
        assert_eq!(message.get("severity"), Some(&Value::from("warn")));
        assert_eq!(message.get("message"), Some(&Value::from("hello")));
        assert_eq!(message.get("file"), Some(&Value::from("a.cc")));
        assert_eq!(message.get("line"), Some(&Value::from(12)));
    }

    #[test]
    fn synchronous_delivery_on_caller_thread() {
        let (handler, runner, received) = handler_with(true);
        handler.set_log_synchronously_if_possible(true);
        handler.on_log_message(LogSeverity::Error, "b.cc", 3, 0, "boom");
        assert_eq!(received.borrow().len(), 1);
        assert!(runner.tasks.borrow().is_empty());
        let message = received.borrow().first().cloned().unwrap_or_default();
        assert_eq!(message.get("severity"), Some(&Value::from("error")));
    }

    #[test]
    fn info_severity_is_log() {
        let (handler, runner, received) = handler_with(false);
        handler.on_log_message(LogSeverity::Info, "c.cc", 1, 0, "text");
        runner.run_tasks();
        let message = received.borrow().first().cloned().unwrap_or_default();
        assert_eq!(message.get("severity"), Some(&Value::from("log")));
    }

    #[test]
    fn out_of_range_start_gives_empty_message() {
        let (handler, runner, received) = handler_with(false);
        handler.on_log_message(LogSeverity::Fatal, "d.cc", 1, 99, "short");
        runner.run_tasks();
        let message = received.borrow().first().cloned().unwrap_or_default();
        assert_eq!(message.get("message"), Some(&Value::from("")));
        assert_eq!(message.get("severity"), Some(&Value::from("error")));
    }
}
