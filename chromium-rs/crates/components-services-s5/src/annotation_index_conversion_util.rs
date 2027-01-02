// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/annotation_index/annotation_index_conversion_util.{h,cc}`.

use chromium_base::time::Clock;
use chromium_proto::components::multistep_filter::core::annotation_index::proto::annotation_index::{
    AppliedFilterUIString, ExecutionCandidate, ExtractTaskAttributesResponse,
    GetSupportedTasksResponse, GetTaskExecutionStrategiesResponse, TaskAttribute,
};
use chromium_proto::components::optimization_guide::proto::filter_execution_metadata::FilterExecutionRequestContextMetadata;
use chromium_proto::components::optimization_guide::proto::hints::{
    RequestContextMetadata, RequestContextMetadata_MetadataOneof,
};
use components_device_event_log_s1::filter_suggestion_candidate::{
    FilterSuggestionCandidate, FilterSuggestionCandidateAttribute, Uuid as CandidateUuid,
};
use components_enterprise_s3::filter_annotation::{FilterAnnotation, FilterAttribute, Uuid};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `base::Uuid::GenerateRandomV4()`: the random source of the caller. The
/// text must be in the lowercase 8-4-4-4-12 form.
pub trait UuidGenerator {
    /// Returns a new random version 4 UUID in lowercase text.
    fn generate_random_v4(&self) -> String;
}

/// `ToSupportedTasks`: the task type of each supported task.
pub fn to_supported_tasks(response: &GetSupportedTasksResponse) -> Vec<String> {
    response
        .supported_tasks
        .iter()
        .map(|task| task.task_type.clone())
        .collect()
}

/// `ToExecutionCandidate`: the candidate for the annotation, with its attributes
/// in order.
pub fn to_execution_candidate(annotation: &FilterAnnotation) -> ExecutionCandidate {
    ExecutionCandidate {
        candidate_id: annotation.id.as_lowercase_string(),
        task_type: annotation.task_type.clone(),
        task_attributes: annotation
            .attributes
            .iter()
            .map(|attr| TaskAttribute {
                key: attr.key.clone(),
                value: attr.value.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// `ToRequestContextMetadata`: the filter execution metadata with one candidate
/// per annotation.
pub fn to_request_context_metadata(
    filter_annotations: &[FilterAnnotation],
) -> RequestContextMetadata {
    let execution_candidate = filter_annotations
        .iter()
        .map(to_execution_candidate)
        .collect();
    RequestContextMetadata {
        metadata: Some(
            RequestContextMetadata_MetadataOneof::FilterExecutionMetadata(
                FilterExecutionRequestContextMetadata {
                    execution_candidate,
                    ..Default::default()
                },
            ),
        ),
        ..Default::default()
    }
}

/// `ToFilterSuggestionCandidates`. A strategy is left out when its URL is not
/// valid or its candidate ID is not a UUID.
pub fn to_filter_suggestion_candidates(
    response: &GetTaskExecutionStrategiesResponse,
) -> Vec<FilterSuggestionCandidate> {
    let mut candidates = Vec::new();
    for strategy in &response.execution_strategies {
        let attributes: Vec<FilterSuggestionCandidateAttribute> = strategy
            .applied_filters
            .iter()
            .map(|filter: &AppliedFilterUIString| {
                FilterSuggestionCandidateAttribute::new(
                    filter.key.clone(),
                    filter.label.encode_utf16().collect(),
                    filter.value.encode_utf16().collect(),
                )
            })
            .collect();
        let mut navigation_url = GURL::default();
        if let Some(execution) = strategy.execution.as_ref() {
            if execution.has_url_navigation() {
                navigation_url = gurl(&execution.url_navigation().navigation_url);
            }
        }
        if !navigation_url.is_valid() {
            continue;
        }
        if Uuid::parse_lowercase(&strategy.candidate_id).is_none() {
            continue;
        }
        let annotation_id = CandidateUuid::from_lowercase_string(&strategy.candidate_id);
        let (short_text, detailed_text) = match strategy.suggestion_message.as_ref() {
            Some(message) => (
                message.short_text.encode_utf16().collect(),
                message.detailed_text.encode_utf16().collect(),
            ),
            None => (Vec::new(), Vec::new()),
        };
        candidates.push(FilterSuggestionCandidate::new(
            annotation_id,
            navigation_url,
            attributes,
            short_text,
            detailed_text,
        ));
    }
    candidates
}

/// `ToFilterAnnotation`. Returns nothing when the host of `url` is empty, or
/// the response has no task type or no attributes. The annotation gets a new
/// random ID and the current time of `clock`.
pub fn to_filter_annotation(
    url: &GURL,
    response: &ExtractTaskAttributesResponse,
    uuids: &dyn UuidGenerator,
    clock: &dyn Clock,
) -> Option<FilterAnnotation> {
    // The host of a valid URL is ASCII, so it is copied as text.
    let host = String::from_utf8_lossy(url.host()).into_owned();
    if host.is_empty() || response.task_type.is_empty() || response.task_attributes.is_empty() {
        return None;
    }
    let attributes = response
        .task_attributes
        .iter()
        .map(|attr| FilterAttribute::new(attr.key.clone(), attr.value.clone()))
        .collect();
    let id = Uuid::parse_lowercase(&uuids.generate_random_v4())?;
    Some(FilterAnnotation::new(
        id,
        response.task_type.clone(),
        host,
        clock.now(),
        attributes,
    ))
}
