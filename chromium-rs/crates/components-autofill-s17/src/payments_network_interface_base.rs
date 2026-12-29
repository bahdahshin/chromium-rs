// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_network_interface_base.{h,cc}`.
//!
//! [`PaymentsNetworkInterfaceBase`] issues one Payments request at a time and
//! turns the response into a [`PaymentsRpcResult`]. Starting a new request
//! cancels the request that is pending.
//!
//! Ownership: the C++ class is owned by its caller and its callbacks hold raw
//! pointers to it. Here the state is `Rc<RefCell<Inner>>`, and the callbacks
//! (the URL loader, the access token fetcher) hold a `Weak` to it. A callback
//! that finds the interface gone does nothing.
//!
//! The C++ calls into the delegate while `request_` is still set. Here the
//! request is taken out first and no borrow is held during the call, so a
//! delegate that calls back into the interface is safe.
//!
//! Token fetches: `identity_manager_->CreateAccessTokenFetcherForAccount()` is
//! the trait method `start_access_token_fetch`. The result is reported with
//! [`PaymentsNetworkInterfaceBase::access_token_fetch_finished`], which the
//! owner of the identity manager calls with the fetch id it was given.
//! The C++ `PaymentsAccessTokenFetcher` path reports with
//! [`PaymentsNetworkInterfaceBase::on_access_token_fetch_finished`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use components_autofill_s10::payments_service_url::is_payments_production_enabled;
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::PaymentsRequest;
use components_autofill_s3::autofill_payments_features::AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX;
use components_signin_s1::access_token_info::AccessTokenInfo;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_base_s2::net_error_list::ERR_TIMED_OUT;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;

use crate::payments_access_token_fetcher::{FetchId, PaymentsAccessTokenFetcher};
use crate::payments_network_common::{
    annotation_tag, fetch_local_id, fetch_owner, get_request_url, response_code_of,
    rpc_result_for_ok_response, tagged_fetch_id, OwnerTaggedIdentity, PaymentsNetworkDeps, HTTP_OK,
    HTTP_REQUEST_TIMEOUT, HTTP_UNAUTHORIZED,
};

/// The owner of the fetches that the interface starts itself (`token_fetcher_`).
const INTERFACE_FETCH_OWNER: u32 = 0;

/// The owner of the fetches of the `PaymentsAccessTokenFetcher`.
const PAYMENTS_FETCHER_OWNER: u32 = 1;

/// The text of `policy` and `semantics` of the `payments_sync_cards` annotation.
const TRAFFIC_ANNOTATION_TEXT: &str = r#"
        semantics {
          sender: "Payments"
          description:
            "This service communicates with Google Payments servers to "
            "save/retrieve the user's payment methods (e.g., credit cards, "
            "IBANs) as well as facilitate payments for Pix QR codes."
          trigger:
            "Requests are triggered by a user action, such as selecting a "
            "masked server card from Chromium's credit card autofill dropdown, "
            "submitting a form which has credit card information, or accepting "
            "the prompt to save a credit card to Payments servers."
          data:
            "In case of save, a protocol buffer containing relevant address, "
            "credit card and nickname information which should be saved in "
            "Google Payments servers, along with user credentials. In case of "
            "load, a protocol buffer containing the id of the credit card to "
            "unmask, an encrypted cvc value, an optional updated card "
            "expiration date, and user credentials. For virtual card numbers, "
            "the merchant domain and last 4 digits of cards are extracted from "
            "the web page. For virtual card verification, OTP and 3CSC etc "
            "are collected from the user and sent to Google Payments servers. "
            "For Pix, the QR code detected from the web page is sent to Google "
            "Payments servers. User agent is sent to Google Payments servers "
            "to determine the platform and return the corresponding response."
          destination: GOOGLE_OWNED_SERVICE
          legacy_api_url: "https://payments.google.com/"
          internal {
            contacts: {
                email: "payments-autofill-team@google.com"
            }
          }
          user_data {
            type: USER_CONTENT
            type: CREDIT_CARD_DATA
            type: SENSITIVE_URL
            type: PROFILE_DATA
            type: WEB_CONTENT
            type: GAIA_ID
          }
          last_reviewed: "2024-01-24"
        }
        policy {
          cookies_allowed: NO
          setting:
            "Users can enable or disable this feature in Chromium settings by "
            "toggling 'Credit cards and addresses using Google Payments', "
            "under 'Advanced sync settings...'. This feature is enabled by "
            "default."
          chrome_policy {
            AutoFillEnabled {
              policy_options {mode: MANDATORY}
              AutoFillEnabled: false
            }
          }
        }"#;

