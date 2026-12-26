// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/protocol_translator.{h,cc}`: translates the
//! wire messages of a feed response into the store messages.
//!
//! The C++ calls `MetricsReporter::ActivityLoggingEnabled`, a static function
//! of `metrics_reporter.h`, which is in no crate. It is the trait
//! [`ActivityLoggingMetrics`], given by the caller.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::feed::core::proto::v2::packing::DismissData;
use chromium_proto::components::feed::core::proto::v2::store::{
    Content, DataOperation as StoreDataOperation, Metadata_StreamMetadata_ContentLifetime,
    StreamContentHashList, StreamData, StreamSharedState, StreamStructure,
    StreamStructure_Operation, StreamStructure_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use chromium_proto::components::feed::core::proto::v2::wire::content_lifetime::ContentLifetime;
use chromium_proto::components::feed::core::proto::v2::wire::data_operation::{
    DataOperation as WireDataOperation, DataOperation_Operation, DataOperation_PayloadOneof,
};
use chromium_proto::components::feed::core::proto::v2::wire::duration::Duration;
use chromium_proto::components::feed::core::proto::v2::wire::feature::{
    Feature, Feature_RenderableUnit,
};
use chromium_proto::components::feed::core::proto::v2::wire::render_data::{
    RenderData, RenderData_RenderDataType,
};
use chromium_proto::components::feed::core::proto::v2::wire::request_schedule::RequestSchedule as WireRequestSchedule;
use chromium_proto::components::feed::core::proto::v2::wire::response::{
    Response, Response_ResponseVersion,
};
use chromium_proto::wire::Message;
use components_signin_s6::types::AccountInfo;

use crate::feedstore_util::{
    content_hash_from_prefetch_metadata, from_timestamp_micros, from_timestamp_millis,
    set_last_added_time,
};
use crate::ios_shared_experiments_translator::{translate_experiments, Experiments};

/// `RequestSchedule` of `scheduling.h`, which is in no crate. Only the fields
/// that the translator sets are here.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestSchedule {
    pub anchor_time: Time,
    pub refresh_offsets: Vec<TimeDelta>,
    pub schedule_type: RequestScheduleType,
}

/// `RequestSchedule::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestScheduleType {
    #[default]
    ScheduledRefresh = 0,
    FeedCloseRefresh = 1,
}

/// `MetricsReporter::ActivityLoggingEnabled`, the static function of the
/// metrics reporter that the translator calls.
pub trait ActivityLoggingMetrics {
    /// `ActivityLoggingEnabled(response_has_logging_enabled)`.
    fn activity_logging_enabled(&self, response_has_logging_enabled: bool);
}

/// `StreamModelUpdateRequest::Source`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StreamModelUpdateRequestSource {
    #[default]
    NetworkUpdate,
    InitialLoadFromStore,
    NetworkLoadMore,
}

/// `StreamModelUpdateRequest`: data for updating `StreamModel`. This can be
/// sourced from the network or persistent storage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamModelUpdateRequest {
    /// Whether this data originates is from the initial load of content from
    /// the local data store.
    pub source: StreamModelUpdateRequestSource,
    /// The set of Contents marked UPDATE_OR_APPEND in the response, in the
    /// order in which they were received.
    pub content: Vec<Content>,
    /// Contains the root ContentId, tokens, a timestamp for when the most
    /// recent content was added, and a list of ContentIds for clusters in the
    /// response.
    pub stream_data: StreamData,
    /// The set of StreamSharedStates marked UPDATE_OR_APPEND in the order in
    /// which they were received.
    pub shared_states: Vec<StreamSharedState>,
    pub stream_structures: Vec<StreamStructure>,
    pub max_structure_sequence_number: i32,
}

/// `RefreshResponseData`: the data of a refresh response.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefreshResponseData {
    pub model_update_request: Option<Box<StreamModelUpdateRequest>>,
    /// Server-defined request schedule, if provided.
    pub request_schedule: Option<RequestSchedule>,
    /// Server-defined content lifetime, if provided.
    pub content_lifetime: Option<Metadata_StreamMetadata_ContentLifetime>,
    /// Server-defined session id token, if provided.
    pub session_id: Option<String>,
    /// List of experiments from the server, if provided.
    pub experiments: Option<Experiments>,
    /// Serialized server-provided feed launch CUI metadata.
    pub feed_launch_cui_metadata: Option<Vec<u8>>,
    /// Server-reported network timestamps. They can be compared to each other
    /// but not to client timestamps.
    pub server_request_received_timestamp: Time,
    pub server_response_sent_timestamp: Time,
    /// The client-side timestamp that the response is fetched.
    pub last_fetch_timestamp: Time,
    pub web_and_app_activity_enabled: bool,
    pub discover_personalization_enabled: bool,
}

