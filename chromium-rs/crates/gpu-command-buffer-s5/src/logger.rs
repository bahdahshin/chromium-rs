// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::gles2::Logger`: forwards GL error and performance messages to a
//! callback, up to a limit.
//!
//! The `LOG` calls of the C++ are not ported: the message is counted, prefixed
//! and passed to the callback, but it is not written to the process log.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use gpu_command_buffer_s3::debug_marker_manager::DebugMarkerManager;
use gpu_config_s1::gpu_switches::SUPPRESS_PERFORMANCE_LOGS;

/// `Logger::kMaxLogMessages`: the number of messages after which no more are
/// passed on, unless the error limit is disabled.
pub const MAX_LOG_MESSAGES: i32 = 256;

/// `Logger::LogMessageCallback`, a `base::RepeatingCallback<void(const
/// std::string&)>`.
pub type LogMessageCallback = Rc<dyn Fn(&str)>;

/// `gpu::gles2::Logger`.
pub struct Logger<'a> {
    debug_marker_manager: &'a DebugMarkerManager,
    log_message_callback: LogMessageCallback,
    log_message_count: i32,
    log_synthesized_gl_errors: bool,
    disable_gl_error_limit: bool,
    suppress_performance_logs: bool,
}

impl<'a> Logger<'a> {
    /// `Logger::Logger`. The performance logs are suppressed when the command
    /// line has `--suppress-performance-logs`. Synthesized GL errors are
    /// logged by default.
    pub fn new(
        debug_marker_manager: &'a DebugMarkerManager,
        callback: LogMessageCallback,
        disable_gl_error_limit: bool,
        command_line: &CommandLine,
    ) -> Self {
        Self {
            debug_marker_manager,
            log_message_callback: callback,
            log_message_count: 0,
            log_synthesized_gl_errors: true,
            disable_gl_error_limit,
            suppress_performance_logs: command_line.has_switch(SUPPRESS_PERFORMANCE_LOGS),
        }
    }

    /// `Logger::LogMessage`. The file name and line are for the `LOG` calls,
    /// which are not ported, so they are not used.
    pub fn log_message(&mut self, _filename: &str, _line: i32, msg: &str) {
        if self.log_message_count < MAX_LOG_MESSAGES || self.disable_gl_error_limit {
            let prefixed_msg = format!("[{}]{}", self.get_log_prefix(), msg);
            self.log_message_count += 1;
            // The C++ logs `prefixed_msg` here when log_synthesized_gl_errors_
            // is set. That output is not ported.
            (self.log_message_callback)(&prefixed_msg);
        } else if self.log_message_count == MAX_LOG_MESSAGES {
            self.log_message_count += 1;
            // The C++ logs "Too many GL errors" here. That output is not
            // ported.
        }
    }

    /// `Logger::GetLogPrefix`: the current debug marker.
    pub fn get_log_prefix(&self) -> &str {
        self.debug_marker_manager.get_marker()
    }

    /// `Logger::SuppressPerformanceLogs`.
    pub fn suppress_performance_logs(&self) -> bool {
        self.suppress_performance_logs
    }

    /// `Logger::set_log_synthesized_gl_errors`. The default is true. Only the
    /// `LOG` output depends on it, and that output is not ported.
    pub fn set_log_synthesized_gl_errors(&mut self, enabled: bool) {
        self.log_synthesized_gl_errors = enabled;
    }

    /// Whether synthesized GL errors are logged. Kept for the setter above.
    pub fn log_synthesized_gl_errors(&self) -> bool {
        self.log_synthesized_gl_errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn collector() -> (Rc<RefCell<Vec<String>>>, LogMessageCallback) {
        let messages = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&messages);
        (
            messages,
            Rc::new(move |msg: &str| sink.borrow_mut().push(msg.to_owned())),
        )
    }

    #[test]
    fn prefixes_messages_with_the_marker() {
        let mut markers = DebugMarkerManager::new();
        markers.set_marker("draw");
        let (messages, callback) = collector();
        let mut logger = Logger::new(&markers, callback, false, &CommandLine::from_argv([]));
        logger.log_message("file.cc", 7, "GL_INVALID_VALUE");
        assert_eq!(
            *messages.borrow(),
            vec!["[.draw]GL_INVALID_VALUE".to_owned()]
        );
    }

    #[test]
    fn stops_after_max_messages_unless_limit_disabled() {
        let markers = DebugMarkerManager::new();
        let (messages, callback) = collector();
        let mut logger = Logger::new(&markers, callback, false, &CommandLine::from_argv([]));
        for _ in 0..MAX_LOG_MESSAGES + 10 {
            logger.log_message("f", 1, "e");
        }
        assert_eq!(messages.borrow().len(), MAX_LOG_MESSAGES as usize);

        let (all, callback) = collector();
        let mut logger = Logger::new(&markers, callback, true, &CommandLine::from_argv([]));
        for _ in 0..MAX_LOG_MESSAGES + 10 {
            logger.log_message("f", 1, "e");
        }
        assert_eq!(all.borrow().len(), MAX_LOG_MESSAGES as usize + 10);
    }

    #[test]
    fn suppress_performance_logs_follows_the_switch() {
        let markers = DebugMarkerManager::new();
        let (_, callback) = collector();
        let logger = Logger::new(
            &markers,
            Rc::clone(&callback),
            false,
            &CommandLine::from_argv([]),
        );
        assert!(!logger.suppress_performance_logs());
        let switched = CommandLine::from_argv(["chrome", "--suppress-performance-logs"]);
        let logger = Logger::new(&markers, callback, false, &switched);
        assert!(logger.suppress_performance_logs());
    }

    #[test]
    fn synthesized_errors_are_logged_by_default() {
        let markers = DebugMarkerManager::new();
        let (_, callback) = collector();
        let mut logger = Logger::new(&markers, callback, false, &CommandLine::from_argv([]));
        assert!(logger.log_synthesized_gl_errors());
        logger.set_log_synthesized_gl_errors(false);
        assert!(!logger.log_synthesized_gl_errors());
    }
}
