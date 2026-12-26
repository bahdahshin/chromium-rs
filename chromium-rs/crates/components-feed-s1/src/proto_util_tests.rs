// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/proto_util_unittest.cc`.
//!
//! The C++ tests read the text format of the protos (`ToTextProto`). Here the
//! same fields are compared one by one. The tests that are compiled only for
//! Android are not in this file.

use chromium_base::feature::FeatureList;
use chromium_proto::components::feed::core::proto::v2::wire::capability::Capability;
use chromium_proto::components::feed::core::proto::v2::wire::chrome_fulfillment_info::{
    ChromeSignInStatus_SignInStatus, DefaultSearchEngine_SearchEngine,
};
use chromium_proto::components::feed::core::proto::v2::wire::client_info::ClientInfo_AppType;
use chromium_proto::components::feed::core::proto::v2::wire::feed_query::FeedQuery_RequestReason;
use chromium_proto::components::feed::core::proto::v2::wire::info_card::InfoCardTrackingState;
use chromium_proto::components::feed::core::proto::v2::wire::request::Request;
use chromium_proto::components::feed::core::proto::v2::wire::version::Version_BuildType;
use components_signin_s3::feed_feature_list::{
    FEED_SIGNED_OUT_VIEW_DEMOTION, FEED_STREAMING, INTEREST_FEED_V2,
};
use components_signin_s6::config::{
    override_config_with_finch_for_testing, set_feed_config_for_testing, Config,
};
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::{ChromeInfo, DisplayMetrics, StreamKind, TabGroupEnabledState};
use components_update_client_s1::version::Version;
use components_variations_s2::channel::Channel;

use crate::proto_util::{create_client_info, create_feed_query_refresh_request, SysInfo};
use crate::types::{DocViewCount, RequestMetadata};

/// A system with a fixed architecture and version.
struct FakeSysInfo;

impl SysInfo for FakeSysInfo {
    fn operating_system_architecture(&self) -> String {
        "x86_64".to_string()
    }
    fn operating_system_version_numbers(&self) -> (i32, i32, i32) {
        (10, 15, 7)
    }
}

/// Resets the feed config of this thread, since the tests of a thread share it.
fn reset_config() {
    set_feed_config_for_testing(Config::default());
}

fn refresh_request(
    features: &FeatureList,
    request_metadata: &RequestMetadata,
    doc_view_counts: &[DocViewCount],
) -> Request {
    create_feed_query_refresh_request(
        features,
        &FakeSysInfo,
        &StreamType::new(StreamKind::ForYou),
        FeedQuery_RequestReason::MANUAL_REFRESH,
        request_metadata,
        &[],
        doc_view_counts,
    )
}

fn capabilities(request: &Request) -> Vec<Capability> {
    request
        .feed_request
        .as_ref()
        .map(|feed_request| feed_request.client_capability.clone())
        .unwrap_or_default()
}

fn fulfillment_info(
    request: &Request,
) -> chromium_proto::components::feed::core::proto::v2::wire::chrome_fulfillment_info::ChromeFulfillmentInfo{
    request
        .feed_request
        .as_ref()
        .and_then(|feed_request| feed_request.feed_query.as_ref())
        .and_then(|query| query.chrome_fulfillment_info.clone())
        .unwrap_or_default()
}

#[test]
fn create_client_info_test() {
    reset_config();
    let request_metadata = RequestMetadata {
        chrome_info: ChromeInfo {
            version: Version::from_components(vec![1, 2, 3, 4]),
            channel: Channel::Stable,
            ..Default::default()
        },
        display_metrics: DisplayMetrics {
            density: 1.0,
            width_pixels: 2,
            height_pixels: 3,
        },
        language_tag: "en-US".to_string(),
        ..Default::default()
    };

    let result = create_client_info(&FakeSysInfo, &request_metadata);
    assert_eq!(result.app_type, Some(ClientInfo_AppType::CHROME_ANDROID));
    let app_version = result.app_version.clone().unwrap_or_default();
    assert_eq!(app_version.build_type, Some(Version_BuildType::RELEASE));
    assert_eq!(app_version.major, Some(1));
    assert_eq!(app_version.minor, Some(2));
    assert_eq!(app_version.build, Some(3));
    assert_eq!(app_version.revision, Some(4));
    let display_info = result.display_info.first().cloned().unwrap_or_default();
    assert_eq!(display_info.screen_density, Some(1.0));
    assert_eq!(display_info.screen_width_in_pixels, Some(2));
    assert_eq!(display_info.screen_height_in_pixels, Some(3));
    assert_eq!(result.locale.as_deref(), Some("en-US"));
}

