// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/host_starter_oauth_helper.{h,cc}`.
//!
//! [`HostStarterOAuthHelper`] exchanges an authorization code for OAuth tokens,
//! and checks that the code was made for the expected account. It is used once.
//!
//! The C++ constructor makes a `gaia::GaiaOAuthClient` from a URL loader
//! factory. Here the client takes the network through a
//! [`GaiaOAuthEnvironment`], which the caller supplies.
//!
//! The client reports to its delegate through a `Weak` pointer, so the helper is
//! made in an `Rc`, as [`HostStarterOAuthHelper::new`] does.
//!
//! The C++ member `oauth_client_info_` is never read, so it is not kept.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_optimization_guide_s9::gaia_oauth_client::{
    Delegate, GaiaOAuthClient, GaiaOAuthEnvironment, OAuthClientInfo,
};
use remoting_host_s3::setup::host_starter::HostStarterResult;

/// `kMaxGetTokensRetries`.
const MAX_GET_TOKENS_RETRIES: i32 = 3;

/// `OnDoneCallback`: the user email, the access token, the refresh token and
/// the scopes, which are always empty here.
pub type OnDoneCallback = Box<dyn FnOnce(String, String, String, String)>;

/// `OnErrorCallback`: the error message and the result.
pub type OnErrorCallback = Box<dyn FnOnce(String, HostStarterResult)>;

#[derive(Default)]
struct State {
    /// `access_token_`.
    access_token: String,
    /// `refresh_token_`.
    refresh_token: String,
    /// `expected_user_email_`.
    expected_user_email: String,
    /// `done_callback_`.
    done_callback: Option<OnDoneCallback>,
    /// `error_callback_`.
    error_callback: Option<OnErrorCallback>,
}

/// `HostStarterOAuthHelper`.
pub struct HostStarterOAuthHelper {
    state: RefCell<State>,
    /// `oauth_client_`.
    oauth_client: GaiaOAuthClient,
    /// The helper itself, as the delegate of the client.
    self_weak: Weak<Self>,
}

impl HostStarterOAuthHelper {
    /// The constructor. The returned `Rc` must be kept, since the client calls
    /// the helper through a `Weak`.
    pub fn new(environment: Rc<dyn GaiaOAuthEnvironment>) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            state: RefCell::new(State::default()),
            oauth_client: GaiaOAuthClient::new(environment),
            self_weak: weak.clone(),
        })
    }

    /// `FetchTokens()`: exchanges `authorization_code` for tokens. If
    /// `user_email` is not empty, it must be the account that made the code.
    ///
    /// # Panics
    ///
    /// Panics if the helper was already used, as the C++ `CHECK`s do.
    pub fn fetch_tokens(
        &self,
        user_email: &str,
        authorization_code: &str,
        oauth_client_info: OAuthClientInfo,
        done_callback: OnDoneCallback,
        error_callback: OnErrorCallback,
    ) {
        {
            let mut state = self.state.borrow_mut();
            // An instance of this class should only be used once.
            assert!(state.expected_user_email.is_empty());
            assert!(state.done_callback.is_none());
            assert!(state.error_callback.is_none());
            state.expected_user_email = user_email.to_string();
            state.done_callback = Some(done_callback);
            state.error_callback = Some(error_callback);
        }
        let delegate: Weak<dyn Delegate> = self.self_weak.clone();
        self.oauth_client.get_tokens_from_auth_code(
            &oauth_client_info,
            authorization_code,
            MAX_GET_TOKENS_RETRIES,
            delegate,
        );
    }

    /// Runs the error callback, if it is still set. The state is not borrowed
    /// while the callback runs.
    fn run_error(&self, error_message: String, result: HostStarterResult) {
        let callback = self.state.borrow_mut().error_callback.take();
        if let Some(callback) = callback {
            callback(error_message, result);
        }
    }
}