/// `TranslateOperationType`.
fn translate_operation_type(operation: DataOperation_Operation) -> StreamStructure_Operation {
    match operation {
        DataOperation_Operation::UNKNOWN_OPERATION => StreamStructure_Operation::UNKNOWN,
        DataOperation_Operation::CLEAR_ALL => StreamStructure_Operation::CLEAR_ALL,
        DataOperation_Operation::UPDATE_OR_APPEND => StreamStructure_Operation::UPDATE_OR_APPEND,
        DataOperation_Operation::REMOVE => StreamStructure_Operation::REMOVE,
        _ => StreamStructure_Operation::UNKNOWN,
    }
}

/// `TranslateNodeType`.
fn translate_node_type(renderable_unit: Feature_RenderableUnit) -> StreamStructure_Type {
    match renderable_unit {
        Feature_RenderableUnit::UNKNOWN_RENDERABLE_UNIT => StreamStructure_Type::UNKNOWN_TYPE,
        Feature_RenderableUnit::STREAM => StreamStructure_Type::STREAM,
        Feature_RenderableUnit::CONTENT => StreamStructure_Type::CONTENT,
        Feature_RenderableUnit::GROUP => StreamStructure_Type::GROUP,
        _ => StreamStructure_Type::UNKNOWN_TYPE,
    }
}

/// `TranslateContentLifetime`.
fn translate_content_lifetime(
    content_lifetime: &ContentLifetime,
) -> Metadata_StreamMetadata_ContentLifetime {
    Metadata_StreamMetadata_ContentLifetime {
        stale_age_ms: content_lifetime.stale_age_ms(),
        invalid_age_ms: content_lifetime.invalid_age_ms(),
        ..Default::default()
    }
}

/// `TranslateDuration`: seconds plus nanoseconds. The nanoseconds are cut to
/// microseconds, since the time types here have microseconds.
fn translate_duration(v: &Duration) -> TimeDelta {
    TimeDelta::from_secs(v.seconds) + TimeDelta::from_micros(i64::from(v.nanos) / 1000)
}

/// `TranslateRequestSchedule`: the schedule that the server sent, anchored at
/// `now`.
fn translate_request_schedule(now: Time, v: &WireRequestSchedule) -> Option<RequestSchedule> {
    let mut schedule = RequestSchedule {
        anchor_time: now,
        refresh_offsets: Vec::new(),
        schedule_type: RequestScheduleType::ScheduledRefresh,
    };
    let time_schedule = v.time_based_schedule();
    for duration in &time_schedule.refresh_time_from_response_time {
        schedule.refresh_offsets.push(translate_duration(duration));
    }
    schedule.anchor_time = now;
    Some(schedule)
}

/// `ConvertedGlobalData`: fields that should be present at most once in the
/// response.
#[derive(Default)]
struct ConvertedGlobalData {
    request_schedule: Option<RequestSchedule>,
}

/// `ConvertedDataOperation`.
#[derive(Default)]
struct ConvertedDataOperation {
    stream_structure: StreamStructure,
    content: Option<Content>,
    shared_state: Option<StreamSharedState>,
    next_page_token: Option<Vec<u8>>,
}

/// `TranslateFeature`. Returns false when the content has no xsurface content.
fn translate_feature(feature: &mut Feature, result: &mut ConvertedDataOperation) -> bool {
    let node_type = translate_node_type(feature.renderable_unit());
    result.stream_structure.r#type = node_type;

    if node_type == StreamStructure_Type::CONTENT {
        let wire_content = feature.content.get_or_insert_with(Default::default);

        let Some(xsurface_content) = wire_content.xsurface_content.as_mut() else {
            return false;
        };

        // Not yet translated: score, availability_time_seconds, offline_metadata, and
        // representation_data, which populate content_info.

        let mut content = Content {
            content_id: Some(
                result
                    .stream_structure
                    .content_id
                    .clone()
                    .unwrap_or_default(),
            ),
            ..Default::default()
        };
        content.frame = xsurface_content.xsurface_output.take().unwrap_or_default();
        if !wire_content.prefetch_metadata.is_empty() {
            content.prefetch_metadata = std::mem::take(&mut wire_content.prefetch_metadata);
        }
        result.content = Some(content);
    }
    true
}

/// `TranslateSharedState`: the shared state of an XSurface render data. Other
/// render data types are not translated.
fn translate_shared_state(
    content_id: ContentId,
    wire_shared_state: &mut RenderData,
) -> Option<StreamSharedState> {
    if wire_shared_state.render_data_type != Some(RenderData_RenderDataType::XSURFACE) {
        return None;
    }

    let container = wire_shared_state
        .xsurface_container
        .get_or_insert_with(Default::default);
    let shared_state = StreamSharedState {
        content_id: Some(content_id),
        shared_state_data: container.render_data.take().unwrap_or_default(),
        ..Default::default()
    };
    Some(shared_state)
}

