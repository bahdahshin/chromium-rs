// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/identity_manager.{h,cc}`.
//!
//! The C++ `IdentityManager` owns the token service, the account tracker, the
//! account fetcher, the Gaia cookie manager and the primary account manager.
//! These internal classes have no crate. This port takes the calls that the
//! identity manager makes on them as small traits, and the embedder implements
//! [`IdentityManagerServices`] with its own services. The services report their
//! events back through the `on_*` methods of [`IdentityManager`], which the
//! embedder calls where the C++ services call their observer.
//!
//! The mutators are handed out as associated types of the services. The
//! `IdentityMutator` that owns them is in `identity_mutator.cc`, which is in no
//! slice, so the embedder provides them.

use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::binding_key_registration_token_result::BindingKeyRegistrationTokenResult;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s3::signin_switches::AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE;
use components_signin_s5::access_token_fetcher::{
    AccessTokenFetcher, Mode, OAuthConsumer, PrimaryAccountManager, ProfileOAuth2TokenService,
    ScopeSet, Source, TokenCallback,
};
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo, CoreAccountInfo};
use crypto_obsolete_s1::sign::SignatureKind;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

#[cfg(test)]
mod fake;
#[cfg(test)]
mod unittest;

use crate::primary_account_change_event::PrimaryAccountChangeEvent as ChangeEvent;

/// The part of `PrimaryAccountChangeEvent` that the identity manager reads.
pub trait PrimaryAccountChangeEvent {
    /// `event.GetCurrentState().primary_account.account_id`.
    fn current_primary_account_id(&self) -> CoreAccountId;

    /// `event.GetCurrentState().consent_level`.
    fn current_consent_level(&self) -> ConsentLevel;

    /// A copy of the event, as `TestIdentityManagerObserver` keeps it. The
    /// observers of the C++ get the event by reference, so this is the value
    /// that the event has when the callback runs.
    fn to_event(&self) -> ChangeEvent;
}

/// `IdentityManager::Observer`. Every method does nothing by default. The
/// iOS-only methods are not ported.
pub trait Observer<C: AccountCapabilitiesApi> {
    /// `OnPrimaryAccountChanged`.
    fn on_primary_account_changed(&self, _event_details: &dyn PrimaryAccountChangeEvent) {}

    /// `OnRefreshTokenUpdatedForAccount`.
    fn on_refresh_token_updated_for_account(&self, _account_info: &CoreAccountInfo) {}

    /// `OnRefreshTokenRemovedForAccount`.
    fn on_refresh_token_removed_for_account(&self, _account_id: &CoreAccountId) {}

    /// `OnErrorStateOfRefreshTokenUpdatedForAccount`.
    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        _account_info: &CoreAccountInfo,
        _error: &GoogleServiceAuthError,
        _token_operation_source: SourceForRefreshTokenOperation,
    ) {
    }

    /// `OnRefreshTokensLoaded`.
    fn on_refresh_tokens_loaded(&self) {}

    /// `OnAccountsInCookieUpdated`.
    fn on_accounts_in_cookie_updated(
        &self,
        _accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        _error: &GoogleServiceAuthError,
    ) {
    }

    /// `OnAccountsCookieDeletedByUserAction`.
    fn on_accounts_cookie_deleted_by_user_action(&self) {}

    /// `OnEndBatchOfRefreshTokenStateChanges`.
    fn on_end_batch_of_refresh_token_state_changes(&self) {}

    /// `OnExtendedAccountInfoUpdated`.
    fn on_extended_account_info_updated(&self, _info: &AccountInfo<C>) {}

    /// `OnExtendedAccountInfoRemoved`.
    fn on_extended_account_info_removed(&self, _info: &AccountInfo<C>) {}

    /// `OnIdentityManagerShutdown`. The C++ method also gets the identity
    /// manager; the port does not pass it, since the observer has no way to
    /// name the generic type.
    fn on_identity_manager_shutdown(&self) {}
}

/// `IdentityManager::DiagnosticsObserver`.
pub trait DiagnosticsObserver {
    /// `OnAccessTokenRequested`.
    fn on_access_token_requested(
        &self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
    ) {
    }

    /// `OnAccessTokenRequestCompleted`.
    fn on_access_token_request_completed(
        &self,
        _account_id: &CoreAccountId,
        _consumer_id: &str,
        _scopes: &ScopeSet,
        _error: &GoogleServiceAuthError,
        _expiration_time: Time,
    ) {
    }

    /// `OnAccessTokenRemovedFromCache`.
    fn on_access_token_removed_from_cache(&self, _account_id: &CoreAccountId, _scopes: &ScopeSet) {}

    /// `OnRefreshTokenUpdatedForAccountFromSource`.
    fn on_refresh_token_updated_for_account_from_source(
        &self,
        _account_id: &CoreAccountId,
        _is_refresh_token_valid: bool,
        _source: &str,
    ) {
    }

