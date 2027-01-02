// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `projector_xhr_sender.rs`. The C++ has no unit test for this file,
//! so the expected values are read from the C++ source.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::Mode;
use components_signin_s5::account_info::CoreAccountInfo;
use components_user_manager_s1::account_id::empty_account_id;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_ACCESS_DENIED, ERR_FAILED, ERR_TIMED_OUT, OK};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::projector_oauth_token_fetcher::{
    AccessTokenFetchCompletion, AccessTokenFetcherHandle, OAuthIdentityManager,
};
use crate::projector_xhr_sender::{
    get_js_net_error_code_from_net_error, request_type_to_string, JsNetErrorCode,
    ProjectorXhrEnvironment, ProjectorXhrSender, RequestType, SendRequestCallback, XhrResponse,
    XhrResponseCode,
};
use crate::simple_url_loader::{
    LoadResult, LoaderOptions, ResourceRequest, SimpleUrlLoaderFactory,
};

const PRIMARY_EMAIL: &str = "primary@example.com";
const API_KEY: &str = "test-key";

struct TestEnvironment;

impl ProjectorXhrEnvironment for TestEnvironment {
    fn api_key(&self) -> String {
        API_KEY.to_string()
    }
    fn is_dvs_playback_endpoint_enabled(&self) -> bool {
        false
    }
}

/// A fake network that answers every request with the same result, and keeps
/// the requests.
struct FakeLoaderFactory {
    result: LoadResult,
    requests: RefCell<Vec<(ResourceRequest, LoaderOptions)>>,
}

impl SimpleUrlLoaderFactory for FakeLoaderFactory {
    fn download_to_string(
        &self,
        request: ResourceRequest,
        options: LoaderOptions,
        on_complete: Box<dyn FnOnce(LoadResult)>,
    ) -> Box<dyn Any> {
        self.requests.borrow_mut().push((request, options));
        on_complete(self.result.clone());
        Box::new(())
    }
}

/// A fake identity manager with one account, which keeps the fetches.
struct FakeIdentityManager {
    primary: CoreAccountInfo,
    pending: RefCell<Vec<AccessTokenFetchCompletion>>,
    removed: RefCell<Vec<String>>,
}

impl OAuthIdentityManager for FakeIdentityManager {
    type Account = String;

    fn get_extended_account_info_for_accounts_with_refresh_token(&self) -> Vec<String> {
        vec![PRIMARY_EMAIL.to_string()]
    }

    fn account_email(account: &String) -> &str {
        account
    }

    fn get_primary_account_info(&self, _consent: ConsentLevel) -> CoreAccountInfo {
        self.primary.clone()
    }

    fn get_primary_account_id(&self, _consent: ConsentLevel) -> CoreAccountId {
        self.primary.account_id.clone()
    }

    fn find_account_id_by_email(&self, email: &str) -> CoreAccountId {
        CoreAccountId::from_email(email)
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: &CoreAccountId,
        consumer: OAuthConsumerId,
        callback: AccessTokenFetchCompletion,
        mode: Mode,
    ) -> AccessTokenFetcherHandle {
        assert_eq!(consumer, OAuthConsumerId::ProjectorTokenFetcher);
        assert_eq!(mode, Mode::Immediate);
        self.pending.borrow_mut().push(callback);
        Box::new(())
    }

    fn remove_access_token_from_cache(
        &self,
        _account_id: &CoreAccountId,
        _consumer: OAuthConsumerId,
        token: &str,
    ) {
        self.removed.borrow_mut().push(token.to_string());
    }
}

fn identity_manager() -> Rc<FakeIdentityManager> {
    Rc::new(FakeIdentityManager {
        primary: CoreAccountInfo {
            account_id: CoreAccountId::from_email(PRIMARY_EMAIL),
            email: PRIMARY_EMAIL.to_string(),
            ..Default::default()
        },
        pending: RefCell::new(Vec::new()),
        removed: RefCell::new(Vec::new()),
    })
}

fn ok_response(body: &str) -> LoadResult {
    LoadResult {
        response_body: Some(body.as_bytes().to_vec()),
        response_code: Some(200),
        net_error: OK,
    }
}

/// Runs `send` and returns the response it gives.
fn send_and_capture(
    sender: &ProjectorXhrSender<FakeIdentityManager>,
    url: &str,
    use_api_key: bool,
    account_email: Option<&str>,
) -> Rc<RefCell<Option<XhrResponse>>> {
    let slot: Rc<RefCell<Option<XhrResponse>>> = Rc::new(RefCell::new(None));
    let slot_for_callback = slot.clone();
    let callback: SendRequestCallback = Box::new(move |response| {
        *slot_for_callback.borrow_mut() = Some(response);
    });
    let target: GURL = gurl(url);
    sender.send(
        &target,
        RequestType::Get,
        None,
        false,
        use_api_key,
        callback,
        None,
        account_email.map(str::to_string),
    );
    slot
}

fn make_sender(
    identity: Rc<FakeIdentityManager>,
    factory: Rc<FakeLoaderFactory>,
) -> ProjectorXhrSender<FakeIdentityManager> {
    ProjectorXhrSender::new(
        identity,
        factory,
        Rc::new(TestEnvironment),
        empty_account_id().clone(),
    )
}

#[test]
fn request_type_strings() {
    assert_eq!(request_type_to_string(RequestType::Post), "POST");
    assert_eq!(request_type_to_string(RequestType::Get), "GET");
    assert_eq!(request_type_to_string(RequestType::Patch), "PATCH");
    assert_eq!(request_type_to_string(RequestType::Delete), "DELETE");
}

