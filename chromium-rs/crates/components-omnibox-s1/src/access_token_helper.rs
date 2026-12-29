// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/access_token_helper.h` and `.cc`.
//!
//! Differences from the C++:
//! - `signin::IdentityManager*` is `Option<Rc<I>>`, where `I` implements
//!   [`TokenIdentityManager`]. The identity manager itself is not in a crate, so
//!   its calls are taken as traits. `HasPrimaryAccount()` is
//!   [`TokenIdentityManager::has_primary_account`].
//! - The task runner of `base::SequencedTaskRunner::GetCurrentDefault()` is the
//!   [`TaskQueue`] that the caller passes in. Callbacks are posted to it.
//! - The UMA histograms are recorded in the [`Histograms`] that the caller passes
//!   in.
//! - `base::Time`-based timing is not in this file. The token fetcher reads the
//!   [`Clock`] that is passed in.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    IdentityManagerForPrimaryFetcher, Mode, PrimaryAccountAccessTokenFetcher,
};
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// `OptimizationGuideAccessTokenResult`: the various results of an access token
/// request.
///
/// Keep in sync with `OptimizationGuideAccessTokenResult` in enums.xml.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OptimizationGuideAccessTokenResult {
    #[default]
    Unknown = 0,
    /// The access token was received successfully.
    Success = 1,
    /// User was not signed in.
    UserNotSignedIn = 2,
    /// Failed with a transient error.
    TransientError = 3,
    /// Failed with a persistent error.
    PersistentError = 4,
}

impl OptimizationGuideAccessTokenResult {
    /// `kMaxValue`. Add new values above the other values.
    pub const MAX_VALUE: Self = Self::PersistentError;
}

/// `AccessTokenReceivedCallback`: `base::OnceCallback<void(const std::string&)>`.
pub type AccessTokenReceivedCallback = Box<dyn FnOnce(&str)>;

/// `kOptimizationGuideAccessTokenResultHistogram`: the name of the histogram of
/// the results.
const ACCESS_TOKEN_RESULT_HISTOGRAM: &str = "OptimizationGuide.AccessTokenHelper.Result";

/// The part of `signin::IdentityManager` that the token request uses.
pub trait TokenIdentityManager: IdentityManagerForPrimaryFetcher {
    /// `IdentityManager::HasPrimaryAccount(consent_level)`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;
}

/// `RecordAccessTokenResultHistogram`.
fn record_access_token_result_histogram(
    histograms: &Histograms,
    result: OptimizationGuideAccessTokenResult,
) {
    histograms.record(ACCESS_TOKEN_RESULT_HISTOGRAM, result as i64);
}

/// `OnAccessTokenRequestCompleted`: invoked when the access token is ready.
fn on_access_token_request_completed(
    callback: AccessTokenReceivedCallback,
    histograms: &Histograms,
    error: &GoogleServiceAuthError,
    access_token_info: &AccessTokenInfo,
) {
    debug_assert_eq!(
        access_token_info.token.is_empty(),
        error.state() != State::None
    );
    callback(&access_token_info.token);
    if error.state() == State::None {
        record_access_token_result_histogram(
            histograms,
            OptimizationGuideAccessTokenResult::Success,
        );
    } else if error.is_transient_error() {
        record_access_token_result_histogram(
            histograms,
            OptimizationGuideAccessTokenResult::TransientError,
        );
    } else {
        record_access_token_result_histogram(
            histograms,
            OptimizationGuideAccessTokenResult::PersistentError,
        );
    }
}

