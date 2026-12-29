// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/user_info_fetcher.h` and `.cc`.
//!
//! The C++ `SimpleURLLoader` and its shared URL loader factory are not in the
//! tree that this crate uses. The download is the trait [`UserInfoLoader`],
//! which the caller implements. The C++ `UMA` histograms are recorded to a
//! per-thread [`Histograms`] recorder, read with [`uma_histograms`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use components_policy_s2::features::POLICY_USER_INFO_FETCHER_USE_OMIT_BUG_WORKAROUND;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_error_list::{Error as NetError, ERR_FAILED, OK};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `EnterpriseUserInfoFetchStatus`. Persisted to histograms, so the values are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EnterpriseUserInfoFetchStatus {
    Success = 0,
    FailedWithNetworkError = 1,
    CantParseJsonInResponse = 2,
    ResponseIsNotDict = 3,
}

impl EnterpriseUserInfoFetchStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ResponseIsNotDict;
}

/// `UserInfoFetcher::Delegate`. The delegate may drop the fetcher in these
/// callbacks.
pub trait UserInfoFetcherDelegate {
    /// `OnGetUserInfoSuccess(response)`: the parsed response.
    fn on_get_user_info_success(&self, response: &Dict);

    /// `OnGetUserInfoFailure(error)`.
    fn on_get_user_info_failure(&self, error: &GoogleServiceAuthError);
}

/// The request that [`UserInfoFetcher::start`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserInfoRequest {
    /// The URL of the UserInfo API.
    pub url: GURL,
    /// The `Authorization` header value, `Bearer <token>`.
    pub authorization: String,
    /// The credentials mode of the request.
    pub credentials_mode: CredentialsMode,
}

/// What a download reports when it completes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadResult {
    /// The network error, `net::OK` on success.
    pub net_error: NetError,
    /// The HTTP response code. `None` if the response has no headers.
    pub response_code: Option<i32>,
    /// The body, `None` if there is none.
    pub body: Option<Vec<u8>>,
}

/// A download that is running. Dropping it cancels the download, as the C++
/// `SimpleURLLoader` does.
pub trait UserInfoDownload {}

impl<T: ?Sized> UserInfoDownload for T {}

/// The network part of the fetcher: `SimpleURLLoader::DownloadToString` with
/// the shared URL loader factory.
pub trait UserInfoLoader {
    /// Starts the download of `request`, with at most `max_body_size` bytes.
    /// `on_complete` is called with the result. The returned handle keeps the
    /// download running.
    fn download_to_string(
        &self,
        request: UserInfoRequest,
        max_body_size: usize,
        on_complete: Box<dyn FnOnce(DownloadResult)>,
    ) -> Box<dyn UserInfoDownload>;
}

/// The URL host that the legacy host replaces.
const LEGACY_GOOGLE_APIS_HOST: &str = "www.googleapis.com";

/// `MakeAuthorizationHeader`: `Bearer <token>`.
fn make_authorization_header(auth_token: &str) -> String {
    format!("Bearer {auth_token}")
}

/// `SwitchBackToLegacyHostIfNeeded`: replaces the host of the User Info API URL
/// with the legacy host if the URL is on the new OAuth2 host.
fn switch_back_to_legacy_host_if_needed(url: &GURL) -> GURL {
    if url.get_host() == b"oauth2.googleapis.com" {
        let mut replace_host = Replacements::<u8>::default();
        replace_host.set_host_str(LEGACY_GOOGLE_APIS_HOST.as_bytes());
        return url.replace_components(&Url::default(), &replace_host);
    }
    url.clone()
}

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms that this thread's user info fetches have recorded.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Forgets the histograms that this thread has recorded.
pub fn clear_uma_histograms() {
    UMA_HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}

/// `RecordFetchStatus`.
fn record_fetch_status(status: EnterpriseUserInfoFetchStatus) {
    UMA_HISTOGRAMS.with(|histograms| {
        histograms
            .borrow()
            .record("Enterprise.UserInfoFetch.Status", status as i64)
    });
}

