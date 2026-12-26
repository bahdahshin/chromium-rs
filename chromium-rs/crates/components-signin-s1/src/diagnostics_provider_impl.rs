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
    /// `GetDetailedStateOfLoadingOfRefreshTokens()`. The C++ dereferences the
    /// delegate after a `DCHECK`. Without a delegate, this returns
    /// `NotStarted` in release builds.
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

    /// `GetDelayBeforeMakingCookieRequests()`. The C++ dereferences the backoff
    /// entry after a `DCHECK`. Without an entry, this returns zero in release builds.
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
    use super::*;

    /// Fake token service. The values are the ones the test sets.
    struct FakeTokenService {
        state: Option<LoadCredentialsState>,
        delay: Option<TimeDelta>,
    }

    impl ProfileOAuth2TokenServiceAccess for FakeTokenService {
        fn delegate_load_credentials_state(&self) -> Option<LoadCredentialsState> {
            self.state
        }
        fn delegate_time_until_release(&self) -> Option<TimeDelta> {
            self.delay
        }
    }

    struct FakeCookieService {
        delay: Option<TimeDelta>,
    }

    impl GaiaCookieManagerServiceAccess for FakeCookieService {
        fn backoff_time_until_release(&self) -> Option<TimeDelta> {
            self.delay
        }
    }

    #[test]
    fn access_token_delay_is_zero_without_backoff_entry() {
        let token = FakeTokenService {
            state: Some(LoadCredentialsState::FinishedWithSuccess),
            delay: None,
        };
        let cookie = FakeCookieService { delay: None };
        let provider = DiagnosticsProviderImpl::new(&token, &cookie);
        assert_eq!(
            provider.get_delay_before_making_access_token_requests(),
            TimeDelta::ZERO
        );
    }

    #[test]
    fn access_token_delay_is_time_until_release() {
        let token = FakeTokenService {
            state: None,
            delay: Some(TimeDelta::from_secs(30)),
        };
        let cookie = FakeCookieService { delay: None };
        let provider = DiagnosticsProviderImpl::new(&token, &cookie);
        assert_eq!(
            provider.get_delay_before_making_access_token_requests(),
            TimeDelta::from_secs(30)
        );
    }

    #[test]
    fn cookie_delay_is_time_until_release() {
        let token = FakeTokenService {
            state: None,
            delay: None,
        };
        let cookie = FakeCookieService {
            delay: Some(TimeDelta::from_millis(1500)),
        };
        let provider = DiagnosticsProviderImpl::new(&token, &cookie);
        assert_eq!(
            provider.get_delay_before_making_cookie_requests(),
            TimeDelta::from_millis(1500)
        );
    }

    #[test]
    fn cookie_delay_is_zero_when_release_time_has_passed() {
        let token = FakeTokenService {
            state: None,
            delay: None,
        };
        let cookie = FakeCookieService {
            delay: Some(TimeDelta::ZERO),
        };
        let provider = DiagnosticsProviderImpl::new(&token, &cookie);
        assert_eq!(
            provider.get_delay_before_making_cookie_requests(),
            TimeDelta::ZERO
        );
    }

    #[test]
    fn loading_state_is_passed_through() {
        let cookie = FakeCookieService { delay: None };
        for state in [
            LoadCredentialsState::FinishedWithSuccess,
            LoadCredentialsState::FinishedWithDbErrors,
            LoadCredentialsState::InProgress,
        ] {
            let token = FakeTokenService {
                state: Some(state),
                delay: None,
            };
            let provider = DiagnosticsProviderImpl::new(&token, &cookie);
            assert_eq!(
                provider.get_detailed_state_of_loading_of_refresh_tokens(),
                state
            );
        }
    }
}
