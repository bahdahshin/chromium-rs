// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants, enums and helpers of supervised users, from
//! `components/supervised_user/core/common/supervised_user_constants.h` and
//! `.cc`.
//!
//! The constants of `supervised_user_shared_constants.cc` (three settings
//! names and a URL, exported to Java) are here too, since they are short.
//!
//! The enum values are the numbers that are logged to UMA. The C++ `kMaxValue`
//! of each enum is a `MAX_VALUE` constant.

use ui_base_s1::page_transition_types::{page_transition_strip_qualifier, PageTransition};

use crate::pref_names as prefs;

/// C++ `LocalApprovalResult`: the result of the local approval flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LocalApprovalResult {
    /// The parent has locally approved.
    Approved = 0,
    /// The parent has explicitly declined the approval.
    Declined = 1,
    /// The local web approval is canceled without user intervention.
    Canceled = 2,
    /// The local web approval is interrupted due to an error, e.g. parsing
    /// error or unexpected `result` from the server. Value 4 is deprecated.
    Error = 3,
}

impl LocalApprovalResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Error;
}

/// C++ `ParentAccessWidgetError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ParentAccessWidgetError {
    OAuthError = 0,
    DelegateNotAvailable = 1,
    DecodingError = 2,
    ParsingError = 3,
    UnknownCallback = 4,
}

impl ParentAccessWidgetError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnknownCallback;
}

/// C++ `LocalWebApprovalErrorType`: a type of error in the local web approval
/// flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LocalWebApprovalErrorType {
    FailureToDecodePacpResponse = 0,
    FailureToParsePacpResponse = 1,
    UnexpectedPacpResponse = 2,
    PacpTimeoutExceeded = 3,
    PacpEmptyResponse = 4,
}

impl LocalWebApprovalErrorType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PacpEmptyResponse;
}

/// C++ `WebFilterType`: the web filter type, from Family Link or local
/// settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WebFilterType {
    /// The web filter is set to "Allow all sites".
    AllowAllSites = 0,
    /// The web filter is set to "Try to block mature sites".
    TryToBlockMatureSites = 1,
    /// The web filter is set to "Only allow certain sites".
    CertainSites = 2,
    /// Used for UMA only. There are multiple web filters on the device.
    Mixed = 3,
    /// Web filter is neutralized: it behaves as if there were no filtering and
    /// is not recording metrics.
    Disabled = 4,
}

impl WebFilterType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Disabled;
}

/// C++ `WebFilterTypeToDisplayString`: the user-visible string of a web filter
/// type, for the user feedback log.
///
/// # Panics
///
/// Panics for [`WebFilterType::Mixed`]. This is the C++ `NOTREACHED`.
pub fn web_filter_type_to_display_string(web_filter_type: WebFilterType) -> &'static str {
    match web_filter_type {
        WebFilterType::AllowAllSites => "allow_all_sites",
        WebFilterType::CertainSites => "allow_certain_sites",
        WebFilterType::TryToBlockMatureSites => "block_mature_sites",
        WebFilterType::Disabled => "disabled",
        WebFilterType::Mixed => panic!("NOTREACHED: mixed web filter has no display string"),
    }
}

/// C++ `ToggleState`: the state of a Family Link toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ToggleState {
    Disabled = 0,
    Enabled = 1,
    Mixed = 2,
}

impl ToggleState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Mixed;
}

/// C++ `FamilyLinkAccountType`. This distinction only exists for metrics: the
/// same supervision applies to both account types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FamilyLinkAccountType {
    MonolithicSupervision = 0,
    ChromeSupervisionBundle = 1,
}

impl FamilyLinkAccountType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ChromeSupervisionBundle;
}

/// C++ `SupervisedUserSafetyFilterResult`. The values correspond to
/// `SupervisedUserSafetyFilterResult` in `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SupervisedUserSafetyFilterResult {
    FilteringBehaviorAllow = 1,
    FilteringBehaviorAllowUncertain = 2,
    /// Deprecated.
    FilteringBehaviorBlockDenylist = 3,
    FilteringBehaviorBlockSafesites = 4,
    FilteringBehaviorBlockManual = 5,
    FilteringBehaviorBlockDefault = 6,
    /// Deprecated.
    FilteringBehaviorAllowAllowlist = 7,
}

