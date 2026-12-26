// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enrollment results of Chrome browser cloud management.
//!
//! Ports `components/policy/core/common/cloud/chrome_browser_cloud_management_metrics.h`.

/// Result of enrolling a browser with cloud management. The values are
/// persisted to logs and must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ChromeBrowserCloudManagementEnrollmentResult {
    Success = 0,
    FailedToFetch = 1,
    FailedToStore = 2,
}

impl ChromeBrowserCloudManagementEnrollmentResult {
    /// The last entry of the enum (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::FailedToStore;
}
