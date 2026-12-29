// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/safe_mode_delegate.h`.
//!
//! When the DeviceSettings are corrupted, the device is in "Safe Mode", where
//! only the owner can sign in. This trait connects the code that mounts the
//! cryptohome with the code that has the DeviceSettings.

/// `IsOwnerCallback`: receives whether the user can act as an owner.
pub type IsOwnerCallback = Box<dyn FnOnce(bool)>;

/// `ash::SafeModeDelegate`, implemented by the code that has the
/// DeviceSettings.
pub trait SafeModeDelegate {
    /// `IsSafeMode()`: whether the device is running in safe mode.
    fn is_safe_mode(&mut self) -> bool;

    /// `CheckSafeModeOwnership(user_id_hash, callback)`: calls `callback` with
    /// whether the user `user_id_hash` can act as an owner in safe mode.
    fn check_safe_mode_ownership(&mut self, user_id_hash: &str, callback: IsOwnerCallback);
}