impl Delegate for HostStarterOAuthHelper {
    /// `OnGetTokensResponse()`. `expires_in_seconds` is ignored, since the setup
    /// completes long before the tokens expire.
    fn on_get_tokens_response(
        &self,
        refresh_token: &str,
        access_token: &str,
        _expires_in_seconds: i32,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.access_token = access_token.to_string();
            state.refresh_token = refresh_token.to_string();
        }
        // Get the email that corresponds to the access token.
        let delegate: Weak<dyn Delegate> = self.self_weak.clone();
        self.oauth_client.get_user_email(access_token, 1, delegate);
    }

    /// `OnGetUserEmailResponse()`: checks the email, and runs the done callback.
    fn on_get_user_email_response(&self, user_email: &str) {
        let mismatch = {
            let state = self.state.borrow();
            !state.expected_user_email.is_empty()
                && !state.expected_user_email.eq_ignore_ascii_case(user_email)
        };
        if mismatch {
            // Verify that the token retrieved matches the expected user email.
            let expected = self.state.borrow().expected_user_email.clone();
            self.run_error(
                format!(
                    "authorization_code was created for `{user_email}` which does not match the expected account: `{expected}`"
                ),
                HostStarterResult::PermissionDenied,
            );
            return;
        }
        let (access_token, refresh_token, callback) = {
            let mut state = self.state.borrow_mut();
            (
                state.access_token.clone(),
                state.refresh_token.clone(),
                state.done_callback.take(),
            )
        };
        if let Some(callback) = callback {
            callback(
                user_email.to_string(),
                access_token,
                refresh_token,
                String::new(),
            );
        }
    }

    /// `OnOAuthError()`.
    fn on_oauth_error(&self) {
        self.run_error(
            "Failed to exchange the authorization_code due to an OAuth error.".to_string(),
            HostStarterResult::OauthError,
        );
    }

    /// `OnNetworkError()`.
    fn on_network_error(&self, response_code: i32) {
        self.run_error(
            format!(
                "Failed to exchange the authorization_code due to a network error: {response_code}."
            ),
            HostStarterResult::NetworkError,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use components_optimization_guide_s9::gaia_oauth_client::{
        GaiaOAuthEnvironment, OAuthClientInfo, OAuthRequest, OAuthResponse, OAuthUrls,
    };
    use remoting_host_s3::setup::host_starter::HostStarterResult;

    use super::HostStarterOAuthHelper;

    const ACCESS_TOKEN: &str = "LEGIT_ACCESS_TOKEN";
    const REFRESH_TOKEN: &str = "LEGIT_REFRESH_TOKEN";
    const TEST_EMAIL: &str = "user@test.com";
    const DIFFERENT_TEST_EMAIL: &str = "different_user@test.com";
    const AUTHORIZATION_CODE: &str = "auth_code";

    fn get_tokens_response() -> Vec<u8> {
        format!(
            r#"{{"refresh_token": "{REFRESH_TOKEN}", "access_token": "{ACCESS_TOKEN}", "expires_in": 3600, "token_type": "Bearer"}}"#
        )
        .into_bytes()
    }

    fn get_user_email_response(email: &str) -> Vec<u8> {
        format!(r#"{{"email": "{email}"}}"#).into_bytes()
    }

    /// The network of the tests. The answers are given in order, and the last
    /// one is repeated. The delayed tasks, such as retries, wait until the test
    /// runs them.
    struct FakeEnvironment {
        urls: OAuthUrls,
        clock: Rc<dyn Clock>,
        answers: RefCell<VecDeque<OAuthResponse>>,
        last_answer: RefCell<Option<OAuthResponse>>,
        delayed_tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl FakeEnvironment {
        fn new(answers: Vec<OAuthResponse>) -> Rc<Self> {
            Rc::new(Self {
                urls: OAuthUrls::default(),
                clock: Rc::new(TestClock::default()),
                answers: RefCell::new(answers.into()),
                last_answer: RefCell::new(None),
                delayed_tasks: RefCell::new(Vec::new()),
            })
        }

        /// Runs the delayed tasks until none is left.
        fn run_delayed_tasks(&self) {
            loop {
                let tasks: Vec<_> = self.delayed_tasks.borrow_mut().drain(..).collect();
                if tasks.is_empty() {
                    return;
                }
                for task in tasks {
                    task();
                }
            }
        }
    }

    impl GaiaOAuthEnvironment for FakeEnvironment {
        fn urls(&self) -> &OAuthUrls {
            &self.urls
        }

        fn clock(&self) -> Rc<dyn Clock> {
            self.clock.clone()
        }

        fn post_delayed_task(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
            self.delayed_tasks.borrow_mut().push(task);
        }

        fn send(&self, _request: OAuthRequest, on_complete: Box<dyn FnOnce(OAuthResponse)>) {
            let next = self.answers.borrow_mut().pop_front();
            let answer = match next {
                Some(answer) => {
                    *self.last_answer.borrow_mut() = Some(answer.clone());
                    answer
                }
                None => self.last_answer.borrow().clone().unwrap_or(OAuthResponse {
                    response_code: -1,
                    body: None,
                }),
            };
            on_complete(answer);
        }
    }

    fn ok(body: Vec<u8>) -> OAuthResponse {
        OAuthResponse {
            response_code: 200,
            body: Some(body),
        }
    }

    fn status(response_code: i32) -> OAuthResponse {
        OAuthResponse {
            response_code,
            body: Some(Vec::new()),
        }
    }

    /// What the done and error callbacks received.
    #[derive(Default)]
    struct Outcome {
        done: RefCell<Option<(String, String, String, String)>>,
        error: RefCell<Option<(String, HostStarterResult)>>,
        // Set when a callback ran, so that a missing callback can be told.
        calls: Cell<u32>,
    }

    fn fetch(helper: &HostStarterOAuthHelper, expected_email: &str) -> Rc<Outcome> {
        let outcome = Rc::new(Outcome::default());
        let done_outcome = outcome.clone();
        let error_outcome = outcome.clone();
        helper.fetch_tokens(
            expected_email,
            AUTHORIZATION_CODE,
            OAuthClientInfo::default(),
            Box::new(move |email, access, refresh, scopes| {
                done_outcome.calls.set(done_outcome.calls.get() + 1);
                *done_outcome.done.borrow_mut() = Some((email, access, refresh, scopes));
            }),
            Box::new(move |message, result| {
                error_outcome.calls.set(error_outcome.calls.get() + 1);
                *error_outcome.error.borrow_mut() = Some((message, result));
            }),
        );
        outcome
    }

    #[test]
    fn no_user_email_tokens_retrieved_successfully() {
        let env = FakeEnvironment::new(vec![
            ok(get_tokens_response()),
            ok(get_user_email_response(TEST_EMAIL)),
        ]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        let outcome = fetch(&helper, "");
        env.run_delayed_tasks();

        let done = outcome.done.borrow().clone();
        assert_eq!(
            done,
            Some((
                TEST_EMAIL.to_string(),
                ACCESS_TOKEN.to_string(),
                REFRESH_TOKEN.to_string(),
                String::new()
            ))
        );
        assert!(outcome.error.borrow().is_none());
    }

    #[test]
    fn user_email_tokens_retrieved_successfully() {
        let env = FakeEnvironment::new(vec![
            ok(get_tokens_response()),
            ok(get_user_email_response(TEST_EMAIL)),
        ]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        // The email differs only in case, which is accepted.
        let outcome = fetch(&helper, "User@Test.com");
        env.run_delayed_tasks();

        let done = outcome.done.borrow().clone();
        assert_eq!(
            done.map(|(email, _, _, _)| email),
            Some(TEST_EMAIL.to_string())
        );
        assert!(outcome.error.borrow().is_none());
    }

    #[test]
    fn different_user_email_runs_error_callback() {
        let env = FakeEnvironment::new(vec![
            ok(get_tokens_response()),
            ok(get_user_email_response(TEST_EMAIL)),
        ]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        let outcome = fetch(&helper, DIFFERENT_TEST_EMAIL);
        env.run_delayed_tasks();

        assert!(outcome.done.borrow().is_none());
        let error = outcome.error.borrow().clone();
        let Some((message, result)) = error else {
            panic!("the error callback must run");
        };
        assert!(!message.is_empty());
        assert_eq!(result, HostStarterResult::PermissionDenied);
    }

    #[test]
    fn get_tokens_network_error_runs_error_callback() {
        let env = FakeEnvironment::new(vec![status(503)]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        let outcome = fetch(&helper, "");
        env.run_delayed_tasks();

        assert!(outcome.done.borrow().is_none());
        let error = outcome.error.borrow().clone();
        let Some((message, result)) = error else {
            panic!("the error callback must run");
        };
        assert!(!message.is_empty());
        assert_eq!(result, HostStarterResult::NetworkError);
    }

    #[test]
    fn get_tokens_oauth_error_runs_error_callback() {
        let env = FakeEnvironment::new(vec![status(401)]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        let outcome = fetch(&helper, "");
        env.run_delayed_tasks();

        assert!(outcome.done.borrow().is_none());
        let error = outcome.error.borrow().clone();
        let Some((message, result)) = error else {
            panic!("the error callback must run");
        };
        assert_eq!(
            message,
            "Failed to exchange the authorization_code due to an OAuth error."
        );
        assert_eq!(result, HostStarterResult::OauthError);
    }

    #[test]
    fn get_user_email_network_error_runs_error_callback() {
        let env = FakeEnvironment::new(vec![ok(get_tokens_response()), status(503)]);
        let helper = HostStarterOAuthHelper::new(env.clone());
        let outcome = fetch(&helper, "");
        env.run_delayed_tasks();

        assert!(outcome.done.borrow().is_none());
        let error = outcome.error.borrow().clone();
        let Some((_, result)) = error else {
            panic!("the error callback must run");
        };
        assert_eq!(result, HostStarterResult::NetworkError);
        assert_eq!(outcome.calls.get(), 1);
    }
}
