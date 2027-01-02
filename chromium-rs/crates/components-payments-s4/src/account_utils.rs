// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_tasks/public/account_utils.{h,cc}`.
//!
//! The C++ functions take a `signin::IdentityManager*`, which may be null. The
//! Rust functions take `Option<&M>`: `None` is the null pointer. Every call on
//! the identity manager in the C++ uses `ConsentLevel::kSignin`; the trait
//! below does not take a consent level for that reason.

use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s5::account_info::CoreAccountInfo;
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use net_base_s1::url_util::get_value_for_key_in_query;
use url_s2::gurl::GURL;

/// The calls that the functions of this file make on the identity manager.
/// Each one is the C++ method with `ConsentLevel::kSignin`.
pub trait IdentityManagerForAccountUtils {
    /// `IdentityManager::GetPrimaryAccountInfo`.
    fn get_primary_account_info(&self) -> CoreAccountInfo;
    /// `IdentityManager::GetPrimaryAccountId`.
    fn get_primary_account_id(&self) -> CoreAccountId;
    /// `IdentityManager::HasPrimaryAccountWithRefreshToken`.
    fn has_primary_account_with_refresh_token(&self) -> bool;
    /// `IdentityManager::HasAccountWithRefreshTokenInPersistentErrorState`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;
    /// `IdentityManager::GetAccountsInCookieJar`.
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;
}

impl<S: IdentityManagerServices> IdentityManagerForAccountUtils for IdentityManager<S> {
    fn get_primary_account_info(&self) -> CoreAccountInfo {
        IdentityManager::get_primary_account_info(self, consent_level_signin())
    }

    fn get_primary_account_id(&self) -> CoreAccountId {
        IdentityManager::get_primary_account_id(self, consent_level_signin())
    }

    fn has_primary_account_with_refresh_token(&self) -> bool {
        IdentityManager::has_primary_account_with_refresh_token(self, consent_level_signin())
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        IdentityManager::has_account_with_refresh_token_in_persistent_error_state(self, account_id)
    }

    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        IdentityManager::get_accounts_in_cookie_jar(self)
    }
}

/// `signin::ConsentLevel::kSignin`, the only consent level used in this file.
fn consent_level_signin() -> components_signin_s1::consent_level::ConsentLevel {
    components_signin_s1::consent_level::ConsentLevel::Signin
}

/// `contextual_tasks::GetUserIndex`. Looks for `/u/<index>/` in the path, then
/// for `authuser=<index>` in the query. The path match is the first occurrence
/// of the pattern `/u/(\d+)/`. If its number does not fit in an `int`, the C++
/// RE2 match fails and the query is looked at instead. A negative number is
/// converted to `size_t` as the C++ does.
pub fn get_user_index(url: &GURL) -> Option<usize> {
    if let Some(index) = user_index_from_path(url.path()) {
        return Some(index);
    }

    let account_id_str = get_value_for_key_in_query(url, "authuser")?;
    let account_id_str = std::str::from_utf8(&account_id_str).ok()?;
    let account_id: i32 = chromium_base::strings::string_to_int(account_id_str)?;
    Some(account_id as usize)
}

/// The `/u/(\d+)/` part of `GetUserIndex`. The leftmost match anywhere in the
/// path is used, as `RE2::PartialMatch` does. `None` if there is no match, or
/// if the number does not fit in an `int`: RE2 then fails without looking for
/// a later match.
fn user_index_from_path(path: &[u8]) -> Option<usize> {
    const PREFIX: &[u8] = b"/u/";
    for start in 0..path.len() {
        if !path[start..].starts_with(PREFIX) {
            continue;
        }
        let digits_start = start + PREFIX.len();
        let digits_len = path[digits_start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits_len == 0 || path.get(digits_start + digits_len) != Some(&b'/') {
            continue;
        }
        let digits = std::str::from_utf8(&path[digits_start..digits_start + digits_len]).ok()?;
        let account_id: i32 = digits.parse().ok()?;
        return Some(account_id as usize);
    }
    None
}

/// `contextual_tasks::GetPrimaryAccountInfoFromProfile`. The account is empty
/// if the profile is not signed in or if there is no identity manager.
pub fn get_primary_account_info_from_profile<M>(identity_manager: Option<&M>) -> CoreAccountInfo
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    match identity_manager {
        None => CoreAccountInfo::default(),
        Some(identity_manager) => identity_manager.get_primary_account_info(),
    }
}