/// The state of the interface. Callbacks reach it through a `Weak`.
struct Inner {
    /// The dependencies, which the constructor takes.
    deps: PaymentsNetworkDeps,
    /// `is_off_the_record_`: incognito mode.
    is_off_the_record: bool,
    /// `request_`: the current request.
    request: Option<Box<dyn PaymentsRequest>>,
    /// `resource_request_`: taken by `set_oauth2_token_and_start_request`.
    resource_request: Option<Box<ResourceRequest>>,
    /// `simple_url_loader_`: the loader of the current request.
    simple_url_loader: Option<Rc<SimpleURLLoader>>,
    /// `token_fetcher_`: the id of the token fetch in flight, when the
    /// fetcher is the identity manager directly.
    token_fetch_id: Option<FetchId>,
    /// `payments_access_token_fetcher_`. Taken out while it runs, see
    /// [`PaymentsNetworkInterfaceBase::take_payments_fetcher`].
    payments_access_token_fetcher: Option<PaymentsAccessTokenFetcher>,
    /// Counts the cancellations, so that a fetcher which is taken out during
    /// a cancellation is not put back.
    cancel_generation: u64,
    /// `access_token_`: the OAuth2 token, or empty if not fetched.
    access_token: String,
    /// `has_retried_authorization_`.
    has_retried_authorization: bool,
    /// The next id of a fetch that the interface starts itself.
    next_fetch_id: FetchId,
    /// The weak pointer that the callbacks take.
    self_weak: Weak<RefCell<Inner>>,
}

/// `PaymentsNetworkInterfaceBase`.
pub struct PaymentsNetworkInterfaceBase {
    inner: Rc<RefCell<Inner>>,
}

