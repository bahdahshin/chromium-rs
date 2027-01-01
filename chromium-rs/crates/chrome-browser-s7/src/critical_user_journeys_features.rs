// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/critical_user_journeys/features.{h,cc}`.
//!
//! The Android branch is left out: the journey features are declared only
//! when `!BUILDFLAG(IS_ANDROID)`. The default of `kCriticalUserJourneyService`
//! is the non-Android one, which is enabled.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::{time_delta_from_string, TimeDelta};

/// `metrics::kCriticalUserJourneyService`.
pub const CRITICAL_USER_JOURNEY_SERVICE: Feature = Feature {
    name: "CriticalUserJourneyService",
    enabled_by_default: true,
};

pub const CHRO_MENU_SEARCH_JOURNEY: Feature = Feature {
    name: "ChroMenuSearchJourney",
    enabled_by_default: true,
};
pub const CLEAR_BROWSING_HISTORY_JOURNEY: Feature = Feature {
    name: "ClearBrowsingHistoryJourney",
    enabled_by_default: true,
};
pub const VIEW_DOWNLOADED_FILE_JOURNEY: Feature = Feature {
    name: "ViewDownloadedFileJourney",
    enabled_by_default: true,
};
pub const VIEW_DOWNLOADED_FILE_FROM_APP_MENU_JOURNEY: Feature = Feature {
    name: "ViewDownloadedFileFromAppMenuJourney",
    enabled_by_default: true,
};
pub const PIN_EXTENSION_JOURNEY: Feature = Feature {
    name: "PinExtensionJourney",
    enabled_by_default: true,
};
pub const PRINT_PREVIEW_JOURNEY: Feature = Feature {
    name: "PrintPreviewJourney",
    enabled_by_default: true,
};
pub const SETTINGS_GLOWUP_JOURNEYS: Feature = Feature {
    name: "SettingsGlowupJourneys",
    enabled_by_default: true,
};
pub const SETTINGS_APPEARANCE_THEMES_JOURNEY: Feature = Feature {
    name: "SettingsAppearanceThemesJourney",
    enabled_by_default: true,
};
pub const SETTINGS_CLEAR_BROWSING_DATA_JOURNEY: Feature = Feature {
    name: "SettingsClearBrowsingDataJourney",
    enabled_by_default: true,
};
pub const SETTINGS_NAV_IA_JOURNEY: Feature = Feature {
    name: "SettingsNavIAJourney",
    enabled_by_default: true,
};
pub const SETTINGS_SEARCH_ENGINE_JOURNEY: Feature = Feature {
    name: "SettingsSearchEngineJourney",
    enabled_by_default: true,
};
pub const SETTINGS_SITES_DASHBOARD_JOURNEY: Feature = Feature {
    name: "SettingsSitesDashboardJourney",
    enabled_by_default: true,
};
pub const SETTINGS_SUPERCHARGED_SEARCH_JOURNEY: Feature = Feature {
    name: "SettingsSuperchargedSearchJourney",
    enabled_by_default: true,
};
pub const CUSTOMIZE_CHROME_JOURNEY: Feature = Feature {
    name: "CustomizeChromeJourney",
    enabled_by_default: true,
};
pub const EDIT_PDF_JOURNEY: Feature = Feature {
    name: "EditPdfJourney",
    enabled_by_default: true,
};
pub const READ_ANYTHING_JOURNEY: Feature = Feature {
    name: "ReadAnythingJourney",
    enabled_by_default: true,
};
pub const SHARE_URL_JOURNEY: Feature = Feature {
    name: "ShareUrlJourney",
    enabled_by_default: true,
};
pub const SPLIT_VIEW_JOURNEY: Feature = Feature {
    name: "SplitViewJourney",
    enabled_by_default: true,
};
pub const TAB_SEARCH_JOURNEY: Feature = Feature {
    name: "TabSearchJourney",
    enabled_by_default: true,
};
pub const FOCUS_MODE_JOURNEY: Feature = Feature {
    name: "FocusModeJourney",
    enabled_by_default: true,
};
pub const PICK_UP_JOURNEY: Feature = Feature {
    name: "PickUpJourney",
    enabled_by_default: true,
};
pub const SEARCH_JOURNEY: Feature = Feature {
    name: "SearchJourney",
    enabled_by_default: true,
};

/// `kFocusModeMinCompletionDwell`, a `base::TimeDelta` parameter of
/// `kFocusModeJourney` with the default 30 seconds.
pub const FOCUS_MODE_MIN_COMPLETION_DWELL: TimeDeltaParam = TimeDeltaParam {
    feature: &FOCUS_MODE_JOURNEY,
    name: "FocusModeMinCompletionDwell",
    default: TimeDelta::from_secs(30),
};
/// `kPickUpDwellThreshold`, a parameter of `kPickUpJourney`, 15 seconds.
pub const PICK_UP_DWELL_THRESHOLD: TimeDeltaParam = TimeDeltaParam {
    feature: &PICK_UP_JOURNEY,
    name: "PickUpDwellThreshold",
    default: TimeDelta::from_secs(15),
};
/// `kSearchJourneyPostLoadDelay`, a parameter of `kSearchJourney`, 5 seconds.
pub const SEARCH_JOURNEY_POST_LOAD_DELAY: TimeDeltaParam = TimeDeltaParam {
    feature: &SEARCH_JOURNEY,
    name: "SearchJourneyPostLoadDelay",
    default: TimeDelta::from_secs(5),
};

