// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/crash_switches.h` and `.cc`.
//!
//! The command-line switches for the crash reporter. The C++ names `kFoo` are
//! `FOO` here. The Windows-only parts are left out.

/// The process type that makes the process run as the Crashpad handler. On
/// Linux and ChromeOS the handler is a standalone executable.
pub const CRASHPAD_HANDLER: &str = "crashpad-handler";

/// The process ID of the Crashpad handler (Linux and ChromeOS).
pub const CRASHPAD_HANDLER_PID: &str = "crashpad-handler-pid";

/// A time_t, passed by session_manager into the Chrome user session (ChromeOS).
/// If Chrome crashes before that time, session_manager treats it as a crash
/// loop and logs the user out.
pub const CRASH_LOOP_BEFORE: &str = "crash-loop-before";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names_match_chromium() {
        assert_eq!(CRASHPAD_HANDLER, "crashpad-handler");
        assert_eq!(CRASHPAD_HANDLER_PID, "crashpad-handler-pid");
        assert_eq!(CRASH_LOOP_BEFORE, "crash-loop-before");
    }
}
