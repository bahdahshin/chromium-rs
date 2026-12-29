// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface that identifies the referrer chain of a navigation.
//!
//! Port of `components/safe_browsing/core/browser/referrer_chain_provider.h`.
//! The class is an interface: the implementation is in another file.

use chromium_proto::components::safe_browsing::core::common::proto::csd::ReferrerChainEntry;
use components_feature_engagement_s1::session_id::SessionID;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use url_s2::gurl::GURL;

/// `ReferrerChain`: a `RepeatedPtrField` of referrer chain entries.
pub type ReferrerChain = Vec<ReferrerChainEntry>;

/// `ReferrerChainProvider::AttributionResult`. For UMA histogram counting; the
/// values must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AttributionResult {
    /// The identified referrer chain is not empty.
    Success = 1,
    /// The landing page was identified.
    SuccessLandingPage = 2,
    /// The landing referrer was identified.
    SuccessLandingReferrer = 3,
    InvalidUrl = 4,
    NavigationEventNotFound = 5,
    /// Extra referrers beyond the landing referrer were identified.
    SuccessReferrer = 6,
}

impl AttributionResult {
    /// `ATTRIBUTION_FAILURE_TYPE_MAX`: always at the end of the C++ enum.
    pub const ATTRIBUTION_FAILURE_TYPE_MAX: i32 = 7;

    /// The C++ value of the enumerator, as used for histograms.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// `ReferrerChainProvider`: identifies the referrer chain of a navigation.
pub trait ReferrerChainProvider {
    /// `content::RenderFrameHost`, which the implementation supplies.
    type RenderFrameHost: ?Sized;

    /// Identifies the referrer chain from a render frame host. A null frame
    /// host is `None`.
    fn identify_referrer_chain_by_render_frame_host(
        &mut self,
        render_frame_host: Option<&mut Self::RenderFrameHost>,
        user_gesture_count_limit: i32,
        out_referrer_chain: &mut ReferrerChain,
    ) -> AttributionResult;

    /// Identifies the referrer chain from an event URL, in the tab and the
    /// outermost main frame of the event. This is the first overload of
    /// `IdentifyReferrerChainByEventURL`.
    fn identify_referrer_chain_by_event_url(
        &mut self,
        event_url: &GURL,
        event_tab_id: SessionID,
        event_outermost_main_frame_id: &GlobalRenderFrameHostId,
        user_gesture_count_limit: i32,
        out_referrer_chain: &mut ReferrerChain,
    ) -> AttributionResult;

    /// Identifies the referrer chain from an event URL and a tab, without a
    /// frame. This is the second overload of `IdentifyReferrerChainByEventURL`.
    /// Rust has no overloads, so it has its own name.
    fn identify_referrer_chain_by_event_url_without_frame(
        &mut self,
        event_url: &GURL,
        event_tab_id: SessionID,
        user_gesture_count_limit: i32,
        out_referrer_chain: &mut ReferrerChain,
    ) -> AttributionResult;

    /// Identifies the referrer chain from the URL of a pending event.
    fn identify_referrer_chain_by_pending_event_url(
        &mut self,
        event_url: &GURL,
        user_gesture_count_limit: i32,
        out_referrer_chain: &mut ReferrerChain,
    ) -> AttributionResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribution_values_match_cpp() {
        assert_eq!(AttributionResult::Success.as_i32(), 1);
        assert_eq!(AttributionResult::SuccessLandingPage.as_i32(), 2);
        assert_eq!(AttributionResult::SuccessLandingReferrer.as_i32(), 3);
        assert_eq!(AttributionResult::InvalidUrl.as_i32(), 4);
        assert_eq!(AttributionResult::NavigationEventNotFound.as_i32(), 5);
        assert_eq!(AttributionResult::SuccessReferrer.as_i32(), 6);
        assert_eq!(AttributionResult::ATTRIBUTION_FAILURE_TYPE_MAX, 7);
    }
}
