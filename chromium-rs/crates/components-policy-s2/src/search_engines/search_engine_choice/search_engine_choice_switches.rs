// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/search_engine_choice/search_engine_choice_switches.{h,cc}`,
//! for Linux. The features are in the `switches` namespace of C++.

use chromium_base::feature::Feature;

/// `switches::kChoiceScreenEligibilityCheckAccountCapabilities`.
pub static CHOICE_SCREEN_ELIGIBILITY_CHECK_ACCOUNT_CAPABILITIES: Feature = Feature {
    name: "ChoiceScreenEligibilityCheckAccountCapabilities",
    enabled_by_default: true,
};

/// `switches::kChoiceScreenEligibilityCheckManagementStatus`.
pub static CHOICE_SCREEN_ELIGIBILITY_CHECK_MANAGEMENT_STATUS: Feature = Feature {
    name: "ChoiceScreenEligibilityCheckManagementStatus",
    enabled_by_default: true,
};

/// `switches::kSearchSettingsWithMoreEngines`. Declared for Windows, macOS,
/// Linux and ChromeOS, so it is here.
pub static SEARCH_SETTINGS_WITH_MORE_ENGINES: Feature = Feature {
    name: "SearchSettingsWithMoreEngines",
    enabled_by_default: true,
};

/// `switches::kRememberChoiceCompletionsInOtherRegions`.
pub static REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS: Feature = Feature {
    name: "RememberChoiceCompletionsInOtherRegions",
    enabled_by_default: false,
};
