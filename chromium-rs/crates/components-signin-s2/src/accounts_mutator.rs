// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/accounts_mutator.h`.
//!
//! The C++ class is an interface with only pure virtual methods. Here it is a
//! trait, and the implementation is supplied by the caller. The default argument
//! `const TokenBindingInfo& info = {}` is an explicit parameter: callers without
//! token binding pass `&TokenBindingInfo::default()`.

use components_signin_s1::token_binding_info::TokenBindingInfo;
use components_signin_s1::tribool::Tribool;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::signin_metrics::{AccessPoint, SourceForRefreshTokenOperation};

/// `AccountsMutator`: seeds account information and mutates the refresh tokens
/// of the user's Gaia accounts.
pub trait AccountsMutator {
    /// Updates the information of the account associated with `gaia_id`, first
    /// adding that account to the system if it is not known.
    ///
    /// `None` for `access_point` does not update the access point, and in
    /// particular does not clear it if it was previously set.
    #[allow(clippy::too_many_arguments)]
    fn add_or_update_account(
        &mut self,
        gaia_id: &GaiaId,
        email: &str,
        refresh_token: &str,
        is_under_advanced_protection: bool,
        access_point: Option<AccessPoint>,
        source: SourceForRefreshTokenOperation,
        info: &TokenBindingInfo,
    ) -> CoreAccountId;

    /// Updates the information about the account identified by `account_id`.
    /// `Tribool::Unknown` leaves that attribute unchanged.
    fn update_account_info(
        &mut self,
        account_id: &CoreAccountId,
        is_child_account: Tribool,
        is_under_advanced_protection: Tribool,
    );

    /// Removes the account given by `account_id`. Also revokes the token
    /// server-side if needed.
    fn remove_account(
        &mut self,
        account_id: &CoreAccountId,
        source: SourceForRefreshTokenOperation,
    );

    /// Removes all accounts.
    fn remove_all_accounts(&mut self, source: SourceForRefreshTokenOperation);

    /// Invalidates the refresh token of the primary account. The primary
    /// account must be set by the time this is called.
    fn invalidate_refresh_token_for_primary_account(
        &mut self,
        source: SourceForRefreshTokenOperation,
    );

    /// Removes the credentials of `account_id` from the internal storage and
    /// moves them to `target`. The credentials are not revoked on the server.
    /// The C++ `IdentityManager::Observer::OnRefreshTokenRemovedForAccount()`
    /// notification is sent by the implementation. A new device ID is created
    /// for this mutator; the device ID is not moved to `target`.
    fn move_account(&mut self, target: &mut dyn AccountsMutator, account_id: &CoreAccountId);

    /// Seeds an account into the account tracker. Used by the user session
    /// manager to seed the primary account before the credentials are loaded.
    /// ChromeOS only in C++.
    fn seed_account_info(&mut self, gaia: &GaiaId, email: &str) -> CoreAccountId;
}
