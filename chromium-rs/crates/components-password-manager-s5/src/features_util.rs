// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The two enums of `components/password_manager/core/browser/features/
//! password_manager_features_util.h` that the metrics of this crate read.
//! The rest of that header (the functions that read the sync service and the
//! strings of the password change feature) belongs to another slice, and is
//! not ported here.

/// `features_util::PasswordAccountStorageUserState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordAccountStorageUserState {
    SignedOutUser,
    SignedInUser,
    SignedInAccountStoreUser,
    SyncUser,
}

/// `features_util::PasswordAccountStorageUsageLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordAccountStorageUsageLevel {
    NotUsingAccountStorage = 0,
    UsingAccountStorage = 1,
    Syncing = 2,
}