#[test]
fn net_error_mapping() {
    assert_eq!(
        get_js_net_error_code_from_net_error(OK),
        JsNetErrorCode::NoError
    );
    assert_eq!(
        get_js_net_error_code_from_net_error(ERR_ACCESS_DENIED),
        JsNetErrorCode::AccessDenied
    );
    assert_eq!(
        get_js_net_error_code_from_net_error(ERR_ABORTED),
        JsNetErrorCode::Abort
    );
    assert_eq!(
        get_js_net_error_code_from_net_error(ERR_TIMED_OUT),
        JsNetErrorCode::Timeout
    );
    assert_eq!(
        get_js_net_error_code_from_net_error(ERR_FAILED),
        JsNetErrorCode::HttpError
    );
}

#[test]
fn url_outside_the_allowlist_is_refused_without_a_request() {
    let factory = Rc::new(FakeLoaderFactory {
        result: ok_response(""),
        requests: RefCell::new(Vec::new()),
    });
    let sender = make_sender(identity_manager(), factory.clone());
    let slot = send_and_capture(&sender, "https://example.com/drive/v3/files/x", true, None);
    let response = slot.borrow().clone().expect("the callback ran");
    assert_eq!(response.response_code, XhrResponseCode::UnsupportedUrl);
    assert!(factory.requests.borrow().is_empty());
}

#[test]
fn api_key_request_is_sent_without_a_token() {
    let factory = Rc::new(FakeLoaderFactory {
        result: ok_response("{\"ok\":true}"),
        requests: RefCell::new(Vec::new()),
    });
    let sender = make_sender(identity_manager(), factory.clone());
    let slot = send_and_capture(
        &sender,
        "https://www.googleapis.com/drive/v3/files/abc",
        true,
        None,
    );
    let response = slot.borrow().clone().expect("the callback ran");
    assert_eq!(response.response_code, XhrResponseCode::Success);
    assert_eq!(response.response, b"{\"ok\":true}".to_vec());
    assert_eq!(response.net_error_code, Some(JsNetErrorCode::NoError));

    let requests = factory.requests.borrow();
    assert_eq!(requests.len(), 1);
    let (request, options) = &requests[0];
    assert_eq!(
        request.url.spec(),
        format!("https://www.googleapis.com/drive/v3/files/abc?key={API_KEY}").as_bytes()
    );
    assert_eq!(request.method, "GET");
    assert!(request.redirect_error);
    assert!(!request.include_credentials);
    assert!(request
        .headers
        .iter()
        .all(|(name, _)| !name.eq_ignore_ascii_case("Authorization")));
    assert!(request
        .headers
        .iter()
        .any(|(name, value)| name == "Accept" && value == "application/json"));
    assert!(options.allow_http_error_results);
    assert_eq!(options.max_retries, 3);
    assert!(options.upload.is_none());
    assert!(options.max_body_size.is_none());
}

#[test]
fn unknown_account_email_is_refused() {
    let factory = Rc::new(FakeLoaderFactory {
        result: ok_response(""),
        requests: RefCell::new(Vec::new()),
    });
    let sender = make_sender(identity_manager(), factory.clone());
    let slot = send_and_capture(
        &sender,
        "https://www.googleapis.com/drive/v3/files/abc",
        false,
        Some("stranger@example.com"),
    );
    let response = slot.borrow().clone().expect("the callback ran");
    assert_eq!(response.response_code, XhrResponseCode::InvalidAccountEmail);
    assert!(factory.requests.borrow().is_empty());
}

#[test]
fn oauth_request_uses_the_token_from_the_primary_account() {
    let identity = identity_manager();
    let factory = Rc::new(FakeLoaderFactory {
        result: ok_response("done"),
        requests: RefCell::new(Vec::new()),
    });
    let sender = make_sender(identity.clone(), factory.clone());
    let slot = send_and_capture(
        &sender,
        "https://www.googleapis.com/drive/v3/files/abc",
        false,
        None,
    );
    assert!(slot.borrow().is_none());

    // The token fetch completes, and the request is sent with the token.
    let completion = identity.pending.borrow_mut().remove(0);
    completion(
        GoogleServiceAuthError::auth_error_none(),
        AccessTokenInfo::new(
            "tok".to_string(),
            Time::from_origin(TimeDelta::from_secs_f64(4.0e9)),
            String::new(),
        ),
    );

    let response = slot.borrow().clone().expect("the callback ran");
    assert_eq!(response.response_code, XhrResponseCode::Success);
    let requests = factory.requests.borrow();
    let (request, _) = &requests[0];
    assert!(request
        .headers
        .iter()
        .any(|(name, value)| name == "Authorization" && value == "Bearer tok"));
}

#[test]
fn unauthorized_response_invalidates_the_token() {
    let identity = identity_manager();
    let factory = Rc::new(FakeLoaderFactory {
        result: LoadResult {
            response_body: Some(b"denied".to_vec()),
            response_code: Some(401),
            net_error: OK,
        },
        requests: RefCell::new(Vec::new()),
    });
    let sender = make_sender(identity.clone(), factory);
    let slot = send_and_capture(
        &sender,
        "https://www.googleapis.com/drive/v3/files/abc",
        true,
        None,
    );
    let response = slot.borrow().clone().expect("the callback ran");
    // The body of a non-2xx response is passed on, with the failure code.
    assert_eq!(response.response_code, XhrResponseCode::XhrFetchFailure);
    assert_eq!(response.response, b"denied".to_vec());
    // With an API key the token is empty, and it is invalidated all the same.
    assert_eq!(*identity.removed.borrow(), vec![String::new()]);
}
