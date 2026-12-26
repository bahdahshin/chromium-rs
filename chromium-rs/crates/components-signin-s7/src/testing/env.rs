// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of the sign-in tests: an identity manager on the fake services
//! of [`super::fake`]. The helpers do what the helpers of
//! `components/signin/public/identity_manager/identity_test_utils.cc` and
//! `IdentityTestEnvironment` do for these tests, on the same fake state. The
//! events that the fake services queue are delivered to the identity manager
//! after the state is released, as the C++ observers run after the change.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::TestClock;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::primary_account_mutator::PrimaryAccountMutator;
use components_signin_s2::signin_metrics::{AccessPoint, ProfileSignout};
use components_signin_s5::account_info::AccountInfo;
use components_signin_s6::identity_manager::IdentityManager;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};

use super::fake::{Event, FakePrimaryMutator, FakeServices, SharedWorld, TestCapabilities, World};

/// `GetTestGaiaIdForEmail`: `"gaia_id_for_" + email`, with '@' replaced by '_'.
pub fn test_gaia_id_for_email(email: &str) -> GaiaId {
    GaiaId::new(format!("gaia_id_for_{email}").replace('@', "_"))
}

/// The identity manager of one test, with no account.
pub struct Env {
    world: SharedWorld,
    im: Rc<IdentityManager<FakeServices>>,
}

impl Env {
    /// The fixture constructor of `IdentityTestEnvironment`: no account, and
    /// the refresh tokens are loaded.
    pub fn new() -> Env {
        let world: SharedWorld = Rc::new(RefCell::new(World {
            all_credentials_loaded: true,
            ..World::default()
        }));
        let clock: Rc<dyn chromium_base::time::Clock> = Rc::new(TestClock::default());
        let im = Rc::new(IdentityManager::new(
            FakeServices::new(Rc::clone(&world)),
            FeatureList::default(),
            clock,
        ));
        Env { world, im }
    }

    /// The identity manager.
    pub fn im(&self) -> &IdentityManager<FakeServices> {
        &self.im
    }

    /// `AccountTrackerService::SeedAccountInfo` for `gaia_id` and `email`.
    pub fn seed_account(&self, gaia_id: &GaiaId, email: &str) -> CoreAccountId {
        self.world.borrow_mut().seed_account(gaia_id, email)
    }

    /// `MakeAccountAvailable(identity_manager, email)`: the account is seeded
    /// unless it is known, and it gets a valid refresh token.
    pub fn make_account_available(&self, email: &str) -> AccountInfo<TestCapabilities> {
        let account_id = self.seed_unknown_account(email);
        self.set_valid_refresh_token(&account_id);
        self.world.borrow().account_info(&account_id)
    }

    /// `MakePrimaryAccountAvailable(identity_manager, email, consent_level)`.
    pub fn make_primary_account_available(
        &self,
        email: &str,
        consent_level: ConsentLevel,
    ) -> AccountInfo<TestCapabilities> {
        let info = self.make_account_available(email);
        self.set_primary_account(email, consent_level);
        info
    }

    /// `SetPrimaryAccount(identity_manager, email, consent_level)`: the
    /// account must be known.
    pub fn set_primary_account(&self, email: &str, consent_level: ConsentLevel) {
        let account_id = self
            .world
            .borrow()
            .find_account_id_by_email(email)
            .expect("the account is known: use make_account_available first");
        {
            let mut mutator = FakePrimaryMutator::new(Rc::clone(&self.world));
            let _ = mutator.set_primary_account(
                &account_id,
                consent_level,
                AccessPoint::StartPage,
                None,
            );
        }
        self.flush();
    }

    /// `IdentityTestEnvironment::SetCookieAccounts`: the cookie jar lists
    /// these accounts, in this order, as signed in and valid.
    pub fn set_cookie_accounts(&self, accounts: &[(String, GaiaId)]) {
        let listed: Vec<ListedAccount> = accounts
            .iter()
            .map(|(email, gaia_id)| ListedAccount {
                id: CoreAccountId::from_gaia_id(gaia_id),
                email: email.clone(),
                gaia_id: gaia_id.clone(),
                raw_email: email.clone(),
                ..ListedAccount::default()
            })
            .collect();
        self.world.borrow_mut().cookie_accounts = listed;
    }

    /// `GetPrimaryAccountMutator()->RemovePrimaryAccountButKeepTokens(source)`
    /// for `kSignoutForAccountSwitching`. Returns whether the primary account
    /// was removed.
    pub fn remove_primary_account_but_keep_tokens(&self) -> bool {
        let removed = {
            let mut mutator = FakePrimaryMutator::new(Rc::clone(&self.world));
            mutator
                .remove_primary_account_but_keep_tokens(ProfileSignout::SignoutForAccountSwitching)
        };
        self.flush();
        removed
    }

