// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! System permission states and callbacks. Port of
//! `chrome/browser/permissions/system/system_permission_common.h`. The header
//! has no `.cc` file.
//!
//! The C++ callback of a changed permission is over `ContentSettingsType`,
//! which is generic here: `T` stands for it.

/// `system_permission_settings::SystemPermission`. The values are used in
/// statistics and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SystemPermission {
    NotDetermined = 0,
    Restricted = 1,
    Denied = 2,
    Allowed = 3,
}

impl SystemPermission {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Allowed;
}

/// True if the permission is denied or restricted.
pub fn is_system_permission_denied(permission: SystemPermission) -> bool {
    permission == SystemPermission::Denied || permission == SystemPermission::Restricted
}

/// True if the permission is allowed.
pub fn is_system_permission_allowed(permission: SystemPermission) -> bool {
    permission == SystemPermission::Allowed
}

/// True if the user has not been asked for the permission yet.
pub fn is_system_permission_prompt(permission: SystemPermission) -> bool {
    permission == SystemPermission::NotDetermined
}

/// `SystemPermissionResponseCallback`.
pub type SystemPermissionResponseCallback = Box<dyn FnOnce()>;

/// `SystemPermissionChangedCallback`: called with the content settings type
/// (`T`) and whether it is blocked.
pub type SystemPermissionChangedCallback<T> = Box<dyn FnMut(T, bool)>;

/// `SystemPermissionDeniedCallback`.
pub type SystemPermissionDeniedCallback = Box<dyn FnOnce(bool)>;
