// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/device_management_error_details.h` and `.cc`: the
//! interface of the platform-specific details of a device management error.
//! Each platform implements the trait, and `GoogleServiceAuthError` holds it.

/// Platform-specific details of a device management error.
///
/// Implementations store the data needed to handle and display the error.
pub trait DeviceManagementErrorDetails {
    /// Creates a deep copy of the platform-specific details. The C++ `Clone()`.
    fn clone_box(&self) -> Box<dyn DeviceManagementErrorDetails>;

    /// Compares the platform-specific data with another instance. The C++
    /// `Equals()`.
    fn equals(&self, other: &dyn DeviceManagementErrorDetails) -> bool;

    /// Returns true if the error requires user interaction to resolve. The C++
    /// `IsUserActionable()`.
    fn is_user_actionable(&self) -> bool;
}