    /// `OnRefreshTokenRemovedForAccountFromSource`.
    fn on_refresh_token_removed_for_account_from_source(
        &self,
        _account_id: &CoreAccountId,
        _source: &str,
    ) {
    }
}

/// The calls that the identity manager makes on `ProfileOAuth2TokenService`,
/// besides the ones of [`ProfileOAuth2TokenService`] that the access token
/// fetchers make.
pub trait TokenServiceForIdentityManager: ProfileOAuth2TokenService {
    /// `ProfileOAuth2TokenService::GetAccounts`.
    fn get_accounts(&self) -> Vec<CoreAccountId>;

    /// `ProfileOAuth2TokenService::AreAllCredentialsLoaded`.
    fn are_all_credentials_loaded(&self) -> bool;

    /// `ProfileOAuth2TokenService::GetAuthError`.
    fn get_auth_error(&self, account_id: &CoreAccountId) -> GoogleServiceAuthError;

    /// `ProfileOAuth2TokenService::InvalidateAccessToken`.
    fn invalidate_access_token(
        &self,
        account_id: &CoreAccountId,
        scopes: &ScopeSet,
        access_token: &str,
    );

    /// `ProfileOAuth2TokenService::GetWrappedBindingKey`. Empty when the
    /// account has no bound token.
    fn get_wrapped_binding_key(&self, account_id: &CoreAccountId) -> Vec<u8>;

    /// `ProfileOAuth2TokenService::IsRefreshTokenBoundToMtls`.
    fn is_refresh_token_bound_to_mtls(&self, account_id: &CoreAccountId) -> bool;

    /// `ProfileOAuth2TokenService::AllBoundTokensShareSameBindingKey`.
    fn all_bound_tokens_share_same_binding_key(&self) -> bool;

    /// `ProfileOAuth2TokenService::GenerateBindingKeyRegistrationToken`.
    /// Returns false when the request could not be started. The callback
    /// receives the result, or `None` on failure.
    fn generate_binding_key_registration_token(
        &self,
        supported_algorithms: &[SignatureKind],
        auth_code: &str,
        callback: Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>,
    ) -> bool;

    /// `ProfileOAuth2TokenService::RemoveAccessTokenDiagnosticsObserver`, called
    /// with the identity manager as the observer. The C++ constructor adds the
    /// identity manager as that observer. This port does not add it: the
    /// embedder that registered the observer removes it here, when the identity
    /// manager is shut down.
    fn remove_access_token_diagnostics_observer(&self);
}

/// The calls that the identity manager makes on `AccountTrackerService`.
pub trait AccountTrackerForIdentityManager {
    /// The capabilities that the accounts have.
    type Capabilities: AccountCapabilitiesApi;

    /// `AccountTrackerService::GetAccountInfo`.
    fn get_account_info(&self, account_id: &CoreAccountId) -> AccountInfo<Self::Capabilities>;

    /// `AccountTrackerService::FindAccountInfoByEmail`.
    fn find_account_info_by_email(&self, email: &str) -> AccountInfo<Self::Capabilities>;

    /// `AccountTrackerService::FindAccountInfoByGaiaId`.
    fn find_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> AccountInfo<Self::Capabilities>;

    /// `AccountTrackerService::PickAccountIdForAccount`.
    fn pick_account_id_for_account(&self, gaia_id: &GaiaId, email: &str) -> CoreAccountId;

    /// `AccountTrackerService::SetCapabilityOverride`.
    fn set_capability_override(
        &self,
        account_id: &CoreAccountId,
        capability_name: &str,
        override_value: Option<Tribool>,
    );
}

/// The calls that the identity manager makes on `AccountFetcherService`.
pub trait AccountFetcherForIdentityManager {
    /// `AccountFetcherService::OnNetworkInitialized`.
    fn on_network_initialized(&self);

    /// `AccountFetcherService::DestroyFetchers`. The C++ calls it only on
    /// Android, when an account is removed, so [`IdentityManager::on_account_removed`]
    /// does not call it. The embedder may call it itself.
    fn destroy_fetchers(&self, account_id: &CoreAccountId);

    /// `AccountFetcherService::PrepareForFetchingAccountCapabilities`.
    fn prepare_for_fetching_account_capabilities(&self);
}

/// The calls that the identity manager makes on `GaiaCookieManagerService`.
pub trait GaiaCookieManagerForIdentityManager {
    /// `GaiaCookieManagerService::InitCookieListener`.
    fn init_cookie_listener(&self);

    /// `GaiaCookieManagerService::ListAccounts`.
    fn list_accounts(&self) -> AccountsInCookieJarInfo;

    /// `GaiaCookieManagerService::GetCachedListAccounts`.
    fn get_cached_list_accounts(&self) -> AccountsInCookieJarInfo;
}