/// `contextual_tasks::GetAccountFromCookieJar`. Without an index in the URL,
/// the first account of the cookie jar is returned.
pub fn get_account_from_cookie_jar<M>(
    identity_manager: Option<&M>,
    url: &GURL,
) -> Option<ListedAccount>
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    let identity_manager = identity_manager?;
    let accounts_in_cookie_jar = identity_manager.get_accounts_in_cookie_jar();
    let accounts = accounts_in_cookie_jar.get_all_accounts();

    let first = accounts.first()?;
    let Some(user_index) = get_user_index(url) else {
        return Some(first.clone());
    };

    accounts.get(user_index).cloned()
}

/// `contextual_tasks::IsUrlForPrimaryAccount`. True if the account that the URL
/// names is the primary account. A URL without an account index names the
/// first account of the cookie jar.
pub fn is_url_for_primary_account<M>(identity_manager: Option<&M>, url: &GURL) -> bool
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    let primary_account = get_primary_account_info_from_profile(identity_manager);
    if primary_account.is_empty() {
        return false;
    }

    let Some(account_from_url) = get_account_from_cookie_jar(identity_manager, url) else {
        return false;
    };

    primary_account.gaia == account_from_url.gaia_id
}

/// `contextual_tasks::IsUserSignedInToWeb`. True if the URL names an account of
/// the cookie jar.
pub fn is_user_signed_in_to_web<M>(identity_manager: Option<&M>, url: &GURL) -> bool
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    get_account_from_cookie_jar(identity_manager, url).is_some()
}

/// `contextual_tasks::CookieJarContainsPrimaryAccount`. A null identity manager
/// (a guest browser) gives false.
pub fn cookie_jar_contains_primary_account<M>(identity_manager: Option<&M>) -> bool
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    let Some(identity_manager) = identity_manager else {
        return false;
    };

    let primary_account = identity_manager.get_primary_account_info();
    let accounts_in_cookie_jar = identity_manager.get_accounts_in_cookie_jar();
    let accounts = accounts_in_cookie_jar.get_all_accounts();
    accounts
        .iter()
        .any(|account| account.gaia_id == primary_account.gaia)
}

/// `contextual_tasks::IsSignedInToBrowserWithValidCredentials`. The primary
/// account has a refresh token and is not in a persistent error state.
pub fn is_signed_in_to_browser_with_valid_credentials<M>(identity_manager: Option<&M>) -> bool
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    let Some(identity_manager) = identity_manager else {
        return false;
    };

    if !identity_manager.has_primary_account_with_refresh_token() {
        return false;
    }

    let primary_account = identity_manager.get_primary_account_id();
    !identity_manager.has_account_with_refresh_token_in_persistent_error_state(&primary_account)
}

/// `contextual_tasks::IsSignedInToBrowserAndWeb`. The primary account has valid
/// credentials and is a valid, signed-in account of the cookie jar.
pub fn is_signed_in_to_browser_and_web<M>(identity_manager: Option<&M>) -> bool
where
    M: IdentityManagerForAccountUtils + ?Sized,
{
    if !is_signed_in_to_browser_with_valid_credentials(identity_manager) {
        return false;
    }
    let Some(identity_manager) = identity_manager else {
        return false;
    };

    let primary_account = identity_manager.get_primary_account_info();
    let accounts_in_cookie_jar = identity_manager.get_accounts_in_cookie_jar();
    accounts_in_cookie_jar
        .get_valid_signed_in_accounts()
        .iter()
        .any(|account| account.gaia_id == primary_account.gaia)
}

#[cfg(test)]
#[path = "account_utils_tests.rs"]
mod tests;