/// `HandleTokenRequestFlow()`: handles the token request flow and invokes
/// `callback` asynchronously on completion.
///
/// `require_token` says whether a token is needed. When it is not, `callback` is
/// posted at once with an empty token. Otherwise the access token is requested
/// from `identity_manager` for the primary account, with the consent level
/// `ConsentLevel::Signin`, and `callback` is invoked when the request ends.
/// The request status is recorded in `histograms`.
pub fn handle_token_request_flow<I: TokenIdentityManager>(
    require_token: bool,
    identity_manager: Option<Rc<I>>,
    oauth_consumer_id: OAuthConsumerId,
    callback: AccessTokenReceivedCallback,
    task_queue: &TaskQueue,
    histograms: &Histograms,
    clock: Rc<dyn Clock>,
) {
    if !require_token {
        task_queue.post(move || callback(""));
        return;
    }

    let Some(identity_manager) = identity_manager else {
        record_access_token_result_histogram(
            histograms,
            OptimizationGuideAccessTokenResult::UserNotSignedIn,
        );
        task_queue.post(move || callback(""));
        return;
    };

    if !identity_manager.has_primary_account(ConsentLevel::Signin) {
        record_access_token_result_histogram(
            histograms,
            OptimizationGuideAccessTokenResult::UserNotSignedIn,
        );
        task_queue.post(move || callback(""));
        return;
    }

    // The fetcher is shared, so that the callback keeps it alive until the token
    // request has completed, as the C++ callback owns the unique_ptr.
    let access_token_fetcher = Rc::new(PrimaryAccountAccessTokenFetcher::new(
        oauth_consumer_id,
        identity_manager,
        Mode::Immediate,
        ConsentLevel::Signin,
        clock,
    ));
    let owner = Rc::clone(&access_token_fetcher);
    let histograms = histograms.clone();
    let token_callback: TokenCallback = Box::new(move |error, access_token_info| {
        let _owner = owner;
        on_access_token_request_completed(callback, &histograms, &error, &access_token_info);
    });
    access_token_fetcher.start(token_callback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::TestClock;
    use chromium_base::time::TimeTicks;
    use components_signin_s6::primary_account_access_token_fetcher::AccessTokenFetcherHandle;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;

    /// An identity manager with no accounts. The tests only use the paths that
    /// do not start a token fetch.
    struct SignedOutIdentityManager {
        fetches: Cell<usize>,
    }

    impl IdentityManagerForPrimaryFetcher for SignedOutIdentityManager {
        fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
            CoreAccountId::default()
        }

        fn has_account_with_refresh_token(&self, _account_id: &CoreAccountId) -> bool {
            false
        }

        fn create_access_token_fetcher_for_account(
            &self,
            _account_id: &CoreAccountId,
            _oauth_consumer_id: OAuthConsumerId,
            _callback: TokenCallback,
            _mode: components_signin_s5::access_token_fetcher::Mode,
        ) -> Box<dyn AccessTokenFetcherHandle> {
            self.fetches.set(self.fetches.get() + 1);
            struct NoOp;
            impl AccessTokenFetcherHandle for NoOp {
                fn set_fetch_start_time(&mut self, _fetch_start_time: TimeTicks) {}
            }
            Box::new(NoOp)
        }
    }

    impl TokenIdentityManager for SignedOutIdentityManager {
        fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
            false
        }
    }

    fn consumer() -> OAuthConsumerId {
        OAuthConsumerId::MAX_VALUE
    }

    #[test]
    fn max_value_is_the_last_result() {
        assert_eq!(
            OptimizationGuideAccessTokenResult::PersistentError,
            OptimizationGuideAccessTokenResult::MAX_VALUE
        );
    }

    #[test]
    fn token_not_required_posts_an_empty_token() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let received = Rc::new(RefCell::new(None::<String>));
        let sink = Rc::clone(&received);
        handle_token_request_flow::<SignedOutIdentityManager>(
            false,
            None,
            consumer(),
            Box::new(move |token| *sink.borrow_mut() = Some(token.to_owned())),
            &queue,
            &histograms,
            Rc::new(TestClock::default()),
        );
        // The callback is posted, not run here.
        assert_eq!(None, *received.borrow());
        queue.run_until_idle();
        assert_eq!(Some(String::new()), *received.borrow());
        assert!(histograms.samples(ACCESS_TOKEN_RESULT_HISTOGRAM).is_empty());
    }

    #[test]
    fn missing_identity_manager_records_user_not_signed_in() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let received = Rc::new(RefCell::new(None::<String>));
        let sink = Rc::clone(&received);
        handle_token_request_flow::<SignedOutIdentityManager>(
            true,
            None,
            consumer(),
            Box::new(move |token| *sink.borrow_mut() = Some(token.to_owned())),
            &queue,
            &histograms,
            Rc::new(TestClock::default()),
        );
        queue.run_until_idle();
        assert_eq!(Some(String::new()), *received.borrow());
        assert_eq!(
            vec![OptimizationGuideAccessTokenResult::UserNotSignedIn as i64],
            histograms.samples(ACCESS_TOKEN_RESULT_HISTOGRAM)
        );
    }

    #[test]
    fn signed_out_user_records_user_not_signed_in_without_a_fetch() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let identity_manager = Rc::new(SignedOutIdentityManager {
            fetches: Cell::new(0),
        });
        let received = Rc::new(RefCell::new(None::<String>));
        let sink = Rc::clone(&received);
        handle_token_request_flow(
            true,
            Some(Rc::clone(&identity_manager)),
            consumer(),
            Box::new(move |token| *sink.borrow_mut() = Some(token.to_owned())),
            &queue,
            &histograms,
            Rc::new(TestClock::default()),
        );
        queue.run_until_idle();
        assert_eq!(Some(String::new()), *received.borrow());
        assert_eq!(0, identity_manager.fetches.get());
        assert_eq!(
            vec![OptimizationGuideAccessTokenResult::UserNotSignedIn as i64],
            histograms.samples(ACCESS_TOKEN_RESULT_HISTOGRAM)
        );
    }
}
