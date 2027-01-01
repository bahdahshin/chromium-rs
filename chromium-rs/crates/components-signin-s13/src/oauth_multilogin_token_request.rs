// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `OAuthMultiloginTokenRequest`, from
//! `components/signin/internal/identity_manager/oauth_multilogin_token_request.{h,cc}`.
//!
//! The request fetches an access token for an account, and calls its callback
//! with the token, or with the error.

use components_metrics_s2::oauth_multilogin_token_response::OAuthMultiloginTokenResponse;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use google_apis_gaia_s2::oauth2_access_token_manager::{
    AccessTokenConsumer, AccessTokenRequest, OAuth2AccessTokenManager, RequestImpl, ScopeSet,
};
use google_apis_youtube_music_s1::oauth2_access_token_consumer::TokenResponse;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `OAuthMultiloginTokenRequest::Result`: `base::expected`.
pub type Result = std::result::Result<OAuthMultiloginTokenResponse, GoogleServiceAuthError>;

/// `OAuthMultiloginTokenRequest::Callback`. The request is passed to it.
pub type Callback = Box<dyn FnOnce(&OAuthMultiloginTokenRequest, Result)>;

/// The consumer id that the requests report to the token manager.
const CONSUMER_ID: &str = "oauth_multilogin_token_request";

/// Fetches an access token for one account, as a consumer of the token manager.
///
/// The request is shared as `Rc`. The token manager holds only a weak
/// reference to its consumer, so the request is kept alive by its owner, as
/// the C++ owner keeps it.
pub struct OAuthMultiloginTokenRequest {
    account_id: CoreAccountId,
    /// Taken out when it is called, so it runs at most once.
    callback: RefCell<Option<Callback>>,
    access_token_request: RefCell<Option<RequestImpl>>,
}

impl OAuthMultiloginTokenRequest {
    /// The callback is a `Box`, so it is never null: the C++ `CHECK(callback_)`
    /// holds by construction.
    pub fn new(account_id: CoreAccountId, callback: Callback) -> Rc<Self> {
        Rc::new(Self {
            account_id,
            callback: RefCell::new(Some(callback)),
            access_token_request: RefCell::new(None),
        })
    }

    pub fn account_id(&self) -> &CoreAccountId {
        &self.account_id
    }

    /// Starts fetching an access token with `scopes` from `manager`. The
    /// callback is invoked on completion.
    pub fn start_access_token_request(
        self: &Rc<Self>,
        manager: &OAuth2AccessTokenManager,
        scopes: &ScopeSet,
    ) {
        let consumer: Rc<dyn AccessTokenConsumer> = self.clone();
        let request = manager.start_request(&self.account_id, scopes, consumer);
        *self.access_token_request.borrow_mut() = Some(request);
    }

    /// Calls the callback with `result`, once. The callback is taken out before
    /// it runs, so no borrow is held while it runs.
    pub fn invoke_callback_with_result(&self, result: Result) {
        let callback = self.callback.borrow_mut().take();
        assert!(callback.is_some(), "the callback runs at most once");
        if let Some(callback) = callback {
            callback(self, result);
        }
    }

    /// A weak reference to this request, as `AsWeakPtr()`.
    pub fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

impl AccessTokenConsumer for OAuthMultiloginTokenRequest {
    fn id(&self) -> String {
        CONSUMER_ID.to_string()
    }

    fn on_get_token_success(
        &self,
        _request: &dyn AccessTokenRequest,
        token_response: &TokenResponse,
    ) {
        self.invoke_callback_with_result(Ok(OAuthMultiloginTokenResponse::from_oauth_token(
            token_response.access_token.clone(),
        )));
    }

    fn on_get_token_failure(
        &self,
        _request: &dyn AccessTokenRequest,
        error: &GoogleServiceAuthError,
    ) {
        self.invoke_callback_with_result(Err(error.clone()));
    }
}
