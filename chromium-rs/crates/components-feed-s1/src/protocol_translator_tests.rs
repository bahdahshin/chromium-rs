// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/protocol_translator_unittest.cc`, except
//! `TranslateRealResponse`: it needs `components/test/data/feed/response.binarypb`,
//! which is not in the source tree, and it compares a text dump of the whole
//! response.
//!
//! The C++ tests check the histogram `ContentSuggestions.Feed.ActivityLoggingEnabled`
//! of the metrics reporter. The histogram is the metrics reporter's, so
//! `activity_logging_enabled` here checks the value that the translator gives
//! to [`ActivityLoggingMetrics`].
//!
//! The C++ `ToTextProto` comparisons are replaced by comparing the fields.

use std::cell::RefCell;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::feed::core::proto::v2::packing::DismissData;
use chromium_proto::components::feed::core::proto::v2::store::{
    StreamStructure_Operation, StreamStructure_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::chrome_feed_response_metadata::ChromeFeedResponseMetadata;
use chromium_proto::components::feed::core::proto::v2::wire::chrome_feed_response_metadata::Experiment;
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use chromium_proto::components::feed::core::proto::v2::wire::content_lifetime::ContentLifetime;
use chromium_proto::components::feed::core::proto::v2::wire::cui_server_metadata::CuiServerMetadata;
use chromium_proto::components::feed::core::proto::v2::wire::data_operation::{
    DataOperation, DataOperation_Operation, DataOperation_PayloadOneof,
};
use chromium_proto::components::feed::core::proto::v2::wire::eventid::EventIdMessage;
use chromium_proto::components::feed::core::proto::v2::wire::feature::{
    Feature, Feature_RenderableUnit,
};
use chromium_proto::components::feed::core::proto::v2::wire::feed_response::FeedResponse;
use chromium_proto::components::feed::core::proto::v2::wire::feed_response::FeedResponseMetadata;
use chromium_proto::components::feed::core::proto::v2::wire::next_page_token::NextPageToken;
use chromium_proto::components::feed::core::proto::v2::wire::payload_metadata::PayloadMetadata;
use chromium_proto::components::feed::core::proto::v2::wire::render_data::{
    RenderData, RenderData_RenderDataType,
};
use chromium_proto::components::feed::core::proto::v2::wire::response::{
    Response, Response_ResponseVersion,
};
use chromium_proto::components::feed::core::proto::v2::wire::stream_structure::{
    Content as WireContent, PrefetchMetadata,
};
use chromium_proto::components::feed::core::proto::v2::wire::token::Token;
use chromium_proto::components::feed::core::proto::v2::wire::xsurface_container::XSurfaceContainer;
use chromium_proto::components::feed::core::proto::v2::wire::xsurface_content::XSurfaceContent;
use chromium_proto::wire::Message;
use components_signin_s6::types::AccountInfo;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::ios_shared_experiments_translator::{ExperimentGroup, Experiments};
use crate::protocol_translator::{
    translate_data_operation, translate_dismiss_data, translate_wire_response,
    ActivityLoggingMetrics, RefreshResponseData, StreamModelUpdateRequestSource,
};

fn current_time() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(123)
}

fn test_account_info() -> AccountInfo {
    AccountInfo::new(GaiaId::new("gaia".to_string()), "user@foo.com".to_string())
}

/// Records the calls to `ActivityLoggingEnabled`.
#[derive(Default)]
struct RecordingMetrics {
    calls: RefCell<Vec<bool>>,
}

impl ActivityLoggingMetrics for RecordingMetrics {
    fn activity_logging_enabled(&self, response_has_logging_enabled: bool) {
        self.calls.borrow_mut().push(response_has_logging_enabled);
    }
}

fn empty_wire_response() -> Response {
    Response {
        response_version: Some(Response_ResponseVersion::FEED_RESPONSE),
        ..Default::default()
    }
}

