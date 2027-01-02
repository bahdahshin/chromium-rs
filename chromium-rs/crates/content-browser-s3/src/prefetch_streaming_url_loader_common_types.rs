// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prefetch/prefetch_streaming_url_loader_common_types.{h,cc}`:
//! the statuses of the streaming URL loader of a prefetch, the callbacks that
//! the loader is given, and the state of the service worker of a prefetch.
//!
//! The deprecated values of the C++ enums are left out, as the C++ comments
//! them out, and the numbers of the other values are kept.

use std::fmt;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s6::resource_request::ResourceRequest;

/// `content::PrefetchStreamingURLLoaderStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PrefetchStreamingURLLoaderStatus {
    /// The streaming URL loader is in progress.
    WaitingOnHead = 0,
    HeadReceivedWaitingOnBody = 1,
    // DEPRECATED kRedirected = 2.
    /// Both the head and body of the response were received successfully.
    SuccessfulNotServed = 3,
    SuccessfulServedAfterCompletion = 4,
    SuccessfulServedBeforeCompletion = 5,
    // Failure reasons based on the head of the response, corresponding to
    // `PrefetchErrorOnResponseReceived`.
    PrefetchWasDecoy = 6,
    // DEPRECATED kFailedInvalidHead = 7.
    FailedInvalidHeaders = 8,
    FailedNon2XX = 9,
    FailedMIMENotSupported = 10,
    // Failure reasons where the head of the response was good, but an error
    // occurred while receiving the body of the response.
    FailedNetError = 11,
    FailedNetErrorButServed = 12,
    // Statuses related to redirects.
    /// `kFollowRedirect_DEPRECATED`.
    FollowRedirectDeprecated = 13,
    // DEPRECATED kPauseRedirectForEligibilityCheck = 14.
    FailedInvalidRedirect = 15,
    StopSwitchInNetworkContextForRedirect = 16,
    /// The streaming URL loader was previously stopped after a redirect required
    /// a change in network context, and is served.
    ServedSwitchInNetworkContextForRedirect = 17,
}

/// `PrefetchStreamingURLLoaderStatus::kMaxValue`.
pub const PREFETCH_STREAMING_URL_LOADER_STATUS_MAX_VALUE: PrefetchStreamingURLLoaderStatus =
    PrefetchStreamingURLLoaderStatus::ServedSwitchInNetworkContextForRedirect;

/// `content::PrefetchRedirectStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchRedirectStatus {
    Follow,
    Fail,
    SwitchNetworkContext,
}

/// `PrefetchRequestHandler`: the handler that receives the request of a
/// prefetch, with the loader and the client to serve it to.
pub type PrefetchRequestHandler = Box<
    dyn FnOnce(
        &ResourceRequest,
        PendingReceiver<dyn URLLoader>,
        PendingRemote<dyn URLLoaderClient>,
    ),
>;

/// `content::PrefetchErrorOnResponseReceived`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchErrorOnResponseReceived {
    PrefetchWasDecoy,
    // DEPRECATED kFailedInvalidHead.
    FailedInvalidHeaders,
    FailedNon2XX,
    FailedMIMENotSupported,
}

/// `OnPrefetchResponseStartedCallback`: may change the head, and returns the
/// error that makes the prefetch fail, if any.
pub type OnPrefetchResponseStartedCallback =
    Box<dyn FnOnce(&mut URLResponseHead) -> Option<PrefetchErrorOnResponseReceived>>;

/// `OnPrefetchDeterminedHeadCallback`.
pub type OnPrefetchDeterminedHeadCallback = Box<dyn FnOnce(bool)>;

/// `OnPrefetchResponseCompletedCallback`.
pub type OnPrefetchResponseCompletedCallback = Box<dyn FnOnce(bool, &URLLoaderCompletionStatus)>;

/// `OnPrefetchRedirectCallback`: a repeating callback, which may be called
/// for each redirect.
pub type OnPrefetchRedirectCallback = Box<dyn FnMut(&RedirectInfo, URLResponseHead)>;

/// `content::PrefetchServiceWorkerState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchServiceWorkerState {
    /// [Final state] All prefetch requests are ineligible for allowing
    /// ServiceWorker interception. This is the existing behavior with the
    /// feature flag disabled.
    Disallowed,
    /// The initial prefetch request is eligible for allowing ServiceWorker
    /// interception. All requests after redirects are ineligible.
    Allowed,
    /// The prefetch request is intercepted by a controlling ServiceWorker and
    /// is waiting for the initial request's response.
    Controlled,
}

impl fmt::Display for PrefetchServiceWorkerState {
    /// `operator<<`: the names "Disallowed", "Allowed" and "Controlled".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Disallowed => "Disallowed",
            Self::Allowed => "Allowed",
            Self::Controlled => "Controlled",
        };
        f.write_str(name)
    }
}

/// `OnServiceWorkerStateDeterminedCallback`.
pub type OnServiceWorkerStateDeterminedCallback = Box<dyn FnOnce(PrefetchServiceWorkerState)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_status_values_keep_the_cpp_numbers() {
        assert_eq!(PrefetchStreamingURLLoaderStatus::WaitingOnHead as i32, 0);
        assert_eq!(
            PrefetchStreamingURLLoaderStatus::FailedNetErrorButServed as i32,
            12
        );
        assert_eq!(
            PrefetchStreamingURLLoaderStatus::FollowRedirectDeprecated as i32,
            13
        );
        assert_eq!(PREFETCH_STREAMING_URL_LOADER_STATUS_MAX_VALUE as i32, 17);
    }

    #[test]
    fn service_worker_states_print_their_names() {
        assert_eq!(
            PrefetchServiceWorkerState::Disallowed.to_string(),
            "Disallowed"
        );
        assert_eq!(PrefetchServiceWorkerState::Allowed.to_string(), "Allowed");
        assert_eq!(
            PrefetchServiceWorkerState::Controlled.to_string(),
            "Controlled"
        );
    }

    #[test]
    fn redirect_and_error_enums_have_their_variants() {
        let redirects = [
            PrefetchRedirectStatus::Follow,
            PrefetchRedirectStatus::Fail,
            PrefetchRedirectStatus::SwitchNetworkContext,
        ];
        assert_eq!(redirects.len(), 3);
        assert_ne!(
            PrefetchErrorOnResponseReceived::PrefetchWasDecoy,
            PrefetchErrorOnResponseReceived::FailedNon2XX
        );
    }
}