/// The calls that the identity manager makes on `PrimaryAccountManager`,
/// besides `HasPrimaryAccount` of [`PrimaryAccountManager`].
pub trait PrimaryAccountManagerForIdentityManager: PrimaryAccountManager {
    /// `PrimaryAccountManager::GetPrimaryAccountInfo`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;

    /// `PrimaryAccountManager::UpdatePrimaryAccountInfo`.
    fn update_primary_account_info(&self);
}

/// The calls that the identity manager makes on the signin client.
pub trait SigninClientForIdentityManager {
    /// `SigninClient::IsClearPrimaryAccountAllowed`.
    fn is_clear_primary_account_allowed(&self) -> bool;

    /// `SigninClient::GetOAuthConsumerFromId`.
    fn get_oauth_consumer_from_id(
        &self,
        oauth_consumer_id: OAuthConsumerId,
    ) -> Box<dyn OAuthConsumer>;

    /// `signin::GetOAuthConsumerForDynamicScopes`. That function is in
    /// `oauth_consumer_registry.cc`, which is in no slice, so the embedder
    /// supplies the consumer.
    fn get_oauth_consumer_for_dynamic_scopes(
        &self,
        oauth_consumer_id: OAuthConsumerId,
        scopes: &ScopeSet,
    ) -> Box<dyn OAuthConsumer>;
}

/// The internal services of one identity manager. The `IdentityManager` owns
/// them, as the C++ owns its `unique_ptr`s.
pub trait IdentityManagerServices {
    /// The capabilities of the accounts.
    type Capabilities: AccountCapabilitiesApi;
    /// The token service.
    type TokenService: TokenServiceForIdentityManager;
    /// The account tracker.
    type AccountTracker: AccountTrackerForIdentityManager<Capabilities = Self::Capabilities>;
    /// The account fetcher.
    type AccountFetcher: AccountFetcherForIdentityManager;
    /// The Gaia cookie manager.
    type CookieManager: GaiaCookieManagerForIdentityManager;
    /// The primary account manager.
    type PrimaryAccountManager: PrimaryAccountManagerForIdentityManager;
    /// The signin client.
    type SigninClient: SigninClientForIdentityManager;
    /// The diagnostics provider. The identity manager only hands it out.
    type DiagnosticsProvider: components_signin_s1::diagnostics_provider::DiagnosticsProvider;
    /// The primary account mutator, of `components-signin-s2`. The identity
    /// manager only hands it out.
    type PrimaryAccountMutator: components_signin_s2::primary_account_mutator::PrimaryAccountMutator;
    /// The accounts mutator, of `components-signin-s2`. The identity manager
    /// only hands it out.
    type AccountsMutator: components_signin_s2::accounts_mutator::AccountsMutator;
    /// The accounts cookie mutator, of `accounts_cookie_mutator.h`. That class
    /// has no crate, so the identity manager only hands it out.
    type AccountsCookieMutator;
    /// The device accounts synchronizer, of `device_accounts_synchronizer.h`.
    /// That class has no crate, so the identity manager only hands it out.
    type DeviceAccountsSynchronizer;

    /// The token service.
    fn token_service(&self) -> &Self::TokenService;
    /// The account tracker.
    fn account_tracker(&self) -> &Self::AccountTracker;
    /// The account fetcher.
    fn account_fetcher(&self) -> &Self::AccountFetcher;
    /// The Gaia cookie manager.
    fn cookie_manager(&self) -> &Self::CookieManager;
    /// The primary account manager.
    fn primary_account_manager(&self) -> &Self::PrimaryAccountManager;
    /// The signin client.
    fn signin_client(&self) -> &Self::SigninClient;
    /// The diagnostics provider.
    fn diagnostics_provider(&self) -> &Self::DiagnosticsProvider;
    /// The primary account mutator.
    fn primary_account_mutator(&self) -> &Self::PrimaryAccountMutator;
    /// The accounts mutator.
    fn accounts_mutator(&self) -> &Self::AccountsMutator;
    /// The accounts cookie mutator.
    fn accounts_cookie_mutator(&self) -> &Self::AccountsCookieMutator;
    /// The device accounts synchronizer.
    fn device_accounts_synchronizer(&self) -> &Self::DeviceAccountsSynchronizer;
}

/// The ChromeOS-only part of `InitParameters`: the account manager facade, which
/// `GetAccountManagerFacade` returns. The class `account_manager::AccountManagerFacade`
/// is in `components/account_manager_core/account_manager_facade.h`, which no
/// crate has. This port hands out the value that the embedder supplies, and
/// makes no call on it.
pub trait ChromeOsServices {
    /// `account_manager::AccountManagerFacade`.
    type AccountManagerFacade;

