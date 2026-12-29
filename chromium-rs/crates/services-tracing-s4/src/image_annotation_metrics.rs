// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/image_annotation/image_annotation_metrics.{h,cc}.
//!
//! The histogram names are those of the C++. The names with `%s` are formatted
//! with the engine or type name, as `absl::StrFormat` does. The samples go to
//! [`crate::uma`].

use chromium_base::time::TimeDelta;
use chromium_mojom::services::image_annotation::public::mojom::image_annotation::AnnotationType;

use crate::image_annotation_utils::DescFailureReason;
use crate::uma::{count_sample, record, record_bool};

/// Implementation details exposed only for testing. May change without warning.
pub mod metrics_internal {
    pub const K_CACHE_HIT: &str = "ImageAnnotationService.AccessibilityV1.CacheHit";
    pub const K_CLIENT_RESULT: &str = "ImageAnnotationService.AccessibilityV1.ClientResult";
    pub const K_DESC_FAILURE: &str = "ImageAnnotationService.AccessibilityV1.DescFailure";
    pub const K_DESC_TYPE: &str = "ImageAnnotationService.AccessibilityV1.DescType";
    pub const K_ENCODED_JPEG_SIZE: &str =
        "ImageAnnotationService.AccessibilityV1.EncodedJpegSizeKB";
    pub const K_ENGINE_KNOWN: &str = "ImageAnnotationService.AccessibilityV1.EngineKnown";
    pub const K_IMAGE_REQUEST_INCLUDES_DESC: &str =
        "ImageAnnotationService.AccessibilityV1.ImageRequestIncludesDesc";
    pub const K_IMAGE_REQUEST_INCLUDES_ICON: &str =
        "ImageAnnotationService.AccessibilityV1.ImageRequestIncludesIcon";
    pub const K_JSON_PARSE_SUCCESS: &str =
        "ImageAnnotationService.AccessibilityV1.JsonParseSuccess";
    pub const K_MANTA_IMAGE_RESULT: &str =
        "ImageAnnotationService.AccessibilityV1.MantaImageResult";
    pub const K_PIXEL_FETCH_SUCCESS: &str =
        "ImageAnnotationService.AccessibilityV1.PixelFetchSuccess";
    pub const K_SERVER_HTTP_RESPONSE_CODE: &str =
        "ImageAnnotationService.AccessibilityV1.ServerHttpResponseCode";
    pub const K_SERVER_LATENCY: &str = "ImageAnnotationService.AccessibilityV1.ServerLatencyMs";
    pub const K_SERVER_NET_ERROR: &str = "ImageAnnotationService.AccessibilityV1.ServerNetError";
    pub const K_SERVER_REQUEST_SIZE: &str =
        "ImageAnnotationService.AccessibilityV1.ServerRequestSizeKB";
    pub const K_SERVER_RESPONSE_SIZE: &str =
        "ImageAnnotationService.AccessibilityV1.ServerResponseSizeBytes";
    pub const K_SOURCE_PIXEL_COUNT: &str =
        "ImageAnnotationService.AccessibilityV1.SourcePixelCount";
    /// A template: `%s` is the engine or type name.
    pub const K_ANNOTATION_CONFIDENCE: &str =
        "ImageAnnotationService.%s.AccessibilityV1.Confidence";
    /// A template: `%s` is the engine or type name.
    pub const K_ANNOTATION_EMPTY: &str = "ImageAnnotationService.%s.AccessibilityV1.Empty";
    /// A template: `%s` is the engine name.
    pub const K_ANNOTATION_STATUS: &str = "ImageAnnotationService.%s.AccessibilityV1.Status";
}

use metrics_internal::{
    K_ANNOTATION_CONFIDENCE, K_ANNOTATION_EMPTY, K_ANNOTATION_STATUS, K_CACHE_HIT, K_CLIENT_RESULT,
    K_DESC_FAILURE, K_DESC_TYPE, K_ENCODED_JPEG_SIZE, K_ENGINE_KNOWN,
    K_IMAGE_REQUEST_INCLUDES_DESC, K_IMAGE_REQUEST_INCLUDES_ICON, K_JSON_PARSE_SUCCESS,
    K_MANTA_IMAGE_RESULT, K_PIXEL_FETCH_SUCCESS, K_SERVER_HTTP_RESPONSE_CODE, K_SERVER_LATENCY,
    K_SERVER_NET_ERROR, K_SERVER_REQUEST_SIZE, K_SERVER_RESPONSE_SIZE, K_SOURCE_PIXEL_COUNT,
};

