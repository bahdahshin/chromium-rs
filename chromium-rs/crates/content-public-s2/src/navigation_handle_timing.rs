// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_handle_timing.h` and `.cc`: the times
//! and delays of one navigation, for metrics.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::services::network::public::mojom::load_timing_internal_info::{
    AdvertisedAltSvcState, MultiplexedSessionCreationInitiator, QuicConnectionReuseDetails,
    ResolutionDetails, SessionSource,
};

/// `NavigationHandleTiming::SessionDetails`: details of the network session
/// that a navigation used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionDetails {
    /// `session_source`.
    pub session_source: Option<SessionSource>,
    /// `advertised_alt_svc_state`.
    pub advertised_alt_svc_state: AdvertisedAltSvcState,
    /// `http_network_session_quic_enabled`.
    pub http_network_session_quic_enabled: bool,
    /// `max_stream_limit_pending_delay`.
    pub max_stream_limit_pending_delay: Option<TimeDelta>,
    /// `resolution_details`.
    pub resolution_details: Option<ResolutionDetails>,
    /// `quic_connection_reuse_details`.
    pub quic_connection_reuse_details: Option<QuicConnectionReuseDetails>,
    /// `session_creation_initiator`.
    pub session_creation_initiator: Option<MultiplexedSessionCreationInitiator>,
}

/// `content::NavigationHandleTiming`. All fields are public, as in C++. The
/// copy and move operations are the derived ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationHandleTiming {
    pub loader_start_time: TimeTicks,
    pub first_fetch_start_time: Option<TimeTicks>,
    pub first_request_start_time: TimeTicks,
    pub first_response_start_time: TimeTicks,
    pub first_loader_callback_time: TimeTicks,
    pub final_request_start_time: TimeTicks,
    pub final_response_start_time: TimeTicks,
    pub non_redirected_request_start_time: TimeTicks,
    pub non_redirect_response_start_time: TimeTicks,
    pub non_redirect_response_loader_callback_time: TimeTicks,
    pub final_non_informational_response_start_time: TimeTicks,
    pub final_loader_callback_time: TimeTicks,
    pub request_failed_time: TimeTicks,
    pub navigation_commit_sent_time: TimeTicks,
    pub navigation_commit_received_time: TimeTicks,
    pub navigation_commit_reply_sent_time: TimeTicks,
    pub navigation_did_commit_time: TimeTicks,
    pub first_request_domain_lookup_delay: TimeDelta,
    pub first_request_connect_delay: TimeDelta,
    pub first_request_ssl_delay: TimeDelta,
    pub final_request_domain_lookup_delay: TimeDelta,
    pub final_request_connect_delay: TimeDelta,
    pub final_request_ssl_delay: TimeDelta,
    pub first_request_domain_lookup_start_time: TimeTicks,
    pub first_request_domain_lookup_end_time: TimeTicks,
    pub first_request_connect_start_time: TimeTicks,
    pub first_request_connect_end_time: TimeTicks,
    pub first_request_ssl_start_time: TimeTicks,
    pub final_request_domain_lookup_start_time: TimeTicks,
    pub final_request_domain_lookup_end_time: TimeTicks,
    pub final_request_connect_start_time: TimeTicks,
    pub final_request_connect_end_time: TimeTicks,
    pub final_request_ssl_start_time: TimeTicks,
    pub create_stream_delay: TimeDelta,
    pub connected_callback_delay: TimeDelta,
    pub accept_ch_frame_received: bool,
    pub initialize_stream_delay: TimeDelta,
    pub user_interaction: TimeTicks,
    pub actual_navigation_start: TimeTicks,
    pub before_unload_dialog_duration: TimeDelta,
    pub session_details: Option<SessionDetails>,
    pub fast_fetch_eligibility_check_time: TimeTicks,
    pub is_fast_fetch_eligible: bool,
}
