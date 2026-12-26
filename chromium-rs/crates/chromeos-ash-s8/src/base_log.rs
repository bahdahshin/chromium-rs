// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `LOG` and `VLOG` of `base/logging.h`, for the files of this crate that use
//! them.
//!
//! The messages go to the standard logging system of the thread, which the
//! caller installs with `chromeos_ash_s1::logging::set_standard_logging`. Without
//! one they are dropped, as in C++ without a log handler.

use std::rc::Rc;

use chromeos_ash_s1::logging::{set_standard_logging, LogSeverity, StandardLogging};

/// The standard logging system of this thread, if one is installed.
///
/// `chromeos_ash_s1` has no getter, so the installed system is taken out and put
/// back. The thread-local value is the same before and after.
pub(crate) fn installed() -> Option<Rc<dyn StandardLogging>> {
    let current = set_standard_logging(None);
    set_standard_logging(current.clone());
    current
}

/// Writes `message` to the standard logging system, if one is installed.
pub(crate) fn emit(severity: LogSeverity, file: &str, line: i32, message: &str) {
    if let Some(standard) = installed() {
        standard.emit(severity, file, line, message);
    }
}

/// Whether `VLOG(level)` in `file` is enabled.
pub(crate) fn vlog_enabled(file: &str, level: i32) -> bool {
    installed().is_some_and(|standard| standard.vlog_level(file) >= level)
}

/// `LOG(severity) << ...`. The message is written when the statement ends.
macro_rules! base_log {
    ($severity:ident, $($arg:tt)*) => {{
        let mut message = ::std::string::String::new();
        let _ = ::std::fmt::Write::write_fmt(&mut message, format_args!($($arg)*));
        $crate::base_log::emit(
            chromeos_ash_s1::logging::LogSeverity::$severity,
            file!(),
            line!() as i32,
            &message,
        );
    }};
}

/// `VLOG(level) << ...`, written as an info message when `level` is enabled.
macro_rules! base_vlog {
    ($level:expr, $($arg:tt)*) => {{
        if $crate::base_log::vlog_enabled(file!(), $level) {
            let mut message = ::std::string::String::new();
            let _ = ::std::fmt::Write::write_fmt(&mut message, format_args!($($arg)*));
            $crate::base_log::emit(
                chromeos_ash_s1::logging::LogSeverity::Info,
                file!(),
                line!() as i32,
                &message,
            );
        }
    }};
}
