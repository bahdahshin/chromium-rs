// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/gaia_oauth_client.h` and
//! `remoting/base/gaia_oauth_client.cc`.
//!
//! [`GaiaOAuthClient`] exchanges an OAuth authorization code for a refresh
//! token, and optionally for the user's email. It is the `OAuthClient` of
//! `remoting-base-s3`, built on `gaia::GaiaOAuthClient` from
//! `components-optimization-guide-s9`.
//!
//! The C++ class is its own `gaia::GaiaOAuthClient::Delegate`. Here the
//! delegate is a separate object that holds a `Weak` pointer to the shared
//! state, and that the client owns. The gaia client holds it as a `Weak`, so
//! nothing is kept alive by the callbacks.
//!
//! Differences from the C++:
//!
//! - The C++ takes a `SharedURLLoaderFactory`. Here the gaia client takes the
//!   `GaiaOAuthEnvironment` that supplies the network and the clock.
//! - The completion callback runs with the client's state not borrowed, so it
//!   may start a new request. The C++ runs it inside its own method.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use components_optimization_guide_s9::gaia_oauth_client::{
    Delegate, GaiaOAuthClient as GaiaClient, GaiaOAuthEnvironment, OAuthClientInfo,
};
use remoting_base_s3::oauth_client::OAuthClient;

/// The number of retries after a network error or an invalid response.
/// `kMaxGaiaRetries`.
const MAX_GAIA_RETRIES: i32 = 3;

/// Called with `(user_email, refresh_token)`. Both are empty on error.
pub type CompletionCallback = Box<dyn FnOnce(String, String)>;

/// A request that arrived while another was in progress. `GaiaOAuthClient::Request`.
struct Request {
    oauth_client_info: OAuthClientInfo,
    auth_code: String,
    need_user_email: bool,
    on_done: CompletionCallback,
}

/// The state of the client, shared with its delegate.
struct State {
    gaia: Rc<GaiaClient>,
    /// The delegate, which the gaia client holds as a `Weak` pointer.
    delegate: Weak<dyn Delegate>,
    pending_requests: VecDeque<Request>,
    refresh_token: String,
    need_user_email: bool,
    on_done: Option<CompletionCallback>,
}

/// The delegate of the gaia client. It is the `this` of the C++ class.
struct DelegateAdapter {
    state: Weak<RefCell<State>>,
}

/// Gets the refresh token of an authorization code, and optionally the email of
/// the user. `remoting::GaiaOAuthClient`.
pub struct GaiaOAuthClient {
    state: Rc<RefCell<State>>,
    // Owns the delegate. The gaia client holds it only as a `Weak`.
    _delegate: Rc<DelegateAdapter>,
}

impl GaiaOAuthClient {
    /// Creates the client. `environment` supplies the network, the clock and the
    /// URLs that the gaia client uses.
    pub fn new(environment: Rc<dyn GaiaOAuthEnvironment>) -> Self {
        let gaia = Rc::new(GaiaClient::new(environment));
        let state = Rc::new(RefCell::new(State {
            gaia,
            delegate: Weak::<DelegateAdapter>::new(),
            pending_requests: VecDeque::new(),
            refresh_token: String::new(),
            need_user_email: false,
            on_done: None,
        }));
        let delegate = Rc::new(DelegateAdapter {
            state: Rc::downgrade(&state),
        });
        let delegate_weak: Weak<dyn Delegate> = Rc::<DelegateAdapter>::downgrade(&delegate);
        state.borrow_mut().delegate = delegate_weak;
        Self {
            state,
            _delegate: delegate,
        }
    }
}

/// `GetCredentialsFromAuthCode`. If a request is in progress, the new one waits
/// in the queue.
fn get_credentials_from_auth_code(
    state: &Rc<RefCell<State>>,
    oauth_client_info: OAuthClientInfo,
    auth_code: String,
    need_user_email: bool,
    on_done: CompletionCallback,
) {
    let (gaia, delegate) = {
        let mut st = state.borrow_mut();
        if st.on_done.is_some() {
            st.pending_requests.push_back(Request {
                oauth_client_info,
                auth_code,
                need_user_email,
                on_done,
            });
            return;
        }
        st.need_user_email = need_user_email;
        st.on_done = Some(on_done);
        (st.gaia.clone(), st.delegate.clone())
    };
    gaia.get_tokens_from_auth_code(&oauth_client_info, &auth_code, MAX_GAIA_RETRIES, delegate);
}

/// `SendResponse`: runs the completion callback, then starts the next queued
/// request, if there is one.
fn send_response(state: &Rc<RefCell<State>>, user_email: &str, refresh_token: &str) {
    let on_done = state.borrow_mut().on_done.take();
    if let Some(on_done) = on_done {
        on_done(user_email.to_string(), refresh_token.to_string());
    }
    let next = state.borrow_mut().pending_requests.pop_front();
    if let Some(request) = next {
        get_credentials_from_auth_code(
            state,
            request.oauth_client_info,
            request.auth_code,
            request.need_user_email,
            request.on_done,
        );
    }
}

impl OAuthClient for GaiaOAuthClient {
    type ClientInfo = OAuthClientInfo;
    type CompletionCallback = CompletionCallback;

    fn get_credentials_from_auth_code(
        &mut self,
        oauth_client_info: &OAuthClientInfo,
        auth_code: &str,
        need_user_email: bool,
        on_done: CompletionCallback,
    ) {
        get_credentials_from_auth_code(
            &self.state,
            oauth_client_info.clone(),
            auth_code.to_string(),
            need_user_email,
            on_done,
        );
    }
}

impl Delegate for DelegateAdapter {
    fn on_get_tokens_response(
        &self,
        refresh_token: &str,
        access_token: &str,
        _expires_in_seconds: i32,
    ) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let (gaia, delegate, need_user_email) = {
            let mut st = state.borrow_mut();
            st.refresh_token = refresh_token.to_string();
            (st.gaia.clone(), st.delegate.clone(), st.need_user_email)
        };
        if need_user_email {
            gaia.get_user_email(access_token, MAX_GAIA_RETRIES, delegate);
        } else {
            let refresh_token = state.borrow().refresh_token.clone();
            send_response(&state, "", &refresh_token);
        }
    }

    fn on_refresh_token_response(&self, _access_token: &str, _expires_in_seconds: i32) {
        // The client never refreshes a token, so this is not reached.
        unreachable!("GaiaOAuthClient does not refresh tokens");
    }

    fn on_get_user_email_response(&self, user_email: &str) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let refresh_token = state.borrow().refresh_token.clone();
        send_response(&state, user_email, &refresh_token);
    }

    fn on_oauth_error(&self) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        send_response(&state, "", "");
    }

    fn on_network_error(&self, _response_code: i32) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        send_response(&state, "", "");
    }
}
