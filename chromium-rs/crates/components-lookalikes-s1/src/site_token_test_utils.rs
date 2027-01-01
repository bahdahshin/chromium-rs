// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of the site token provider and its service: an identity
//! that is always signed in, a network that answers with one canned response,
//! and the header parsing callbacks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::Time;
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    AccessTokenSource, LoadResult, OutgoingRequest, RequestLoader,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s2::signin_metrics::{AccessPoint, ProfileSignout};
use components_signin_s5::account_info::CoreAccountInfo;
use components_signin_s9::primary_account_change_event::{
    EventSource, PrimaryAccountChangeEvent, State as PrimaryAccountChangeState,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

/// The identity of the tests. Its account is signed in until
/// [`FakeIdentity::sign_out`] is called, and access tokens are issued at once.
#[derive(Default)]
pub struct FakeIdentity {
    signed_in: Cell<bool>,
}

impl FakeIdentity {
    pub fn sign_in(&self) {
        self.signed_in.set(true);
    }

    pub fn sign_out(&self) {
        self.signed_in.set(false);
    }
}

impl AccessTokenSource for FakeIdentity {
    fn has_primary_account(&self, _consent_level: ConsentLevel) -> bool {
        self.signed_in.get()
    }

    fn fetch_access_token(
        &self,
        _oauth_consumer_id: OAuthConsumerId,
        _consent_level: ConsentLevel,
        callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    ) {
        callback(
            GoogleServiceAuthError::auth_error_none(),
            AccessTokenInfo::new("access-token".to_owned(), Time::MAX, "id-token".to_owned()),
        );
    }
}

/// The network of the tests. It records each request and answers with the
/// result it was given.
pub struct FakeLoader {
    pub result: RefCell<LoadResult>,
    pub requests: RefCell<Vec<OutgoingRequest>>,
}

impl FakeLoader {
    /// A loader that answers with `status` and `body`.
    pub fn answering(status: i32, body: &[u8]) -> Rc<Self> {
        Rc::new(Self {
            result: RefCell::new(LoadResult {
                headers: Some(Rc::new(headers_with_status(status))),
                net_error_code: 0,
                body: Some(body.to_vec()),
            }),
            requests: RefCell::new(Vec::new()),
        })
    }
}

impl RequestLoader for FakeLoader {
    fn load(&self, request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>) {
        self.requests.borrow_mut().push(request);
        let result = self.result.borrow().clone();
        callback(result);
    }

    fn oauth2_chrome_client_id(&self) -> String {
        "chrome-client".to_owned()
    }

    fn add_default_api_key(
        &self,
        _headers: &mut components_endpoint_fetcher_s1::endpoint_fetcher::HeaderList,
        _channel: components_variations_s2::channel::Channel,
    ) {
    }
}

/// The header parsing callbacks. They are not used by the tests, since the
/// status line alone is parsed.
struct TestDeps;

impl ResponseHeadersDeps for TestDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// The response headers of a reply with `status`.
pub fn headers_with_status(status: i32) -> HttpResponseHeaders {
    let raw = format!("HTTP/1.1 {status} Status\0\0");
    HttpResponseHeaders::new(&TestDeps, raw.as_bytes())
}

/// A signed-in account, for the events of the identity.
pub fn test_account() -> CoreAccountInfo {
    CoreAccountInfo {
        gaia: GaiaId::new("gaia-id".to_owned()),
        email: "test@gmail.com".to_owned(),
        ..CoreAccountInfo::default()
    }
}

/// The event of signing in to [`test_account`].
pub fn sign_in_event() -> PrimaryAccountChangeEvent {
    PrimaryAccountChangeEvent::new(
        PrimaryAccountChangeState::default(),
        PrimaryAccountChangeState::new(test_account(), ConsentLevel::Signin),
        EventSource::AccessPoint(AccessPoint::StartPage),
    )
}

/// The event of signing out of [`test_account`].
pub fn sign_out_event() -> PrimaryAccountChangeEvent {
    PrimaryAccountChangeEvent::new(
        PrimaryAccountChangeState::new(test_account(), ConsentLevel::Signin),
        PrimaryAccountChangeState::default(),
        EventSource::ProfileSignout(ProfileSignout::UserClickedSignoutSettings),
    )
}
