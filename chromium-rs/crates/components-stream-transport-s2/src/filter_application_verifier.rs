// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/verification/filter_application_verifier.{h,cc}`.
//!
//! `FilterApplicationVerifier::Verify` checks whether the attributes that were
//! suggested for a page are present in the annotation that was extracted from
//! the page that the suggestion led to. The check has no side effects.

use components_enterprise_s3::filter_annotation::FilterAnnotation;
use components_services_s5::suggestion_application_result::SuggestionApplicationResult;
use components_services_s5::url_filter_suggestion::UrlFilterSuggestion;

/// `FilterApplicationVerifier::Result`: the outcome of one verification, and
/// the keys of the suggested attributes that were missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyResult {
    /// The outcome of the verification.
    pub outcome: SuggestionApplicationResult,
    /// The missing keys. Sorted and without duplicates, unless the outcome is
    /// `FailedNoExtractedAnnotations`, where it holds the key of every suggested
    /// attribute in the order of the suggestion.
    pub missing_keys: Vec<String>,
}

impl VerifyResult {
    /// `Result::is_success()`.
    pub fn is_success(&self) -> bool {
        self.outcome == SuggestionApplicationResult::AllFiltersApplied
    }
}

/// `multistep_filter::FilterApplicationVerifier`.
pub struct FilterApplicationVerifier;

impl FilterApplicationVerifier {
    /// `FilterApplicationVerifier::Verify(suggested_filters, extracted_annotation)`.
    /// Checks whether `extracted_annotation` has every suggested attribute, as a
    /// key and value pair. Extra attributes in the annotation are allowed.
    pub fn verify(
        suggested_filters: &UrlFilterSuggestion,
        extracted_annotation: Option<&FilterAnnotation>,
    ) -> VerifyResult {
        let annotation = match extracted_annotation {
            Some(annotation) if !annotation.attributes.is_empty() => annotation,
            _ => {
                return VerifyResult {
                    outcome: SuggestionApplicationResult::FailedNoExtractedAnnotations,
                    missing_keys: suggested_filters
                        .attribute_ui_labels
                        .iter()
                        .map(|label| label.key.clone())
                        .collect(),
                };
            }
        };

        let mut missing_keys: Vec<String> = Vec::new();
        for suggested_label in &suggested_filters.attribute_ui_labels {
            // `base::UTF16ToUTF8`: unpaired surrogates become U+FFFD.
            let expected_value = String::from_utf16_lossy(&suggested_label.attribute_value);
            let found_match = annotation.attributes.iter().any(|attribute| {
                attribute.key == suggested_label.key && attribute.value == expected_value
            });
            if !found_match {
                missing_keys.push(suggested_label.key.clone());
            }
        }

        if missing_keys.is_empty() {
            return VerifyResult {
                outcome: SuggestionApplicationResult::AllFiltersApplied,
                missing_keys,
            };
        }

        missing_keys.sort();
        missing_keys.dedup();
        VerifyResult {
            outcome: SuggestionApplicationResult::FailedAttributeMismatch,
            missing_keys,
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use components_device_event_log_s1::filter_suggestion_candidate::FilterSuggestionCandidateAttribute;
    use components_enterprise_s3::filter_annotation::{FilterAttribute, Uuid};
    use components_services_s5::url_filter_suggestion::{FilterAttributeUiLabel, Params};
    use url_parse_s1::gurl;

    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `CreateSuggestion(attributes)`.
    fn create_suggestion(attributes: &[(&str, &str)]) -> UrlFilterSuggestion {
        let attribute_ui_labels = attributes
            .iter()
            .map(|(key, value)| {
                FilterAttributeUiLabel::new(FilterSuggestionCandidateAttribute::new(
                    (*key).to_string(),
                    utf16("label"),
                    utf16(value),
                ))
            })
            .collect();
        UrlFilterSuggestion::new(Params {
            navigation_url: gurl("https://example.com/filter"),
            source_host: utf16("example.com"),
            extraction_timestamp: Time::default(),
            attribute_ui_labels,
            triggering_navigation_id: 1,
            triggering_host: "example.com".to_string(),
            task_type: "test_task".to_string(),
            suggestion_message: utf16("Suggestion"),
            short_suggestion_message: utf16("Short"),
        })
    }

    /// `CreateAnnotation(attributes)`.
    fn create_annotation(attributes: &[(&str, &str)]) -> FilterAnnotation {
        let attributes = attributes
            .iter()
            .map(|(key, value)| FilterAttribute::new((*key).to_string(), (*value).to_string()))
            .collect();
        FilterAnnotation::new(
            test_uuid(),
            "test_task".to_string(),
            "example.com".to_string(),
            Time::default(),
            attributes,
        )
    }

    /// A fixed version 4 UUID, in place of `base::Uuid::GenerateRandomV4()`.
    fn test_uuid() -> Uuid {
        match Uuid::parse_lowercase("3f1b2c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d") {
            Some(id) => id,
            None => panic!("the test UUID is not valid"),
        }
    }

    #[test]
    fn verify_outcome_success() {
        let suggestion = create_suggestion(&[("color", "red"), ("size", "XL")]);
        let annotation = create_annotation(&[("color", "red"), ("size", "XL")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::AllFiltersApplied
        );
        assert!(result.missing_keys.is_empty());
    }

    #[test]
    fn verify_outcome_no_extracted_annotations() {
        let suggestion = create_suggestion(&[("color", "red")]);
        let empty_annotation = create_annotation(&[]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&empty_annotation));

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedNoExtractedAnnotations
        );
    }

    #[test]
    fn verify_outcome_null_annotation() {
        let suggestion = create_suggestion(&[("color", "red")]);

        let result = FilterApplicationVerifier::verify(&suggestion, None);

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedNoExtractedAnnotations
        );
    }

    #[test]
    fn verify_outcome_missing_suggested_filters_failure() {
        let suggestion = create_suggestion(&[("color", "red"), ("size", "XL")]);
        let annotation = create_annotation(&[("color", "red")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedAttributeMismatch
        );
        assert_eq!(result.missing_keys, vec!["size".to_string()]);
    }

    #[test]
    fn verify_outcome_extra_extracted_annotations_success() {
        let suggestion = create_suggestion(&[("color", "red")]);
        let annotation = create_annotation(&[("color", "red"), ("size", "XL")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::AllFiltersApplied
        );
        assert!(result.missing_keys.is_empty());
    }

    #[test]
    fn verify_outcome_attribute_mismatch() {
        let suggestion = create_suggestion(&[("color", "red"), ("size", "XL")]);
        let annotation = create_annotation(&[("color", "red"), ("brand", "Acme")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedAttributeMismatch
        );
        assert_eq!(result.missing_keys, vec!["size".to_string()]);
    }

    #[test]
    fn verify_outcome_value_mismatch() {
        let suggestion = create_suggestion(&[("color", "red"), ("size", "XL")]);
        let annotation = create_annotation(&[("color", "blue"), ("size", "XL")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedAttributeMismatch
        );
        assert_eq!(result.missing_keys, vec!["color".to_string()]);
    }

    #[test]
    fn verify_outcome_duplicate_missing_keys_uniqued() {
        let suggestion = create_suggestion(&[("color", "red"), ("color", "blue")]);
        let annotation = create_annotation(&[("size", "XL")]);

        let result = FilterApplicationVerifier::verify(&suggestion, Some(&annotation));

        assert!(!result.is_success());
        assert_eq!(
            result.outcome,
            SuggestionApplicationResult::FailedAttributeMismatch
        );
        assert_eq!(result.missing_keys, vec!["color".to_string()]);
    }
}