/// An enum for reporting the end result of an image annotation request.
///
/// Logged in metrics - do not reuse or reassign values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ClientResult {
    #[default]
    Unknown = 0,
    Succeeded = 1,
    Canceled = 2,
    Failed = 3,
    Shutdown = 4,
}

impl ClientResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: ClientResult = ClientResult::Shutdown;
}

/// Detailed outcome per uncached client request (including coalesced duplicate
/// requests) routed through Manta, separating empty server responses,
/// client-filtered candidates, and local size-policy skips from actual
/// failures.
///
/// Logged in metrics - do not reuse or reassign values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MantaImageResult {
    #[default]
    Succeeded = 0,
    EmptyResponse = 1,
    SkippedByPolicy = 2,
    RequestFailed = 3,
    LocalProcessingFailed = 4,
    Canceled = 5,
    Shutdown = 6,
    AllCandidatesFiltered = 7,
}

impl MantaImageResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: MantaImageResult = MantaImageResult::AllCandidatesFiltered;
}

/// The `%s` of a histogram name template, replaced as `absl::StrFormat` does.
fn format_name(template: &str, arg: &str) -> String {
    template.replacen("%s", arg, 1)
}

/// The number of a percentage sample: `round(confidence * 100)`. NaN gives 0.
fn percent(confidence: f64) -> i64 {
    (confidence * 100.0).round() as i64
}

/// The numeric value of a mojom annotation type, as the enum histogram records it.
fn annotation_type_value(annotation_type: AnnotationType) -> i64 {
    match annotation_type {
        AnnotationType::kOcr => 1,
        AnnotationType::kLabel => 2,
        AnnotationType::kCaption => 3,
        AnnotationType::kIcon => 4,
    }
}

/// Report whether or not annotations for an image were already stored in the
/// service cache.
pub fn report_cache_hit(cache_hit: bool) {
    record_bool(K_CACHE_HIT, cache_hit);
}

/// Report whether or not JSON returned by the image annotation service was
/// successfully parsed or not.
pub fn report_json_parse_success(success: bool) {
    record_bool(K_JSON_PARSE_SUCCESS, success);
}

/// Report whether or not pixel data is successfully fetched from a client.
pub fn report_pixel_fetch_success(success: bool) {
    record_bool(K_PIXEL_FETCH_SUCCESS, success);
}

/// Report metadata for a successful OCR annotation.
pub fn report_ocr_annotation(confidence: f64, empty: bool) {
    record(
        &format_name(K_ANNOTATION_CONFIDENCE, "Ocr"),
        percent(confidence),
    );
    record_bool(&format_name(K_ANNOTATION_EMPTY, "Ocr"), empty);
}

/// Report metadata for a successful description annotation.
pub fn report_desc_annotation(annotation_type: AnnotationType, confidence: f64, empty: bool) {
    let type_name = match annotation_type {
        AnnotationType::kOcr => "DescOcr",
        AnnotationType::kLabel => "DescLabel",
        AnnotationType::kCaption => "DescCaption",
        AnnotationType::kIcon => "DescUnknown",
    };
    record(
        &format_name(K_ANNOTATION_CONFIDENCE, type_name),
        percent(confidence),
    );
    record_bool(&format_name(K_ANNOTATION_EMPTY, type_name), empty);
    record(K_DESC_TYPE, annotation_type_value(annotation_type));
}

/// Report an unsuccessful description response.
pub fn report_desc_failure(reason: DescFailureReason) {
    record(K_DESC_FAILURE, reason as i64);
}

/// Report the net error from the image annotation server request. This will be
/// populated even if e.g. the server URL is incorrect.
pub fn report_server_net_error(code: i32) {
    record(K_SERVER_NET_ERROR, i64::from(code));
}

/// Report a HTTP response code from the image annotation server.
pub fn report_server_response_code(code: i32) {
    record(K_SERVER_HTTP_RESPONSE_CODE, i64::from(code));
}

/// Report the length of time taken for a response to be returned from the
/// server. The histogram is in milliseconds.
pub fn report_server_latency(latency: TimeDelta) {
    record(K_SERVER_LATENCY, latency.in_millis());
}

