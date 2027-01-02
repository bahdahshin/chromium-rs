// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/thread_watcher_report_hang.{h,cc}`, for the
//! platforms that are not Android.
//!
//! `ShutdownHang` and `ReportThreadHang` report a hang so that the call stack
//! shows it. The crash dump, the debugger and the time are outside the crates,
//! so the caller supplies them through [`HangReport`].
//!
//! Differences from the C++:
//! - `NDEBUG` is read as `!cfg!(debug_assertions)`.
//! - `base::debug::Alias` keeps a value in the crash dump. [`HangReport::alias`]
//!   does that, and its default keeps nothing.

/// The calls that the hang reporter makes on the platform.
pub trait HangReport {
    /// `base::TimeTicks::Now().since_origin().InSeconds()`.
    fn now_seconds_since_origin(&self) -> i64;

    /// `base::debug::Alias`: keeps `value` in the crash dump.
    fn alias(&self, _value: i64) {}

    /// `base::debug::DumpWithoutCrashing`.
    fn dump_without_crashing(&self);

    /// `base::debug::BreakDebugger`.
    fn break_debugger(&self);
}

/// `ReportThreadHang`, with the build type given by `ndebug`: in a release
/// build (`NDEBUG`) the hang is dumped, and otherwise the debugger is broken
/// into.
pub fn report_thread_hang_with(reporter: &dyn HangReport, ndebug: bool) {
    // Records the time of the hang in seconds, which can be compared with the
    // times of the task annotator and of the browser main.
    let hang_time = reporter.now_seconds_since_origin();
    reporter.alias(hang_time);

    if ndebug {
        reporter.dump_without_crashing();
    } else {
        reporter.break_debugger();
    }
}

/// `ReportThreadHang`, for the build that is running.
pub fn report_thread_hang(reporter: &dyn HangReport) {
    report_thread_hang_with(reporter, !cfg!(debug_assertions));
}

/// `ShutdownHang`: makes the shutdown hang visible in the call stack.
pub fn shutdown_hang(reporter: &dyn HangReport) {
    report_thread_hang(reporter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Records the calls it gets.
    struct Recorder {
        now: i64,
        aliased: Cell<Option<i64>>,
        calls: RefCell<Vec<&'static str>>,
    }

    impl HangReport for Recorder {
        fn now_seconds_since_origin(&self) -> i64 {
            self.now
        }

        fn alias(&self, value: i64) {
            self.aliased.set(Some(value));
        }

        fn dump_without_crashing(&self) {
            self.calls.borrow_mut().push("dump");
        }

        fn break_debugger(&self) {
            self.calls.borrow_mut().push("break");
        }
    }

    fn recorder() -> Recorder {
        Recorder {
            now: 42,
            aliased: Cell::new(None),
            calls: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn release_build_dumps_without_crashing() {
        let reporter = recorder();
        report_thread_hang_with(&reporter, true);
        assert_eq!(*reporter.calls.borrow(), vec!["dump"]);
        assert_eq!(reporter.aliased.get(), Some(42));
    }

    #[test]
    fn debug_build_breaks_into_the_debugger() {
        let reporter = recorder();
        report_thread_hang_with(&reporter, false);
        assert_eq!(*reporter.calls.borrow(), vec!["break"]);
        assert_eq!(reporter.aliased.get(), Some(42));
    }

    #[test]
    fn shutdown_hang_reports_the_hang() {
        let reporter = recorder();
        shutdown_hang(&reporter);
        let expected = if cfg!(debug_assertions) {
            "break"
        } else {
            "dump"
        };
        assert_eq!(*reporter.calls.borrow(), vec![expected]);
        assert_eq!(reporter.aliased.get(), Some(42));
    }
}
