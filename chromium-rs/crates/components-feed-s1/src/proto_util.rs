// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/proto_util.{h,cc}`: helper functions for
//! the feed proto messages.
//!
//! The C++ reads the global `base::FeatureList` and `base::SysInfo`. Here the
//! feature list and the system information are passed in: see
//! [`FeatureList`] and [`SysInfo`].

use chromium_base::feature::FeatureList;
use chromium_proto::components::feed::core::proto::v2::store::Content;
use chromium_proto::components::feed::core::proto::v2::wire::capability::Capability;
use chromium_proto::components::feed::core::proto::v2::wire::chrome_client_info::ChromeClientInfo;
use chromium_proto::components::feed::core::proto::v2::wire::client_info::{
    ClientInfo, ClientInfo_AppType,
};
use chromium_proto::components::feed::core::proto::v2::wire::column_types::TypeKind;
use chromium_proto::components::feed::core::proto::v2::wire::consistency_token::ConsistencyToken;
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use chromium_proto::components::feed::core::proto::v2::wire::display_info::DisplayInfo;
use chromium_proto::components::feed::core::proto::v2::wire::feed_entry_point_data::FeedEntryPointData;
use chromium_proto::components::feed::core::proto::v2::wire::feed_entry_point_source::FeedEntryPointSource;
use chromium_proto::components::feed::core::proto::v2::wire::feed_query::FeedQuery_RequestReason;
use chromium_proto::components::feed::core::proto::v2::wire::feed_query::FeedQuery_TokenOneof;
use chromium_proto::components::feed::core::proto::v2::wire::feed_request::FeedRequest;
use chromium_proto::components::feed::core::proto::v2::wire::request::{
    Request, Request_RequestVersion,
};
use chromium_proto::components::feed::core::proto::v2::wire::table::{Table, Table_Column};
use chromium_proto::components::feed::core::proto::v2::wire::token::Token;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_request::UploadActionsRequest;
use chromium_proto::components::feed::core::proto::v2::wire::upload_actions_response::UploadActionsResponse;
use chromium_proto::components::feed::core::proto::v2::wire::version::{
    Version, Version_Architecture, Version_BuildType,
};
use components_signin_s3::feed_feature_list::{
    FEED_SIGNED_OUT_VIEW_DEMOTION, FEED_STREAMING, SYNTHETIC_CAPABILITIES,
};
use components_signin_s6::config::get_feed_config;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::{ChromeInfo, StreamKind, TabGroupEnabledState};
use components_variations_s2::channel::Channel;

use crate::types::{DocViewCount, RequestMetadata};

/// The `base::SysInfo` calls that the feed reads. Android and iOS details are
/// not needed on Linux, and `base::SysInfo` itself is in no crate.
pub trait SysInfo {
    /// `base::SysInfo::OperatingSystemArchitecture()`, such as `x86_64`.
    fn operating_system_architecture(&self) -> String;
    /// `base::SysInfo::OperatingSystemVersionNumbers()`: major, minor, revision.
    fn operating_system_version_numbers(&self) -> (i32, i32, i32);
}

/// `feed::ContentId`, the wire message.
pub type ContentIdMessage = ContentId;

/// The architecture of the build, from the `ARCH_CPU_*` macros.
fn get_build_architecture() -> Version_Architecture {
    if cfg!(target_arch = "x86_64") {
        Version_Architecture::X86_64
    } else if cfg!(target_arch = "x86") {
        Version_Architecture::X86
    } else if cfg!(target_arch = "mips64") {
        Version_Architecture::MIPS64
    } else if cfg!(target_arch = "mips") {
        Version_Architecture::MIPS
    } else if cfg!(target_arch = "aarch64") {
        Version_Architecture::ARM64
    } else if cfg!(target_arch = "arm") {
        Version_Architecture::ARM
    } else {
        Version_Architecture::UNKNOWN_ARCHITECTURE
    }
}

