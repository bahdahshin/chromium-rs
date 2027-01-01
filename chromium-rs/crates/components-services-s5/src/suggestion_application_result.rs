// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/verification/suggestion_application_result.{h,cc}`.

/// `multistep_filter::SuggestionApplicationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SuggestionApplicationResult {
    /// All suggested filters were successfully verified on the landing page.
    AllFiltersApplied = 0,
    /// Kept for backward compatibility but replaced the by more fine-grained
    /// failure states below. Represents any failure case that wasn't
    /// abandoned.
    NotAllFiltersApplied = 1,
    /// The user navigated away, closed the tab, or accepted a new suggestion
    /// before the suggestion application could be verified.
    AbandonedBeforeVerification = 2,
    /// The navigation post suggestion application failed or was to an
    /// unsupported scheme.
    FailedErrorPage = 3,
    /// Failed to extract any annotations from the landing page, or the
    /// extracted annotation contained no attributes. This takes precedence
    /// over count mismatch.
    FailedNoExtractedAnnotations = 4,
    /// The number of applied filters did not match the suggested count. Only
    /// reported if at least one annotation was found.
    FailedCountMismatch = 5,
    /// The applied filters did not match the suggested filter keys/values.
    FailedAttributeMismatch = 6,
}

impl SuggestionApplicationResult {
    /// `kMaxValue`: the last entry.
    pub const MAX_VALUE: Self = Self::FailedAttributeMismatch;
}

/// `SuggestionApplicationResultToString`.
pub fn suggestion_application_result_to_string(
    result: SuggestionApplicationResult,
) -> &'static str {
    match result {
        SuggestionApplicationResult::AllFiltersApplied => "all_filters_applied",
        SuggestionApplicationResult::NotAllFiltersApplied => "not_all_filters_applied",
        SuggestionApplicationResult::AbandonedBeforeVerification => "abandoned_before_verification",
        SuggestionApplicationResult::FailedErrorPage => "failed_error_page",
        SuggestionApplicationResult::FailedNoExtractedAnnotations => {
            "error_no_extracted_annotations"
        }
        SuggestionApplicationResult::FailedCountMismatch => "error_filter_count_mismatch",
        SuggestionApplicationResult::FailedAttributeMismatch => "error_attribute_mismatch",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string() {
        assert_eq!(
            suggestion_application_result_to_string(SuggestionApplicationResult::AllFiltersApplied),
            "all_filters_applied"
        );
        assert_eq!(
            suggestion_application_result_to_string(
                SuggestionApplicationResult::NotAllFiltersApplied
            ),
            "not_all_filters_applied"
        );
        assert_eq!(
            suggestion_application_result_to_string(
                SuggestionApplicationResult::AbandonedBeforeVerification
            ),
            "abandoned_before_verification"
        );
        assert_eq!(
            suggestion_application_result_to_string(SuggestionApplicationResult::FailedErrorPage),
            "failed_error_page"
        );
        assert_eq!(
            suggestion_application_result_to_string(
                SuggestionApplicationResult::FailedNoExtractedAnnotations
            ),
            "error_no_extracted_annotations"
        );
        assert_eq!(
            suggestion_application_result_to_string(
                SuggestionApplicationResult::FailedCountMismatch
            ),
            "error_filter_count_mismatch"
        );
        assert_eq!(
            suggestion_application_result_to_string(
                SuggestionApplicationResult::FailedAttributeMismatch
            ),
            "error_attribute_mismatch"
        );
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(SuggestionApplicationResult::AllFiltersApplied as i32, 0);
        assert_eq!(SuggestionApplicationResult::NotAllFiltersApplied as i32, 1);
        assert_eq!(
            SuggestionApplicationResult::AbandonedBeforeVerification as i32,
            2
        );
        assert_eq!(SuggestionApplicationResult::FailedErrorPage as i32, 3);
        assert_eq!(
            SuggestionApplicationResult::FailedNoExtractedAnnotations as i32,
            4
        );
        assert_eq!(SuggestionApplicationResult::FailedCountMismatch as i32, 5);
        assert_eq!(
            SuggestionApplicationResult::FailedAttributeMismatch as i32,
            6
        );
        assert_eq!(SuggestionApplicationResult::MAX_VALUE as i32, 6);
    }
}
