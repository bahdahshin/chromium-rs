// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/captive_portal/core/captive_portal_types.{h,cc}`.

/// `captive_portal::CaptivePortalResult`. `RESULT_COUNT` is
/// [`CAPTIVE_PORTAL_RESULT_COUNT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaptivePortalResult {
    /// There is a confirmed connection to the Internet.
    InternetConnected = 0,
    /// The URL request received a network or HTTP error, or a non-HTTP response.
    NoResponse = 1,
    /// The URL request apparently encountered a captive portal: a valid HTTP
    /// response with a 2xx other than 204, a 3xx, or a 511 status code.
    BehindCaptivePortal = 2,
}

/// `captive_portal::RESULT_COUNT`.
pub const CAPTIVE_PORTAL_RESULT_COUNT: usize = 3;

/// `captive_portal::CaptivePortalWindowType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptivePortalWindowType {
    /// The browser is not used for captive portal resolution.
    None,
    /// The browser is a popup for captive portal resolution.
    Popup,
    /// The browser is a tab for captive portal resolution.
    Tab,
}

/// `kCaptivePortalResultNames`: the names of the results, and at index
/// `RESULT_COUNT` the name of the count.
const CAPTIVE_PORTAL_RESULT_NAMES: [&str; CAPTIVE_PORTAL_RESULT_COUNT + 1] = [
    "InternetConnected",
    "NoResponse",
    "BehindCaptivePortal",
    "NumCaptivePortalResults",
];

/// `CaptivePortalResultToString`.
pub fn captive_portal_result_to_string(result: CaptivePortalResult) -> &'static str {
    match result {
        CaptivePortalResult::InternetConnected => "InternetConnected",
        CaptivePortalResult::NoResponse => "NoResponse",
        CaptivePortalResult::BehindCaptivePortal => "BehindCaptivePortal",
    }
}

/// `CaptivePortalResultToString` for a raw value, as the C++ takes it: the
/// values `0..=RESULT_COUNT` are accepted, and `RESULT_COUNT` gives
/// `"NumCaptivePortalResults"`. Other values give `None`.
pub fn captive_portal_result_value_to_string(value: usize) -> Option<&'static str> {
    CAPTIVE_PORTAL_RESULT_NAMES.get(value).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cc_table() {
        assert_eq!(
            captive_portal_result_to_string(CaptivePortalResult::InternetConnected),
            "InternetConnected"
        );
        assert_eq!(
            captive_portal_result_to_string(CaptivePortalResult::NoResponse),
            "NoResponse"
        );
        assert_eq!(
            captive_portal_result_to_string(CaptivePortalResult::BehindCaptivePortal),
            "BehindCaptivePortal"
        );
    }

    #[test]
    fn raw_values_include_the_count_name() {
        assert_eq!(
            captive_portal_result_value_to_string(0),
            Some("InternetConnected")
        );
        assert_eq!(
            captive_portal_result_value_to_string(CAPTIVE_PORTAL_RESULT_COUNT),
            Some("NumCaptivePortalResults")
        );
        assert_eq!(
            captive_portal_result_value_to_string(CAPTIVE_PORTAL_RESULT_COUNT + 1),
            None
        );
    }

    #[test]
    fn values_and_count_match_the_cc_enum() {
        assert_eq!(
            CaptivePortalResult::BehindCaptivePortal as usize + 1,
            CAPTIVE_PORTAL_RESULT_COUNT
        );
    }
}