fn get_system_architecture(sys: &dyn SysInfo) -> Version_Architecture {
    // By default, use `get_build_architecture()`.
    // In the case of x86 and ARM, the OS might be x86_64 or ARM_64.
    let build_arch = get_build_architecture();
    let os_arch = sys.operating_system_architecture();
    if build_arch == Version_Architecture::X86 && os_arch == "x86_64" {
        return Version_Architecture::X86_64;
    }
    // The C++ condition is `feedwire::Version::ARM && ...`. ARM is a nonzero
    // enum value, so only the architecture string decides.
    if os_arch == "arm64" {
        return Version_Architecture::ARM64;
    }
    build_arch
}

fn get_build_type(channel: Channel) -> Version_BuildType {
    match channel {
        Channel::Canary => Version_BuildType::ALPHA,
        Channel::Dev => Version_BuildType::DEV,
        Channel::Beta => Version_BuildType::BETA,
        Channel::Stable => Version_BuildType::RELEASE,
        _ => Version_BuildType::UNKNOWN_BUILD_TYPE,
    }
}

fn get_platform_version_message(sys: &dyn SysInfo) -> Version {
    let (major, minor, revision) = sys.operating_system_version_numbers();
    Version {
        architecture: Some(get_system_architecture(sys)),
        build_type: Some(Version_BuildType::RELEASE),
        major: Some(major),
        minor: Some(minor),
        revision: Some(revision),
        ..Default::default()
    }
}

fn get_app_version_message(chrome_info: &ChromeInfo) -> Version {
    let mut result = Version {
        architecture: Some(get_build_architecture()),
        build_type: Some(get_build_type(chrome_info.channel)),
        ..Default::default()
    };
    // Chrome's version is in the format: MAJOR,MINOR,BUILD,PATCH.
    let numbers = chrome_info.version.components();
    if let [major, minor, build, revision, ..] = numbers {
        result.major = Some(*major as i32);
        result.minor = Some(*minor as i32);
        result.build = Some(*build as i32);
        result.revision = Some(*revision as i32);
    }
    result
}

/// `feed::ContentCompareFunctor`-style comparison of content IDs. Use it with
/// [`ContentIdCompareFunctor::call`].
pub struct ContentIdCompareFunctor;

impl ContentIdCompareFunctor {
    /// `operator()(const ContentId& a, const ContentId& b)`.
    pub fn call(&self, a: &ContentId, b: &ContentId) -> bool {
        compare_content_id(a, b)
    }
}

/// `ContentCompareFunctor::operator()`.
pub struct ContentCompareFunctor;

impl ContentCompareFunctor {
    /// `operator()(const feedstore::Content& a, const feedstore::Content& b)`.
    pub fn call(&self, a: &Content, b: &Content) -> bool {
        compare_content(a, b)
    }
}

