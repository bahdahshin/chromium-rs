// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_info_fetcher_gaia.{h,cc}`.
//!
//! The fetcher gets an access token for the account, then asks Gaia for the
//! user info with it. The token service is the trait that
//! `components-signin-s13` defines for the same purpose. The Gaia OAuth client
//! is `GaiaOAuthClient` of `components-optimization-guide-s9`, which the caller
//! configures with a [`GaiaOAuthEnvironment`].
//!
//! The C++ constructor takes the token service and the URL loader factory. Here
//! the URL loader factory is part of the environment.
//!
//! `signin::AccountInfoFromUserInfo` is called with the default feature list,
//! since the C++ version reads the features from the global state.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::value::Dict;
use components_optimization_guide_s9::gaia_oauth_client::{
    Delegate as GaiaDelegate, GaiaOAuthClient, GaiaOAuthEnvironment,
};
use components_signin_s10::account_capabilities::AccountCapabilities;
use components_signin_s10::account_info_util::account_info_from_user_info;
use components_signin_s13::account_capabilities_fetcher_gaia::ProfileOAuth2TokenServiceForGaia;
use components_signin_s5::account_info::AccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_constants::{GOOGLE_USER_INFO_EMAIL, GOOGLE_USER_INFO_PROFILE};
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use google_apis_gaia_s2::oauth2_access_token_manager::{
    AccessTokenConsumer, AccessTokenRequest, ScopeSet,
};
use google_apis_youtube_music_s1::oauth2_access_token_consumer::TokenResponse;

/// `AccountInfoFetcherGaia::Consumer` name, `"gaia_account_tracker"`.
const CONSUMER_ID: &str = "gaia_account_tracker";

/// `kMaxRetries` of the user info request.
const MAX_RETRIES: i32 = 3;

/// The callback that receives the account info, or `None` on failure.
pub type AccountInfoCallback = Box<dyn FnOnce(Option<AccountInfo<AccountCapabilities>>)>;

/// The state of one fetch. It is shared with the token consumer and with the
/// delegate of the Gaia client, which hold it weakly.
struct State {
    token_service: Rc<dyn ProfileOAuth2TokenServiceForGaia>,
    env: Rc<dyn GaiaOAuthEnvironment>,
    account_id: CoreAccountId,
    /// `callback_`. Taken out before it runs.
    callback: Option<AccountInfoCallback>,
    /// `login_token_request_`.
    login_token_request: Option<Box<dyn AccessTokenRequest>>,
    /// The consumer of the token request. The request holds it weakly.
    token_consumer: Option<Rc<dyn AccessTokenConsumer>>,
    /// `gaia_oauth_client_`.
    gaia_oauth_client: Option<Rc<GaiaOAuthClient>>,
    /// The delegate of the client. The client holds it weakly.
    gaia_delegate: Option<Rc<dyn GaiaDelegate>>,
}

/// The token consumer of the fetcher. It holds the state weakly.
struct TokenConsumer {
    state: Weak<RefCell<State>>,
}

impl AccessTokenConsumer for TokenConsumer {
    fn id(&self) -> String {
        CONSUMER_ID.to_owned()
    }

    fn on_get_token_success(
        &self,
        request: &dyn AccessTokenRequest,
        token_response: &TokenResponse,
    ) {
        if let Some(state) = self.state.upgrade() {
            on_get_token_success(&state, request, token_response);
        }
    }

    fn on_get_token_failure(
        &self,
        _request: &dyn AccessTokenRequest,
        _error: &GoogleServiceAuthError,
    ) {
        if let Some(state) = self.state.upgrade() {
            // LOG(ERROR) in the C++ code.
            run_callback(&state, None);
        }
    }
}

/// The delegate of the Gaia client. It holds the state weakly.
struct ClientDelegate {
    state: Weak<RefCell<State>>,
}

impl GaiaDelegate for ClientDelegate {
    fn on_get_user_info_response(&self, user_info: &Dict) {
        if let Some(state) = self.state.upgrade() {
            run_callback(
                &state,
                account_info_from_user_info(user_info, &FeatureList::default()),
            );
        }
    }

    fn on_oauth_error(&self) {
        if let Some(state) = self.state.upgrade() {
            run_callback(&state, None);
        }
    }

    fn on_network_error(&self, _response_code: i32) {
        if let Some(state) = self.state.upgrade() {
            run_callback(&state, None);
        }
    }
}

/// Runs the callback once, with the borrow of the state ended.
fn run_callback(state: &RefCell<State>, account_info: Option<AccountInfo<AccountCapabilities>>) {
    let callback = state.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(account_info);
    }
}

/// `AccountInfoFetcherGaia::OnGetTokenSuccess`: starts the user info request
/// with the access token.
fn on_get_token_success(
    state: &Rc<RefCell<State>>,
    request: &dyn AccessTokenRequest,
    token_response: &TokenResponse,
) {
    debug_assert!(
        state
            .borrow()
            .login_token_request
            .as_ref()
            .map(|login| login.get_account_id())
            == Some(request.get_account_id())
    );
    let env = Rc::clone(&state.borrow().env);
    let client = Rc::new(GaiaOAuthClient::new(env));
    let delegate: Rc<dyn GaiaDelegate> = Rc::new(ClientDelegate {
        state: Rc::downgrade(state),
    });
    {
        let mut guard = state.borrow_mut();
        guard.gaia_oauth_client = Some(Rc::clone(&client));
        guard.gaia_delegate = Some(Rc::clone(&delegate));
    }
    client.get_user_info(
        &token_response.access_token,
        MAX_RETRIES,
        Rc::downgrade(&delegate),
    );
}

/// `AccountInfoFetcherGaia`: fetches the account info of one account.
pub struct AccountInfoFetcherGaia {
    state: Rc<RefCell<State>>,
}

impl AccountInfoFetcherGaia {
    /// `AccountInfoFetcherGaia(token_service, url_loader_factory, account_id, callback)`.
    pub fn new(
        token_service: Rc<dyn ProfileOAuth2TokenServiceForGaia>,
        env: Rc<dyn GaiaOAuthEnvironment>,
        account_id: &CoreAccountId,
        callback: AccountInfoCallback,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                token_service,
                env,
                account_id: account_id.clone(),
                callback: Some(callback),
                login_token_request: None,
                token_consumer: None,
                gaia_oauth_client: None,
                gaia_delegate: None,
            })),
        }
    }

    /// `Start()`: requests an access token with the email and profile scopes.
    pub fn start(&mut self) {
        let mut scopes = ScopeSet::new();
        scopes.insert(GOOGLE_USER_INFO_EMAIL.to_owned());
        scopes.insert(GOOGLE_USER_INFO_PROFILE.to_owned());
        let consumer: Rc<dyn AccessTokenConsumer> = Rc::new(TokenConsumer {
            state: Rc::downgrade(&self.state),
        });
        let (token_service, account_id) = {
            let state = self.state.borrow();
            (Rc::clone(&state.token_service), state.account_id.clone())
        };
        let request = token_service.start_request(&account_id, &scopes, Rc::clone(&consumer));
        let mut state = self.state.borrow_mut();
        state.token_consumer = Some(consumer);
        state.login_token_request = Some(request);
    }
}
