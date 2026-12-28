// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_access_token_fetcher.{h,cc}`.
//!
//! The C++ class asks `signin::IdentityManager` for an OAuth2 token. The
//! identity manager answers later, through a callback. Here the identity
//! manager is the trait [`PaymentsIdentityManager`]:
//!
//! - [`PaymentsIdentityManager::start_access_token_fetch`] starts a fetch and
//!   returns at once. The owner of the fetcher calls
//!   [`PaymentsAccessTokenFetcher::access_token_fetch_finished`] with the
//!   result, and passes the `FetchId` that it was given.
//! - A fetch that was replaced by a newer one (`invalidate_old`) is dropped
//!   by the C++ when the new fetch starts, so its result is ignored here too.
//!
//! The C++ reads `base::FeatureList::IsEnabled` globally. This port takes the
//! `FeatureList` as an argument.

use chromium_base::feature::FeatureList;
use components_autofill_s3::autofill_payments_features::AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX;
use components_signin_s1::access_token_info::AccessTokenInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// The id of one token fetch. A new fetch gets a new id.
pub type FetchId = u64;

/// `FinishCallback`: receives the token, or the error of the fetch.
pub type FinishCallback = Box<dyn FnOnce(Result<String, GoogleServiceAuthError>)>;

/// The part of `signin::IdentityManager` that the payments requests use.
pub trait PaymentsIdentityManager {
    /// `GetPrimaryAccountInfo(ConsentLevel::kSignin).account_id`.
    fn primary_account_id(&self) -> CoreAccountId;

    /// `RemoveAccessTokenFromCache` for the Autofill payments consumer.
    fn remove_access_token_from_cache(&mut self, account_id: &CoreAccountId, access_token: &str);

    /// `CreateAccessTokenFetcherForAccount` in immediate mode. The result is
    /// reported later with `access_token_fetch_finished`, using `fetch_id`.
    fn start_access_token_fetch(&mut self, account_id: &CoreAccountId, fetch_id: FetchId);
}

/// `PaymentsAccessTokenFetcher`.
#[derive(Default)]
pub struct PaymentsAccessTokenFetcher {
    /// True while a fetch is in flight (`token_fetcher_` is set in C++).
    fetch_in_flight: Option<FetchId>,
    /// The id given to the next fetch.
    next_fetch_id: FetchId,
    /// The callback of the fetch in flight.
    callback: Option<FinishCallback>,
    /// The access token, or empty if not fetched.
    access_token: String,
}

