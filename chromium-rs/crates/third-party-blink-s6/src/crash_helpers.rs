// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/crash_helpers.h` and `crash_helpers.cc`.
//!
//! The C++ functions crash the process on purpose, for crash reports. Safe
//! Rust has no null pointer write and no bad cast, so both functions abort the
//! process. Neither has a unit test in C++.

/// `internal::CrashIntentionally`: ends the process.
pub fn crash_intentionally() -> ! {
    std::process::abort()
}

/// `internal::BadCastCrashIntentionally`: ends the process.
pub fn bad_cast_crash_intentionally() -> ! {
    std::process::abort()
}
