// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `annotation_index_conversion_util`. `base::Time::Now()` is a
//! `TestClock`, and `base::Uuid::GenerateRandomV4()` is a fixed UUID.

use chromium_base::time::{Time, TestClock};
use chromium_proto::components::multistep_filter::core::annotation_index::proto::annotation_index::{
    AppliedFilterUIString, ExtractTaskAttributesResponse, GetSupportedTasksResponse,
    GetTaskExecutionStrategiesResponse, SupportedTask, TaskAttribute, TaskExecution,
    TaskExecutionStrategy, UrlNavigation,
};
use chromium_proto::components::multistep_filter::core::annotation_index::proto::annotation_index::TaskExecution_StrategyOneof;
use chromium_proto::components::optimization_guide::proto::hints::RequestContextMetadata_MetadataOneof;
use components_enterprise_s3::filter_annotation::{FilterAnnotation, FilterAttribute, Uuid};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::annotation_index_conversion_util::{
    to_execution_candidate, to_filter_annotation, to_filter_suggestion_candidates,
    to_request_context_metadata, to_supported_tasks, UuidGenerator,
};

const TEST_CANDIDATE_ID: &str = "12345678-1234-4678-a234-567812345678";

/// A generator that always gives the same UUID.
struct FixedUuid(&'static str);

impl UuidGenerator for FixedUuid {
    fn generate_random_v4(&self) -> String {
        self.0.to_owned()
    }
}

fn parsed(text: &str) -> Uuid {
    Uuid::parse_lowercase(text).expect("a valid UUID")
}

fn annotation(
    id: &str,
    task_type: &str,
    source_host: &str,
    attributes: Vec<FilterAttribute>,
) -> FilterAnnotation {
    FilterAnnotation::new(
        parsed(id),
        task_type.to_owned(),
        source_host.to_owned(),
        Time::from_time_t(1_767_225_600),
        attributes,
    )
}

#[test]
fn to_supported_tasks_lists_each_task_type() {
    let response = GetSupportedTasksResponse {
        supported_tasks: vec![
            SupportedTask {
                task_type: "TASK1".to_owned(),
                ..Default::default()
            },
            SupportedTask {
                task_type: "TASK2".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(to_supported_tasks(&response), vec!["TASK1", "TASK2"]);
}

#[test]
fn to_execution_candidate_copies_the_annotation() {
    let annotation = annotation(
        TEST_CANDIDATE_ID,
        "SEARCH_FLIGHTS",
        "sub.travel.com",
        vec![
            FilterAttribute::new("PRICE_MIN".to_owned(), "100".to_owned()),
            FilterAttribute::new("PRICE_MAX".to_owned(), "500".to_owned()),
        ],
    );
    let candidate = to_execution_candidate(&annotation);
    assert_eq!(candidate.candidate_id, TEST_CANDIDATE_ID);
    assert_eq!(candidate.task_type, "SEARCH_FLIGHTS");
    assert_eq!(candidate.task_attributes.len(), 2);
    assert_eq!(candidate.task_attributes[0].key, "PRICE_MIN");
    assert_eq!(candidate.task_attributes[0].value, "100");
    assert_eq!(candidate.task_attributes[1].key, "PRICE_MAX");
    assert_eq!(candidate.task_attributes[1].value, "500");
}

#[test]
fn to_request_context_metadata_has_one_candidate_per_annotation() {
    let annotations = vec![
        annotation(
            "11111111-1111-1111-1111-111111111111",
            "TASK1",
            "sub.example.com",
            vec![FilterAttribute::new("KEY1".to_owned(), "VAL1".to_owned())],
        ),
        annotation(
            "22222222-2222-2222-2222-222222222222",
            "TASK2",
            "sub.example.com",
            vec![FilterAttribute::new("KEY2".to_owned(), "VAL2".to_owned())],
        ),
    ];
    let metadata = to_request_context_metadata(&annotations);
    let Some(RequestContextMetadata_MetadataOneof::FilterExecutionMetadata(filter)) =
        metadata.metadata
    else {
        panic!("the filter execution metadata is set");
    };
    assert_eq!(filter.execution_candidate.len(), 2);
    assert_eq!(
        filter.execution_candidate[0].candidate_id,
        "11111111-1111-1111-1111-111111111111"
    );
    assert_eq!(filter.execution_candidate[0].task_type, "TASK1");
    assert_eq!(
        filter.execution_candidate[1].candidate_id,
        "22222222-2222-2222-2222-222222222222"
    );
    assert_eq!(filter.execution_candidate[1].task_type, "TASK2");
}

#[test]
fn to_filter_suggestion_candidates_skips_invalid_strategies() {
    let url_navigation = |url: &str| TaskExecution {
        strategy: Some(TaskExecution_StrategyOneof::UrlNavigation(UrlNavigation {
            navigation_url: url.to_owned(),
            ..Default::default()
        })),
        ..Default::default()
    };
    let response = GetTaskExecutionStrategiesResponse {
        execution_strategies: vec![
            TaskExecutionStrategy {
                candidate_id: TEST_CANDIDATE_ID.to_owned(),
                applied_filters: vec![
                    AppliedFilterUIString {
                        key: "PRICE_MIN".to_owned(),
                        label: "Min Price".to_owned(),
                        value: "100".to_owned(),
                        ..Default::default()
                    },
                    AppliedFilterUIString {
                        key: "PRICE_MAX".to_owned(),
                        label: "Max Price".to_owned(),
                        value: "500".to_owned(),
                        ..Default::default()
                    },
                ],
                execution: Some(url_navigation("https://travel.com/flights?min=100&max=500")),
                ..Default::default()
            },
            TaskExecutionStrategy {
                candidate_id: "invalid-candidate".to_owned(),
                execution: Some(url_navigation("invalid-url")),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let candidates = to_filter_suggestion_candidates(&response);
    assert_eq!(candidates.len(), 1);
    let suggestion = &candidates[0];
    assert_eq!(
        suggestion.filter_annotation_id.as_lowercase_string(),
        TEST_CANDIDATE_ID
    );
    assert_eq!(
        suggestion.navigation_url.spec(),
        b"https://travel.com/flights?min=100&max=500"
    );
    assert_eq!(suggestion.attributes.len(), 2);
    assert_eq!(suggestion.attributes[0].key, "PRICE_MIN");
    assert_eq!(
        suggestion.attributes[0].label,
        "Min Price".encode_utf16().collect::<Vec<u16>>()
    );
    assert_eq!(
        suggestion.attributes[0].value,
        "100".encode_utf16().collect::<Vec<u16>>()
    );
    assert_eq!(suggestion.attributes[1].key, "PRICE_MAX");
    assert_eq!(
        suggestion.attributes[1].label,
        "Max Price".encode_utf16().collect::<Vec<u16>>()
    );
    assert_eq!(
        suggestion.attributes[1].value,
        "500".encode_utf16().collect::<Vec<u16>>()
    );
}

#[test]
fn to_filter_annotation_makes_the_annotation() {
    let response = ExtractTaskAttributesResponse {
        task_type: "SEARCH_FLIGHTS".to_owned(),
        task_attributes: vec![
            TaskAttribute {
                key: "PRICE_MIN".to_owned(),
                value: "100".to_owned(),
                ..Default::default()
            },
            TaskAttribute {
                key: "PRICE_MAX".to_owned(),
                value: "500".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let clock = TestClock::default();
    clock.set_now(Time::from_time_t(1_767_225_600));
    let generated = "33333333-3333-4333-8333-333333333333";
    let annotation = to_filter_annotation(
        &gurl("https://example.com"),
        &response,
        &FixedUuid(generated),
        &clock,
    )
    .expect("an annotation");
    assert_eq!(annotation.id.as_lowercase_string(), generated);
    assert_eq!(annotation.task_type, "SEARCH_FLIGHTS");
    assert_eq!(annotation.source_host, "example.com");
    assert_eq!(
        annotation.creation_timestamp,
        Time::from_time_t(1_767_225_600)
    );
    assert_eq!(annotation.attributes.len(), 2);
    assert_eq!(annotation.attributes[0].key, "PRICE_MIN");
    assert_eq!(annotation.attributes[0].value, "100");
    assert_eq!(annotation.attributes[1].key, "PRICE_MAX");
    assert_eq!(annotation.attributes[1].value, "500");
}

#[test]
fn to_filter_annotation_empty_response_gives_nothing() {
    let response = ExtractTaskAttributesResponse::default();
    let clock = TestClock::default();
    assert!(to_filter_annotation(
        &gurl("https://example.com"),
        &response,
        &FixedUuid(TEST_CANDIDATE_ID),
        &clock,
    )
    .is_none());
}

#[test]
fn to_filter_annotation_empty_host_gives_nothing() {
    let response = ExtractTaskAttributesResponse {
        task_type: "SEARCH_FLIGHTS".to_owned(),
        task_attributes: vec![TaskAttribute {
            key: "PRICE_MIN".to_owned(),
            value: "100".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let clock = TestClock::default();
    let url: GURL = gurl("file:///invalid-host");
    assert!(to_filter_annotation(&url, &response, &FixedUuid(TEST_CANDIDATE_ID), &clock).is_none());
}
