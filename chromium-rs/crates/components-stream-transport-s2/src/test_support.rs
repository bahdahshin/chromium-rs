// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes that the tests of the crate share.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::{Mode as AccessTokenMode, TokenCallback};
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use crate::identity::IdentityManagerForStream;

// ---------------------------------------------------------------------------
// Fake identity manager.
// ---------------------------------------------------------------------------

/// A token request that the fetcher made and that waits for a response.
pub(crate) struct PendingTokenRequest {
    callback: TokenCallback,
    cancelled: Rc<Cell<bool>>,
}

/// The handle of a token request. Dropping it cancels the request, as
/// destroying the `AccessTokenFetcher` does in C++.
pub(crate) struct FakeTokenHandle {
    cancelled: Rc<Cell<bool>>,
}

impl AccessTokenFetcherHandle for FakeTokenHandle {
    fn set_fetch_start_time(&mut self, _fetch_start_time: TimeTicks) {}
}

impl Drop for FakeTokenHandle {
    fn drop(&mut self) {
        self.cancelled.set(true);
    }
}

#[derive(Default)]
pub(crate) struct FakeIdentityState {
    primary: Option<CoreAccountId>,
    automatic_issue: bool,
    pending: VecDeque<PendingTokenRequest>,
    removed_token_accounts: Vec<CoreAccountId>,
}

/// The identity manager of the tests. Without automatic issue, a token request
/// waits until the test answers it.
pub(crate) struct FakeIdentity {
    state: RefCell<FakeIdentityState>,
    task_queue: Rc<TaskQueue>,
}

impl FakeIdentity {
    pub(crate) fn new(task_queue: Rc<TaskQueue>) -> Self {
        Self {
            state: RefCell::new(FakeIdentityState::default()),
            task_queue,
        }
    }

    /// `MakePrimaryAccountAvailable()`. Returns the account.
    pub(crate) fn make_primary_account_available(&self, email: &str) -> CoreAccountId {
        let account_id = CoreAccountId::from_email(email);
        self.state.borrow_mut().primary = Some(account_id.clone());
        account_id
    }

    /// `ClearPrimaryAccount()`.
    pub(crate) fn clear_primary_account(&self) {
        self.state.borrow_mut().primary = None;
    }

    /// `SetAutomaticIssueOfAccessTokens()`.
    pub(crate) fn set_automatic_issue_of_access_tokens(&self, automatic: bool) {
        self.state.borrow_mut().automatic_issue = automatic;
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken()`: answers the
    /// oldest token request that is still alive.
    pub(crate) fn respond_with_token(&self, token: &str) {
        self.respond(Ok(token.to_owned()));
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError()`.
    pub(crate) fn respond_with_error(&self, error: GoogleServiceAuthError) {
        self.respond(Err(error));
    }

    fn respond(&self, answer: Result<String, GoogleServiceAuthError>) {
        let request = {
            let mut state = self.state.borrow_mut();
            let request = state.pending.pop_front();
            request.filter(|request| !request.cancelled.get())
        };
        let request = request.expect("a token request is pending");
        // The callback runs outside the borrow: the client calls back in.
        match answer {
            Ok(token) => (request.callback)(
                GoogleServiceAuthError::default(),
                AccessTokenInfo::new(token, Time::UNIX_EPOCH, String::new()),
            ),
            Err(error) => (request.callback)(
                error,
                AccessTokenInfo::new(String::new(), Time::UNIX_EPOCH, String::new()),
            ),
        }
    }

    /// The accounts of the removed access tokens, in order.
    pub(crate) fn removed_token_accounts(&self) -> Vec<CoreAccountId> {
        self.state.borrow().removed_token_accounts.clone()
    }
}

impl IdentityManagerForPrimaryFetcher for FakeIdentity {
    fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
        self.state.borrow().primary.clone().unwrap_or_default()
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.state.borrow().primary.as_ref() == Some(account_id)
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        let cancelled = Rc::new(Cell::new(false));
        if self.state.borrow().automatic_issue {
            let token = format!("automatic-token-{account_id}");
            let request_cancelled = Rc::clone(&cancelled);
            self.task_queue.post(move || {
                if !request_cancelled.get() {
                    callback(
                        GoogleServiceAuthError::default(),
                        AccessTokenInfo::new(token, Time::UNIX_EPOCH, String::new()),
                    );
                }
            });
        } else {
            self.state
                .borrow_mut()
                .pending
                .push_back(PendingTokenRequest {
                    callback,
                    cancelled: Rc::clone(&cancelled),
                });
        }
        Box::new(FakeTokenHandle { cancelled })
    }
}

impl IdentityManagerForStream for FakeIdentity {
    fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
        self.state.borrow().primary.is_some()
    }

    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        _access_token: &str,
    ) {
        self.state
            .borrow_mut()
            .removed_token_accounts
            .push(account_id.clone());
    }
}