impl SupervisedUserSafetyFilterResult {
    /// `FILTERING_BEHAVIOR_MAX`.
    pub const MAX: Self = Self::FilteringBehaviorAllowAllowlist;
}

/// C++ `FilteringContext`: why the filtering was issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FilteringContext {
    /// Default setting used if filtering context is not explicitly specified
    /// (e.g. for tools in chrome:// internal pages).
    Default = 0,
    /// Used for filtering triggered by content::NavigationThrottle events.
    NavigationThrottle = 1,
    /// Used for filtering triggered by content::WebContentsObserver events.
    NavigationObserver = 2,
    /// Used for filtering triggered by changes to Family Link.
    FamilyLinkSettingsUpdated = 3,
}

/// C++ `GetFilteringContextName`: the suffix of the histogram name for the
/// context.
pub const fn get_filtering_context_name(context: FilteringContext) -> &'static str {
    match context {
        FilteringContext::Default => ".Default",
        FilteringContext::NavigationThrottle => ".NavigationThrottle",
        FilteringContext::NavigationObserver => ".NavigationObserver",
        FilteringContext::FamilyLinkSettingsUpdated => ".FamilyLinkSettingsUpdated",
    }
}

/// C++ `SupervisedUserFilterTopLevelResult`: the result of top level filtering.
/// Its histogram value is `context * spacing + result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SupervisedUserFilterTopLevelResult {
    /// A parent has explicitly allowed the domain on the allowlist or all sites
    /// are allowed through parental controls.
    Allow = 0,
    /// Site is blocked by the safe sites filter.
    BlockSafeSites = 1,
    /// Sites that were blocked due to being on the blocklist.
    BlockManual = 2,
    /// Sites are blocked by default when the "Only allow certain sites" setting
    /// is enabled for the supervised user. Sites on the allowlist are not
    /// blocked.
    BlockNotInAllowlist = 3,
}

/// C++ `WebFilterMetricsOptions`: the options of the web filtering metrics for
/// one call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebFilterMetricsOptions {
    pub transition_type: Option<PageTransition>,
    pub filtering_context: FilteringContext,
}

impl Default for WebFilterMetricsOptions {
    fn default() -> Self {
        Self {
            transition_type: None,
            filtering_context: FilteringContext::Default,
        }
    }
}

/// C++ `kHistogramFilteringBehaviorSpacing`.
pub const HISTOGRAM_FILTERING_BEHAVIOR_SPACING: i32 = 100;
/// C++ `kSupervisedUserURLFilteringResultHistogramMax`.
pub const SUPERVISED_USER_URL_FILTERING_RESULT_HISTOGRAM_MAX: i32 = 800;

/// C++ `kHistogramPageTransitionMaxKnownValue`.
const HISTOGRAM_PAGE_TRANSITION_MAX_KNOWN_VALUE: i32 = PageTransition::KEYWORD_GENERATED.bits();
/// C++ `kHistogramPageTransitionFallbackValue`.
const HISTOGRAM_PAGE_TRANSITION_FALLBACK_VALUE: i32 = HISTOGRAM_FILTERING_BEHAVIOR_SPACING - 1;

const _: () = assert!(
    HISTOGRAM_PAGE_TRANSITION_MAX_KNOWN_VALUE < HISTOGRAM_PAGE_TRANSITION_FALLBACK_VALUE,
    "HistogramPageTransition MaxKnownValue must be < FallbackValue"
);
const _: () = assert!(
    SupervisedUserSafetyFilterResult::MAX as i32 * HISTOGRAM_FILTERING_BEHAVIOR_SPACING
        + HISTOGRAM_PAGE_TRANSITION_FALLBACK_VALUE
        < SUPERVISED_USER_URL_FILTERING_RESULT_HISTOGRAM_MAX,
    "Invalid kSupervisedUserURLFilteringResultHistogramMax value"
);