/// `TranslatePayload`. Returns false for a payload that cannot be translated,
/// and for a missing payload.
fn translate_payload(
    now: Time,
    operation: &mut WireDataOperation,
    global_data: Option<&mut ConvertedGlobalData>,
    result: &mut ConvertedDataOperation,
) -> bool {
    match operation.payload.as_mut() {
        Some(DataOperation_PayloadOneof::Feature(feature)) => {
            debug_assert!(result.stream_structure.parent_id.is_none());
            if feature.has_parent_id() {
                result.stream_structure.parent_id = match feature.parent_info.take() {
                    Some(chromium_proto::components::feed::core::proto::v2::wire::feature::Feature_ParentInfoOneof::ParentId(id)) => Some(id),
                    _ => None,
                };
            } else if feature.is_root() {
                result.stream_structure.is_root = true;
            }

            if !translate_feature(feature, result) {
                return false;
            }
            true
        }
        Some(DataOperation_PayloadOneof::NextPageToken(token)) => {
            result.stream_structure.parent_id = token.parent_id.take();
            let next = token.next_page_token.get_or_insert_with(Default::default);
            result.next_page_token = Some(next.next_page_token.take().unwrap_or_default());
            true
        }
        Some(DataOperation_PayloadOneof::RenderData(render_data)) => {
            let content_id = result
                .stream_structure
                .content_id
                .clone()
                .unwrap_or_default();
            result.shared_state = translate_shared_state(content_id, render_data);
            result.shared_state.is_some()
        }
        Some(DataOperation_PayloadOneof::RequestSchedule(request_schedule)) => {
            if let Some(global_data) = global_data {
                global_data.request_schedule = translate_request_schedule(now, request_schedule);
            }
            true
        }
        None => false,
    }
}

/// `TranslateDataOperationInternal`. Returns `None` for an operation that
/// cannot be translated.
fn translate_data_operation_internal(
    now: Time,
    mut operation: WireDataOperation,
    global_data: Option<&mut ConvertedGlobalData>,
) -> Option<ConvertedDataOperation> {
    let operation_type = translate_operation_type(operation.operation.unwrap_or_default());

    let mut result = ConvertedDataOperation::default();
    result.stream_structure.operation = operation_type;

    if operation_type == StreamStructure_Operation::CLEAR_ALL {
        return Some(result);
    }
    if operation_type == StreamStructure_Operation::UPDATE_OR_APPEND {
        let metadata = operation.metadata.as_mut()?;
        let content_id = metadata.content_id.take()?;
        result.stream_structure.content_id = Some(content_id);

        if !translate_payload(now, &mut operation, global_data, &mut result) {
            return None;
        }
        return Some(result);
    }
    if operation_type == StreamStructure_Operation::REMOVE {
        let metadata = operation.metadata.as_mut()?;
        let content_id = metadata.content_id.take()?;
        result.stream_structure.content_id = Some(content_id);
        return Some(result);
    }
    // UNKNOWN and any other value.
    None
}

/// `TranslateDataOperation`: a single operation from an action, which has no
/// shared states and no global data. Returns `None` for an operation that
/// cannot be translated, or that has a shared state.
pub fn translate_data_operation(
    now: Time,
    wire_operation: WireDataOperation,
) -> Option<StoreDataOperation> {
    // Some data in data operations is not supported here, which is why the
    // global data is not passed.
    let converted = translate_data_operation_internal(now, wire_operation, None)?;

    // Shared states are only translated when they are attached to
    // StreamModelUpdateRequests.
    if converted.shared_state.is_some() {
        return None;
    }

    let mut store_operation = StoreDataOperation {
        structure: Some(converted.stream_structure),
        ..Default::default()
    };
    if let Some(content) = converted.content {
        store_operation.content = Some(content);
    }
    Some(store_operation)
}

