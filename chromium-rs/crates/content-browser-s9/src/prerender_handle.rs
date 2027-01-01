// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/prerender_handle.h`.
//!
//! The header is an interface, so the C++ class becomes the trait
//! [`PrerenderHandle`]. Its implementations are in other crates.
//!
//! `PrerenderHandle::Observer` is the trait [`PrerenderHandleObserver`]. The
//! C++ observer is a raw pointer in an `ObserverList`, which does not own the
//! observer. Here the handle holds a `Weak` pointer to each observer, so that
//! an observer that has been dropped is skipped.

use std::rc::Weak;

use content_public_s1::preloading::PreloadingFailureReason;
use content_public_s2::prerender_host_id::PrerenderHostId;
use content_public_s8::http_no_vary_search_data::HttpNoVarySearchData;
use url_s2::gurl::GURL;

/// `PrerenderLifecycleStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrerenderLifecycleStatus {
    /// `kHTTPSuccessResponse`: headers were received successfully. The
    /// prerender is ready for activation.
    HTTPSuccessResponse,
    /// `kActivated`: the prerendered page was successfully activated.
    Activated,
    /// `kHttpBadResponse`: failed due to a bad HTTP response (e.g. 4xx, 5xx).
    HttpBadResponse,
    /// `kStop`: failed because prerendering was stopped.
    Stop,
    /// `kCancelled`: failed due to intentional cancellation by the embedder or
    /// the expected end of the lifecycle.
    Cancelled,
    /// `kOtherFailure`: failed due to other reasons (e.g., a process crash or
    /// low memory).
    OtherFailure,
}

/// `PrerenderHandle::Observer`.
pub trait PrerenderHandleObserver {
    /// `OnLifecycleStateChanged(status)`. It is called at least once, with a
    /// terminal status.
    fn on_lifecycle_state_changed(&self, status: PrerenderLifecycleStatus);
}

/// `content::PrerenderHandle`.
pub trait PrerenderHandle {
    /// `GetPrerenderHostId()`.
    fn get_prerender_host_id(&self) -> PrerenderHostId;

    /// `GetInitialPrerenderingUrl()`: the initial URL that is passed to
    /// `PrerenderHostRegistry` for starting a prerendering page.
    fn get_initial_prerendering_url(&self) -> &GURL;

    /// `GetNoVarySearchHint()`: the No-Vary-Search hint of this prerendering
    /// attempt, if there is one.
    fn get_no_vary_search_hint(&self) -> Option<&HttpNoVarySearchData>;

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<dyn PrerenderHandle>;

    /// `SetPreloadingAttemptFailureReason(reason)`.
    fn set_preloading_attempt_failure_reason(&self, reason: PreloadingFailureReason);

    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: Weak<dyn PrerenderHandleObserver>);

    /// `RemoveObserver(observer)`: removes the observer that is the same object
    /// as `observer`.
    fn remove_observer(&self, observer: &Weak<dyn PrerenderHandleObserver>);

    /// `IsValid()`: whether prerendering has not been activated or canceled yet.
    fn is_valid(&self) -> bool;

    /// `IsWaitingForResponseHeaders()`: whether the prerender is still waiting
    /// for its response headers.
    fn is_waiting_for_response_headers(&self) -> bool;
}
