// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/internal/identity_manager/diagnostics_provider_impl.h` and `.cc`.
//!
//! The C++ class reads two services. Here each service is a trait with the
//! calls that the provider makes, so the provider does not depend on the
//! identity manager, which no crate has yet.

use chromium_base::time::TimeDelta;

use crate::diagnostics_provider::DiagnosticsProvider;
use crate::load_credentials_state::LoadCredentialsState;

/// The part of `ProfileOAuth2TokenService` that the diagnostics provider reads.
pub trait ProfileOAuth2TokenServiceAccess {
    /// `GetDelegate()->load_credentials_state()`. `None` when there is no delegate.
    fn delegate_load_credentials_state(&self) -> Option<LoadCredentialsState>;
    /// `GetDelegateBackoffEntry()->GetTimeUntilRelease()`. `None` when there is
    /// no backoff entry, which is a valid state in C++.
    fn delegate_time_until_release(&self) -> Option<TimeDelta>;
}

/// The part of `GaiaCookieManagerService` that the diagnostics provider reads.
pub trait GaiaCookieManagerServiceAccess {
    /// `GetBackoffEntry()->GetTimeUntilRelease()`. `None` when there is no backoff entry.
    fn backoff_time_until_release(&self) -> Option<TimeDelta>;
}

/// `signin::DiagnosticsProviderImpl`.
pub struct DiagnosticsProviderImpl<'a, P, G> {
    gaia_cookie_manager_service: &'a G,
    profile_oauth2_token_service: &'a P,
}

impl<'a, P, G> DiagnosticsProviderImpl<'a, P, G> {
    /// `DiagnosticsProviderImpl(ProfileOAuth2TokenService*, GaiaCookieManagerService*)`.
    pub fn new(profile_oauth2_token_service: &'a P, gaia_cookie_manager_service: &'a G) -> Self {
        Self {
            gaia_cookie_manager_service,
            profile_oauth2_token_service,
        }
    }
}

