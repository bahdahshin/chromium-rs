// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/well_known_change_password/well_known_change_password_state.{h,cc}`:
//! decides whether a site supports `.well-known/change-password`.
//!
//! The state sends a request to a path that must not exist, and it asks the
//! affiliation service for a change password URL. A timer stops the wait for
//! the affiliation service after [`FETCH_TIMEOUT`]. The delegate is told once,
//! when both status codes are known and the affiliation answer is either in or
//! not needed.
//!
//! The C++ `SimpleURLLoader` and `base::OneShotTimer` are the traits
//! [`WellKnownUrlLoader`] and [`OneShotTimer`]. The C++ traffic annotation is a
//! tag for the network stack, and it is not kept.
//!
//! The C++ state owns its `SimpleURLLoader`, so that the request is cancelled
//! when the state is destroyed. Here the loader owns the request, and dropping
//! the state does not cancel it.
//!
//! # Panics
//!
//! The `DCHECK` of the C++ is a `debug_assert!`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use components_affiliations_s1::affiliation_service::{AffiliationService, ChangePasswordUrlMatch};
use components_password_manager_s10::well_known_change_password_util::create_well_known_non_existing_resource_url;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::TrustedParams;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `WellKnownChangePasswordState::kFetchTimeout`: how long the state waits for
/// the affiliation service.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(2);

/// `WellKnownChangePasswordStateDelegate`: told once whether the site supports
/// `.well-known/change-password`.
pub trait WellKnownChangePasswordStateDelegate {
    /// `OnProcessingFinished(bool)`.
    fn on_processing_finished(&mut self, is_supported: bool);
}

/// The request that the state sends to the path that must not exist. These are
/// the fields that the C++ `CreateResourceRequestToWellKnownNonExistingResourceFor`
/// sets.
pub struct NonExistingResourceRequest {
    /// `resource_request->url`: `CreateWellKnownNonExistingResourceURL(url)`.
    pub url: GURL,
    /// `credentials_mode`: always `kOmit`.
    pub credentials_mode: CredentialsMode,
    /// `load_flags`: always `LOAD_DISABLE_CACHE`.
    pub load_flags: i32,
    /// `request_initiator`, as the caller gave it.
    pub request_initiator: Option<Origin>,
    /// `trusted_params`, as the caller gave them.
    pub trusted_params: Option<TrustedParams>,
}

/// The network part of the state: `network::SimpleURLLoader` with
/// `DownloadHeadersOnly`.
pub trait WellKnownUrlLoader {
    /// `DownloadHeadersOnly()` for `request`. `callback` gets the response
    /// headers, or `None` if the request failed.
    fn download_headers_only(
        &mut self,
        request: NonExistingResourceRequest,
        callback: Box<dyn FnOnce(Option<Arc<HttpResponseHeaders>>)>,
    );
}