#[test]
fn default_capabilities() {
    reset_config();
    let request = refresh_request(&FeatureList::default(), &RequestMetadata::default(), &[]);
    // Additional features may be present based on the current testing config.
    let caps = capabilities(&request);
    for expected in [
        Capability::REQUEST_SCHEDULE,
        Capability::LOTTIE_ANIMATIONS,
        Capability::LONG_PRESS_CARD_MENU,
        Capability::OPEN_IN_TAB,
        Capability::OPEN_IN_INCOGNITO,
        Capability::CARD_MENU,
        Capability::INFINITE_FEED,
        Capability::DISMISS_COMMAND,
        Capability::MATERIAL_NEXT_BASELINE,
        Capability::UI_THEME_V2,
        Capability::UNDO_FOR_DISMISS_COMMAND,
        Capability::PREFETCH_METADATA,
        Capability::SHARE,
        Capability::CONTENT_LIFETIME,
        Capability::INFO_CARD_ACKNOWLEDGEMENT_TRACKING,
        Capability::SPORTS_IN_GAME_UPDATE,
        Capability::DYNAMIC_COLORS,
    ] {
        assert!(caps.contains(&expected), "missing {expected:?}");
    }
}

#[test]
fn disable_capabilities_with_finch() {
    reset_config();
    // Try to disable _MATERIAL_NEXT_BASELINE.
    let mut features = FeatureList::default();
    features.set_enabled(&INTEREST_FEED_V2, true);
    features.set_param(&INTEREST_FEED_V2, "enable_MATERIAL_NEXT_BASELINE", "false");
    override_config_with_finch_for_testing(&features);
    let request = refresh_request(&features, &RequestMetadata::default(), &[]);
    // Additional features may be present based on the current testing config.
    let caps = capabilities(&request);
    assert!(!caps.contains(&Capability::MATERIAL_NEXT_BASELINE));
    assert!(caps.contains(&Capability::CONTENT_LIFETIME));
    reset_config();
}

#[test]
fn read_later_enabled() {
    reset_config();
    let request = refresh_request(&FeatureList::default(), &RequestMetadata::default(), &[]);
    let caps = capabilities(&request);
    assert!(caps.contains(&Capability::READ_LATER));
    assert!(!caps.contains(&Capability::DOWNLOAD_LINK));
}

#[test]
fn feed_signed_out_view_demotion_enables_capability() {
    reset_config();
    let mut features = FeatureList::default();
    features.set_enabled(&FEED_SIGNED_OUT_VIEW_DEMOTION, true);
    let request = refresh_request(&features, &RequestMetadata::default(), &[]);
    assert!(capabilities(&request).contains(&Capability::ON_DEVICE_VIEW_HISTORY));
}

#[test]
fn feed_streaming_enables_capability() {
    reset_config();
    let mut features = FeatureList::default();
    features.set_enabled(&FEED_STREAMING, true);
    let request = refresh_request(&features, &RequestMetadata::default(), &[]);
    assert!(capabilities(&request).contains(&Capability::STREAMING_FULL));
}

