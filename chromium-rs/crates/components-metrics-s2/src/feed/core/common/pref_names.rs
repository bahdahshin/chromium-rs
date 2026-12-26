// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/common/pref_names.{h,cc}`.
//!
//! The C++ names are in the `feed::prefs` namespace, and the constants keep
//! their values. The iOS-only and Android-only prefs are not ported.

use chromium_base::time::Time;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// The pref name for the feed host override.
pub const HOST_OVERRIDE_HOST: &str = "feed.host_override.host";

/// The pref name for the feed host override auth token.
pub const HOST_OVERRIDE_BLESS_NONCE: &str = "feed.host_override.bless_nonce";

/// Unused, and should be cleared or removed (b/213622639). The pref name for
/// the bit that says whether the conditions are reached to upload clicks and
/// views with the notice card.
pub const HAS_REACHED_CLICK_AND_VIEW_ACTIONS_UPLOAD_CONDITIONS: &str =
    "feed.clicks_and_views_upload_conditions_reached";

/// The pref name for the bit that says whether the notice card was in the last
/// fetch. It is true by default, so that uploads wait until the card is known.
pub const LAST_FETCH_HAD_NOTICE_CARD: &str = "feed.last_fetch_had_notice_card";

/// The pref name for the number of views of the privacy notice card.
pub const NOTICE_CARD_VIEWS_COUNT: &str = "feed.notice_card_views_count";

/// The pref name for the number of clicks on the privacy notice card.
pub const NOTICE_CARD_CLICKS_COUNT: &str = "feed.notice_card_clicks_count";

/// The pref name for the request throttler counts. Used by v2 only.
pub const THROTTLER_REQUEST_COUNT_LIST_PREF_NAME: &str = "feedv2.request_throttler.request_counts";

/// The pref name for the request throttler's last request time. Used by v2 only.
pub const THROTTLER_LAST_REQUEST_TIME: &str = "feedv2.request_throttler.last_request_time";

/// The pref name for storing `DebugStreamData`.
pub const DEBUG_STREAM_DATA: &str = "feedv2.debug_stream_data";

/// The pref name for storing the request schedules.
pub const REQUEST_SCHEDULE: &str = "feedv2.request_schedule";

/// The pref name for storing the persistent metrics data.
pub const METRICS_DATA: &str = "feedv2.metrics_data";

/// The pref name for storing the client instance id.
pub const CLIENT_INSTANCE_ID: &str = "feedv2.client_instance_id";

/// The pref name for the Discover API endpoint override. It applies to all
/// Discover APIs, despite the name.
pub const DISCOVER_API_ENDPOINT_OVERRIDE: &str = "feedv2.actions_endpoint_override";

/// Random bytes that make the reliability logging ID.
pub const RELIABILITY_LOGGING_ID_SALT: &str = "feedv2.reliability_logging_id_salt";

/// Whether the Feed may have data stored, which must be deleted when the Feed
/// is turned off.
pub const HAS_STORED_DATA: &str = "feedv2.has_stored_data";

/// The pref name for the keys of the info cards.
pub const INFO_CARD_STATES: &str = "feed.info_card_states";

/// The pref name for the server experiments that the client is in.
pub const EXPERIMENTS_V3: &str = "feedv2.experiments_v3";

/// The dictionary of tracking states of all info cards in the feed.
pub const INFO_CARD_TRACKING_STATE_DICT: &str = "info-card-tracking-state-dict";

/// Deprecated June 2024: the server experiments that the client was in.
pub const EXPERIMENTS_V2_DEPRECATED: &str = "feedv2.experiments_v2";

/// `feed::RegisterProfilePrefs`: registers the profile prefs of the feed.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(HOST_OVERRIDE_HOST, "", 0);
    registry.register_string_pref(HOST_OVERRIDE_BLESS_NONCE, "", 0);
    registry.register_list_pref(THROTTLER_REQUEST_COUNT_LIST_PREF_NAME, 0);
    registry.register_time_pref(THROTTLER_LAST_REQUEST_TIME, Time::default(), 0);
    registry.register_string_pref(DEBUG_STREAM_DATA, "", 0);
    registry.register_dictionary_pref(REQUEST_SCHEDULE, 0);
    registry.register_dictionary_pref(METRICS_DATA, 0);
    registry.register_string_pref(CLIENT_INSTANCE_ID, "", 0);
    registry.register_string_pref(DISCOVER_API_ENDPOINT_OVERRIDE, "", 0);
    registry.register_boolean_pref(
        HAS_REACHED_CLICK_AND_VIEW_ACTIONS_UPLOAD_CONDITIONS,
        false,
        0,
    );
    registry.register_boolean_pref(LAST_FETCH_HAD_NOTICE_CARD, true, 0);
    registry.register_integer_pref(NOTICE_CARD_VIEWS_COUNT, 0, 0);
    registry.register_integer_pref(NOTICE_CARD_CLICKS_COUNT, 0, 0);
    registry.register_uint64_pref(RELIABILITY_LOGGING_ID_SALT, 0, 0);
    registry.register_boolean_pref(HAS_STORED_DATA, false, 0);
    registry.register_dictionary_pref(INFO_CARD_STATES, 0);
    registry.register_dictionary_pref(EXPERIMENTS_V3, 0);
    registry.register_dictionary_pref(INFO_CARD_TRACKING_STATE_DICT, 0);
    register_obsolete_prefs_jun_2024(registry);
}

/// Deprecated prefs of June 2024, still registered so that their data loads.
fn register_obsolete_prefs_jun_2024(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(EXPERIMENTS_V2_DEPRECATED, 0);
}
