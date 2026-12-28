// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/safe_browsing_hats_delegate.{h,cc}`.

use std::collections::BTreeMap;

use components_safe_browsing_s4::sb_protocol_manager_util::SbThreatType;

/// `SurveyBitsData`: named bit values sent with user survey responses.
pub type SurveyBitsData = BTreeMap<String, bool>;

/// `SurveyStringData`: named string values sent with user survey responses.
pub type SurveyStringData = BTreeMap<String, String>;

/// `SafeBrowsingHatsDelegate`: a wrapper for the HaTS service.
pub trait SafeBrowsingHatsDelegate {
    /// A wrapper for the HaTS service LaunchSurvey method.
    fn launch_red_warning_survey(
        &self,
        // Named string values sent with user survey responses.
        product_specific_string_data: SurveyStringData,
        // Named bit values sent with user survey responses.
        product_specific_bits_data: SurveyBitsData,
        // Whether the survey is being triggered due to a tab close.
        is_tab_closed: bool,
    );
}

/// `MatchFound`: whether `report_value` equals one of the comma-separated
/// `filter_values`, ignoring ASCII case. ASCII whitespace around each filter is
/// trimmed, as `TRIM_WHITESPACE` does in the C++, and empty filters are dropped.
fn match_found(report_value: &str, filter_values: &str) -> bool {
    filter_values
        .split(',')
        .map(|filter| {
            filter.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'))
        })
        .filter(|filter_value| !filter_value.is_empty())
        .any(|filter_value| report_value.eq_ignore_ascii_case(filter_value))
}

/// `ThreatTypeToReportType`: the report name of a threat type that can be
/// surveyed, or `UNSUPPORTED_THREAT_TYPE`.
fn threat_type_to_report_type(threat_type: SbThreatType) -> &'static str {
    match threat_type {
        SbThreatType::UrlPhishing => "URL_PHISHING",
        SbThreatType::UrlMalware => "URL_MALWARE",
        SbThreatType::UrlUnwanted => "URL_UNWANTED",
        SbThreatType::UrlClientSidePhishing => "URL_CLIENT_SIDE_PHISHING",
        _ => "UNSUPPORTED_THREAT_TYPE",
    }
}

/// `SafeBrowsingHatsDelegate::IsSurveyCandidate`: whether the user is a
/// candidate for a HaTS survey. The report type must match
/// `report_type_filter`, and whether the user proceeded must match
/// `did_proceed_filter`.
pub fn is_survey_candidate(
    threat_type: SbThreatType,
    report_type_filter: &str,
    did_proceed: bool,
    did_proceed_filter: &str,
) -> bool {
    if !match_found(threat_type_to_report_type(threat_type), report_type_filter) {
        return false;
    }
    if !match_found(
        if did_proceed { "TRUE" } else { "FALSE" },
        did_proceed_filter,
    ) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_REPORT_TYPE_FILTERS: &str =
        "URL_PHISHING,URL_MALWARE,URL_UNWANTED,URL_CLIENT_SIDE_PHISHING";
    const ALL_DID_PROCEED_FILTERS: &str = "TRUE,FALSE";

    #[test]
    fn is_survey_candidate_with_all_filters() {
        // Validate all supported report types are included.
        assert!(is_survey_candidate(
            SbThreatType::UrlPhishing,
            ALL_REPORT_TYPE_FILTERS,
            true,
            ALL_DID_PROCEED_FILTERS,
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlMalware,
            ALL_REPORT_TYPE_FILTERS,
            false,
            ALL_DID_PROCEED_FILTERS,
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlUnwanted,
            ALL_REPORT_TYPE_FILTERS,
            true,
            ALL_DID_PROCEED_FILTERS,
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlClientSidePhishing,
            ALL_REPORT_TYPE_FILTERS,
            false,
            ALL_DID_PROCEED_FILTERS,
        ));

        // Validate unsupported SB threat types are excluded.
        assert!(!is_survey_candidate(
            SbThreatType::SavedPasswordReuse,
            ALL_REPORT_TYPE_FILTERS,
            true,
            ALL_DID_PROCEED_FILTERS,
        ));
        assert!(!is_survey_candidate(
            SbThreatType::AdSample,
            ALL_REPORT_TYPE_FILTERS,
            false,
            ALL_DID_PROCEED_FILTERS,
        ));
    }

    #[test]
    fn is_survey_candidate_with_some_filters() {
        assert!(is_survey_candidate(
            SbThreatType::UrlMalware,
            ALL_REPORT_TYPE_FILTERS,
            false,
            "FALSE",
        ));
        assert!(!is_survey_candidate(
            SbThreatType::UrlMalware,
            ALL_REPORT_TYPE_FILTERS,
            false,
            "TRUE",
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlMalware,
            "URL_MALWARE",
            true,
            "TRUE",
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlMalware,
            "URL_MALWARE,URL_PHISHING",
            true,
            "TRUE",
        ));
        assert!(is_survey_candidate(
            SbThreatType::UrlPhishing,
            "URL_MALWARE,URL_PHISHING",
            true,
            "TRUE",
        ));
        assert!(!is_survey_candidate(
            SbThreatType::UrlPhishing,
            "URL_UNWANTED",
            true,
            "TRUE",
        ));
    }

    #[test]
    fn is_survey_candidate_trims_only_ascii_whitespace() {
        // ASCII whitespace around a filter is trimmed, and empty filters are
        // dropped, as the C++ does with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY.
        assert!(is_survey_candidate(
            SbThreatType::UrlMalware,
            " URL_UNWANTED \t, ,\nURL_MALWARE\r\x0b\x0c",
            true,
            " TRUE ",
        ));
        // A non-ASCII space is not whitespace for the C++, so it stays in the
        // filter and the filter does not match.
        assert!(!is_survey_candidate(
            SbThreatType::UrlMalware,
            "URL_MALWARE\u{a0}",
            true,
            "TRUE",
        ));
        assert!(!is_survey_candidate(
            SbThreatType::UrlMalware,
            "URL_MALWARE",
            true,
            "\u{3000}TRUE",
        ));
    }
}
