// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/platform_keys/key_permissions/key_permissions_service.{h,cc}.
//!
//! The C++ class is a `KeyedService` with only pure virtual methods, so it is
//! a trait. The `KeyedService` base class is in no crate and is not needed
//! here.

use chromeos_ash_s27::platform_keys::Status;

/// `platform_keys::CanUserGrantPermissionForKeyCallback`.
pub type CanUserGrantPermissionForKeyCallback = Box<dyn FnOnce(bool)>;

/// `platform_keys::IsCorporateKeyCallback`. `None` stands for `std::nullopt`.
pub type IsCorporateKeyCallback = Box<dyn FnOnce(Option<bool>, Status)>;

/// `platform_keys::SetCorporateKeyCallback`.
pub type SetCorporateKeyCallback = Box<dyn FnOnce(Status)>;

/// `platform_keys::KeyPermissionsService`.
pub trait KeyPermissionsService {
    /// Determines if the user can grant unlimited sign permission for
    /// `public_key_spki_der` to extensions. `callback` is run with the result.
    fn can_user_grant_permission_for_key(
        &self,
        public_key_spki_der: Vec<u8>,
        callback: CanUserGrantPermissionForKeyCallback,
    );

    /// Determines if the key identified by `public_key_spki_der` is marked for
    /// corporate usage. `callback` is run with the result, or with `None` and
    /// `Status::ErrorKeyNotFound` if the key is not found on any token available
    /// to the profile.
    fn is_corporate_key(&self, public_key_spki_der: Vec<u8>, callback: IsCorporateKeyCallback);

    /// Marks the key identified by `public_key_spki_der` as corporate usage.
    /// `callback` is run with the resulting status.
    fn set_corporate_key(&self, public_key_spki_der: Vec<u8>, callback: SetCorporateKeyCallback);
}