/// `CreateFeedQueryRequest`: the request for a feed query. The C++ reads the
/// feature list and the experimental capabilities of `GetFeedConfig()`.
fn create_feed_query_request(
    features: &FeatureList,
    sys: &dyn SysInfo,
    stream_type: &StreamType,
    request_reason: FeedQuery_RequestReason,
    request_metadata: &RequestMetadata,
    consistency_token: &[u8],
    next_page_token: &[u8],
) -> Request {
    let mut request = Request {
        request_version: Some(Request_RequestVersion::FEED_QUERY),
        ..Default::default()
    };

    let feed_request = request
        .feed_request
        .get_or_insert_with(FeedRequest::default);

    let mut add = |capability: Capability| feed_request.client_capability.push(capability);
    for capability in [
        Capability::CARD_MENU,
        Capability::LOTTIE_ANIMATIONS,
        Capability::LONG_PRESS_CARD_MENU,
        Capability::SHARE,
        Capability::OPEN_IN_INCOGNITO,
        Capability::DISMISS_COMMAND,
        Capability::INFINITE_FEED,
        Capability::PREFETCH_METADATA,
        Capability::REQUEST_SCHEDULE,
        Capability::UI_THEME_V2,
        Capability::UNDO_FOR_DISMISS_COMMAND,
        Capability::SPORTS_IN_GAME_UPDATE,
        Capability::INFO_CARD_ACKNOWLEDGEMENT_TRACKING,
    ] {
        add(capability);
    }

    for capability in get_feed_config().experimental_capabilities.iter() {
        add(*capability);
    }

    add(Capability::READ_LATER);

    if features.is_enabled(&FEED_SIGNED_OUT_VIEW_DEMOTION) {
        add(Capability::ON_DEVICE_VIEW_HISTORY);
    }

    if features.is_enabled(&SYNTHETIC_CAPABILITIES) {
        add(Capability::SYNTHETIC_CAPABILITIES);
    }

    add(Capability::DYNAMIC_COLORS);

    if features.is_enabled(&FEED_STREAMING) {
        add(Capability::STREAMING_FULL);
    }

    match request_metadata.tab_group_enabled_state {
        TabGroupEnabledState::None => add(Capability::OPEN_IN_TAB),
        TabGroupEnabledState::Replaced => add(Capability::OPEN_IN_NEW_TAB_IN_GROUP),
        TabGroupEnabledState::Both => {
            add(Capability::OPEN_IN_TAB);
            add(Capability::OPEN_IN_NEW_TAB_IN_GROUP);
        }
    }

    feed_request.client_info = Some(create_client_info(sys, request_metadata));
    let query = feed_request.feed_query.get_or_insert_with(Default::default);
    query.reason = Some(request_reason);

    // Set the feed entry point based on the stream type.
    let entry_point: &mut FeedEntryPointData = query
        .feed_entry_point_data
        .get_or_insert_with(FeedEntryPointData::default);
    if stream_type.is_for_you() {
        entry_point.feed_entry_point_source_value =
            Some(FeedEntryPointSource::CHROME_DISCOVER_FEED.0);
    }

    // `consistency_token`, for action reporting, is only applicable to
    // signed-in requests. The presence of `client_instance_id`, also
    // signed-in only, can be used as a proxy for checking if we're creating a
    // signed-in request.
    if !consistency_token.is_empty() && !request_metadata.client_instance_id.is_empty() {
        feed_request.consistency_token = Some(ConsistencyToken {
            token: Some(consistency_token.to_vec()),
            ..Default::default()
        });
    }

    if !next_page_token.is_empty() {
        debug_assert_eq!(request_reason, FeedQuery_RequestReason::NEXT_PAGE_SCROLL);
        let token = match query.token.take() {
            Some(FeedQuery_TokenOneof::NextPageToken(token)) => token,
            _ => Token::default(),
        };
        let mut token = token;
        let next = token.next_page_token.get_or_insert_with(Default::default);
        next.next_page_token = Some(next_page_token.to_vec());
        query.token = Some(FeedQuery_TokenOneof::NextPageToken(token));
    }
    request
}

/// `SetNoticeCardAcknowledged`.
fn set_notice_card_acknowledged(request: &mut Request, request_metadata: &RequestMetadata) {
    if request_metadata.notice_card_acknowledged {
        fulfillment_info(request).notice_card_acknowledged = Some(true);
    }
}

/// The `chrome_fulfillment_info` of the query of a request, which the C++
/// creates when it is missing.
fn fulfillment_info(
    request: &mut Request,
) -> &mut chromium_proto::components::feed::core::proto::v2::wire::chrome_fulfillment_info::ChromeFulfillmentInfo
{
    request
        .feed_request
        .get_or_insert_with(FeedRequest::default)
        .feed_query
        .get_or_insert_with(Default::default)
        .chrome_fulfillment_info
        .get_or_insert_with(Default::default)
}

/// `SetInfoCardTrackingStates`.
fn set_info_card_tracking_states(request: &mut Request, request_metadata: &RequestMetadata) {
    for state in &request_metadata.info_card_tracking_states {
        fulfillment_info(request)
            .info_card_tracking_state
            .push(state.clone());
    }
}

