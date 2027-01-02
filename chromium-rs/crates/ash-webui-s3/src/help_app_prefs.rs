// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/help_app_ui/help_app_prefs.{h,cc}`: the profile preferences of the
//! help app.

use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

pub const HAS_COMPLETED_NEW_DEVICE_CHECKLIST: &str = "help_app.has_completed_new_device_checklist";
pub const HAS_VISITED_HOW_TO_PAGE: &str = "help_app.has_visited_how_to_page";
pub const NOTIFICATION_LAST_SHOWN_MILESTONE: &str = "help_app_notification_last_shown_milestone";
pub const SHOULD_SHOW_GET_STARTED: &str = "help_app.should_show_get_started";
pub const SHOULD_SHOW_PARENTAL_CONTROL: &str = "help_app.should_show_parental_control";
pub const TABLET_MODE_DURING_OOBE: &str = "help_app.tablet_mode_during_oobe";

/// `prefs::RegisterProfilePrefs`: registers the defaults with no registration
/// flags, as the C++ does.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(HAS_COMPLETED_NEW_DEVICE_CHECKLIST, false, 0);
    registry.register_boolean_pref(HAS_VISITED_HOW_TO_PAGE, false, 0);
    registry.register_integer_pref(NOTIFICATION_LAST_SHOWN_MILESTONE, -10, 0);
    registry.register_boolean_pref(SHOULD_SHOW_GET_STARTED, false, 0);
    registry.register_boolean_pref(SHOULD_SHOW_PARENTAL_CONTROL, false, 0);
    registry.register_boolean_pref(TABLET_MODE_DURING_OOBE, false, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_all_defaults() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
        assert!(registry
            .registry()
            .get_registered_pref_type(NOTIFICATION_LAST_SHOWN_MILESTONE)
            .is_some());
        assert!(registry
            .registry()
            .get_registered_pref_type(TABLET_MODE_DURING_OOBE)
            .is_some());
    }
}
