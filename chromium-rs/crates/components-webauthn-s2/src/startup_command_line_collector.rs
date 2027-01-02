// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/browser/reporting/startup_command_line_collector.{h,cc}`.
//!
//! `StartupCommandLineCollector` keeps the command line of the initial launch of
//! the browser, for the enterprise reports. It is one per process, so its state
//! is a `static`. Only the switch names are exposed, and never their values.
//!
//! The command line is passed to [`StartupCommandLineCollector::collect_command_line`]
//! by the caller, in place of `base::CommandLine::ForCurrentProcess()`.

use std::sync::{Mutex, MutexGuard};

use chromium_base::command_line::CommandLine;

/// The command line of the startup, once it has been collected.
static STARTUP_COMMAND_LINE: Mutex<Option<CommandLine>> = Mutex::new(None);

/// The process-wide collector. It has no state of its own.
pub struct StartupCommandLineCollector {
    _private: (),
}

static INSTANCE: StartupCommandLineCollector = StartupCommandLineCollector { _private: () };

/// Locks the stored command line. A poisoned lock is still used: the stored
/// value is a whole command line, which a panic cannot leave half-written.
fn lock() -> MutexGuard<'static, Option<CommandLine>> {
    STARTUP_COMMAND_LINE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl StartupCommandLineCollector {
    /// Returns the process-wide instance (`GetInstance`).
    pub fn get_instance() -> &'static StartupCommandLineCollector {
        &INSTANCE
    }

    /// Collects `command_line` (the current process command line in C++) and
    /// stores it. This is called exactly once early in the startup.
    ///
    /// # Panics
    ///
    /// Panics if a command line has already been collected. The C++ `CHECK` is
    /// the same. The stored command line is kept.
    pub fn collect_command_line(&self, command_line: &CommandLine) {
        let mut stored = lock();
        let already_collected = stored.is_some();
        if !already_collected {
            *stored = Some(command_line.clone());
        }
        drop(stored);
        assert!(
            !already_collected,
            "the startup command line was collected before"
        );
    }

    /// The switch names of the collected command line, in sorted order. Values
    /// are not included. Empty if nothing has been collected.
    pub fn get_collected_switch_keys(&self) -> Vec<String> {
        match lock().as_ref() {
            Some(command_line) => command_line.switches().keys().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// Forgets the collected command line. Only for tests.
    pub fn reset_for_testing(&self) {
        let previous = lock().take();
        drop(previous);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chromium_base::command_line::CommandLine;

    use super::*;

    /// The collector is process-wide, so the tests that use it run one at a time.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn collector() -> &'static StartupCommandLineCollector {
        StartupCommandLineCollector::get_instance()
    }

    #[test]
    fn collect_command_line() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        collector().reset_for_testing();
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch("test-switch-1", "");
        command_line.append_switch("test-switch-2", "value-2");

        collector().collect_command_line(&command_line);

        let switches = collector().get_collected_switch_keys();
        assert!(switches.contains(&"test-switch-1".to_string()));
        assert!(switches.contains(&"test-switch-2".to_string()));
        collector().reset_for_testing();
    }

    #[test]
    fn idempotency() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        collector().reset_for_testing();
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch("first-switch", "");
        collector().collect_command_line(&command_line);
        assert!(collector()
            .get_collected_switch_keys()
            .contains(&"first-switch".to_string()));

        // A second collection fails, as the C++ CHECK does. Adding a switch
        // after the snapshot does not change what was collected.
        command_line.append_switch("second-switch", "");
        let second = std::panic::catch_unwind(|| {
            collector().collect_command_line(&command_line);
        });
        assert!(second.is_err());
        let switches = collector().get_collected_switch_keys();
        assert!(switches.contains(&"first-switch".to_string()));
        assert!(!switches.contains(&"second-switch".to_string()));
        collector().reset_for_testing();
    }

    #[test]
    fn value_exclusion() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        collector().reset_for_testing();
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch("switch-with-value", "the-value");
        collector().collect_command_line(&command_line);

        let switches = collector().get_collected_switch_keys();
        assert!(switches.contains(&"switch-with-value".to_string()));
        // Only the switch key is stored, not the value.
        assert!(!switches.contains(&"the-value".to_string()));
        collector().reset_for_testing();
    }

    #[test]
    fn empty_command_line() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        collector().reset_for_testing();
        // A command line with only the program name.
        let command_line = CommandLine::from_argv(["program"]);
        collector().collect_command_line(&command_line);
        assert!(collector().get_collected_switch_keys().is_empty());
        collector().reset_for_testing();
    }
}