/// C++ `GetHistogramValueForTransitionType`: the core transition of the
/// navigation, as a histogram value.
///
/// # Panics
///
/// Panics if the core transition is not a known value. This is the C++
/// `NOTREACHED`.
pub fn get_histogram_value_for_transition_type(transition_type: PageTransition) -> i32 {
    let value = page_transition_strip_qualifier(transition_type).bits();
    if (0..=HISTOGRAM_PAGE_TRANSITION_MAX_KNOWN_VALUE).contains(&value) {
        return value;
    }
    panic!("NOTREACHED: unknown page transition {value}");
}

// Keys for supervised user settings. These are configured remotely and mapped
// to preferences by the SupervisedUserPrefStore.

/// The authorization header scheme.
pub const AUTHORIZATION_HEADER: &str = "Bearer";
/// Setting: camera and microphone are disabled.
pub const CAMERA_MIC_DISABLED: &str = "CameraMicDisabled";
/// Setting: the default filtering behavior of the content pack.
pub const CONTENT_PACK_DEFAULT_FILTERING_BEHAVIOR: &str = "ContentPackDefaultFilteringBehavior";
/// Setting: the hosts with a manual filtering behavior in the content pack.
pub const CONTENT_PACK_MANUAL_BEHAVIOR_HOSTS: &str = "ContentPackManualBehaviorHosts";
/// Setting: the URLs with a manual filtering behavior in the content pack.
pub const CONTENT_PACK_MANUAL_BEHAVIOR_URLS: &str = "ContentPackManualBehaviorURLs";
/// Setting: cookies are always allowed.
pub const COOKIES_ALWAYS_ALLOWED: &str = "CookiesAlwaysAllowed";
/// Setting: geolocation is disabled.
pub const GEOLOCATION_DISABLED: &str = "GeolocationDisabled";
/// Setting: safe sites are enabled.
pub const SAFE_SITES_ENABLED: &str = "SafeSites";
/// Setting: signing in is allowed.
pub const SIGNIN_ALLOWED: &str = "SigninAllowed";
/// Setting: signing in is allowed on the next startup.
pub const SIGNIN_ALLOWED_ON_NEXT_STARTUP: &str = "kSigninAllowedOnNextStartup";
/// Setting: parent approval is skipped to install extensions.
pub const SKIP_PARENT_APPROVAL_TO_INSTALL_EXTENSIONS: &str =
    "SkipParentApprovalToInstallExtensions";

/// A special supervised user ID used for child accounts.
pub const CHILD_ACCOUNT_SUID: &str = "ChildAccountSUID";

// Keys for supervised user shared settings. These can be configured remotely
// or by SupervisedUserPrefMappingService.

/// Shared setting: the Chrome avatar index.
pub const CHROME_AVATAR_INDEX: &str = "chrome-avatar-index";
/// Shared setting: the ChromeOS avatar index.
pub const CHROME_OS_AVATAR_INDEX: &str = "chromeos-avatar-index";
/// Shared setting: the ChromeOS password data.
pub const CHROME_OS_PASSWORD_DATA: &str = "chromeos-password-data";

/// A group of preferences of both primary and secondary custodians.
pub const CUSTODIAN_INFO_PREFS: [&str; 10] = [
    prefs::SUPERVISED_USER_CUSTODIAN_NAME,
    prefs::SUPERVISED_USER_CUSTODIAN_EMAIL,
    prefs::SUPERVISED_USER_CUSTODIAN_OBFUSCATED_GAIA_ID,
    prefs::SUPERVISED_USER_CUSTODIAN_PROFILE_URL,
    prefs::SUPERVISED_USER_CUSTODIAN_PROFILE_IMAGE_URL,
    prefs::SUPERVISED_USER_SECOND_CUSTODIAN_NAME,
    prefs::SUPERVISED_USER_SECOND_CUSTODIAN_EMAIL,
    prefs::SUPERVISED_USER_SECOND_CUSTODIAN_OBFUSCATED_GAIA_ID,
    prefs::SUPERVISED_USER_SECOND_CUSTODIAN_PROFILE_URL,
    prefs::SUPERVISED_USER_SECOND_CUSTODIAN_PROFILE_IMAGE_URL,
];

