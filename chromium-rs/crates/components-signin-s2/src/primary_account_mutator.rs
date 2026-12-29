// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/primary_account_mutator.h`.
//!
//! The C++ class is an interface. Here it is a trait, and the implementation is
//! supplied by the caller. The C++ `base::OnceClosure` is a boxed `FnOnce`, and
//! the C++ `base::NullCallback()` is `None`.
//!
//! The methods that the C++ compiles only outside ChromeOS and Android are
//! included, since this port covers Linux and ChromeOS.

use components_signin_s1::consent_level::ConsentLevel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

use crate::signin_metrics::{AccessPoint, ProfileSignout};

/// `PrimaryAccountMutator::PrimaryAccountError`: the error of
/// `set_primary_account`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrimaryAccountError {
    /// No error, the operation was successful.
    NoError = 0,
    /// Account info is empty.
    AccountInfoEmpty = 1,
    /// Sync consent was already set.
    SyncConsentAlreadySet = 2,
    /// Sign-in is disallowed.
    SigninNotAllowed = 4,
    /// The primary account cannot be modified.
    PrimaryAccountChangeNotAllowed = 5,
}

/// `PrimaryAccountMutator`: sets and clears the primary account.
pub trait PrimaryAccountMutator {
    /// Sets the primary account for `ConsentLevel::Sync` or `ConsentLevel::Signin`.
    ///
    /// For `ConsentLevel::Sync` the account must be known by the identity
    /// manager, and on non-ChromeOS platforms setting the primary account must be
    /// allowed, the account username must be allowed by policy, and no primary
    /// account may be set yet. For `ConsentLevel::Signin` the account must be
    /// known and a different primary account must not be set; the C++ triggers
    /// `NOTREACHED()` in that case, and the implementation decides how to fail.
    ///
    /// The account state changes are recorded in UMA, attributed to
    /// `access_point`. `prefs_committed_callback` runs once the primary account
    /// preferences are written to the persistent storage.
    fn set_primary_account(
        &mut self,
        account_id: &CoreAccountId,
        consent_level: ConsentLevel,
        access_point: AccessPoint,
        prefs_committed_callback: Option<Box<dyn FnOnce()>>,
    ) -> PrimaryAccountError;

    /// Revokes sync consent from the primary account, which is left at
    /// `ConsentLevel::Signin`. Expects that the user already consented for sync.
    fn revoke_sync_consent(&mut self, source_metric: ProfileSignout);

    /// Clears the primary account, removes all accounts and revokes the sync
    /// consent. Returns `false` if there was no primary account.
    fn clear_primary_account(&mut self, source_metric: ProfileSignout) -> bool;

    /// Removes the primary account and revokes the sync consent, but keeps the
    /// accounts signed in to the web and the tokens. Returns `false` if there
    /// was no primary account.
    fn remove_primary_account_but_keep_tokens(&mut self, source_metric: ProfileSignout) -> bool;
}
