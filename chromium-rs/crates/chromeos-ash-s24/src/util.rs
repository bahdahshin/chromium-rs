// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/util.{h,cc}`.
//!
//! The functions are in `chromeos-ash-s16`, which has the same `boca/util.cc`.
//! These wrappers give them the names and the module of the C++ header.

/// `IsTestEnvironment`.
pub fn is_test_environment() -> bool {
    chromeos_ash_s16::boca_util::is_test_environment()
}

/// `GetSchoolToolsUrl`.
pub fn get_school_tools_url() -> String {
    chromeos_ash_s16::boca_util::get_school_tools_url()
}