    /// `ClearPrimaryAccount(identity_manager)`: the C++ calls
    /// `ClearPrimaryAccount` of the mutator, which signs out with
    /// `kRemoveAllAccounts`. So the primary account and the refresh token of
    /// every account are removed, and the observers are told of each change.
    pub fn clear_primary_account(&self) {
        if !self.im.has_primary_account(ConsentLevel::Signin) {
            return;
        }
        {
            let mut mutator = FakePrimaryMutator::new(Rc::clone(&self.world));
            let _ = mutator.clear_primary_account(ProfileSignout::ForceSignoutAlwaysAllowedForTest);
        }
        self.flush();
        let account_ids: Vec<CoreAccountId> = self.world.borrow().tokens.keys().cloned().collect();
        for account_id in account_ids {
            self.remove_refresh_token_for_account(&account_id);
        }
    }

    /// `SetRefreshTokenForPrimaryAccount(identity_manager)`.
    pub fn set_refresh_token_for_primary_account(&self) {
        let account_id = self.im.get_primary_account_id(ConsentLevel::Signin);
        self.set_valid_refresh_token(&account_id);
    }

    /// `SetInvalidRefreshTokenForPrimaryAccount(identity_manager)`. The C++
    /// helper updates the token with `kInvalidRefreshToken`, and the token
    /// service then reports `INVALID_GAIA_CREDENTIALS`.
    pub fn set_invalid_refresh_token_for_primary_account(&self) {
        let account_id = self.im.get_primary_account_id(ConsentLevel::Signin);
        self.set_error_for_account(
            &account_id,
            GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
                InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
            ),
        );
    }

    /// `RemoveRefreshTokenForAccount(identity_manager, account_id)`.
    pub fn remove_refresh_token_for_account(&self, account_id: &CoreAccountId) {
        if !self.im.has_account_with_refresh_token(account_id) {
            return;
        }
        {
            let mut world = self.world.borrow_mut();
            world.tokens.remove(account_id);
            world
                .events
                .push(Event::RefreshTokenRevoked(account_id.clone()));
        }
        self.flush();
    }

    /// Seeds the account with the test Gaia id of `email`, unless it is known.
    fn seed_unknown_account(&self, email: &str) -> CoreAccountId {
        let known = self.world.borrow().find_account_id_by_email(email);
        match known {
            Some(account_id) => account_id,
            None => self.seed_account(&test_gaia_id_for_email(email), email),
        }
    }

    /// `SetRefreshTokenForAccount`: a valid token, which clears any error.
    fn set_valid_refresh_token(&self, account_id: &CoreAccountId) {
        self.set_error_for_account(account_id, GoogleServiceAuthError::auth_error_none());
    }

    /// Stores the token of `account_id` with `error` as its state, then tells
    /// the identity manager, as the token service does.
    fn set_error_for_account(&self, account_id: &CoreAccountId, error: GoogleServiceAuthError) {
        {
            let mut world = self.world.borrow_mut();
            let binding = world
                .tokens
                .get(account_id)
                .map(|token| token.binding.clone())
                .unwrap_or_default();
            world.tokens.insert(
                account_id.clone(),
                super::fake::TokenRecord {
                    binding,
                    error: error.clone(),
                },
            );
            world
                .events
                .push(Event::RefreshTokenAvailable(account_id.clone()));
            world
                .events
                .push(Event::AuthErrorChanged(account_id.clone(), error));
        }
        self.flush();
    }

    /// Delivers the queued events to the identity manager. The state is not
    /// borrowed while the identity manager runs, since it calls back into the
    /// services.
    fn flush(&self) {
        loop {
            let events = std::mem::take(&mut self.world.borrow_mut().events);
            if events.is_empty() {
                break;
            }
            for event in events {
                match event {
                    Event::PrimaryChanged(change) => self.im.on_primary_account_changed(&change),
                    Event::RefreshTokenAvailable(account_id) => {
                        self.im.on_refresh_token_available(&account_id);
                    }
                    Event::RefreshTokenRevoked(account_id) => {
                        self.im.on_refresh_token_revoked(&account_id);
                    }
                    Event::AuthErrorChanged(account_id, error) => {
                        self.im.on_auth_error_changed(
                            &account_id,
                            &error,
                            components_signin_s2::signin_metrics::SourceForRefreshTokenOperation::Unknown,
                        );
                    }
                    Event::AccessTokenRemoved(account_id, scopes) => {
                        self.im.on_access_token_removed(&account_id, &scopes);
                    }
                }
            }
        }
    }
}