    /// `InitParameters::account_manager_facade`, or null when none was given.
    fn account_manager_facade(&self) -> Option<&Self::AccountManagerFacade>;
}

/// The `RegisterPrefs` functions of the internal services that the identity
/// manager registers. Those services are in `components/signin/internal`, which
/// is in no slice, so the embedder supplies these functions. The function
/// bodies of the C++ services are not ported here.
pub trait InternalServicePrefs {
    /// `PrimaryAccountManager::RegisterPrefs`.
    fn primary_account_manager_register_prefs(registry: &PrefRegistrySimple);

    /// `ProfileOAuth2TokenService::RegisterProfilePrefs`.
    fn token_service_register_profile_prefs(registry: &PrefRegistrySimple);

    /// `PrimaryAccountManager::RegisterProfilePrefs`.
    fn primary_account_manager_register_profile_prefs(registry: &PrefRegistrySimple);

    /// `AccountFetcherService::RegisterPrefs`.
    fn account_fetcher_register_prefs(registry: &PrefRegistrySimple);

    /// `AccountTrackerService::RegisterPrefs`.
    fn account_tracker_register_prefs(registry: &PrefRegistrySimple);

    /// `GaiaCookieManagerService::RegisterPrefs`.
    fn gaia_cookie_manager_register_prefs(registry: &PrefRegistrySimple);
}

/// `IdentityManager::RegisterLocalStatePrefs`, in the same order of calls.
pub fn register_local_state_prefs<P: InternalServicePrefs>(registry: &PrefRegistrySimple) {
    P::primary_account_manager_register_prefs(registry);
}

/// `IdentityManager::RegisterProfilePrefs`, in the same order of calls.
pub fn register_profile_prefs<P: InternalServicePrefs>(registry: &PrefRegistrySimple) {
    P::token_service_register_profile_prefs(registry);
    P::primary_account_manager_register_profile_prefs(registry);
    P::account_fetcher_register_prefs(registry);
    P::account_tracker_register_prefs(registry);
    P::gaia_cookie_manager_register_prefs(registry);
}

/// `signin::IdentityManager`.
///
/// The C++ class is observed through `ScopedObservation` and through the
/// callbacks of the services. In this port the embedder calls the `on_*`
/// methods for those events.
pub struct IdentityManager<S: IdentityManagerServices> {
    services: S,
    features: FeatureList,
    clock: Rc<dyn Clock>,
    observer_list: ObserverList<dyn Observer<S::Capabilities>>,
    diagnostics_observation_list: ObserverList<dyn DiagnosticsObserver>,
}

impl<S: IdentityManagerServices> IdentityManager<S> {
    /// The `IdentityManager(InitParameters&&)` constructor. `features` is the
    /// feature list that `kAvoidAutoTriggerListAccountsOnStale` is read from,
    /// and `clock` is used for the token fetchers.
    pub fn new(services: S, features: FeatureList, clock: Rc<dyn Clock>) -> Self {
        Self {
            services,
            features,
            clock,
            observer_list: ObserverList::default(),
            diagnostics_observation_list: ObserverList::default(),
        }
    }