/// `SetChromeSignInStatus`: the sign-in status of the request metadata.
fn set_chrome_sign_in_status(request: &mut Request, request_metadata: &RequestMetadata) {
    fulfillment_info(request)
        .sign_in_status
        .get_or_insert_with(Default::default)
        .sign_in_status = Some(request_metadata.sign_in_status);
}

/// `SetDefaultSearchEngine`: the default search engine of Chrome.
fn set_default_search_engine(request: &mut Request, request_metadata: &RequestMetadata) {
    fulfillment_info(request)
        .default_search_engine
        .get_or_insert_with(Default::default)
        .search_engine = Some(request_metadata.default_search_engine);
}

/// `WriteDocIdsTable`: one table of document IDs and their view counts.
fn write_doc_ids_table(doc_view_counts: &[DocViewCount], table: &mut Table) {
    table.name = Some("url_all_ondevice".to_string());
    table.num_rows = Some(doc_view_counts.len() as i32);

    let ids = Table_Column {
        name: Some("dimension_key".to_string()),
        r#type: Some(TypeKind::TYPE_UINT64),
        ..Default::default()
    };
    let counts = Table_Column {
        name: Some("FEED_CARD_VIEW".to_string()),
        r#type: Some(TypeKind::TYPE_INT64),
        ..Default::default()
    };
    let (mut ids, mut counts) = (ids, counts);
    for doc_view_count in doc_view_counts {
        ids.uint64_values.push(doc_view_count.docid);
        counts.int64_values.push(doc_view_count.view_count);
    }
    table.columns.push(ids);
    table.columns.push(counts);
}

/// `feed::ContentIdString`: `domain,type,id`.
pub fn content_id_string(content_id: &ContentId) -> String {
    format!(
        "{},{},{}",
        content_id.content_domain(),
        content_id.r#type(),
        content_id.id()
    )
}

/// `feed::Equal` for content IDs: the domain, the ID and the type.
pub fn equal(a: &ContentId, b: &ContentId) -> bool {
    a.content_domain() == b.content_domain() && a.id() == b.id() && a.r#type() == b.r#type()
}

/// `feed::CompareContentId`: whether `a` sorts before `b`, by domain, then ID,
/// then type.
///
/// The C++ stores the ID and the type in `int` variables. The ID is therefore
/// truncated to 32 bits before it is compared, and this does the same.
pub fn compare_content_id(a: &ContentId, b: &ContentId) -> bool {
    let a_id = a.id() as i32;
    let b_id = b.id() as i32;
    let a_type = a.r#type();
    let b_type = b.r#type();
    (a.content_domain(), a_id, a_type) < (b.content_domain(), b_id, b_type)
}

/// `feed::CompareContent`: whether `a` sorts before `b`, by the ID of the
/// content ID, then its type, then the frame.
pub fn compare_content(a: &Content, b: &Content) -> bool {
    let a_id = a.content_id();
    let b_id = b.content_id();
    if a_id.id() < b_id.id() {
        return true;
    }
    if a_id.id() > b_id.id() {
        return false;
    }
    if a_id.r#type() < b_id.r#type() {
        return true;
    }
    if a_id.r#type() > b_id.r#type() {
        return false;
    }
    a.frame < b.frame
}

