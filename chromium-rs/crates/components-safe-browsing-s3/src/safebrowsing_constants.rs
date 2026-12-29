// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/safebrowsing_constants.{h,cc}`.

use net_base_s2::net_error_list::ERR_BLOCKED_BY_CLIENT;

/// `kSafeBrowsingBaseFilename`. The C++ type is `base::FilePath::CharType`,
/// which is `char` on Linux.
pub const SAFE_BROWSING_BASE_FILENAME: &str = "Safe Browsing";

/// `kCookiesFile`: filename suffix for the cookie database.
pub const COOKIES_FILE: &str = " Cookies";

/// `kCustomCancelReasonForURLLoader`: the cancellation reason that notifies
/// the implementation side when SafeBrowsing cancels a URLLoader.
pub const CUSTOM_CANCEL_REASON_FOR_URL_LOADER: &str = "SafeBrowsing";

/// `kNetErrorCodeForSafeBrowsing`: the error code used when Safe Browsing
/// blocks a request.
pub const NET_ERROR_CODE_FOR_SAFE_BROWSING: i32 = ERR_BLOCKED_BY_CLIENT;

/// `kSafeBrowsingEnabledHistogramName`.
pub const SAFE_BROWSING_ENABLED_HISTOGRAM_NAME: &str = "SafeBrowsing.Pref.General";

/// `GetExcludedCountries()`: countries that have no Safe Browsing endpoint.
#[must_use]
pub fn get_excluded_countries() -> Vec<String> {
    // Safe Browsing endpoint doesn't exist.
    vec!["cn".to_owned()]
}

/// `CredentialPhishedStatus`. The values are persisted to logs, so entries
/// are not renumbered and numeric values are not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CredentialPhishedStatus {
    /// The credential was just marked as phished.
    MarkedAsPhished = 0,
    /// The credential's site was marked as legitimate.
    SiteMarkedAsLegitimate = 1,
}

impl CredentialPhishedStatus {
    /// `kMaxValue`, which equals `kSiteMarkedAsLegitimate`.
    pub const MAX_VALUE: Self = Self::SiteMarkedAsLegitimate;
}

/// `kFlaggedUrl`: Product Specific (String) Data field name for the URL that
/// triggered the warning.
pub const FLAGGED_URL: &str = "Flagged URL";
/// `kMainFrameUrl`: Product Specific (String) Data field name for the main
/// frame URL.
pub const MAIN_FRAME_URL: &str = "Main frame URL";
/// `kReferrerUrl`: Product Specific (String) Data field name for the referrer
/// URL.
pub const REFERRER_URL: &str = "Referrer URL";
/// `kReferringApp`: Product Specific (String) Data field name for the
/// referring app.
pub const REFERRING_APP: &str = "Referring app";
/// `kTimeWarningVisible`: Product Specific (String) Data field name for the
/// time the warning was visible.
pub const TIME_WARNING_VISIBLE: &str = "Time warning visible";
/// `kUserActivityWithUrls`: Product Specific (String) Data field name for user
/// activity.
pub const USER_ACTIVITY_WITH_URLS: &str = "User activity with URLs";
/// `kUserAction`: Product Specific (String) Data field name for user action.
pub const USER_ACTION: &str = "User action";
/// `kLearnMoreClicked`: Product Specific (Bits) Data field name for whether the
/// user clicked learn more.
pub const LEARN_MORE_CLICKED: &str = "Learn more clicked";
/// `kShowMoreClicked`: Product Specific (Bits) Data field name for whether the
/// user clicked show more on the interstitial.
pub const SHOW_MORE_CLICKED: &str = "Show more clicked";
/// `kOpenDiagnostic`: Product Specific (Bits) Data field name for whether the
/// user clicked the diagnostic link on the interstitial.
pub const OPEN_DIAGNOSTIC: &str = "Open diagnostic clicked";
/// `kRepeatVisit`: Product Specific (Bits) Data field name for whether the
/// user visited this site before.
pub const REPEAT_VISIT: &str = "Repeat visit";
/// `kReportPhishingErrorClicked`: Product Specific (Bits) Data field name for
/// whether the user clicked report phishing error link on the interstitial.
pub const REPORT_PHISHING_ERROR_CLICKED: &str = "Report phishing error clicked";
/// `kReportType`: Product Specific (String) Data field name for the threat
/// report type.
pub const REPORT_TYPE: &str = "Report type";
/// `kUserActionUnknown`: user action when it could not be determined.
pub const USER_ACTION_UNKNOWN: &str = "UNKNOWN";
/// `kUserActionProceed`: the user proceeded past the warning.
pub const USER_ACTION_PROCEED: &str = "PROCEED";
/// `kUserActionDontProceed`: the user decided not to proceed past the warning.
pub const USER_ACTION_DONT_PROCEED: &str = "DONT_PROCEED";
/// `kUserActionCloseTab`: the user closed the tab.
pub const USER_ACTION_CLOSE_TAB: &str = "CLOSE_TAB";
/// `kUserActionNavigateAway`: the user navigated away without interacting
/// with the UI.
pub const USER_ACTION_NAVIGATE_AWAY: &str = "NAVIGATE_AWAY";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_countries_is_china_only() {
        assert_eq!(get_excluded_countries(), vec!["cn".to_owned()]);
    }

    #[test]
    fn credential_phished_status_values() {
        assert_eq!(CredentialPhishedStatus::MarkedAsPhished as i32, 0);
        assert_eq!(CredentialPhishedStatus::SiteMarkedAsLegitimate as i32, 1);
        assert_eq!(
            CredentialPhishedStatus::MAX_VALUE,
            CredentialPhishedStatus::SiteMarkedAsLegitimate
        );
    }

    #[test]
    fn network_error_code_is_blocked_by_client() {
        assert_eq!(NET_ERROR_CODE_FOR_SAFE_BROWSING, ERR_BLOCKED_BY_CLIENT);
    }
}