/// Report whether or not a request for image annotation includes parameters for
/// the description engine; requests for images that violate the description
/// engine policy (e.g. are too small) will not.
pub fn report_image_request_includes_desc(includes_desc: bool) {
    record_bool(K_IMAGE_REQUEST_INCLUDES_DESC, includes_desc);
}

/// Report whether or not a request for image annotation includes parameters for
/// the icon engine; requests for images that violate the description
/// engine policy (e.g. are too large) will not.
pub fn report_image_request_includes_icon(includes_icon: bool) {
    record_bool(K_IMAGE_REQUEST_INCLUDES_ICON, includes_icon);
}

/// Report the size of the request sent to the image annotation server.
pub fn report_server_request_size_kb(size_kb: usize) {
    record(K_SERVER_REQUEST_SIZE, count_sample(size_kb));
}

/// Report the size of the response returned by the image annotation server.
pub fn report_server_response_size_bytes(size_bytes: usize) {
    record(K_SERVER_RESPONSE_SIZE, count_sample(size_bytes));
}

/// Report the status code attached to the OCR engine response.
pub fn report_ocr_status(status: i32) {
    record(&format_name(K_ANNOTATION_STATUS, "Ocr"), i64::from(status));
}

/// Report the status code attached to the description engine response.
pub fn report_desc_status(status: i32) {
    record(&format_name(K_ANNOTATION_STATUS, "Desc"), i64::from(status));
}

/// Report whether or not each engine is recognised as either OCR or description.
pub fn report_engine_known(known: bool) {
    record_bool(K_ENGINE_KNOWN, known);
}

/// Report the number of source (i.e. pre-scaling) pixels in an image sent to the
/// image annotation service.
pub fn report_source_pixel_count(pixel_count: usize) {
    record(K_SOURCE_PIXEL_COUNT, count_sample(pixel_count));
}

/// Report the size of a single encoded image to be sent to the image annotation
/// service.
pub fn report_encoded_jpeg_size(size_bytes: usize) {
    record(K_ENCODED_JPEG_SIZE, count_sample(size_bytes));
}

/// Report the result of the image annotation request for a client.
pub fn report_client_result(result: ClientResult) {
    record(K_CLIENT_RESULT, result as i64);
}

/// Report the detailed per-image result for requests handled through Manta.
pub fn report_manta_image_result(result: MantaImageResult) {
    record(K_MANTA_IMAGE_RESULT, result as i64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uma::histograms;

    #[test]
    fn names_are_formatted() {
        assert_eq!(
            "ImageAnnotationService.Ocr.AccessibilityV1.Confidence",
            format_name(K_ANNOTATION_CONFIDENCE, "Ocr")
        );
        assert_eq!(
            "ImageAnnotationService.DescLabel.AccessibilityV1.Empty",
            format_name(K_ANNOTATION_EMPTY, "DescLabel")
        );
    }

    #[test]
    fn percent_rounds_and_maps_nan_to_zero() {
        assert_eq!(50, percent(0.5));
        assert_eq!(99, percent(0.994));
        assert_eq!(100, percent(0.995));
        assert_eq!(0, percent(f64::NAN));
    }

    #[test]
    fn desc_annotation_uses_the_type_name() {
        report_desc_annotation(AnnotationType::kLabel, 0.25, true);
        let h = histograms();
        assert_eq!(
            vec![25],
            h.samples("ImageAnnotationService.DescLabel.AccessibilityV1.Confidence")
        );
        assert_eq!(
            vec![1],
            h.samples("ImageAnnotationService.DescLabel.AccessibilityV1.Empty")
        );
        assert_eq!(vec![2], h.samples(K_DESC_TYPE));
    }

    #[test]
    fn latency_is_in_milliseconds() {
        report_server_latency(TimeDelta::from_millis(1234));
        assert_eq!(vec![1234], histograms().samples(K_SERVER_LATENCY));
    }

    #[test]
    fn enum_values_are_recorded() {
        report_client_result(ClientResult::Shutdown);
        report_manta_image_result(MantaImageResult::AllCandidatesFiltered);
        report_desc_failure(DescFailureReason::Adult);
        let h = histograms();
        assert_eq!(vec![4], h.samples(K_CLIENT_RESULT));
        assert_eq!(vec![7], h.samples(K_MANTA_IMAGE_RESULT));
        assert_eq!(vec![3], h.samples(K_DESC_FAILURE));
    }
}