impl PaymentsNetworkInterfaceBase {
    /// The constructor. `is_off_the_record` denotes incognito mode.
    pub fn new(deps: PaymentsNetworkDeps, is_off_the_record: bool) -> Self {
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(Inner {
                deps,
                is_off_the_record,
                request: None,
                resource_request: None,
                simple_url_loader: None,
                token_fetch_id: None,
                payments_access_token_fetcher: None,
                cancel_generation: 0,
                access_token: String::new(),
                has_retried_authorization: false,
                next_fetch_id: 0,
                self_weak: weak.clone(),
            })
        });
        Self { inner }
    }

    /// Returns the interface of a state that is still alive.
    fn from_weak(weak: &Weak<RefCell<Inner>>) -> Option<Self> {
        weak.upgrade().map(|inner| Self { inner })
    }

    /// `CancelRequest()`: cancels and clears the current request.
    pub fn cancel_request(&self) {
        let released = {
            let mut s = self.inner.borrow_mut();
            s.cancel_generation = s.cancel_generation.wrapping_add(1);
            s.token_fetch_id = None;
            s.has_retried_authorization = false;
            s.access_token.clear();
            (
                s.request.take(),
                s.resource_request.take(),
                s.simple_url_loader.take(),
                s.payments_access_token_fetcher.take(),
            )
        };
        // The order of the C++ resets. Nothing runs while a borrow is held.
        drop(released);
    }

    /// `set_url_loader_factory_for_testing`.
    pub fn set_url_loader_factory_for_testing(
        &self,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    ) {
        self.inner.borrow_mut().deps.url_loader_factory = url_loader_factory;
    }

    /// `set_access_token_for_testing`.
    pub fn set_access_token_for_testing(&self, access_token: String) {
        self.inner.borrow_mut().access_token = access_token;
    }

    /// `IssueRequest`: starts `request`, after an OAuth2 token is available.
    pub fn issue_request(&self, request: Box<dyn PaymentsRequest>) {
        let previous = {
            let mut s = self.inner.borrow_mut();
            let previous = s.request.replace(request);
            s.has_retried_authorization = false;
            previous
        };
        drop(previous);

        self.initialize_resource_request();

        let (use_payments_fetcher, token_is_empty) = {
            let s = self.inner.borrow();
            (
                s.deps
                    .features
                    .is_enabled(&AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX),
                s.access_token.is_empty(),
            )
        };
        if token_is_empty || use_payments_fetcher {
            self.start_token_fetch(false);
        } else {
            self.set_oauth2_token_and_start_request();
        }
    }

    /// `InitializeResourceRequest()`: creates `resource_request_`, which
    /// `set_oauth2_token_and_start_request` uses later.
    pub fn initialize_resource_request(&self) {
        let mut s = self.inner.borrow_mut();
        let path = s
            .request
            .as_mut()
            .map(|request| request.get_request_url_path())
            .unwrap_or_default();
        let url = get_request_url(&s.deps.command_line, &path);
        let mut resource_request = Box::<ResourceRequest>::default();
        resource_request.url = url;
        resource_request.load_flags = LOAD_DISABLE_CACHE;
        resource_request.credentials_mode = CredentialsMode::kOmit;
        resource_request.method = b"POST".to_vec();
        s.resource_request = Some(resource_request);
    }

    /// `OnSimpleLoaderComplete`: the body callback of the loader. Takes the
    /// response code from the loader, then runs the internal handling.
    pub fn on_simple_loader_complete(&self, response_body: Option<Vec<u8>>) {
        let loader = self.inner.borrow().simple_url_loader.clone();
        let response_code = loader.as_deref().map_or(-1, response_code_of);
        self.on_simple_loader_complete_internal(response_code, &response_body.unwrap_or_default());
    }

    /// `OnSimpleLoaderCompleteInternal`: maps the response to a result, and
    /// reports it to the request. A 401 response starts one token refresh.
    ///
    /// The C++ flag `kAllowReentryFromRespondToDelegate` is not read. The
    /// request is always taken out before the delegate runs, which is the
    /// behaviour the flag turns on.
    pub fn on_simple_loader_complete_internal(&self, response_code: i32, data: &[u8]) {
        let request_info = self.inner.borrow().request.as_ref().map(|request| {
            (
                request.get_timeout().is_some(),
                request.get_histogram_name(),
            )
        });
        let Some((has_timeout, histogram_name)) = request_info else {
            // No request: nothing to report.
            return;
        };

        // Only the successful responses and the client-side timeouts are
        // compared, to measure the effect of the timeouts on saves.
        if has_timeout && (response_code == HTTP_OK || response_code == ERR_TIMED_OUT) {
            let name =
                format!("Autofill.PaymentsNetworkInterface.{histogram_name}.ClientSideTimedOut");
            self.inner
                .borrow()
                .deps
                .histograms
                .record(&name, i64::from(response_code == ERR_TIMED_OUT));
        }

        let result = match response_code {
            HTTP_OK => {
                let mut s = self.inner.borrow_mut();
                match s.request.as_mut() {
                    Some(request) => rpc_result_for_ok_response(request.as_mut(), data),
                    None => PaymentsRpcResult::PermanentFailure,
                }
            }
            HTTP_UNAUTHORIZED => {
                let already_retried = self.inner.borrow().has_retried_authorization;
                if already_retried {
                    PaymentsRpcResult::PermanentFailure
                } else {
                    self.inner.borrow_mut().has_retried_authorization = true;
                    self.initialize_resource_request();
                    self.start_token_fetch(true);
                    return;
                }
            }
            // The server did not answer in time.
            HTTP_REQUEST_TIMEOUT => PaymentsRpcResult::NetworkError,
            // The request hit the client-side timeout. The server may still
            // complete the call, but the client stopped waiting.
            ERR_TIMED_OUT => PaymentsRpcResult::ClientSideTimeout,
            // Any other response is a generic permanent failure.
            _ => PaymentsRpcResult::PermanentFailure,
        };

        // The request is taken out first, so that the delegate can start a
        // new request from inside its callback.
        let request = self.inner.borrow_mut().request.take();
        if let Some(mut request) = request {
            request.respond_to_delegate(result);
        }
    }

    /// Routes the result of a fetch that the identity manager finished, to
    /// the fetch that gave `fetch_id`. A result of a fetch that is no longer
    /// current is ignored.
    pub fn access_token_fetch_finished(
        &self,
        fetch_id: FetchId,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        match fetch_owner(fetch_id) {
            INTERFACE_FETCH_OWNER => {
                self.interface_access_token_fetch_finished(fetch_id, error, access_token_info)
            }
            PAYMENTS_FETCHER_OWNER => {
                let (mut fetcher, generation) = self.take_payments_fetcher();
                fetcher.access_token_fetch_finished(
                    fetch_local_id(fetch_id),
                    error,
                    access_token_info,
                );
                self.restore_payments_fetcher(fetcher, generation);
            }
            _ => {}
        }
    }

    /// `AccessTokenFetchFinished`: the result of the fetch that the interface
    /// started with `token_fetcher_`.
    fn interface_access_token_fetch_finished(
        &self,
        fetch_id: FetchId,
        error: GoogleServiceAuthError,
        access_token_info: AccessTokenInfo,
    ) {
        {
            let mut s = self.inner.borrow_mut();
            if s.token_fetch_id != Some(fetch_id) {
                return;
            }
            s.token_fetch_id = None;
        }

        if error.state() != State::None {
            self.access_token_error(&error);
            return;
        }

        let has_resource_request = {
            let mut s = self.inner.borrow_mut();
            s.access_token = access_token_info.token;
            s.resource_request.is_some()
        };
        if has_resource_request {
            self.set_oauth2_token_and_start_request();
        }
    }

    /// `OnAccessTokenFetchFinished`: the result of the
    /// `PaymentsAccessTokenFetcher`, which holds either the token or the error.
    pub fn on_access_token_fetch_finished(&self, result: Result<String, GoogleServiceAuthError>) {
        match result {
            Err(error) => self.access_token_error(&error),
            Ok(token) => {
                let has_resource_request = {
                    let mut s = self.inner.borrow_mut();
                    s.access_token = token;
                    s.resource_request.is_some()
                };
                if has_resource_request {
                    self.set_oauth2_token_and_start_request();
                }
            }
        }
    }

    /// `AccessTokenError`: drops the loader and reports a permanent failure.
    /// C++ logs the error, which is not ported here.
    pub fn access_token_error(&self, _error: &GoogleServiceAuthError) {
        let loader = self.inner.borrow_mut().simple_url_loader.take();
        drop(loader);
        let request = self.inner.borrow_mut().request.take();
        if let Some(mut request) = request {
            request.respond_to_delegate(PaymentsRpcResult::PermanentFailure);
        }
    }

    /// `StartTokenFetch`: starts a fetch of the OAuth2 token. With
    /// `invalidate_old`, the cached token is removed from the identity manager
    /// first.
    pub fn start_token_fetch(&self, invalidate_old: bool) {
        let features = self.inner.borrow().deps.features.clone();
        if features.is_enabled(&AUTOFILL_ENABLE_O_AUTH2_TOKEN_FIX) {
            let identity = self.inner.borrow().deps.identity_manager.clone();
            let weak = self.inner.borrow().self_weak.clone();
            let (mut fetcher, generation) = self.take_payments_fetcher();
            {
                let mut guard = identity.borrow_mut();
                let mut tagged = OwnerTaggedIdentity {
                    identity: &mut *guard,
                    owner: PAYMENTS_FETCHER_OWNER,
                };
                fetcher.get_access_token(
                    &mut tagged,
                    &features,
                    invalidate_old,
                    Box::new(move |result| {
                        if let Some(me) = Self::from_weak(&weak) {
                            me.on_access_token_fetch_finished(result);
                        }
                    }),
                );
            }
            self.restore_payments_fetcher(fetcher, generation);
            return;
        }

        // C++ returns while the last fetch is still pending, unless the old
        // token is to be replaced.
        let (identity, account_id, old_token, local_id) = {
            let mut s = self.inner.borrow_mut();
            if !invalidate_old && s.token_fetch_id.is_some() {
                return;
            }
            let account_id = s
                .deps
                .account_info_getter
                .as_ref()
                .map(|getter| getter.get_account_info_for_payments_server().account_id)
                .unwrap_or_default();
            let local_id = s.next_fetch_id;
            s.next_fetch_id = s.next_fetch_id.wrapping_add(1);
            (
                s.deps.identity_manager.clone(),
                account_id,
                s.access_token.clone(),
                local_id,
            )
        };

        if invalidate_old {
            debug_assert!(!old_token.is_empty());
            identity
                .borrow_mut()
                .remove_access_token_from_cache(&account_id, &old_token);
        }
        {
            let mut s = self.inner.borrow_mut();
            s.access_token.clear();
            s.token_fetch_id = Some(tagged_fetch_id(INTERFACE_FETCH_OWNER, local_id));
        }
        identity.borrow_mut().start_access_token_fetch(
            &account_id,
            tagged_fetch_id(INTERFACE_FETCH_OWNER, local_id),
        );
    }

    /// `SetOAuth2TokenAndStartRequest`: sets the token on `resource_request_`,
    /// creates the loader, and starts the download.
    ///
    /// # Panics
    ///
    /// Panics if the client-side timeout is not positive, as `CHECK` does.
    pub fn set_oauth2_token_and_start_request(&self) {
        let (old_loader, loader, factory) = {
            let mut s = self.inner.borrow_mut();
            let Some(mut resource_request) = s.resource_request.take() else {
                return;
            };
            let bearer = format!("Bearer {}", s.access_token);
            resource_request
                .headers
                .set_header(b"Authorization", bearer.as_bytes());

            let (content, content_type, timeout) = match s.request.as_mut() {
                Some(request) => (
                    request.get_request_content(),
                    request.get_request_content_type(),
                    request.get_timeout(),
                ),
                None => return,
            };

            let production = is_payments_production_enabled(&s.deps.command_line);
            let loader = Rc::new(
                s.deps
                    .variations
                    .create_simple_url_loader_with_variations_header(
                        s.deps.task_queue.clone(),
                        resource_request,
                        s.is_off_the_record,
                        annotation_tag("payments_sync_cards", TRAFFIC_ANNOTATION_TEXT),
                    ),
            );
            loader.attach_string_for_upload(content.into_bytes(), Some(content_type.as_bytes()));

            // The sandbox server is slower than production, so the client-side
            // timeout is used only with production.
            if let Some(timeout) = timeout {
                if production {
                    assert!(timeout > TimeDelta::ZERO);
                    loader.set_timeout_duration(timeout);
                }
            }

            let old_loader = s.simple_url_loader.replace(loader.clone());
            let factory: Rc<dyn URLLoaderFactory> = s.deps.url_loader_factory.clone();
            (old_loader, loader, factory)
        };
        drop(old_loader);

        let weak = self.inner.borrow().self_weak.clone();
        loader.download_to_string_of_unbounded_size(
            Some(factory),
            Box::new(move |body| {
                if let Some(me) = Self::from_weak(&weak) {
                    me.on_simple_loader_complete(body);
                }
            }),
        );
    }

    /// Takes the `PaymentsAccessTokenFetcher` out, so that its callbacks can
    /// reach the interface. Returns the cancellation count at the time.
    fn take_payments_fetcher(&self) -> (PaymentsAccessTokenFetcher, u64) {
        let mut s = self.inner.borrow_mut();
        let fetcher = s.payments_access_token_fetcher.take().unwrap_or_default();
        (fetcher, s.cancel_generation)
    }

    /// Puts the fetcher back, unless the request was cancelled while it was
    /// out, or another fetcher was made in the meantime.
    fn restore_payments_fetcher(&self, fetcher: PaymentsAccessTokenFetcher, generation: u64) {
        let mut s = self.inner.borrow_mut();
        if s.cancel_generation == generation && s.payments_access_token_fetcher.is_none() {
            s.payments_access_token_fetcher = Some(fetcher);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_owners_are_distinct() {
        assert_ne!(
            tagged_fetch_id(INTERFACE_FETCH_OWNER, 0),
            tagged_fetch_id(PAYMENTS_FETCHER_OWNER, 0)
        );
    }
}
