// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Biometric and screen lock availability, from
//! `components/device_reauth/device_auth_availability_checker.h`.
//!
//! The C++ `BiometricStatus` enum and `GetBiometricAvailabilityStatus()` exist
//! only on Android, so they are not here.

/// `DeviceAuthAvailabilityChecker`: checks whether biometrics or the screen lock
/// are available, before credentials are shared with a website.
pub trait DeviceAuthAvailabilityChecker {
    /// Returns whether biometrics are available for the device.
    fn can_authenticate_with_biometrics(&mut self) -> bool;
    /// Returns whether biometrics or the screen lock are available for the device.
    fn can_authenticate_with_biometric_or_screen_lock(&mut self) -> bool;
}
