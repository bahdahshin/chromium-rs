// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_list_utils.{h,cc}`.
//!
//! The candidate accounts for sign-in promos and UI, in priority order.
//!
//! Differences from the C++:
//! - Each function takes `compiler: &impl RegexCompiler`, which the eligibility
//!   check needs for the `RestrictSigninToPattern` pattern. See
//!   [`crate::identity_utils`].
//! - C++ overloads have different names here.
//!   `GetOrderedAccountsForDisplay(const IdentityManager*, ...)` is
//!   [`get_ordered_accounts_for_display`], and the overload that takes a
//!   preview service is [`get_ordered_accounts_for_display_with_preview`].
//! - The iOS and Android branches of `GetOrderedAccountsForDisplay` are not
//!   ported. This port builds for Linux, which takes the desktop branch: the
//!   accounts with refresh tokens are ordered by the Gaia cookie jar.

use components_metrics_s2::account_preview_data_service::AccountPreviewDataService;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo};
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices};

use crate::identity_utils::{
    get_primary_account_eligibility, PrimaryAccountEligibility, RegexCompiler,
};

/// `IsAccountEligible`: whether an account with `email` can be the primary
/// account.
fn is_account_eligible<C: RegexCompiler>(
    compiler: &C,
    local_state: Option<&PrefService>,
    email: &str,
) -> bool {
    get_primary_account_eligibility(compiler, local_state, email)
        == PrimaryAccountEligibility::Eligible
}

/// `GetOrderedAccountsForDisplay(const IdentityManager*, const PrefService*)`.
///
/// The primary account comes first. Then the accounts with refresh tokens, in
/// the order of the Gaia cookie jar. Accounts that are not eligible for the
/// primary account are left out when `local_state` has a pattern.
///
/// # Panics
///
/// Panics if `identity_manager` is `None` (the C++ `CHECK`).
pub fn get_ordered_accounts_for_display<S, C>(
    identity_manager: Option<&IdentityManager<S>>,
    compiler: &C,
    local_state: Option<&PrefService>,
) -> Vec<AccountInfo<S::Capabilities>>
where
    S: IdentityManagerServices,
    C: RegexCompiler,
{
    let Some(identity_manager) = identity_manager else {
        panic!("CHECK failed: identity_manager is not null");
    };

    let mut accounts: Vec<AccountInfo<S::Capabilities>> = Vec::new();
    let primary_account_id = identity_manager.get_primary_account_id(ConsentLevel::Signin);

    // 1. The primary account, if any, is first, even if it is not in the
    // cookie jar.
    if !primary_account_id.empty() {
        let primary_account = identity_manager.find_extended_account_info(
            &identity_manager.get_primary_account_info(ConsentLevel::Signin),
        );
        if !primary_account.get_email().is_empty()
            && is_account_eligible(compiler, local_state, primary_account.get_email())
        {
            accounts.push(primary_account);
        }
    }

    // 4. Desktop: the token service keeps the accounts in a map, so the order
    // is the order of the Gaia cookie jar.
    let accounts_with_tokens: Vec<AccountInfo<S::Capabilities>> =
        identity_manager.get_extended_account_info_for_accounts_with_refresh_token();
    let accounts_in_jar = identity_manager.get_accounts_in_cookie_jar();

    for listed_account in accounts_in_jar.get_potentially_invalid_signed_in_accounts() {
        if listed_account.id == primary_account_id {
            continue;
        }
        if !is_account_eligible(compiler, local_state, &listed_account.email) {
            continue;
        }
        if let Some(account) = accounts_with_tokens
            .iter()
            .find(|account| *account.get_account_id() == listed_account.id)
        {
            accounts.push(account.clone());
        }
    }

    accounts
}

/// `GetOrderedAccountsForDisplay(const IdentityManager&, const
/// AccountPreviewDataService*, const PrefService*)`.
///
/// As [`get_ordered_accounts_for_display`], but if there is no primary
/// account, the account that `account_preview_data_service` prefers for
/// sign-in moves to the front. `account_preview_data_service` may be `None`.
pub fn get_ordered_accounts_for_display_with_preview<S, C, P>(
    identity_manager: &IdentityManager<S>,
    account_preview_data_service: Option<&P>,
    compiler: &C,
    local_state: Option<&PrefService>,
) -> Vec<AccountInfo<S::Capabilities>>
where
    S: IdentityManagerServices,
    C: RegexCompiler,
    P: AccountPreviewDataService + ?Sized,
{
    let mut accounts =
        get_ordered_accounts_for_display(Some(identity_manager), compiler, local_state);
    let Some(account_preview_data_service) = account_preview_data_service else {
        return accounts;
    };
    if identity_manager.has_primary_account(ConsentLevel::Signin) {
        return accounts;
    }

    let Some(preferred_preference) =
        account_preview_data_service.get_preferred_account_for_signin()
    else {
        return accounts;
    };

    let position = accounts
        .iter()
        .position(|account| *account.get_gaia_id() == preferred_preference.gaia_id);
    if let Some(position) = position {
        // Rotates `[0, position]` so that the preferred account moves to the
        // front and the order of the others is kept, as `std::rotate` does.
        if let Some(prefix) = accounts.get_mut(..=position) {
            prefix.rotate_right(1);
        }
    }

    accounts
}

/// `GetSingleAccountForPromos`: the account to use in promos. The account
/// that `account_preview_data_service` prefers for sign-in if there is one,
/// otherwise the first of the ordered accounts. An empty account if there are
/// none.
///
/// # Panics
///
/// Panics if `identity_manager` is `None` (the C++ `CHECK_DEREF`).
pub fn get_single_account_for_promos<S, C, P>(
    identity_manager: Option<&IdentityManager<S>>,
    account_preview_data_service: Option<&P>,
    compiler: &C,
    local_state: Option<&PrefService>,
) -> AccountInfo<S::Capabilities>
where
    S: IdentityManagerServices,
    C: RegexCompiler,
    P: AccountPreviewDataService + ?Sized,
    S::Capabilities: AccountCapabilitiesApi,
{
    let Some(identity_manager) = identity_manager else {
        panic!("CHECK_DEREF failed: identity_manager is not null");
    };
    get_ordered_accounts_for_display_with_preview(
        identity_manager,
        account_preview_data_service,
        compiler,
        local_state,
    )
    .into_iter()
    .next()
    .unwrap_or_default()
}