    /// `IdentityManager::GetWeakPtr`. The C++ weak pointer is invalidated when
    /// the identity manager is destroyed, and so is this one: the embedder
    /// holds the `IdentityManager` in an `Rc`, and the weak pointer is the
    /// [`Weak`] of that `Rc`.
    pub fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(this)
    }

    /// `IdentityManager::Shutdown`. Notifies the observers, removes the
    /// identity manager from the token service's diagnostics observers, and
    /// releases the services.
    ///
    /// The C++ method keeps the object alive and resets its services in this
    /// order: diagnostics provider, identity mutator, account fetcher, cookie
    /// manager, primary account manager, token service, account tracker. Here
    /// the services are one value, which is dropped as a whole, in the field
    /// order of `S`. The method takes `self`, so no accessor can be called
    /// after the services are released, which the C++ leaves undefined.
    pub fn shutdown(self) {
        self.observer_list
            .notify(|observer| observer.on_identity_manager_shutdown());
        self.services
            .token_service()
            .remove_access_token_diagnostics_observer();
    }

    /// The services that this identity manager uses.
    pub fn services(&self) -> &S {
        &self.services
    }

    /// `IdentityManager::GetAccountManagerFacade`, which is ChromeOS only. The
    /// C++ returns the raw pointer of `InitParameters`, which may be null.
    pub fn get_account_manager_facade(
        &self,
    ) -> Option<&<S as ChromeOsServices>::AccountManagerFacade>
    where
        S: ChromeOsServices,
    {
        self.services.account_manager_facade()
    }

    /// `IdentityManager::AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        self.observer_list.add(observer);
    }

    /// `IdentityManager::RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        self.observer_list.remove(observer);
    }

    /// `IdentityManager::AddDiagnosticsObserver`.
    pub fn add_diagnostics_observer(&self, observer: &Rc<dyn DiagnosticsObserver>) {
        self.diagnostics_observation_list.add(observer);
    }

    /// `IdentityManager::RemoveDiagnosticsObserver`.
    pub fn remove_diagnostics_observer(&self, observer: &Rc<dyn DiagnosticsObserver>) {
        self.diagnostics_observation_list.remove(observer);
    }

    /// `IdentityManager::GetPrimaryAccountInfo`.
    pub fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo {
        self.services
            .primary_account_manager()
            .get_primary_account_info(consent)
    }

    /// `IdentityManager::GetPrimaryAccountId`.
    pub fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId {
        self.get_primary_account_info(consent).account_id
    }

    /// `IdentityManager::HasPrimaryAccount`.
    pub fn has_primary_account(&self, consent: ConsentLevel) -> bool {
        self.services
            .primary_account_manager()
            .has_primary_account(consent)
    }

    /// `IdentityManager::CreateAccessTokenFetcherWithDynamicScopesForAccount`.
    pub fn create_access_token_fetcher_with_dynamic_scopes_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        scopes: &ScopeSet,
        callback: TokenCallback,
        mode: Mode,
        token_source: Source,
    ) -> AccessTokenFetcher<'_, S::TokenService, S::PrimaryAccountManager> {
        let consumer = self
            .services
            .signin_client()
            .get_oauth_consumer_for_dynamic_scopes(oauth_consumer_id, scopes);
        AccessTokenFetcher::new(
            account_id,
            oauth_consumer_id,
            consumer.as_ref(),
            self.services.token_service(),
            self.services.primary_account_manager(),
            callback,
            mode,
            token_source,
            &self.features,
            Rc::clone(&self.clock),
        )
    }

    /// `IdentityManager::CreateAccessTokenFetcherForAccount`, without a URL
    /// loader factory.
    pub fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        mode: Mode,
        token_source: Source,
    ) -> AccessTokenFetcher<'_, S::TokenService, S::PrimaryAccountManager> {
        let consumer = self
            .services
            .signin_client()
            .get_oauth_consumer_from_id(oauth_consumer_id);
        AccessTokenFetcher::new(
            account_id,
            oauth_consumer_id,
            consumer.as_ref(),
            self.services.token_service(),
            self.services.primary_account_manager(),
            callback,
            mode,
            token_source,
            &self.features,
            Rc::clone(&self.clock),
        )
    }

    /// `IdentityManager::CreateAccessTokenFetcherForAccount` with a URL loader
    /// factory.
    pub fn create_access_token_fetcher_for_account_with_url_loader_factory(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        url_loader_factory: Rc<<S::TokenService as ProfileOAuth2TokenService>::UrlLoaderFactory>,
        callback: TokenCallback,
        mode: Mode,
    ) -> AccessTokenFetcher<'_, S::TokenService, S::PrimaryAccountManager> {
        let consumer = self
            .services
            .signin_client()
            .get_oauth_consumer_from_id(oauth_consumer_id);
        AccessTokenFetcher::new_with_url_loader_factory(
            account_id,
            oauth_consumer_id,
            consumer.as_ref(),
            self.services.token_service(),
            self.services.primary_account_manager(),
            url_loader_factory,
            callback,
            mode,
            Source::Profile,
            &self.features,
            Rc::clone(&self.clock),
        )
    }

    /// `IdentityManager::RemoveAccessTokenFromCache`.
    pub fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        access_token: &str,
    ) {
        if account_id.empty() || access_token.is_empty() {
            return;
        }
        let consumer = self
            .services
            .signin_client()
            .get_oauth_consumer_from_id(oauth_consumer_id);
        self.services.token_service().invalidate_access_token(
            account_id,
            consumer.get_scopes(),
            access_token,
        );
    }

    /// `IdentityManager::GetAccountsWithRefreshTokens`.
    pub fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.services
            .token_service()
            .get_accounts()
            .iter()
            .map(|account_id| {
                self.get_account_info_for_account_with_refresh_token(account_id)
                    .get_core_account_info()
                    .clone()
            })
            .collect()
    }

    /// `IdentityManager::GetExtendedAccountInfoForAccountsWithRefreshToken`.
    pub fn get_extended_account_info_for_accounts_with_refresh_token(
        &self,
    ) -> Vec<AccountInfo<S::Capabilities>> {
        self.services
            .token_service()
            .get_accounts()
            .iter()
            .map(|account_id| self.get_account_info_for_account_with_refresh_token(account_id))
            .collect()
    }

    /// `IdentityManager::HasPrimaryAccountWithRefreshToken`.
    pub fn has_primary_account_with_refresh_token(&self, consent_level: ConsentLevel) -> bool {
        self.has_account_with_refresh_token(&self.get_primary_account_id(consent_level))
    }

    /// `IdentityManager::HasAccountWithRefreshToken`.
    pub fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.services
            .token_service()
            .refresh_token_is_available(account_id)
    }

    /// `IdentityManager::AreRefreshTokensLoaded`.
    pub fn are_refresh_tokens_loaded(&self) -> bool {
        self.services.token_service().are_all_credentials_loaded()
    }

    /// `IdentityManager::HasAccountWithRefreshTokenInPersistentErrorState`.
    pub fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.get_error_state_of_refresh_token_for_account(account_id)
            .is_persistent_error()
    }

    /// `IdentityManager::GenerateBindingKeyRegistrationToken`.
    pub fn generate_binding_key_registration_token(
        &self,
        supported_algorithms: &[SignatureKind],
        auth_code: &str,
        callback: Box<dyn FnOnce(Option<BindingKeyRegistrationTokenResult>)>,
    ) -> bool {
        self.services
            .token_service()
            .generate_binding_key_registration_token(supported_algorithms, auth_code, callback)
    }

    /// `IdentityManager::HasAccountWithBoundRefreshToken`.
    pub fn has_account_with_bound_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        !self
            .services
            .token_service()
            .get_wrapped_binding_key(account_id)
            .is_empty()
    }

    /// `IdentityManager::HasAccountWithRefreshTokenBoundToMtls`.
    pub fn has_account_with_refresh_token_bound_to_mtls(&self, account_id: &CoreAccountId) -> bool {
        self.services
            .token_service()
            .is_refresh_token_bound_to_mtls(account_id)
    }

    /// `IdentityManager::AllBoundTokensShareSameBindingKey`.
    pub fn all_bound_tokens_share_same_binding_key(&self) -> bool {
        self.services
            .token_service()
            .all_bound_tokens_share_same_binding_key()
    }

    /// `IdentityManager::GetWrappedBindingKey`.
    ///
    /// # Panics
    ///
    /// Panics when the refresh tokens are not loaded yet, as the C++ `CHECK`.
    pub fn get_wrapped_binding_key(&self) -> Vec<u8> {
        assert!(
            self.are_refresh_tokens_loaded(),
            "GetWrappedBindingKey before the refresh tokens are loaded"
        );
        if self.has_primary_account(ConsentLevel::Signin) {
            let key = self
                .services
                .token_service()
                .get_wrapped_binding_key(&self.get_primary_account_id(ConsentLevel::Signin));
            if !key.is_empty() {
                return key;
            }
        }
        for account_id in self.services.token_service().get_accounts() {
            let key = self
                .services
                .token_service()
                .get_wrapped_binding_key(&account_id);
            if !key.is_empty() {
                return key;
            }
        }
        Vec::new()
    }

    /// `IdentityManager::GetErrorStateOfRefreshTokenForAccount`.
    pub fn get_error_state_of_refresh_token_for_account(
        &self,
        account_id: &CoreAccountId,
    ) -> GoogleServiceAuthError {
        self.services.token_service().get_auth_error(account_id)
    }

    /// `IdentityManager::FindExtendedAccountInfo`.
    pub fn find_extended_account_info(
        &self,
        account_info: &CoreAccountInfo,
    ) -> AccountInfo<S::Capabilities> {
        self.find_extended_account_info_by_account_id(&account_info.account_id)
    }

    /// `IdentityManager::FindExtendedAccountInfoByAccountId`.
    pub fn find_extended_account_info_by_account_id(
        &self,
        account_id: &CoreAccountId,
    ) -> AccountInfo<S::Capabilities> {
        self.services.account_tracker().get_account_info(account_id)
    }

    /// `IdentityManager::FindExtendedAccountInfoByEmailAddress`.
    pub fn find_extended_account_info_by_email_address(
        &self,
        email_address: &str,
    ) -> AccountInfo<S::Capabilities> {
        self.services
            .account_tracker()
            .find_account_info_by_email(email_address)
    }

    /// `IdentityManager::FindExtendedAccountInfoByGaiaId`.
    pub fn find_extended_account_info_by_gaia_id(
        &self,
        gaia_id: &GaiaId,
    ) -> AccountInfo<S::Capabilities> {
        self.services
            .account_tracker()
            .find_account_info_by_gaia_id(gaia_id)
    }

    /// `IdentityManager::GetAccountsInCookieJar`.
    pub fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        if self
            .features
            .is_enabled(&AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE)
        {
            self.services.cookie_manager().get_cached_list_accounts()
        } else {
            self.services.cookie_manager().list_accounts()
        }
    }

    /// `IdentityManager::GetCachedAccountsInCookieJar`.
    pub fn get_cached_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        self.services.cookie_manager().get_cached_list_accounts()
    }

    /// `IdentityManager::GetSessionIndexForPrimaryAccount`.
    pub fn get_session_index_for_primary_account(&self) -> Option<usize> {
        let primary_account_info = self.get_primary_account_info(ConsentLevel::Signin);
        if primary_account_info.gaia.empty() {
            return None;
        }
        let accounts_in_cookie_jar = self.get_accounts_in_cookie_jar();
        accounts_in_cookie_jar
            .get_all_accounts()
            .iter()
            .position(|account| account.gaia_id == primary_account_info.gaia)
    }

    /// `IdentityManager::SetCapabilityOverride`.
    pub fn set_capability_override(
        &self,
        account_id: &CoreAccountId,
        capability_name: &str,
        override_value: Option<Tribool>,
    ) {
        self.services.account_tracker().set_capability_override(
            account_id,
            capability_name,
            override_value,
        );
    }

    /// `IdentityManager::OnNetworkInitialized`.
    pub fn on_network_initialized(&self) {
        self.services.cookie_manager().init_cookie_listener();
        self.services.account_fetcher().on_network_initialized();
        if self
            .features
            .is_enabled(&AVOID_AUTO_TRIGGER_LIST_ACCOUNTS_ON_STALE)
        {
            let _ = self.services.cookie_manager().list_accounts();
        }
    }

    /// `IdentityManager::PickAccountIdForAccount`.
    pub fn pick_account_id_for_account(&self, gaia: &GaiaId, email: &str) -> CoreAccountId {
        self.services
            .account_tracker()
            .pick_account_id_for_account(gaia, email)
    }

    /// `IdentityManager::GetDiagnosticsProvider`.
    pub fn get_diagnostics_provider(&self) -> &S::DiagnosticsProvider {
        self.services.diagnostics_provider()
    }

    /// `IdentityManager::GetPrimaryAccountMutator`.
    pub fn get_primary_account_mutator(&self) -> &S::PrimaryAccountMutator {
        self.services.primary_account_mutator()
    }

    /// `IdentityManager::GetAccountsMutator`.
    pub fn get_accounts_mutator(&self) -> &S::AccountsMutator {
        self.services.accounts_mutator()
    }

    /// `IdentityManager::GetAccountsCookieMutator`.
    pub fn get_accounts_cookie_mutator(&self) -> &S::AccountsCookieMutator {
        self.services.accounts_cookie_mutator()
    }

    /// `IdentityManager::GetDeviceAccountsSynchronizer`.
    pub fn get_device_accounts_synchronizer(&self) -> &S::DeviceAccountsSynchronizer {
        self.services.device_accounts_synchronizer()
    }

    /// `IdentityManager::PrepareForAddingNewAccount`.
    pub fn prepare_for_adding_new_account(&self) {
        self.services
            .account_fetcher()
            .prepare_for_fetching_account_capabilities();
    }

    /// `IdentityManager::IsClearPrimaryAccountAllowed`.
    pub fn is_clear_primary_account_allowed(&self) -> bool {
        self.services
            .signin_client()
            .is_clear_primary_account_allowed()
    }

    /// `IdentityManager::FindExtendedPrimaryAccountInfo`.
    pub fn find_extended_primary_account_info(
        &self,
        consent_level: ConsentLevel,
    ) -> AccountInfo<S::Capabilities> {
        let account_id = self.get_primary_account_id(consent_level);
        self.services
            .account_tracker()
            .get_account_info(&account_id)
    }

    /// `IdentityManager::GetAccountInfoForAccountWithRefreshToken`.
    fn get_account_info_for_account_with_refresh_token(
        &self,
        account_id: &CoreAccountId,
    ) -> AccountInfo<S::Capabilities> {
        debug_assert!(self.has_account_with_refresh_token(account_id));
        let account_info = self.services.account_tracker().get_account_info(account_id);
        debug_assert!(!account_info.is_empty());
        account_info
    }

    /// `IdentityManager::OnPrimaryAccountChanged`.
    pub fn on_primary_account_changed(&self, event_details: &dyn PrimaryAccountChangeEvent) {
        let event_primary_account_id = event_details.current_primary_account_id();
        debug_assert_eq!(
            event_primary_account_id,
            self.get_primary_account_id(event_details.current_consent_level())
        );
        self.observer_list.notify(|observer| {
            observer.on_primary_account_changed(event_details);
            debug_assert_eq!(
                event_primary_account_id,
                self.get_primary_account_id(event_details.current_consent_level())
            );
        });
    }

    /// `IdentityManager::OnRefreshTokenAvailable`.
    pub fn on_refresh_token_available(&self, account_id: &CoreAccountId) {
        let account_info = self
            .get_account_info_for_account_with_refresh_token(account_id)
            .get_core_account_info()
            .clone();
        self.observer_list.notify(|observer| {
            observer.on_refresh_token_updated_for_account(&account_info);
        });
    }

    /// `IdentityManager::OnRefreshTokenRevoked`.
    pub fn on_refresh_token_revoked(&self, account_id: &CoreAccountId) {
        self.observer_list.notify(|observer| {
            observer.on_refresh_token_removed_for_account(account_id);
        });
    }

    /// `IdentityManager::OnRefreshTokensLoaded`.
    pub fn on_refresh_tokens_loaded(&self) {
        self.observer_list
            .notify(|observer| observer.on_refresh_tokens_loaded());
    }

    /// `IdentityManager::OnEndBatchChanges`.
    pub fn on_end_batch_changes(&self) {
        self.observer_list
            .notify(|observer| observer.on_end_batch_of_refresh_token_state_changes());
    }

    /// `IdentityManager::OnAuthErrorChanged`.
    pub fn on_auth_error_changed(
        &self,
        account_id: &CoreAccountId,
        auth_error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        let account_info = self
            .get_account_info_for_account_with_refresh_token(account_id)
            .get_core_account_info()
            .clone();
        self.observer_list.notify(|observer| {
            observer.on_error_state_of_refresh_token_updated_for_account(
                &account_info,
                auth_error,
                token_operation_source,
            );
        });
    }

    /// `IdentityManager::OnGaiaAccountsInCookieUpdated`.
    ///
    /// # Panics
    ///
    /// Panics when the freshness of the accounts does not match the error, as
    /// the C++ `CHECK`.
    pub fn on_gaia_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        let succeeded = error.state() == State::None;
        assert!(
            accounts_in_cookie_jar_info.are_accounts_fresh() == succeeded,
            "accounts freshness does not match the cookie update error"
        );
        self.observer_list.notify(|observer| {
            observer.on_accounts_in_cookie_updated(accounts_in_cookie_jar_info, error);
        });
    }

    /// `IdentityManager::OnGaiaCookieDeletedByUserAction`.
    pub fn on_gaia_cookie_deleted_by_user_action(&self) {
        self.observer_list
            .notify(|observer| observer.on_accounts_cookie_deleted_by_user_action());
    }

    /// `IdentityManager::OnAccessTokenRequested`.
    pub fn on_access_token_requested(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
    ) {
        self.diagnostics_observation_list.notify(|observer| {
            observer.on_access_token_requested(account_id, consumer_id, scopes);
        });
    }

    /// `IdentityManager::OnFetchAccessTokenComplete`.
    pub fn on_fetch_access_token_complete(
        &self,
        account_id: &CoreAccountId,
        consumer_id: &str,
        scopes: &ScopeSet,
        error: &GoogleServiceAuthError,
        expiration_time: Time,
    ) {
        self.diagnostics_observation_list.notify(|observer| {
            observer.on_access_token_request_completed(
                account_id,
                consumer_id,
                scopes,
                error,
                expiration_time,
            );
        });
    }

    /// `IdentityManager::OnAccessTokenRemoved`.
    pub fn on_access_token_removed(&self, account_id: &CoreAccountId, scopes: &ScopeSet) {
        self.diagnostics_observation_list.notify(|observer| {
            observer.on_access_token_removed_from_cache(account_id, scopes);
        });
    }

    /// `IdentityManager::OnRefreshTokenAvailableFromSource`.
    pub fn on_refresh_token_available_from_source(
        &self,
        account_id: &CoreAccountId,
        is_refresh_token_valid: bool,
        source: &str,
    ) {
        self.diagnostics_observation_list.notify(|observer| {
            observer.on_refresh_token_updated_for_account_from_source(
                account_id,
                is_refresh_token_valid,
                source,
            );
        });
    }

    /// `IdentityManager::OnRefreshTokenRevokedFromSource`.
    pub fn on_refresh_token_revoked_from_source(&self, account_id: &CoreAccountId, source: &str) {
        self.diagnostics_observation_list.notify(|observer| {
            observer.on_refresh_token_removed_for_account_from_source(account_id, source);
        });
    }

    /// `IdentityManager::OnAccountUpdated`: the account tracker reports an
    /// updated account.
    pub fn on_account_updated(&self, info: &AccountInfo<S::Capabilities>) {
        if self.has_primary_account(ConsentLevel::Signin)
            && self.get_primary_account_id(ConsentLevel::Signin) == *info.get_account_id()
        {
            self.services
                .primary_account_manager()
                .update_primary_account_info();
        }
        self.observer_list.notify(|observer| {
            observer.on_extended_account_info_updated(info);
        });
    }

    /// `IdentityManager::OnAccountRemoved`: the account tracker removed an
    /// account. The C++ calls `AccountFetcherService::DestroyFetchers` only on
    /// Android, so this port does not call it.
    pub fn on_account_removed(&self, info: &AccountInfo<S::Capabilities>) {
        self.observer_list.notify(|observer| {
            observer.on_extended_account_info_removed(info);
        });
    }
}
