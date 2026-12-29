// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_feature_manager.h`.

use crate::features_util::PasswordAccountStorageUsageLevel;

/// `password_manager::PasswordFeatureManager`: keeps track of which feature of
/// the password manager is enabled.
pub trait PasswordFeatureManager {
    fn is_generation_enabled(&self) -> bool;

    /// Whether the user should be asked for authentication before filling
    /// passwords. This is true for eligible users that have enabled this feature
    /// before.
    fn is_biometric_authentication_before_filling_enabled(&self) -> bool;

    /// Whether the Google account storage for passwords is active for the
    /// current signed-in user. This always returns false for sync-the-feature
    /// users and signed out users. Account storage can be enabled or disabled
    /// with `syncer::SyncUserSettings::SetSelectedType()`.
    ///
    /// "Active" is largely in line with Sync's definition: account storage is
    /// enabled and there are no sync errors that prevent password sync from
    /// working. Sync's own definition is slightly stricter, because during
    /// startup it does not consider a data type active before it knows whether
    /// the type will have errors. This method assumes no errors in that case.
    ///
    /// Sync-the-feature users may still sync passwords to the Google account
    /// with the profile store.
    fn is_account_storage_active(&self) -> bool;

    /// The "usage level" of the account-scoped password storage. See the
    /// definition of `PasswordAccountStorageUsageLevel`.
    fn compute_password_account_storage_usage_level(&self) -> PasswordAccountStorageUsageLevel;
}