impl<P, G> DiagnosticsProvider for DiagnosticsProviderImpl<'_, P, G>
where
    P: ProfileOAuth2TokenServiceAccess,
    G: GaiaCookieManagerServiceAccess,
{
    /// `GetDetailedStateOfLoadingOfRefreshTokens()`. Without a delegate, this
    /// panics in debug builds and returns `NotStarted` otherwise.
    fn get_detailed_state_of_loading_of_refresh_tokens(&self) -> LoadCredentialsState {
        let state = self
            .profile_oauth2_token_service
            .delegate_load_credentials_state();
        debug_assert!(state.is_some(), "the token service has no delegate");
        state.unwrap_or(LoadCredentialsState::NotStarted)
    }

    /// `GetDelayBeforeMakingAccessTokenRequests()`: zero when there is no backoff entry.
    fn get_delay_before_making_access_token_requests(&self) -> TimeDelta {
        self.profile_oauth2_token_service
            .delegate_time_until_release()
            .unwrap_or(TimeDelta::ZERO)
    }

    /// `GetDelayBeforeMakingCookieRequests()`. Without a backoff entry, this
    /// panics in debug builds and returns zero otherwise.
    fn get_delay_before_making_cookie_requests(&self) -> TimeDelta {
        let delay = self
            .gaia_cookie_manager_service
            .backoff_time_until_release();
        debug_assert!(delay.is_some(), "the cookie service has no backoff entry");
        delay.unwrap_or(TimeDelta::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// The email of the account, as in `diagnostics_provider_unittest.cc`.
    const ACCOUNT_EMAIL: &str = "user @gmail.com ";

    /// Stands in for `IdentityManager` and `IdentityTestEnvironment`. It holds
    /// the state that the C++ fixture reaches through the test environment.
    /// Both services read from it, so one fake implements both traits.
    struct FakeIdentityManager {
        load_state: LoadCredentialsState,
        accounts: RefCell<Vec<String>>,
        /// `None` until a persistent error is set: the C++ backoff entry is null.
        token_time_until_release: Cell<Option<TimeDelta>>,
        /// The C++ cookie backoff entry exists from the start.
        cookie_time_until_release: Cell<Option<TimeDelta>>,
    }

    impl FakeIdentityManager {
        /// The C++ fixture constructor: `WaitForRefreshTokensLoaded()`.
        fn new() -> Self {
            Self {
                load_state: LoadCredentialsState::FinishedWithSuccess,
                accounts: RefCell::new(Vec::new()),
                token_time_until_release: Cell::new(None),
                cookie_time_until_release: Cell::new(Some(TimeDelta::ZERO)),
            }
        }

        /// `IdentityTestEnvironment::MakeAccountAvailable()`.
        fn make_account_available(&self, email: &str) {
            self.accounts.borrow_mut().push(email.to_string());
        }

        /// `UpdatePersistentErrorOfRefreshTokenForAccount()`: the token backoff
        /// entry is created and its release time is in the future.
        fn update_persistent_error_of_refresh_token_for_account(&self, email: &str) {
            assert!(
                self.accounts.borrow().iter().any(|a| a == email),
                "the account must be available first"
            );
            self.token_time_until_release
                .set(Some(TimeDelta::from_secs(30)));
        }

        /// `AccountsCookieMutator::LogOutAllAccounts()`: the cookie requests
        /// are no longer backed off.
        fn log_out_all_accounts(&self) {
            self.cookie_time_until_release.set(Some(TimeDelta::ZERO));
        }

        /// `SimulateGaiaLogOutFailure()`: the cookie backoff release time is in the future.
        fn simulate_gaia_log_out_failure(&self) {
            self.cookie_time_until_release
                .set(Some(TimeDelta::from_secs(30)));
        }
    }

    impl ProfileOAuth2TokenServiceAccess for FakeIdentityManager {
        fn delegate_load_credentials_state(&self) -> Option<LoadCredentialsState> {
            Some(self.load_state)
        }
        fn delegate_time_until_release(&self) -> Option<TimeDelta> {
            self.token_time_until_release.get()
        }
    }

    impl GaiaCookieManagerServiceAccess for FakeIdentityManager {
        fn backoff_time_until_release(&self) -> Option<TimeDelta> {
            self.cookie_time_until_release.get()
        }
    }

    /// `DiagnosticsProviderTest`: the fixture gives the fake and the provider
    /// that reads from it.
    mod diagnostics_provider_test {
        use super::*;

        #[test]
        fn basic() {
            // Accessing the DiagnosticProvider should not crash.
            let identity = FakeIdentityManager::new();
            let provider = DiagnosticsProviderImpl::new(&identity, &identity);
            let _: &dyn DiagnosticsProvider = &provider;
        }

        #[test]
        fn get_detailed_state_of_loading_of_refresh_tokens() {
            let identity = FakeIdentityManager::new();
            let provider = DiagnosticsProviderImpl::new(&identity, &identity);
            assert_eq!(
                LoadCredentialsState::FinishedWithSuccess,
                provider.get_detailed_state_of_loading_of_refresh_tokens()
            );
        }

        #[test]
        fn get_delay_before_making_access_token_requests() {
            let zero = TimeDelta::ZERO;
            let identity = FakeIdentityManager::new();
            let provider = DiagnosticsProviderImpl::new(&identity, &identity);
            assert_eq!(
                zero,
                provider.get_delay_before_making_access_token_requests()
            );

            identity.make_account_available(ACCOUNT_EMAIL);
            identity.update_persistent_error_of_refresh_token_for_account(ACCOUNT_EMAIL);
            assert!(provider.get_delay_before_making_access_token_requests() > zero);
        }

        #[test]
        fn get_delay_before_making_cookie_requests() {
            let zero = TimeDelta::ZERO;
            let identity = FakeIdentityManager::new();
            let provider = DiagnosticsProviderImpl::new(&identity, &identity);

            identity.log_out_all_accounts();
            assert_eq!(zero, provider.get_delay_before_making_cookie_requests());

            identity.simulate_gaia_log_out_failure();
            assert!(provider.get_delay_before_making_cookie_requests() > zero);
        }
    }
}