impl PaymentsAccessTokenFetcher {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetAccessToken`. Returns the cached token at once if there is one, and
    /// the flag is off. Otherwise starts a fetch, and `callback` runs when the
    /// fetch finishes. A call while a fetch is in flight (and `invalidate_old`
    /// is false) returns without running `callback`, as the C++ does.
    pub fn get_access_token(
        &mut self,
        identity_manager: &mut dyn PaymentsIdentityManager,
        features: &FeatureList,
        invalidate_old: bool,
        callback: FinishCallback,
    ) {
        if !invalidate_old {
            if self.fetch_in_flight.is_some() {
                // We're still waiting for the last request to come back.
                return;
            }
            if !self.access_token.is_empty()
                && !features.is_enabled(&AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX)
            {
                // If there is an access_token ready for use, return it directly.
                callback(Ok(self.access_token.clone()));
                return;
            }
        }

        // Otherwise starts fetching a new access token.
        let account_id = identity_manager.primary_account_id();

        // Invalidate old token before fetching, if necessary.
        if invalidate_old && !self.access_token.is_empty() {
            identity_manager.remove_access_token_from_cache(&account_id, &self.access_token);
        }

        self.access_token.clear();
        self.callback = Some(callback);
        let fetch_id = self.next_fetch_id;
        self.next_fetch_id = self.next_fetch_id.wrapping_add(1);
        self.fetch_in_flight = Some(fetch_id);
        identity_manager.start_access_token_fetch(&account_id, fetch_id);
    }

    /// `AccessTokenFetchFinished`. The owner calls this with the result of the
    /// fetch that `start_access_token_fetch` got `fetch_id` for. A result for
    /// a fetch that is no longer current is ignored.
    pub fn access_token_fetch_finished(
        &mut self,
        fetch_id: FetchId,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        if self.fetch_in_flight != Some(fetch_id) {
            return;
        }
        self.fetch_in_flight = None;
        let Some(callback) = self.callback.take() else {
            return;
        };
        if error.state() != google_apis_gaia_s1::google_service_auth_error::State::None {
            callback(Err(error));
        } else {
            self.access_token = access_token_info.token.clone();
            callback(Ok(access_token_info.token));
        }
    }

    /// `set_access_token_for_testing`.
    pub fn set_access_token_for_testing(&mut self, access_token: &str) {
        self.access_token = access_token.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_base_s2::net_error_list::ERR_TIMED_OUT;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A fake identity manager that records what the fetcher asks for.
    #[derive(Default)]
    struct FakeIdentityManager {
        started: Vec<FetchId>,
        removed_from_cache: Vec<String>,
    }

    impl PaymentsIdentityManager for FakeIdentityManager {
        fn primary_account_id(&self) -> CoreAccountId {
            CoreAccountId::from_email("example@gmail.com")
        }

        fn remove_access_token_from_cache(
            &mut self,
            _account_id: &CoreAccountId,
            access_token: &str,
        ) {
            self.removed_from_cache.push(access_token.to_owned());
        }

        fn start_access_token_fetch(&mut self, _account_id: &CoreAccountId, fetch_id: FetchId) {
            self.started.push(fetch_id);
        }
    }

    type Results = Rc<RefCell<Vec<Result<String, GoogleServiceAuthError>>>>;

    fn recording_callback(results: &Results) -> FinishCallback {
        let results = Rc::clone(results);
        Box::new(move |result| results.borrow_mut().push(result))
    }

    fn token_info(token: &str) -> AccessTokenInfo {
        AccessTokenInfo::new(token.to_owned(), Time::UNIX_EPOCH, String::new())
    }

    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX, true);
        features
    }

    #[test]
    fn abort_if_request_pending() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        assert_eq!(identity.started.len(), 1);
        assert!(results.borrow().is_empty());
        let fetch_id = identity.started[0];
        fetcher.access_token_fetch_finished(
            fetch_id,
            GoogleServiceAuthError::default(),
            token_info("token"),
        );
        assert_eq!(*results.borrow(), vec![Ok("token".to_owned())]);
    }

    #[test]
    fn subsequent_token_fetch() {
        let mut identity = FakeIdentityManager::default();
        let features = enabled_features();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let first = identity.started[0];
        fetcher.access_token_fetch_finished(
            first,
            GoogleServiceAuthError::default(),
            token_info("token"),
        );
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        assert_eq!(identity.started.len(), 2);
        let second = identity.started[1];
        fetcher.access_token_fetch_finished(
            second,
            GoogleServiceAuthError::default(),
            token_info("other_token"),
        );
        assert_eq!(
            *results.borrow(),
            vec![Ok("token".to_owned()), Ok("other_token".to_owned())]
        );
        assert!(identity.removed_from_cache.is_empty());
    }

    #[test]
    fn subsequent_token_fetch_flag_disabled_uses_cached_token() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let first = identity.started[0];
        fetcher.access_token_fetch_finished(
            first,
            GoogleServiceAuthError::default(),
            token_info("token"),
        );
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        assert_eq!(identity.started.len(), 1);
        assert_eq!(
            *results.borrow(),
            vec![Ok("token".to_owned()), Ok("token".to_owned())]
        );
        assert!(identity.removed_from_cache.is_empty());
    }

    #[test]
    fn fetch_token_succeeded() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let fetch_id = identity.started[0];
        fetcher.access_token_fetch_finished(
            fetch_id,
            GoogleServiceAuthError::default(),
            token_info("token"),
        );
        assert_eq!(*results.borrow(), vec![Ok("token".to_owned())]);
    }

    #[test]
    fn fetch_token_succeeded_invalidate_old() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let first = identity.started[0];
        fetcher.access_token_fetch_finished(
            first,
            GoogleServiceAuthError::default(),
            token_info("token"),
        );
        assert!(identity.removed_from_cache.is_empty());
        fetcher.get_access_token(&mut identity, &features, true, recording_callback(&results));
        assert_eq!(identity.removed_from_cache, vec!["token".to_owned()]);
        let second = identity.started[1];
        fetcher.access_token_fetch_finished(
            second,
            GoogleServiceAuthError::default(),
            token_info("other_token"),
        );
        assert_eq!(
            *results.borrow(),
            vec![Ok("token".to_owned()), Ok("other_token".to_owned())]
        );
    }

    #[test]
    fn fetch_token_failed() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let error = GoogleServiceAuthError::from_connection_error(ERR_TIMED_OUT);
        let fetch_id = identity.started[0];
        fetcher.access_token_fetch_finished(fetch_id, error.clone(), token_info(""));
        assert_eq!(*results.borrow(), vec![Err(error)]);
    }

    #[test]
    fn replaced_fetch_result_is_ignored() {
        let mut identity = FakeIdentityManager::default();
        let features = FeatureList::default();
        let results = Results::default();
        let mut fetcher = PaymentsAccessTokenFetcher::new();
        fetcher.get_access_token(
            &mut identity,
            &features,
            false,
            recording_callback(&results),
        );
        let old = identity.started[0];
        fetcher.get_access_token(&mut identity, &features, true, recording_callback(&results));
        fetcher.access_token_fetch_finished(
            old,
            GoogleServiceAuthError::default(),
            token_info("stale"),
        );
        assert!(results.borrow().is_empty());
    }
}