/// `TranslateWireResponse`: the data of a feed response. A response that is
/// not a feed response gives the default data.
pub fn translate_wire_response(
    response: Response,
    source: StreamModelUpdateRequestSource,
    account_info: &AccountInfo,
    current_time: Time,
    metrics: &dyn ActivityLoggingMetrics,
) -> RefreshResponseData {
    let mut response = response;
    if response.response_version.unwrap_or_default() != Response_ResponseVersion::FEED_RESPONSE {
        return RefreshResponseData::default();
    }

    let mut result = Box::new(StreamModelUpdateRequest {
        source,
        ..Default::default()
    });

    let mut global_data = ConvertedGlobalData::default();
    let feed_response = response.feed_response.get_or_insert_with(Default::default);
    for wire_data_operation in std::mem::take(&mut feed_response.data_operation) {
        if wire_data_operation.operation.is_none() {
            continue;
        }

        let Some(operation) = translate_data_operation_internal(
            current_time,
            wire_data_operation,
            Some(&mut global_data),
        ) else {
            continue;
        };

        result.stream_structures.push(operation.stream_structure);

        if let Some(content) = operation.content {
            result.content.push(content);
        }

        if let Some(shared_state) = operation.shared_state {
            result.shared_states.push(shared_state);
        }

        if let Some(next_page_token) = operation.next_page_token {
            result.stream_data.next_page_token = next_page_token;
        }
    }

    if !result.shared_states.is_empty() {
        for shared_state in &result.shared_states {
            result
                .stream_data
                .shared_state_ids
                .push(shared_state.content_id.clone().unwrap_or_default());
        }
    }
    set_last_added_time(current_time, &mut result.stream_data);

    let feed_response = &*feed_response;
    let response_metadata = feed_response
        .feed_response_metadata
        .clone()
        .unwrap_or_default();

    let content_lifetime = response_metadata
        .content_lifetime
        .as_ref()
        .map(translate_content_lifetime);

    let chrome_response_metadata = response_metadata
        .chrome_feed_response_metadata
        .clone()
        .unwrap_or_default();
    // The raw proto bytes of the root event ID are stored, to keep any unknown
    // fields. This value is ignored in next-page responses. Because time_usec
    // is a required field, the message is only serialized when it is set.
    let event_id = response_metadata.event_id.clone().unwrap_or_default();
    if event_id.time_usec.is_some() {
        result.stream_data.root_event_id = event_id.encode();
    }
    result.stream_data.signed_in = !account_info.is_empty();
    result.stream_data.gaia = account_info.gaia.to_string();
    result.stream_data.email = account_info.email.clone();
    result.stream_data.logging_enabled = chrome_response_metadata.logging_enabled.unwrap_or(false);
    result.stream_data.privacy_notice_fulfilled = chrome_response_metadata
        .privacy_notice_fulfilled
        .unwrap_or(false);

    for content in &result.content {
        let mut hash_list: Option<usize> = None;
        for metadata in &content.prefetch_metadata {
            if metadata.uri.is_none() {
                continue;
            }
            let index = match hash_list {
                Some(index) => index,
                None => {
                    result
                        .stream_data
                        .content_hashes
                        .push(StreamContentHashList::default());
                    let index = result.stream_data.content_hashes.len() - 1;
                    hash_list = Some(index);
                    index
                }
            };
            let hash = content_hash_from_prefetch_metadata(metadata) as u32;
            result.stream_data.content_hashes[index].hashes.push(hash);
        }
    }

    let session_id = if !account_info.is_empty() {
        // Signed-in requests don't use session_id tokens; set an empty value
        // to ensure that there are no old session_id tokens left hanging
        // around.
        Some(String::new())
    } else {
        // Signed-out requests can set a new session token; otherwise, we leave
        // the default None value to keep whatever token is already in play.
        chrome_response_metadata.session_id.clone()
    };

    let experiments = translate_experiments(&chrome_response_metadata.experiments);

    metrics.activity_logging_enabled(chrome_response_metadata.logging_enabled.unwrap_or(false));

    let event_time_usec = response_metadata
        .event_id
        .as_ref()
        .and_then(|event_id| event_id.time_usec)
        .unwrap_or(0);
    let response_time_ms = response_metadata.response_time_ms.unwrap_or(0);

    let feed_launch_cui_metadata = response_metadata
        .feed_launch_cui_server_metadata
        .as_ref()
        .map(|metadata| metadata.encode());

    RefreshResponseData {
        model_update_request: Some(result),
        request_schedule: global_data.request_schedule,
        content_lifetime,
        session_id,
        experiments,
        feed_launch_cui_metadata,
        server_request_received_timestamp: from_timestamp_micros(event_time_usec),
        server_response_sent_timestamp: from_timestamp_millis(response_time_ms),
        last_fetch_timestamp: current_time,
        web_and_app_activity_enabled: chrome_response_metadata
            .web_and_app_activity_enabled
            .unwrap_or(false),
        discover_personalization_enabled: chrome_response_metadata
            .discover_personalization_enabled
            .unwrap_or(false),
    }
}

/// `TranslateDismissData`: the store operations of the dismiss data that can be
/// translated, in order.
pub fn translate_dismiss_data(now: Time, data: DismissData) -> Vec<StoreDataOperation> {
    data.data_operations
        .into_iter()
        .filter_map(|operation| translate_data_operation(now, operation))
        .collect()
}

#[cfg(test)]
#[path = "protocol_translator_tests.rs"]
mod tests;