/// `RecordHttpErrorCode`.
fn record_http_error_code(code: i32) {
    UMA_HISTOGRAMS.with(|histograms| {
        histograms
            .borrow()
            .record("Enterprise.UserInfoFetch.HttpErrorCode", i64::from(code))
    });
}

/// The state that the fetcher and the completion callback share.
struct Inner {
    /// `delegate_`.
    delegate: Rc<dyn UserInfoFetcherDelegate>,
    /// `url_loader_`: the download that is running, if any.
    url_loader: Option<Box<dyn UserInfoDownload>>,
}

/// `UserInfoFetcher`: makes a UserInfo request, parses the response, and
/// notifies the delegate when the request is complete.
pub struct UserInfoFetcher {
    inner: Rc<RefCell<Inner>>,
    loader: Rc<dyn UserInfoLoader>,
}

impl UserInfoFetcher {
    /// `UserInfoFetcher(delegate, url_loader_factory)`. The delegate must not be
    /// shared with a fetcher that finishes after it.
    pub fn new(delegate: Rc<dyn UserInfoFetcherDelegate>, loader: Rc<dyn UserInfoLoader>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                delegate,
                url_loader: None,
            })),
            loader,
        }
    }

    /// `Start(access_token)`: starts the UserInfo request with the OAuth2
    /// `access_token`. `oauth_user_info_url` is `GaiaUrls::oauth_user_info_url()`,
    /// and the credentials mode depends on the feature state in `features`.
    pub fn start(&self, access_token: &str, oauth_user_info_url: &GURL, features: &FeatureList) {
        let credentials_mode =
            if features.is_enabled(&POLICY_USER_INFO_FETCHER_USE_OMIT_BUG_WORKAROUND) {
                get_omit_credentials_mode_for_gaia_requests()
            } else {
                CredentialsMode::kOmit
            };
        let request = UserInfoRequest {
            url: switch_back_to_legacy_host_if_needed(oauth_user_info_url),
            authorization: make_authorization_header(access_token),
            credentials_mode,
        };
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        let on_complete: Box<dyn FnOnce(DownloadResult)> = Box::new(move |result| {
            if let Some(inner) = weak.upgrade() {
                UserInfoFetcher::complete(&inner, result);
            }
        });
        // 1 MiB.
        let download = self
            .loader
            .download_to_string(request, 1024 * 1024, on_complete);
        // Replacing the old download cancels it, as the C++ assignment does. The
        // old one is dropped after the borrow ends, since dropping it may run code.
        let previous = self.inner.borrow_mut().url_loader.replace(download);
        drop(previous);
    }

    /// `OnFetchComplete(body)`: called when the download has completed.
    pub fn on_fetch_complete(&self, result: DownloadResult) {
        UserInfoFetcher::complete(&self.inner, result);
    }

    /// The body of `OnFetchComplete`, for the shared state.
    fn complete(inner: &Rc<RefCell<Inner>>, result: DownloadResult) {
        // The download is released after the delegate has been called, as the
        // local `url_loader` of the C++ function is.
        let url_loader = inner.borrow_mut().url_loader.take();
        let delegate = inner.borrow().delegate.clone();

        let mut error = GoogleServiceAuthError::auth_error_none();
        if result.net_error != OK {
            record_fetch_status(EnterpriseUserInfoFetchStatus::FailedWithNetworkError);
            if let Some(response_code) = result.response_code {
                error = GoogleServiceAuthError::from_connection_error(ERR_FAILED);
                record_http_error_code(response_code);
            } else {
                error = GoogleServiceAuthError::from_connection_error(result.net_error);
            }
        }

        if error.state() != State::None {
            delegate.on_get_user_info_failure(&error);
            drop(url_loader);
            return;
        }

        // Successfully fetched userinfo from the server: parse it and hand it off
        // to the delegate.
        let parsed_value = result
            .body
            .as_deref()
            .and_then(|body| std::str::from_utf8(body).ok())
            .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
        match parsed_value {
            Some(Value::Dict(dict)) => {
                record_fetch_status(EnterpriseUserInfoFetchStatus::Success);
                delegate.on_get_user_info_success(&dict);
            }
            parsed => {
                let status = if parsed.is_some() {
                    EnterpriseUserInfoFetchStatus::ResponseIsNotDict
                } else {
                    EnterpriseUserInfoFetchStatus::CantParseJsonInResponse
                };
                record_fetch_status(status);
                delegate.on_get_user_info_failure(&GoogleServiceAuthError::from_connection_error(
                    ERR_FAILED,
                ));
            }
        }
        drop(url_loader);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE;
    use url_parse_s1::gurl;

    const USER_INFO_URL: &str = "https://www.googleapis.com/oauth2/v1/userinfo";
    const USER_INFO_RESPONSE: &str =
        "{  \"email\": \"test_user@test.com\",  \"verified_email\": true,  \"hd\": \"test.com\"}";

    /// A download that the test has not completed yet.
    struct PendingRequest {
        request: UserInfoRequest,
        on_complete: Box<dyn FnOnce(DownloadResult)>,
    }

    /// The loader of the tests: it keeps the requests, and the test completes
    /// them.
    #[derive(Default)]
    struct FakeLoader {
        pending: RefCell<Vec<PendingRequest>>,
    }

    impl UserInfoLoader for FakeLoader {
        fn download_to_string(
            &self,
            request: UserInfoRequest,
            _max_body_size: usize,
            on_complete: Box<dyn FnOnce(DownloadResult)>,
        ) -> Box<dyn UserInfoDownload> {
            self.pending.borrow_mut().push(PendingRequest {
                request,
                on_complete,
            });
            Box::new(())
        }
    }

    impl FakeLoader {
        /// Completes the first pending request for `url` with `body` and the HTTP
        /// `response_code`. Returns false if there is no such request.
        fn simulate_response(&self, url: &str, body: Option<&str>, response_code: i32) -> bool {
            let pending = {
                let mut pending = self.pending.borrow_mut();
                let Some(index) = pending
                    .iter()
                    .position(|request| request.request.url.spec() == url.as_bytes())
                else {
                    return false;
                };
                pending.remove(index)
            };
            // HTTP error codes fail the request, as the loader does.
            let net_error = if response_code >= 400 {
                ERR_HTTP_RESPONSE_CODE_FAILURE
            } else {
                OK
            };
            (pending.on_complete)(DownloadResult {
                net_error,
                response_code: Some(response_code),
                body: body.map(|body| body.as_bytes().to_vec()),
            });
            true
        }

        /// The request that is pending at `index`.
        fn pending_request(&self, index: usize) -> Option<UserInfoRequest> {
            self.pending
                .borrow()
                .get(index)
                .map(|pending| pending.request.clone())
        }
    }

    #[derive(Default)]
    struct RecordingDelegate {
        successes: RefCell<Vec<Dict>>,
        failures: RefCell<Vec<GoogleServiceAuthError>>,
    }

    impl UserInfoFetcherDelegate for RecordingDelegate {
        fn on_get_user_info_success(&self, response: &Dict) {
            self.successes.borrow_mut().push(response.clone());
        }

        fn on_get_user_info_failure(&self, error: &GoogleServiceAuthError) {
            self.failures.borrow_mut().push(error.clone());
        }
    }

    /// A fetcher with a recording delegate and a fake loader, and the histograms
    /// of this thread cleared.
    fn setup() -> (UserInfoFetcher, Rc<RecordingDelegate>, Rc<FakeLoader>) {
        clear_uma_histograms();
        let delegate = Rc::new(RecordingDelegate::default());
        let loader = Rc::new(FakeLoader::default());
        let fetcher = UserInfoFetcher::new(
            delegate.clone() as Rc<dyn UserInfoFetcherDelegate>,
            loader.clone() as Rc<dyn UserInfoLoader>,
        );
        (fetcher, delegate, loader)
    }

    fn start(fetcher: &UserInfoFetcher, features: &FeatureList) {
        fetcher.start("access_token", &gurl(USER_INFO_URL), features);
    }

    #[test]
    fn failed_fetch() {
        let (fetcher, delegate, loader) = setup();
        start(&fetcher, &FeatureList::default());

        // Fake a failed fetch: the failure callback is invoked.
        assert!(loader.simulate_response(USER_INFO_URL, Some(""), 500));

        assert_eq!(delegate.failures.borrow().len(), 1);
        assert!(delegate.successes.borrow().is_empty());
        let histograms = uma_histograms();
        assert_eq!(
            histograms.samples("Enterprise.UserInfoFetch.Status"),
            vec![EnterpriseUserInfoFetchStatus::FailedWithNetworkError as i64]
        );
        assert_eq!(
            histograms.samples("Enterprise.UserInfoFetch.HttpErrorCode"),
            vec![500]
        );
    }

    #[test]
    fn successful_fetch() {
        let (fetcher, delegate, loader) = setup();
        start(&fetcher, &FeatureList::default());

        assert!(loader.simulate_response(USER_INFO_URL, Some(USER_INFO_RESPONSE), 200));

        let mut expected = Dict::new();
        expected.insert(
            "email".to_owned(),
            Value::String("test_user@test.com".to_owned()),
        );
        expected.insert("verified_email".to_owned(), Value::Bool(true));
        expected.insert("hd".to_owned(), Value::String("test.com".to_owned()));
        assert_eq!(*delegate.successes.borrow(), vec![expected]);
        assert!(delegate.failures.borrow().is_empty());
        assert_eq!(
            uma_histograms().samples("Enterprise.UserInfoFetch.Status"),
            vec![EnterpriseUserInfoFetchStatus::Success as i64]
        );
    }

    #[test]
    fn fetch_response_not_parsable_to_json() {
        let (fetcher, delegate, loader) = setup();
        start(&fetcher, &FeatureList::default());

        assert!(loader.simulate_response(USER_INFO_URL, Some("<content>not json</content>"), 200));

        assert_eq!(
            *delegate.failures.borrow(),
            vec![GoogleServiceAuthError::from_connection_error(ERR_FAILED)]
        );
        assert!(delegate.successes.borrow().is_empty());
        assert_eq!(
            uma_histograms().samples("Enterprise.UserInfoFetch.Status"),
            vec![EnterpriseUserInfoFetchStatus::CantParseJsonInResponse as i64]
        );
    }

    #[test]
    fn fetch_response_not_dict() {
        let (fetcher, delegate, loader) = setup();
        start(&fetcher, &FeatureList::default());

        assert!(loader.simulate_response(USER_INFO_URL, Some("[1, 2, 3]"), 200));

        assert_eq!(
            *delegate.failures.borrow(),
            vec![GoogleServiceAuthError::from_connection_error(ERR_FAILED)]
        );
        assert!(delegate.successes.borrow().is_empty());
        assert_eq!(
            uma_histograms().samples("Enterprise.UserInfoFetch.Status"),
            vec![EnterpriseUserInfoFetchStatus::ResponseIsNotDict as i64]
        );
    }

    #[test]
    fn credentials_mode_default() {
        let (fetcher, _delegate, loader) = setup();
        start(&fetcher, &FeatureList::default());

        let request = loader.pending_request(0).expect("a pending request");
        assert_eq!(request.credentials_mode, CredentialsMode::kOmit);
    }

    #[test]
    fn credentials_mode_feature_disabled() {
        let (fetcher, _delegate, loader) = setup();
        let mut features = FeatureList::default();
        features.set_enabled(&POLICY_USER_INFO_FETCHER_USE_OMIT_BUG_WORKAROUND, false);
        start(&fetcher, &features);

        let request = loader.pending_request(0).expect("a pending request");
        assert_eq!(request.credentials_mode, CredentialsMode::kOmit);
    }

    #[test]
    fn credentials_mode_feature_enabled() {
        let (fetcher, _delegate, loader) = setup();
        let mut features = FeatureList::default();
        features.set_enabled(&POLICY_USER_INFO_FETCHER_USE_OMIT_BUG_WORKAROUND, true);
        start(&fetcher, &features);

        let request = loader.pending_request(0).expect("a pending request");
        assert_eq!(
            request.credentials_mode,
            get_omit_credentials_mode_for_gaia_requests()
        );
    }
}