/// `base::FeatureParam<base::TimeDelta>`. The value is read with
/// `TimeDeltaFromString`; an unset or invalid value gives the default.
/// (`chromium_base::feature::ParamValue` cannot be implemented for
/// `TimeDelta` from this crate.)
#[derive(Clone, Copy, Debug)]
pub struct TimeDeltaParam {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: TimeDelta,
}

impl TimeDeltaParam {
    /// `FeatureParam<TimeDelta>::Get()`.
    pub fn get(&self, features: &FeatureList) -> TimeDelta {
        features
            .param(self.feature, self.name)
            .and_then(time_delta_from_string)
            .unwrap_or(self.default)
    }
}

// HaTS survey feature flags.
pub const HAPPINESS_TRACKING_SURVEYS_FOR_DOWNLOAD_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForDownloadJourney",
    enabled_by_default: true,
};
pub const HATS_SURVEY_TRIGGER_DOWNLOAD_JOURNEY: &str = "download-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_PIN_EXTENSION_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForPinExtensionJourney",
    enabled_by_default: true,
};
pub const HATS_SURVEY_TRIGGER_PIN_EXTENSION_JOURNEY: &str = "pin-extension-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_PRINT_PREVIEW_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForPrintPreviewJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_PRINT_PREVIEW_JOURNEY: &str = "print-preview-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_CLEAR_BROWSING_HISTORY: Feature = Feature {
    name: "HappinessTrackingSurveysForClearBrowsingHistory",
    enabled_by_default: true,
};
pub const HATS_SURVEY_TRIGGER_CLEAR_BROWSING_HISTORY_JOURNEY: &str =
    "clear-browsing-history-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_CUSTOMIZE_CHROME_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForCustomizeChromeJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_CUSTOMIZE_CHROME_JOURNEY: &str = "customize-chrome-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_READ_ANYTHING_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForReadAnythingJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_READ_ANYTHING_JOURNEY: &str = "read-anything-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_SHARE_URL_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForShareUrlJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_SHARE_URL_JOURNEY: &str = "share-url-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_SPLIT_VIEW_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForSplitViewJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_SPLIT_VIEW_JOURNEY: &str = "split-view-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_TAB_SEARCH_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForTabSearchJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_TAB_SEARCH_JOURNEY: &str = "tab-search-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_FOCUS_MODE_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForFocusModeJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_FOCUS_MODE_JOURNEY: &str = "focus-mode-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_PICK_UP_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForPickUpJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_PICK_UP_JOURNEY: &str = "pick-up-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_EDIT_PDF_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForEditPdfJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_EDIT_PDF_JOURNEY: &str = "edit-pdf-journey";

pub const HAPPINESS_TRACKING_SURVEYS_FOR_SEARCH_JOURNEY: Feature = Feature {
    name: "HappinessTrackingSurveysForSearchJourney",
    enabled_by_default: false,
};
pub const HATS_SURVEY_TRIGGER_SEARCH_JOURNEY: &str = "search-journey";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_overrides() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&CRITICAL_USER_JOURNEY_SERVICE));
        assert!(features.is_enabled(&CHRO_MENU_SEARCH_JOURNEY));
        assert!(!features.is_enabled(&HAPPINESS_TRACKING_SURVEYS_FOR_SEARCH_JOURNEY));
        assert_eq!(
            FOCUS_MODE_MIN_COMPLETION_DWELL.get(&features),
            TimeDelta::from_secs(30)
        );
        assert_eq!(
            PICK_UP_DWELL_THRESHOLD.get(&features),
            TimeDelta::from_secs(15)
        );
        assert_eq!(
            SEARCH_JOURNEY_POST_LOAD_DELAY.get(&features),
            TimeDelta::from_secs(5)
        );
    }

    #[test]
    fn journey_parameters_are_read_when_the_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_param(&FOCUS_MODE_JOURNEY, "FocusModeMinCompletionDwell", "2m");
        assert_eq!(
            FOCUS_MODE_MIN_COMPLETION_DWELL.get(&features),
            TimeDelta::from_minutes(2)
        );
        features.set_enabled(&FOCUS_MODE_JOURNEY, false);
        assert_eq!(
            FOCUS_MODE_MIN_COMPLETION_DWELL.get(&features),
            TimeDelta::from_secs(30)
        );
    }
}
