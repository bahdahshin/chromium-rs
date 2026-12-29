// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_bubble_experiment`.

use components_password_manager_s1::common::password_manager_pref_names::WAS_AUTO_SIGN_IN_FIRST_RUN_EXPERIENCE_SHOWN;
use components_prefs_s2::pref_service::PrefService;

/// `password_bubble_experiment::GetSmartBubbleDismissalThreshold`.
pub fn get_smart_bubble_dismissal_threshold() -> i32 {
    3
}

/// `password_bubble_experiment::ShouldShowAutoSignInPromptFirstRunExperience`.
pub fn should_show_auto_sign_in_prompt_first_run_experience(prefs: &PrefService) -> bool {
    !prefs.get_boolean(WAS_AUTO_SIGN_IN_FIRST_RUN_EXPERIENCE_SHOWN)
}

/// `password_bubble_experiment::RecordAutoSignInPromptFirstRunExperienceWasShown`.
pub fn record_auto_sign_in_prompt_first_run_experience_was_shown(prefs: &PrefService) {
    prefs.set_boolean(WAS_AUTO_SIGN_IN_FIRST_RUN_EXPERIENCE_SHOWN, true);
}