/// The file name of the supervised user settings.
pub const SUPERVISED_USER_SETTINGS_FILENAME: &str = "Managed Mode Settings";

/// Histogram for the Family Link user segment.
pub const FAMILY_LINK_USER_LOG_SEGMENT_HISTOGRAM_NAME: &str = "FamilyLinkUser.LogSegment";
/// Histogram for the Family Link account type.
pub const FAMILY_LINK_ACCOUNT_TYPE_HISTOGRAM_NAME: &str = "SupervisedUsers.FamilyLinkAccountType";
/// Histogram for the Family Link user web filter type segmentation. This filter
/// only applies to supervised user accounts.
pub const FAMILY_LINK_USER_LOG_SEGMENT_WEB_FILTER_HISTOGRAM_NAME: &str =
    "FamilyUser.WebFilterType.PerRecord";
/// Histogram for the Family Link site permissions toggle state.
pub const SITES_MAY_REQUEST_CAMERA_MIC_LOCATION_HISTOGRAM_NAME: &str =
    "SupervisedUsers.SitesMayRequestCameraMicLocation.PerRecord";
/// Histogram for the Family Link extensions permissions toggle state.
pub const SKIP_PARENT_APPROVAL_TO_INSTALL_EXTENSIONS_HISTOGRAM_NAME: &str =
    "SupervisedUsers.SkipParentApprovalToInstallExtensions.PerRecord";
/// Histogram for URL filtering results with the reason for the filter and the
/// page transition.
pub const SUPERVISED_USER_URL_FILTERING_RESULT_HISTOGRAM_NAME: &str =
    "ManagedUsers.FilteringResult";
/// Histogram for the top level URL filtering results, in the navigation
/// throttle context.
pub const SUPERVISED_USER_TOP_LEVEL_URL_FILTERING_RESULT2_HISTOGRAM_NAME: &str =
    "ManagedUsers.TopLevelFilteringResult2";
/// Histogram for the result of a local URL approval request.
pub const LOCAL_WEB_APPROVAL_RESULT_HISTOGRAM_NAME: &str = "FamilyLinkUser.LocalWebApprovalResult";
/// The URL which the "Managed by your parent" UI links to.
pub const MANAGED_BY_PARENT_UI_MORE_INFO_URL: &str =
    "https://familylink.google.com/setting/resource/94";
/// The string used to denote an account that does not have a family member
/// role.
pub const DEFAULT_EMPTY_FAMILY_MEMBER_ROLE: &str = "not_in_family";
/// Feedback source name for the family member role in Family Link.
pub const FAMILY_MEMBER_ROLE_FEEDBACK_TAG: &str = "Family_Member_Role";
/// Histogram for the headroom of the throttle before its decision was required.
pub const CLASSIFIED_EARLIER_THAN_CONTENT_RESPONSE_HISTOGRAM_NAME: &str =
    "SupervisedUsers.ClassifyUrlThrottle.EarlierThanContentResponse";
/// Histogram for how much the throttle delayed the navigation.
pub const CLASSIFIED_LATER_THAN_CONTENT_RESPONSE_HISTOGRAM_NAME: &str =
    "SupervisedUsers.ClassifyUrlThrottle.LaterThanContentResponse";
/// Histogram for the final verdict of the throttle.
pub const CLASSIFY_URL_THROTTLE_FINAL_STATUS_HISTOGRAM_NAME: &str =
    "SupervisedUsers.ClassifyUrlThrottle.FinalStatus";
/// Histogram for the duration of successful local web approval flows, in
/// milliseconds.
pub const LOCAL_WEB_APPROVAL_DURATION_MILLISECONDS_HISTOGRAM_NAME: &str =
    "FamilyLinkUser.LocalWebApprovalCompleteRequestTotalDuration";
/// Histogram for the error types in the local web approval flow.
pub const LOCAL_WEB_APPROVAL_ERROR_TYPE_HISTOGRAM_NAME: &str =
    "FamilyLinkUser.LocalWebApprovalErrorType";

