// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/oauth_token_fetcher.{h,cc}`,
//! with the `TokenFetcher` interface of `token_fetcher.h` and the
//! `TokenDataWrapper` of `token_data_wrapper.h`.
//!
//! [`OAuthTokenFetcher`] fetches an OAuth access token for the primary account.
//! A failure that may go away (a connection failure or an unavailable
//! service) is retried twice, with a backoff of 500 ms and then 1000 ms.
//!
//! The C++ `base::OneShotTimer` is the [`OneShotTimer`] trait, and the UMA
//! histogram is written to a [`Histograms`] that the owner passes in.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::Mode as AccessTokenMode;
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
};
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

use crate::drivefs_auth::OneShotTimer;

/// `kMaxRetries`: the number of retries after the first request.
const MAX_RETRIES: i32 = 2;

/// `kRetryInitialBackoff`, in milliseconds. The retry number `n` waits
/// `n` times this delay.
const RETRY_INITIAL_BACKOFF_MILLIS: i64 = 500;

/// The default UMA name of the caller, `uma_name` in the C++ constructor.
pub const DEFAULT_UMA_NAME: &str = "Tachyon";

/// `ash::babelorca::TokenDataWrapper`: an access token and its expiration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenDataWrapper {
    /// `token`.
    pub token: String,
    /// `expiration_time`.
    pub expiration_time: Time,
}

impl TokenDataWrapper {
    /// The constructor that takes the token and the expiration time.
    pub fn new(token: String, expiration_time: Time) -> TokenDataWrapper {
        TokenDataWrapper {
            token,
            expiration_time,
        }
    }
}

/// `TokenFetcher::TokenFetchCallback`. No value means the fetch failed.
pub type TokenFetchCallback = Box<dyn FnOnce(Option<TokenDataWrapper>)>;

/// `ash::babelorca::TokenFetcher`: fetches a token for the caller.
pub trait TokenFetcher {
    /// `FetchToken`. The callback runs once, with the token or with `None`.
    fn fetch_token(&self, callback: TokenFetchCallback);
}

/// `OAuthTokenFetcher`: the Tachyon OAuth token fetcher.
pub struct OAuthTokenFetcher {
    inner: Rc<Inner>,
}

/// The state of the fetcher. The callbacks of the access token fetcher and of
/// the retry timer reach it through a `Weak` reference, so that it can be
/// dropped while they are pending, as in C++.
struct Inner {
    /// `identity_manager_`.
    identity_manager: Rc<dyn IdentityManagerForPrimaryFetcher>,
    /// `oauth_consumer_id_`.
    oauth_consumer_id: OAuthConsumerId,
    /// `uma_name_`.
    uma_name: String,
    /// The histograms that `UmaHistogramEnumeration` writes to.
    histograms: Histograms,
    /// `retry_timer_`.
    retry_timer: Box<dyn OneShotTimer>,
    /// `access_token_fetcher_`: set while a request is in flight or waiting
    /// for a retry, so that an overlapping fetch fails.
    access_token_fetcher: RefCell<Option<Box<dyn AccessTokenFetcherHandle>>>,
}

impl OAuthTokenFetcher {
    /// The constructor of the C++ class. The C++ defaults are
    /// [`OAuthConsumerId::ChromeOsBabelOrca`] and [`DEFAULT_UMA_NAME`].
    pub fn new(
        identity_manager: Rc<dyn IdentityManagerForPrimaryFetcher>,
        oauth_consumer_id: OAuthConsumerId,
        uma_name: &str,
        histograms: Histograms,
        retry_timer: Box<dyn OneShotTimer>,
    ) -> OAuthTokenFetcher {
        OAuthTokenFetcher {
            inner: Rc::new(Inner {
                identity_manager,
                oauth_consumer_id,
                uma_name: uma_name.to_string(),
                histograms,
                retry_timer,
                access_token_fetcher: RefCell::new(None),
            }),
        }
    }

    /// The constructor with the C++ defaults.
    pub fn new_with_defaults(
        identity_manager: Rc<dyn IdentityManagerForPrimaryFetcher>,
        histograms: Histograms,
        retry_timer: Box<dyn OneShotTimer>,
    ) -> OAuthTokenFetcher {
        OAuthTokenFetcher::new(
            identity_manager,
            OAuthConsumerId::ChromeOsBabelOrca,
            DEFAULT_UMA_NAME,
            histograms,
            retry_timer,
        )
    }
}

impl TokenFetcher for OAuthTokenFetcher {
    /// `FetchToken`. A fetch that overlaps another one fails at once.
    fn fetch_token(&self, callback: TokenFetchCallback) {
        let overlapping = self.inner.access_token_fetcher.borrow().is_some();
        if overlapping {
            // The callback runs without any borrow held.
            callback(None);
            return;
        }
        Inner::fetch_token_internal(&self.inner, callback, 0);
    }
}

/// `IsOAuthTokenFetchRetryableError`.
fn is_oauth_token_fetch_retryable_error(error_state: State) -> bool {
    matches!(
        error_state,
        State::ConnectionFailed | State::ServiceUnavailable
    )
}

impl Inner {
    /// `FetchTokenInternal`: starts one request, and keeps its handle.
    fn fetch_token_internal(this: &Rc<Inner>, callback: TokenFetchCallback, retry_num: i32) {
        let account_id = this
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        let weak: Weak<Inner> = Rc::downgrade(this);
        let on_completed = Box::new(
            move |error: GoogleServiceAuthError, info: AccessTokenInfo| {
                if let Some(inner) = weak.upgrade() {
                    Inner::on_oauth_token_request_completed(
                        &inner, callback, retry_num, error, info,
                    );
                }
            },
        );
        let handle = this
            .identity_manager
            .create_access_token_fetcher_for_account(
                &account_id,
                this.oauth_consumer_id,
                on_completed,
                AccessTokenMode::WaitUntilRefreshTokenAvailable,
            );
        *this.access_token_fetcher.borrow_mut() = Some(handle);
    }

    /// `OnOAuthTokenRequestCompleted`.
    fn on_oauth_token_request_completed(
        this: &Rc<Inner>,
        callback: TokenFetchCallback,
        retry_num: i32,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        let state = error.state();
        let uma_path = format!("Ash.Boca.Babelorca.{}.OAuthFetchError", this.uma_name);
        this.histograms.record(&uma_path, state as i64);

        if retry_num < MAX_RETRIES && is_oauth_token_fetch_retryable_error(state) {
            let weak: Weak<Inner> = Rc::downgrade(this);
            let delay_millis = RETRY_INITIAL_BACKOFF_MILLIS * i64::from(retry_num + 1);
            this.retry_timer.start(
                TimeDelta::from_millis(delay_millis),
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        Inner::fetch_token_internal(&inner, callback, retry_num + 1);
                    }
                }),
            );
            return;
        }

        // Reset `access_token_fetcher_` to allow new fetch token requests. The
        // handle is taken out first, so that it is dropped without a borrow.
        let finished = this.access_token_fetcher.borrow_mut().take();
        drop(finished);

        if state == State::None {
            callback(Some(TokenDataWrapper::new(
                access_token_info.token,
                access_token_info.expiration_time,
            )));
            return;
        }
        callback(None);
    }
}
