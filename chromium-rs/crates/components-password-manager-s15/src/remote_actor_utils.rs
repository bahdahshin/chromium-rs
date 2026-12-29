// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_utils.cc`.
//!
//! The identity manager, the Google and Gaia URL checks and the sync service
//! methods that are not in the password manager's own `SyncService` trait are
//! taken as traits defined in this module.

use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s3::remote_actor_credential_sharing_policy::{
    parse_remote_actor_target_origin, RemoteActorType,
};
use components_password_manager_s4::browser::password_form::Store;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s6::password_store_util::is_able_to_save_passwords;
use components_password_manager_s8::features::password_manager_features_util::is_account_storage_active;
use components_password_manager_s8::password_sync_util::is_sync_feature_active_including_passwords;
use components_password_manager_s8::sync_service::SyncService;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `password_manager::RemoteActorSyncedStore`. `store` is never null: the
/// C++ returns it only with a non-null pointer.
#[derive(Clone, Copy)]
pub struct RemoteActorSyncedStore<'a, S: ?Sized> {
    pub store: &'a S,
    pub store_type: Store,
}

/// `password_manager::RemoteActorSyncedStoreError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteActorSyncedStoreError {
    NoSyncOrAccountStorage,
    StoreUnavailable,
}

/// `password_manager::RemoteActorIdentityAndVaultState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteActorIdentityAndVaultState {
    Ready,
    NotSignedIn,
    ProfileMismatch,
    VaultLocked,
}

/// The methods of `signin::IdentityManager` that the remote actor code calls.
pub trait RemoteActorIdentityManager {
    /// `GetPrimaryAccountInfo(signin::ConsentLevel::kSignin)`, as the Gaia ID
    /// and the account ID. The Gaia ID is empty when there is no primary
    /// account.
    fn primary_account_gaia_and_id(&self) -> (String, String);

    /// `HasAccountWithRefreshTokenInPersistentErrorState(account_id)`.
    fn has_account_with_refresh_token_in_persistent_error_state(&self, account_id: &str) -> bool;
}

/// The methods of `syncer::SyncService` that the remote actor code calls and
/// that the password manager's `SyncService` trait does not have.
pub trait RemoteActorSyncService: SyncService {
    /// `GetAuthError().IsPersistentError()`.
    fn has_persistent_auth_error(&self) -> bool;

    /// `GetUserSettings()->IsPassphraseRequiredForPreferredDataTypes()`.
    fn is_passphrase_required_for_preferred_data_types(&self) -> bool;

    /// `GetUserSettings()->IsTrustedVaultKeyRequiredForPreferredDataTypes()`.
    fn is_trusted_vault_key_required_for_preferred_data_types(&self) -> bool;

    /// `GetUserActionableError() == UserActionableError::kBookmarksLimitExceeded`.
    fn is_bookmarks_limit_exceeded_error(&self) -> bool;
}

/// The URL checks that need the Google and Gaia URL environment.
pub trait GoogleOrGaiaUrlChecks {
    /// `gaia::HasGaiaSchemeHostPort(url)`.
    fn has_gaia_scheme_host_port(&self, url: &GURL) -> bool;

    /// `google_util::IsGoogleAssociatedDomainUrl(url)`.
    fn is_google_associated_domain_url(&self, url: &GURL) -> bool;
}

/// `password_manager::IsGoogleOrGaiaUrl`.
pub fn is_google_or_gaia_url<D: UrlFunctions, G: GoogleOrGaiaUrlChecks>(
    deps: &D,
    checks: &G,
    url: &GURL,
) -> bool {
    if !url.is_valid() {
        return false;
    }

    // Strip trailing dots so checks like `HasGaiaSchemeHostPort` and
    // `IsGoogleAssociatedDomainUrl` suffixes cannot be bypassed.
    let mut normalized_url = url.clone();
    let host = url.host();
    if host.ends_with(b".") {
        let mut end = host.len();
        while end > 0 && host[end - 1] == b'.' {
            end -= 1;
        }
        let mut replacements = Replacements::<u8>::default();
        replacements.set_host_str(&host[..end]);
        normalized_url = url.replace_components(deps, &replacements);
        if !normalized_url.is_valid() {
            return false;
        }
    }

    checks.has_gaia_scheme_host_port(&normalized_url)
        || checks.is_google_associated_domain_url(&normalized_url)
        || normalized_url.domain_is(b"gmail.com")
        || normalized_url.domain_is(b"googlemail.com")
}

/// `password_manager::GetOriginFromDomainOrOrigin`. `None` for an invalid
/// target and for Google and Gaia origins.
pub fn get_origin_from_domain_or_origin<D: UrlFunctions, G: GoogleOrGaiaUrlChecks>(
    deps: &D,
    checks: &G,
    domain_or_origin: &str,
) -> Option<Origin> {
    let origin = parse_remote_actor_target_origin(domain_or_origin)?;
    // Block Google and Gaia origins so remote actors cannot read or inject
    // credentials for Google accounts or properties.
    if is_google_or_gaia_url(deps, checks, &origin.get_url(deps)) {
        return None;
    }
    Some(origin)
}