/// The name of the Android secure setting that holds the browser content
/// filters. Defined in `supervised_user_shared_constants.cc`.
pub const BROWSER_CONTENT_FILTERS_SETTING_NAME: &str = "browser_content_filters_enabled";
/// The name of the Android secure setting that holds the search content
/// filters. Defined in `supervised_user_shared_constants.cc`.
pub const SEARCH_CONTENT_FILTERS_SETTING_NAME: &str = "search_content_filters_enabled";
/// The help center article about the device content filters. Defined in
/// `supervised_user_shared_constants.cc`.
pub const DEVICE_FILTERS_HELP_CENTER_URL: &str =
    "https://support.google.com/android?p=device_supervision_web_filters";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_strings() {
        assert_eq!(
            "allow_all_sites",
            web_filter_type_to_display_string(WebFilterType::AllowAllSites)
        );
        assert_eq!(
            "allow_certain_sites",
            web_filter_type_to_display_string(WebFilterType::CertainSites)
        );
        assert_eq!(
            "block_mature_sites",
            web_filter_type_to_display_string(WebFilterType::TryToBlockMatureSites)
        );
        assert_eq!(
            "disabled",
            web_filter_type_to_display_string(WebFilterType::Disabled)
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn mixed_web_filter_has_no_display_string() {
        let _ = web_filter_type_to_display_string(WebFilterType::Mixed);
    }

    #[test]
    fn filtering_context_names() {
        assert_eq!(
            ".Default",
            get_filtering_context_name(FilteringContext::Default)
        );
        assert_eq!(
            ".NavigationThrottle",
            get_filtering_context_name(FilteringContext::NavigationThrottle)
        );
        assert_eq!(
            ".NavigationObserver",
            get_filtering_context_name(FilteringContext::NavigationObserver)
        );
        assert_eq!(
            ".FamilyLinkSettingsUpdated",
            get_filtering_context_name(FilteringContext::FamilyLinkSettingsUpdated)
        );
    }

    #[test]
    fn histogram_value_for_transition_type() {
        assert_eq!(
            0,
            get_histogram_value_for_transition_type(PageTransition::LINK)
        );
        assert_eq!(
            1,
            get_histogram_value_for_transition_type(PageTransition::TYPED)
        );
        // The qualifiers are removed first.
        let qualified = PageTransition::TYPED | PageTransition::FROM_API;
        assert_eq!(1, get_histogram_value_for_transition_type(qualified));
        assert_eq!(
            10,
            get_histogram_value_for_transition_type(PageTransition::KEYWORD_GENERATED)
        );
    }

    #[test]
    fn spacing_and_max_values() {
        assert_eq!(100, HISTOGRAM_FILTERING_BEHAVIOR_SPACING);
        assert_eq!(800, SUPERVISED_USER_URL_FILTERING_RESULT_HISTOGRAM_MAX);
        assert_eq!(7, SupervisedUserSafetyFilterResult::MAX as i32);
        assert_eq!(3, FilteringContext::FamilyLinkSettingsUpdated as i32);
        assert_eq!(4, WebFilterType::MAX_VALUE as i32);
    }

    #[test]
    fn custodian_prefs_order() {
        assert_eq!(10, CUSTODIAN_INFO_PREFS.len());
        assert_eq!("profile.managed.custodian_name", CUSTODIAN_INFO_PREFS[0]);
        assert_eq!(
            "profile.managed.second_custodian_profile_image_url",
            CUSTODIAN_INFO_PREFS[9]
        );
    }

    #[test]
    fn short_constants() {
        assert_eq!("Bearer", AUTHORIZATION_HEADER);
        assert_eq!(
            "kSigninAllowedOnNextStartup",
            SIGNIN_ALLOWED_ON_NEXT_STARTUP
        );
        assert_eq!("not_in_family", DEFAULT_EMPTY_FAMILY_MEMBER_ROLE);
        assert_eq!("Managed Mode Settings", SUPERVISED_USER_SETTINGS_FILENAME);
    }
}
