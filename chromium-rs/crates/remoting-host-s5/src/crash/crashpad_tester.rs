// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/crash/crashpad_tester.h`.
//!
//! The functions declared in the header are implemented in
//! `crashpad_tester_main.cc` and the platform backends, which are not in this
//! slice. Only the exit codes are ported here.

/// `kCrashpadTesterSuccessExitCode`.
pub const CRASHPAD_TESTER_SUCCESS_EXIT_CODE: i32 = 0;

/// `kCrashpadTesterUsageExitCode`.
pub const CRASHPAD_TESTER_USAGE_EXIT_CODE: i32 = 1;

/// `kCrashpadTesterErrorExitCode`.
pub const CRASHPAD_TESTER_ERROR_EXIT_CODE: i32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_match_the_cpp_header() {
        assert_eq!(CRASHPAD_TESTER_SUCCESS_EXIT_CODE, 0);
        assert_eq!(CRASHPAD_TESTER_USAGE_EXIT_CODE, 1);
        assert_eq!(CRASHPAD_TESTER_ERROR_EXIT_CODE, 2);
    }
}