#[test]
fn tab_groups_enabled_for_replaced() {
    reset_config();
    let request_metadata = RequestMetadata {
        tab_group_enabled_state: TabGroupEnabledState::Replaced,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    let caps = capabilities(&request);
    assert!(caps.contains(&Capability::OPEN_IN_NEW_TAB_IN_GROUP));
    assert!(!caps.contains(&Capability::OPEN_IN_TAB));
}

#[test]
fn tab_groups_enabled_for_both() {
    reset_config();
    let request_metadata = RequestMetadata {
        tab_group_enabled_state: TabGroupEnabledState::Both,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    let caps = capabilities(&request);
    assert!(caps.contains(&Capability::OPEN_IN_NEW_TAB_IN_GROUP));
    assert!(caps.contains(&Capability::OPEN_IN_TAB));
}

#[test]
fn privacy_notice_card_acknowledged() {
    reset_config();
    let request_metadata = RequestMetadata {
        notice_card_acknowledged: true,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    assert_eq!(
        fulfillment_info(&request).notice_card_acknowledged,
        Some(true)
    );
}

#[test]
fn privacy_notice_card_not_acknowledged() {
    reset_config();
    let request_metadata = RequestMetadata {
        notice_card_acknowledged: false,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    assert_ne!(
        fulfillment_info(&request).notice_card_acknowledged,
        Some(true)
    );
}

#[test]
fn info_card_tracking_states() {
    reset_config();
    let state1 = InfoCardTrackingState {
        r#type: Some(2000),
        view_count: Some(5),
        click_count: Some(2),
        explicitly_dismissed_count: Some(1),
        ..Default::default()
    };
    let state2 = InfoCardTrackingState::default();
    // The C++ test sets the fields of state1 twice (type 101, then 2000, and
    // view count 2, then 5), so state1 ends with the second values.
    let request_metadata = RequestMetadata {
        info_card_tracking_states: vec![state1.clone(), state2.clone()],
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    let info = fulfillment_info(&request);
    assert_eq!(2, info.info_card_tracking_state.len());
    assert_eq!(info.info_card_tracking_state.first(), Some(&state1));
    assert_eq!(info.info_card_tracking_state.get(1), Some(&state2));
}

#[test]
fn sign_in_status_set_on_request() {
    reset_config();
    let request_metadata = RequestMetadata {
        sign_in_status: ChromeSignInStatus_SignInStatus::NOT_SIGNED_IN,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    let status = fulfillment_info(&request)
        .sign_in_status
        .unwrap_or_default()
        .sign_in_status;
    assert_eq!(status, Some(request_metadata.sign_in_status));
}

#[test]
fn without_doc_ids() {
    reset_config();
    let request = refresh_request(&FeatureList::default(), &RequestMetadata::default(), &[]);
    let profile = request
        .feed_request
        .as_ref()
        .and_then(|feed_request| feed_request.client_user_profiles.as_ref());
    assert!(profile
        .and_then(|profile| profile.discover_user_actions_profile.as_ref())
        .is_none());
}

#[test]
fn with_doc_ids() {
    reset_config();
    let request = refresh_request(
        &FeatureList::default(),
        &RequestMetadata::default(),
        &[
            DocViewCount {
                docid: 123,
                view_count: 1,
            },
            DocViewCount {
                docid: 456,
                view_count: 2,
            },
        ],
    );
    let profile = request
        .feed_request
        .as_ref()
        .and_then(|feed_request| feed_request.client_user_profiles.clone())
        .unwrap_or_default();
    let tables = profile
        .view_demotion_profile
        .unwrap_or_default()
        .view_demotion_profile
        .unwrap_or_default()
        .tables;
    assert_eq!(tables.len(), 1);
    let table = tables.first().cloned().unwrap_or_default();
    assert_eq!(table.name.as_deref(), Some("url_all_ondevice"));
    assert_eq!(table.num_rows, Some(2));
    assert_eq!(table.columns.len(), 2);
    let ids = table.columns.first().cloned().unwrap_or_default();
    assert_eq!(ids.name.as_deref(), Some("dimension_key"));
    assert_eq!(
        ids.r#type,
        Some(chromium_proto::components::feed::core::proto::v2::wire::column_types::TypeKind::TYPE_UINT64)
    );
    assert_eq!(ids.uint64_values, vec![123, 456]);
    let counts = table.columns.get(1).cloned().unwrap_or_default();
    assert_eq!(counts.name.as_deref(), Some("FEED_CARD_VIEW"));
    assert_eq!(
        counts.r#type,
        Some(chromium_proto::components::feed::core::proto::v2::wire::column_types::TypeKind::TYPE_INT64)
    );
    assert_eq!(counts.int64_values, vec![1, 2]);
}

#[test]
fn default_search_engine_set_on_request() {
    reset_config();
    let request_metadata = RequestMetadata {
        default_search_engine: DefaultSearchEngine_SearchEngine::ENGINE_GOOGLE,
        ..Default::default()
    };
    let request = refresh_request(&FeatureList::default(), &request_metadata, &[]);
    let search_engine = fulfillment_info(&request)
        .default_search_engine
        .unwrap_or_default()
        .search_engine;
    assert_eq!(search_engine, Some(request_metadata.default_search_engine));
}