/// `feed::CreateClientInfo`: the client information that every request has.
pub fn create_client_info(sys: &dyn SysInfo, request_metadata: &RequestMetadata) -> ClientInfo {
    let mut client_info = ClientInfo::default();

    let display_info = DisplayInfo {
        screen_density: Some(request_metadata.display_metrics.density),
        screen_width_in_pixels: Some(request_metadata.display_metrics.width_pixels),
        screen_height_in_pixels: Some(request_metadata.display_metrics.height_pixels),
        ..Default::default()
    };
    client_info.display_info.push(display_info);

    client_info.locale = Some(request_metadata.language_tag.clone());

    client_info.app_type = Some(ClientInfo_AppType::CHROME_ANDROID);
    client_info.platform_version = Some(get_platform_version_message(sys));
    client_info.app_version = Some(get_app_version_message(&request_metadata.chrome_info));

    // `client_instance_id` and `session_id` should not both be set at the same
    // time.
    debug_assert!(
        request_metadata.client_instance_id.is_empty() || request_metadata.session_id.is_empty()
    );

    // Populate `client_instance_id`, `session_id`, or neither.
    if !request_metadata.client_instance_id.is_empty() {
        client_info.client_instance_id = Some(request_metadata.client_instance_id.clone());
    } else if !request_metadata.session_id.is_empty() {
        client_info.chrome_client_info = Some(ChromeClientInfo {
            session_id: Some(request_metadata.session_id.clone()),
            ..Default::default()
        });
    }
    client_info
}

/// `CreateFeedQueryRefreshRequest`: a request for the feed that replaces the
/// current content.
pub fn create_feed_query_refresh_request(
    features: &FeatureList,
    sys: &dyn SysInfo,
    stream_type: &StreamType,
    request_reason: FeedQuery_RequestReason,
    request_metadata: &RequestMetadata,
    consistency_token: &[u8],
    doc_view_counts: &[DocViewCount],
) -> Request {
    let mut request = create_feed_query_request(
        features,
        sys,
        stream_type,
        request_reason,
        request_metadata,
        consistency_token,
        &[],
    );
    set_notice_card_acknowledged(&mut request, request_metadata);
    set_info_card_tracking_states(&mut request, request_metadata);
    set_chrome_sign_in_status(&mut request, request_metadata);
    set_default_search_engine(&mut request, request_metadata);

    if !doc_view_counts.is_empty() {
        let mut table = Table::default();
        write_doc_ids_table(doc_view_counts, &mut table);
        request
            .feed_request
            .get_or_insert_with(FeedRequest::default)
            .client_user_profiles
            .get_or_insert_with(Default::default)
            .view_demotion_profile
            .get_or_insert_with(Default::default)
            .view_demotion_profile
            .get_or_insert_with(Default::default)
            .tables
            .push(table);
    }

    request
}

/// `CreateFeedQueryLoadMoreRequest`: the request for the next page of the feed.
pub fn create_feed_query_load_more_request(
    features: &FeatureList,
    sys: &dyn SysInfo,
    request_metadata: &RequestMetadata,
    consistency_token: &[u8],
    next_page_token: &[u8],
) -> Request {
    create_feed_query_request(
        features,
        sys,
        &StreamType::new(StreamKind::ForYou),
        FeedQuery_RequestReason::NEXT_PAGE_SCROLL,
        request_metadata,
        consistency_token,
        next_page_token,
    )
}

/// `SetConsistencyToken`: the message types that have a consistency token.
pub trait HasConsistencyToken {
    /// The consistency token field of the message.
    fn consistency_token_field(&mut self) -> &mut Option<ConsistencyToken>;
}

impl HasConsistencyToken for FeedRequest {
    fn consistency_token_field(&mut self) -> &mut Option<ConsistencyToken> {
        &mut self.consistency_token
    }
}

impl HasConsistencyToken for UploadActionsRequest {
    fn consistency_token_field(&mut self) -> &mut Option<ConsistencyToken> {
        &mut self.consistency_token
    }
}

impl HasConsistencyToken for UploadActionsResponse {
    fn consistency_token_field(&mut self) -> &mut Option<ConsistencyToken> {
        &mut self.consistency_token
    }
}

/// `SetConsistencyToken(msg, consistency_token)`: sets the token only when it
/// is not empty.
pub fn set_consistency_token<M: HasConsistencyToken>(msg: &mut M, consistency_token: &[u8]) {
    if !consistency_token.is_empty() {
        msg.consistency_token_field()
            .get_or_insert_with(ConsistencyToken::default)
            .token = Some(consistency_token.to_vec());
    }
}

#[cfg(test)]
#[path = "proto_util_tests.rs"]
mod tests;