fn make_data_operation(operation: DataOperation_Operation) -> DataOperation {
    DataOperation {
        operation: Some(operation),
        metadata: Some(PayloadMetadata {
            content_id: Some(ContentId {
                id: Some(42),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn make_data_operation_with_content(
    operation: DataOperation_Operation,
    xsurface_content: &str,
) -> DataOperation {
    let mut result = make_data_operation(operation);
    result.payload = Some(DataOperation_PayloadOneof::Feature(Feature {
        renderable_unit: Some(Feature_RenderableUnit::CONTENT),
        content: Some(WireContent {
            xsurface_content: Some(XSurfaceContent {
                xsurface_output: Some(xsurface_content.as_bytes().to_vec()),
                ..Default::default()
            }),
            prefetch_metadata: vec![PrefetchMetadata {
                uri: Some(format!("http://uri-for-{xsurface_content}")),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }));
    result
}

fn make_data_operation_with_render_data(
    operation: DataOperation_Operation,
    xsurface_render_data: &str,
) -> DataOperation {
    let mut result = make_data_operation(operation);
    result.payload = Some(DataOperation_PayloadOneof::RenderData(RenderData {
        render_data_type: Some(RenderData_RenderDataType::XSURFACE),
        xsurface_container: Some(XSurfaceContainer {
            render_data: Some(xsurface_render_data.as_bytes().to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    }));
    result
}

/// `TranslateWireResponse(response, account_info)` with the other arguments of
/// the test helper.
fn translate(response: Response) -> RefreshResponseData {
    translate_wire_response(
        response,
        StreamModelUpdateRequestSource::NetworkUpdate,
        &test_account_info(),
        current_time(),
        &RecordingMetrics::default(),
    )
}

fn translate_with_account(response: Response, account_info: &AccountInfo) -> RefreshResponseData {
    translate_wire_response(
        response,
        StreamModelUpdateRequestSource::NetworkUpdate,
        account_info,
        current_time(),
        &RecordingMetrics::default(),
    )
}

fn translate_operation(
    operation: DataOperation,
) -> Option<chromium_proto::components::feed::core::proto::v2::store::DataOperation> {
    translate_data_operation(Time::default(), operation)
}

fn feed_response_metadata_mut(response: &mut Response) -> &mut FeedResponseMetadata {
    response
        .feed_response
        .get_or_insert_with(FeedResponse::default)
        .feed_response_metadata
        .get_or_insert_with(FeedResponseMetadata::default)
}

fn chrome_metadata_mut(response: &mut Response) -> &mut ChromeFeedResponseMetadata {
    feed_response_metadata_mut(response)
        .chrome_feed_response_metadata
        .get_or_insert_with(ChromeFeedResponseMetadata::default)
}

fn push_operation(response: &mut Response, operation: DataOperation) {
    response
        .feed_response
        .get_or_insert_with(FeedResponse::default)
        .data_operation
        .push(operation);
}

#[test]
fn next_page_token() {
    let mut response = empty_wire_response();
    let operation = DataOperation {
        operation: Some(DataOperation_Operation::UPDATE_OR_APPEND),
        metadata: Some(PayloadMetadata {
            content_id: Some(ContentId {
                id: Some(1),
                ..Default::default()
            }),
            ..Default::default()
        }),
        payload: Some(DataOperation_PayloadOneof::NextPageToken(Token {
            next_page_token: Some(NextPageToken {
                next_page_token: Some(b"token".to_vec()),
                ..Default::default()
            }),
            ..Default::default()
        })),
        ..Default::default()
    };
    push_operation(&mut response, operation);

    let translated = translate(response);
    let model_update_request = translated
        .model_update_request
        .expect("a model update request");
    assert_eq!(1, model_update_request.stream_structures.len());
    assert_eq!(
        b"token".to_vec(),
        model_update_request.stream_data.next_page_token
    );
}

#[test]
fn empty_response() {
    assert!(translate(empty_wire_response())
        .model_update_request
        .is_some());
}

#[test]
fn root_event_id_present() {
    let mut response = empty_wire_response();
    feed_response_metadata_mut(&mut response).event_id = Some(EventIdMessage {
        time_usec: Some(123),
        ..Default::default()
    });
    let expected = EventIdMessage {
        time_usec: Some(123),
        ..Default::default()
    }
    .encode();
    let translated = translate(response);
    assert_eq!(
        expected,
        translated
            .model_update_request
            .expect("a model update request")
            .stream_data
            .root_event_id
    );
}

#[test]
fn root_event_id_not_present() {
    let translated = translate(empty_wire_response());
    assert!(translated
        .model_update_request
        .expect("a model update request")
        .stream_data
        .root_event_id
        .is_empty());
}

#[test]
fn was_signed_in_request() {
    let response = empty_wire_response();
    let accounts = [
        AccountInfo::new(GaiaId::new("gaia".to_string()), "user@foo.com".to_string()),
        AccountInfo::default(),
    ];
    for account_info in accounts {
        let refresh = translate_with_account(response.clone(), &account_info);
        let request = refresh
            .model_update_request
            .expect("a model update request");
        assert_eq!(request.stream_data.signed_in, !account_info.is_empty());
    }
}

#[test]
fn activity_logging_enabled() {
    let mut response = empty_wire_response();
    for logging_enabled_state in [true, false] {
        chrome_metadata_mut(&mut response).logging_enabled = Some(logging_enabled_state);
        let metrics = RecordingMetrics::default();
        let refresh = translate_wire_response(
            response.clone(),
            StreamModelUpdateRequestSource::NetworkUpdate,
            &test_account_info(),
            current_time(),
            &metrics,
        );
        let request = refresh
            .model_update_request
            .expect("a model update request");
        assert_eq!(request.stream_data.logging_enabled, logging_enabled_state);
        // The metrics reporter was given the value once.
        assert_eq!(vec![logging_enabled_state], *metrics.calls.borrow());
    }
}

#[test]
fn privacy_notice_fulfilled() {
    let mut response = empty_wire_response();
    for privacy_notice_fulfilled_state in [true, false] {
        chrome_metadata_mut(&mut response).privacy_notice_fulfilled =
            Some(privacy_notice_fulfilled_state);
        let refresh = translate(response.clone());
        let request = refresh
            .model_update_request
            .expect("a model update request");
        assert_eq!(
            request.stream_data.privacy_notice_fulfilled,
            privacy_notice_fulfilled_state
        );
    }
}

#[test]
fn experiments_are_translated() {
    let mut expected = Experiments::new();
    expected.insert(
        "Trial1".to_string(),
        vec![ExperimentGroup {
            name: "Group1".to_string(),
            experiment_id: 123,
        }],
    );
    let mut response = empty_wire_response();
    chrome_metadata_mut(&mut response)
        .experiments
        .push(Experiment {
            trial_name: Some("Trial1".to_string()),
            group_name: Some("Group1".to_string()),
            experiment_id: Some("123".to_string()),
            ..Default::default()
        });
    let refresh = translate(response);
    assert_eq!(Some(expected), refresh.experiments);
}

#[test]
fn experiments_are_not_translated_group_and_id_missing() {
    let mut response = empty_wire_response();
    chrome_metadata_mut(&mut response)
        .experiments
        .push(Experiment {
            trial_name: Some("Trial1".to_string()),
            ..Default::default()
        });
    let refresh = translate(response);
    assert!(refresh.experiments.is_none());
}

#[test]
fn has_feed_launch_cui_metadata() {
    let mut response = empty_wire_response();
    feed_response_metadata_mut(&mut response).feed_launch_cui_server_metadata =
        Some(CuiServerMetadata {
            unknown_fields: b"hello".to_vec(),
        });
    let refresh = translate(response);
    assert_eq!(Some(b"hello".to_vec()), refresh.feed_launch_cui_metadata);
}

#[test]
fn missing_response_version() {
    let response = Response {
        response_version: Some(Response_ResponseVersion::UNKNOWN_RESPONSE_VERSION),
        ..Default::default()
    };
    assert!(translate(response).model_update_request.is_none());
}

#[test]
fn translate_content() {
    let wire_operation =
        make_data_operation_with_content(DataOperation_Operation::UPDATE_OR_APPEND, "content");
    let translated = translate_operation(wire_operation).expect("a translated operation");
    let content = translated.content.expect("content");
    assert_eq!(b"content".to_vec(), content.frame);
    assert_eq!(1, content.prefetch_metadata.len());
    assert_eq!(
        Some("http://uri-for-content".to_string()),
        content
            .prefetch_metadata
            .first()
            .and_then(|m| m.uri.clone())
    );
}

#[test]
fn translate_content_fails_when_missing_content() {
    let mut wire_operation =
        make_data_operation_with_content(DataOperation_Operation::UPDATE_OR_APPEND, "content");
    if let Some(DataOperation_PayloadOneof::Feature(feature)) = wire_operation.payload.as_mut() {
        feature.content = None;
    }
    assert!(translate_operation(wire_operation).is_none());
}

#[test]
fn translate_render_data() {
    let mut response = empty_wire_response();
    push_operation(
        &mut response,
        make_data_operation_with_render_data(
            DataOperation_Operation::UPDATE_OR_APPEND,
            "renderdata",
        ),
    );
    let translated = translate(response);
    let request = translated
        .model_update_request
        .expect("a model update request");
    assert_eq!(1, request.shared_states.len());
    assert_eq!(
        b"renderdata".to_vec(),
        request
            .shared_states
            .first()
            .map(|s| s.shared_state_data.clone())
            .unwrap_or_default()
    );
}

#[test]
fn translate_content_lifetime() {
    let mut response = empty_wire_response();
    feed_response_metadata_mut(&mut response).content_lifetime = Some(ContentLifetime {
        stale_age_ms: Some(123),
        invalid_age_ms: Some(456),
        ..Default::default()
    });
    let translated = translate(response);
    let content_lifetime = translated.content_lifetime.expect("a content lifetime");
    assert_eq!(123, content_lifetime.stale_age_ms);
    assert_eq!(456, content_lifetime.invalid_age_ms);
}

#[test]
fn translate_missing_content_lifetime() {
    assert!(translate(empty_wire_response()).content_lifetime.is_none());
}

#[test]
fn translate_render_data_fails_with_unknown_type() {
    let mut response = empty_wire_response();
    let mut wire_operation = make_data_operation_with_render_data(
        DataOperation_Operation::UPDATE_OR_APPEND,
        "renderdata",
    );
    if let Some(DataOperation_PayloadOneof::RenderData(render_data)) =
        wire_operation.payload.as_mut()
    {
        render_data.render_data_type = None;
    }
    push_operation(&mut response, wire_operation);
    let translated = translate(response);
    let request = translated
        .model_update_request
        .expect("a model update request");
    assert_eq!(0, request.shared_states.len());
}

#[test]
fn render_data_operation_can_only_come_from_full_response() {
    assert!(translate_operation(make_data_operation_with_render_data(
        DataOperation_Operation::UPDATE_OR_APPEND,
        "renderdata",
    ))
    .is_none());
}

#[test]
fn translate_operation_fails_with_no_payload() {
    let mut wire_operation =
        make_data_operation_with_content(DataOperation_Operation::UPDATE_OR_APPEND, "content");
    wire_operation.payload = None;
    assert!(translate_operation(wire_operation).is_none());
}

#[test]
fn translate_operation_without_content_id() {
    let mut update_operation =
        make_data_operation_with_content(DataOperation_Operation::UPDATE_OR_APPEND, "content");
    update_operation.metadata = None;
    assert!(translate_operation(update_operation).is_none());

    let mut remove_operation =
        make_data_operation_with_content(DataOperation_Operation::REMOVE, "content");
    remove_operation.metadata = None;
    assert!(translate_operation(remove_operation).is_none());

    // CLEAR_ALL doesn't need a content ID.
    let clear_operation = make_data_operation(DataOperation_Operation::CLEAR_ALL);
    assert!(translate_operation(clear_operation).is_some());
}

#[test]
fn translate_operation_fails_with_unknown_operation() {
    let wire_operation = make_data_operation(DataOperation_Operation::UNKNOWN_OPERATION);
    assert!(translate_operation(wire_operation).is_none());
}

#[test]
fn translate_dismiss_data_result() {
    let input = DismissData {
        data_operations: vec![
            make_data_operation(DataOperation_Operation::CLEAR_ALL),
            make_data_operation_with_content(DataOperation_Operation::UPDATE_OR_APPEND, "content"),
        ],
        ..Default::default()
    };
    let result = translate_dismiss_data(current_time(), input);
    assert_eq!(2, result.len());

    let first = result.first().cloned().unwrap_or_default();
    let structure = first.structure.clone().unwrap_or_default();
    assert_eq!(structure.operation, StreamStructure_Operation::CLEAR_ALL);
    assert!(structure.content_id.is_none());
    assert!(first.content.is_none());

    let second = result.get(1).cloned().unwrap_or_default();
    let structure = second.structure.clone().unwrap_or_default();
    assert_eq!(
        structure.operation,
        StreamStructure_Operation::UPDATE_OR_APPEND
    );
    assert_eq!(
        structure.content_id,
        Some(ContentId {
            id: Some(42),
            ..Default::default()
        })
    );
    assert_eq!(structure.r#type, StreamStructure_Type::CONTENT);
    let content = second.content.clone().unwrap_or_default();
    assert_eq!(
        content.content_id,
        Some(ContentId {
            id: Some(42),
            ..Default::default()
        })
    );
    assert_eq!(content.frame, b"content".to_vec());
    // The C++ expected text of this test has no `prefetch_metadata`, but
    // `translate_content` shows that the translator keeps it, so the port
    // checks the field.
    assert_eq!(
        content
            .prefetch_metadata
            .first()
            .and_then(|m| m.uri.clone()),
        Some("http://uri-for-content".to_string())
    );
}
