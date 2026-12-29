// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/geolocation/location_system_permission_status.h`.

/// `device::LocationSystemPermissionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationSystemPermissionStatus {
    NotDetermined = 0,
    Denied = 1,
    Allowed = 2,
}

impl LocationSystemPermissionStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Allowed;
}