/// `password_manager::CheckRemoteActorIdentityAndVaultState`.
pub fn check_remote_actor_identity_and_vault_state<I, S>(
    identity_manager: Option<&I>,
    sync_service: Option<&S>,
    gaia_id: &str,
) -> RemoteActorIdentityAndVaultState
where
    I: RemoteActorIdentityManager + ?Sized,
    S: RemoteActorSyncService + ?Sized,
{
    let Some(identity_manager) = identity_manager else {
        return RemoteActorIdentityAndVaultState::NotSignedIn;
    };

    let (primary_gaia, primary_account_id) = identity_manager.primary_account_gaia_and_id();
    if primary_gaia.is_empty() {
        return RemoteActorIdentityAndVaultState::NotSignedIn;
    }

    if primary_gaia != gaia_id {
        return RemoteActorIdentityAndVaultState::ProfileMismatch;
    }

    if identity_manager
        .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id)
    {
        return RemoteActorIdentityAndVaultState::NotSignedIn;
    }

    if let Some(sync_service) = sync_service {
        if sync_service.has_persistent_auth_error() {
            return RemoteActorIdentityAndVaultState::NotSignedIn;
        }
        if sync_service.is_trusted_vault_key_required_for_preferred_data_types()
            || sync_service.is_passphrase_required_for_preferred_data_types()
        {
            return RemoteActorIdentityAndVaultState::VaultLocked;
        }
    }

    RemoteActorIdentityAndVaultState::Ready
}

/// `password_manager::VerifyRemoteActorUserIdentityAndSyncState`.
pub fn verify_remote_actor_user_identity_and_sync_state<I, S>(
    identity_manager: Option<&I>,
    sync_service: Option<&S>,
    gaia_id: &str,
) -> bool
where
    I: RemoteActorIdentityManager + ?Sized,
    S: RemoteActorSyncService + ?Sized,
{
    check_remote_actor_identity_and_vault_state(identity_manager, sync_service, gaia_id)
        == RemoteActorIdentityAndVaultState::Ready
}

/// `password_manager::IsRemoteActorStoreReadyForSaving`.
pub fn is_remote_actor_store_ready_for_saving<P, S>(
    store: Option<&P>,
    sync_service: Option<&S>,
) -> bool
where
    P: PasswordStoreInterface + ?Sized,
    S: RemoteActorSyncService + ?Sized,
{
    let Some(store) = store else {
        return false;
    };

    let error = store.get_error();
    if is_able_to_save_passwords(error) {
        return true;
    }

    // `PasswordStoreBuiltInBackend::GetError()` maps unrelated sync errors such
    // as `kBookmarksLimitExceeded` to `ActionableError::kInactionable`, even
    // though password operations are unaffected. Allow `kInactionable` when
    // `sync_service` reports that unrelated error while still failing closed
    // on shut-down or failed-init stores (which report `kInactionable` without
    // those errors).
    if error == ActionableError::Inactionable {
        if let Some(sync_service) = sync_service {
            if sync_service.is_bookmarks_limit_exceeded_error() {
                return true;
            }
        }
    }

    false
}

/// `password_manager::GetRemoteActorSyncedStore`.
pub fn get_remote_actor_synced_store<'a, S, Y>(
    sync_service: Option<&Y>,
    profile_store: Option<&'a S>,
    account_store: Option<&'a S>,
) -> Result<RemoteActorSyncedStore<'a, S>, RemoteActorSyncedStoreError>
where
    S: PasswordStoreInterface + ?Sized,
    Y: SyncService + ?Sized,
{
    let sync_service = match sync_service {
        Some(sync_service) if !sync_service.is_local_sync_enabled() => sync_service,
        _ => return Err(RemoteActorSyncedStoreError::NoSyncOrAccountStorage),
    };

    // Only use stores that hold credentials synced to the Google Account:
    // - If password sync is active (sync-the-feature), the profile store holds
    //   the synced credentials.
    // - If sync is inactive but account storage is active (sync-the-transport),
    //   the account store holds the account-scoped credentials.
    // Local-only profile stores (when sync is inactive) are excluded.
    if is_sync_feature_active_including_passwords(Some(sync_service)) {
        let store = profile_store.ok_or(RemoteActorSyncedStoreError::StoreUnavailable)?;
        return Ok(RemoteActorSyncedStore {
            store,
            store_type: Store::PROFILE_STORE,
        });
    }

    if is_account_storage_active(Some(sync_service)) {
        let store = account_store.ok_or(RemoteActorSyncedStoreError::StoreUnavailable)?;
        return Ok(RemoteActorSyncedStore {
            store,
            store_type: Store::ACCOUNT_STORE,
        });
    }

    Err(RemoteActorSyncedStoreError::NoSyncOrAccountStorage)
}

/// `password_manager::GetRemoteActorTypeHistogramToken`.
pub fn get_remote_actor_type_histogram_token(actor_type: RemoteActorType) -> &'static str {
    match actor_type {
        RemoteActorType::Gemini => "Gemini",
        RemoteActorType::Search => "Search",
    }
}

#[cfg(test)]
mod tests;
