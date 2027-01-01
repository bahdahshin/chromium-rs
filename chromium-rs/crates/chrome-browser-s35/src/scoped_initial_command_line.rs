// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/reporting/browser_launch/scoped_initial_command_line.{h,cc}`.
//!
//! The C++ keeps a global pointer to the command line that overrides the
//! initial browser command line. The Rust version keeps a copy of the command
//! line in a process-wide `Mutex`, since [`CommandLine`] is `Send`.
//!
//! The C++ `GetInitialBrowserCommandLine()` is defined in `chrome_main.cc` for
//! the browser, and returns the command line captured at startup. That is not
//! in the tree of this crate, so [`get_initial_browser_command_line`] takes the
//! process command line as its argument. It returns a copy, not a reference.

use std::sync::Mutex;

use chromium_base::command_line::CommandLine;

/// `g_initial_command_line_override`: the override that a
/// [`ScopedInitialCommandLine`] sets, if any.
static INITIAL_COMMAND_LINE_OVERRIDE: Mutex<Option<CommandLine>> = Mutex::new(None);

/// Locks the override. A poisoned lock still holds the last value, so it is
/// used as it is.
fn lock_override() -> std::sync::MutexGuard<'static, Option<CommandLine>> {
    INITIAL_COMMAND_LINE_OVERRIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `GetInitialBrowserCommandLine()`: the override if a
/// [`ScopedInitialCommandLine`] is alive, else `process_command_line`. Both are
/// returned as copies.
pub fn get_initial_browser_command_line(process_command_line: &CommandLine) -> CommandLine {
    match lock_override().as_ref() {
        Some(overridden) => overridden.clone(),
        None => process_command_line.clone(),
    }
}

/// `enterprise_reporting::ScopedInitialCommandLine`: overrides the initial
/// command line while it lives.
///
/// Dropping a scope clears the override, even when another scope is still
/// alive, as the C++ does.
#[must_use = "the override ends when this value is dropped"]
pub struct ScopedInitialCommandLine {
    _private: (),
}

impl ScopedInitialCommandLine {
    /// `ScopedInitialCommandLine(command_line)`: overrides the initial command
    /// line with a copy of `command_line`.
    pub fn new(command_line: &CommandLine) -> Self {
        *lock_override() = Some(command_line.clone());
        Self { _private: () }
    }
}

impl Drop for ScopedInitialCommandLine {
    fn drop(&mut self) {
        // The value is dropped after the lock is released.
        let previous = lock_override().take();
        drop(previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The override is process-wide, so tests that set it run one at a time.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn override_is_used_while_the_scope_lives() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let process = CommandLine::from_argv(["chrome"]);
        let overridden = CommandLine::from_argv(["chrome", "--test-switch"]);

        assert_eq!(get_initial_browser_command_line(&process), process);
        {
            let _scope = ScopedInitialCommandLine::new(&overridden);
            assert_eq!(get_initial_browser_command_line(&process), overridden);
        }
        assert_eq!(get_initial_browser_command_line(&process), process);
    }
}