/// `base::OneShotTimer`. `start` replaces a running timer, and the timer is no
/// longer running after it has called its callback.
pub trait OneShotTimer {
    /// `Start(FROM_HERE, delay, ...)`: calls `callback` after `delay`.
    fn start(&mut self, delay: Duration, callback: Box<dyn FnOnce()>);
    /// `Stop()`: the callback of a running timer is not called.
    fn stop(&mut self);
    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

/// The data that the callbacks of the state change.
struct Inner {
    /// `delegate_`: taken when the delegate is told, so that it is told once.
    delegate: Option<Rc<RefCell<dyn WellKnownChangePasswordStateDelegate>>>,
    non_existing_resource_response_code: i32,
    change_password_response_code: i32,
    change_password_url_override: GURL,
    fetch_timer: Box<dyn OneShotTimer>,
}

/// `WellKnownChangePasswordState`.
pub struct WellKnownChangePasswordState {
    inner: Rc<RefCell<Inner>>,
}

impl WellKnownChangePasswordState {
    /// `WellKnownChangePasswordState(delegate)`. `fetch_timer` is the timer of
    /// the C++ `fetch_timer_` member, which the embedder supplies.
    pub fn new(
        delegate: Rc<RefCell<dyn WellKnownChangePasswordStateDelegate>>,
        fetch_timer: Box<dyn OneShotTimer>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                delegate: Some(delegate),
                non_existing_resource_response_code: 0,
                change_password_response_code: 0,
                change_password_url_override: GURL::default(),
                fetch_timer,
            })),
        }
    }

    /// `FetchNonExistingResource(url_loader_factory, url, request_initiator,
    /// trusted_params)`: sends the request through `loader`.
    pub fn fetch_non_existing_resource(
        &self,
        loader: &mut dyn WellKnownUrlLoader,
        url: &GURL,
        request_initiator: Option<Origin>,
        trusted_params: Option<TrustedParams>,
    ) {
        let request = NonExistingResourceRequest {
            url: create_well_known_non_existing_resource_url(url),
            credentials_mode: CredentialsMode::kOmit,
            load_flags: LOAD_DISABLE_CACHE,
            request_initiator,
            trusted_params,
        };
        let state = Rc::downgrade(&self.inner);
        loader.download_headers_only(
            request,
            Box::new(move |headers| {
                if let Some(state) = state.upgrade() {
                    fetch_non_existing_resource_callback(&state, headers);
                }
            }),
        );
    }

    /// `FetchChangePasswordURL(affiliation_service, url)`. Does nothing if
    /// `affiliation_service` is `None`.
    pub fn fetch_change_password_url(
        &self,
        affiliation_service: Option<&mut dyn AffiliationService>,
        url: &GURL,
    ) {
        let Some(affiliation_service) = affiliation_service else {
            return;
        };
        {
            let state = Rc::downgrade(&self.inner);
            let mut inner = self.inner.borrow_mut();
            inner.fetch_timer.start(
                FETCH_TIMEOUT,
                Box::new(move || {
                    if let Some(state) = state.upgrade() {
                        continue_processing(&state);
                    }
                }),
            );
        }
        let state = Rc::downgrade(&self.inner);
        affiliation_service.fetch_change_password_url(
            url,
            Box::new(move |result| {
                if let Some(state) = state.upgrade() {
                    on_change_password_url_fetched(&state, result);
                }
            }),
        );
    }

    /// `SetChangePasswordResponseCode(status_code)`: the owner of the state
    /// reports the status of the request to `.well-known/change-password`.
    pub fn set_change_password_response_code(&self, status_code: i32) {
        self.inner.borrow_mut().change_password_response_code = status_code;
        continue_processing(&self.inner);
    }

    /// `change_password_url_override()`: the URL from the affiliation service,
    /// or an empty URL if there was none or the fetch timed out.
    pub fn change_password_url_override(&self) -> GURL {
        self.inner.borrow().change_password_url_override.clone()
    }
}

/// `FetchNonExistingResourceCallback(headers)`.
fn fetch_non_existing_resource_callback(
    state: &Rc<RefCell<Inner>>,
    headers: Option<Arc<HttpResponseHeaders>>,
) {
    state.borrow_mut().non_existing_resource_response_code =
        headers.map_or(-1, |headers| headers.response_code());
    continue_processing(state);
}

/// `OnChangePasswordURLFetched(result)`: only a result that arrives while the
/// timer runs is used.
fn on_change_password_url_fetched(
    state: &Rc<RefCell<Inner>>,
    result: Option<ChangePasswordUrlMatch>,
) {
    let stopped_timer = {
        let mut inner = state.borrow_mut();
        if inner.fetch_timer.is_running() {
            inner.change_password_url_override = result
                .map(|result| result.change_password_url)
                .unwrap_or_default();
            inner.fetch_timer.stop();
            true
        } else {
            false
        }
    };
    if stopped_timer {
        continue_processing(state);
    }
}

/// `ContinueProcessing()`: tells the delegate when it can be decided.
fn continue_processing(state: &Rc<RefCell<Inner>>) {
    let finished = {
        let mut inner = state.borrow_mut();
        if !both_requests_finished(&inner) {
            return;
        }
        let is_well_known_supported = supports_well_known_change_password_url(&inner);
        // The delegate is told in two cases: the site supports the URL, so the
        // affiliation answer is not needed; or the affiliation answer is not
        // awaited any more, because it arrived or the timer stopped.
        if !is_well_known_supported && inner.fetch_timer.is_running() {
            return;
        }
        // Stop the timer when finishing early. This also stops a late
        // affiliation callback from continuing the processing again.
        inner.fetch_timer.stop();
        inner
            .delegate
            .take()
            .map(|delegate| (delegate, is_well_known_supported))
    };
    if let Some((delegate, is_well_known_supported)) = finished {
        delegate
            .borrow_mut()
            .on_processing_finished(is_well_known_supported);
    }
}

/// `BothRequestsFinished()`.
fn both_requests_finished(inner: &Inner) -> bool {
    inner.non_existing_resource_response_code != 0 && inner.change_password_response_code != 0
}

/// `SupportsWellKnownChangePasswordUrl()`.
fn supports_well_known_change_password_url(inner: &Inner) -> bool {
    debug_assert!(both_requests_finished(inner));
    (200..300).contains(&inner.change_password_response_code)
        && inner.non_existing_resource_response_code == HttpStatusCode::HTTP_NOT_FOUND.0
}

#[cfg(test)]
mod tests;
