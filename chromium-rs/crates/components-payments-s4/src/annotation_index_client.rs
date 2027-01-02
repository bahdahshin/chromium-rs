// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/annotation_index/annotation_index_client.h`.
//! The interface only. The callbacks are `FnOnce` boxes, as `base::OnceCallback`.

use components_device_event_log_s1::filter_suggestion_candidate::FilterSuggestionCandidate;
use components_enterprise_s3::filter_annotation::FilterAnnotation;
use url_s2::gurl::GURL;

/// `multistep_filter::AnnotationIndexClient`: evaluates filter candidates and
/// task types for URLs, and extracts filter annotations.
pub trait AnnotationIndexClient {
    /// Evaluates potential filter candidates and generates a list of
    /// `FilterSuggestionCandidate`s. If no candidates were found, `callback`
    /// gets `None`.
    fn get_filter_suggestion_candidates(
        &mut self,
        url: &GURL,
        filter_annotations: &[FilterAnnotation],
        callback: Box<dyn FnOnce(Option<Vec<FilterSuggestionCandidate>>)>,
        navigation_id: i64,
    );

    /// Retrieves the supported task types for `url`. If none are supported or an
    /// error occurs, `callback` gets an empty vector.
    fn get_supported_tasks(
        &mut self,
        url: &GURL,
        callback: Box<dyn FnOnce(Vec<String>)>,
        navigation_id: i64,
    );

    /// Parses a raw URL to identify and extract a `FilterAnnotation`. If no
    /// annotation is present, `callback` gets `None`.
    fn extract_filter_annotation(
        &mut self,
        url: &GURL,
        callback: Box<dyn FnOnce(Option<FilterAnnotation>)>,
        navigation_id: i64,
    );
}
