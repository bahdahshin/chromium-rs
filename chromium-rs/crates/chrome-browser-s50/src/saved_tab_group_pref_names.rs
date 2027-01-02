// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/tabs/saved_tab_groups/saved_tab_group_pref_names.{h,cc}`.
//!
//! The C++ namespace `tab_groups::saved_tab_groups::prefs` is the module
//! `saved_tab_group_pref_names`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;
use components_prefs_s2::pref_service::PrefService;

/// Booleans that say the user chose "Don't ask again" in the deletion dialog.
pub const TAB_GROUPS_DELETION_SKIP_DIALOG_ON_DELETE: &str =
    "tab_groups.deletion.skip_dialog_on_delete";
pub const TAB_GROUPS_DELETION_SKIP_DIALOG_ON_UNGROUP: &str =
    "tab_groups.deletion.skip_dialog_on_ungroup";
pub const TAB_GROUPS_DELETION_SKIP_DIALOG_ON_REMOVE_TAB: &str =
    "tab_groups.deletion.skip_dialog_on_remove_tab";
pub const TAB_GROUPS_DELETION_SKIP_DIALOG_ON_CLOSE_TAB: &str =
    "tab_groups.deletion.skip_dialog_on_close_tab";

/// How many times the learn more footer of the editor bubble was shown.
pub const TAB_GROUP_LEARN_MORE_FOOTER_SHOWN_COUNT: &str =
    "tab_groups.editor_bubble.learn_more_footer_shown_count";

/// C++ `RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    registry.register_boolean_pref(
        TAB_GROUPS_DELETION_SKIP_DIALOG_ON_DELETE,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        TAB_GROUPS_DELETION_SKIP_DIALOG_ON_UNGROUP,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        TAB_GROUPS_DELETION_SKIP_DIALOG_ON_REMOVE_TAB,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        TAB_GROUPS_DELETION_SKIP_DIALOG_ON_CLOSE_TAB,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_integer_pref(
        TAB_GROUP_LEARN_MORE_FOOTER_SHOWN_COUNT,
        0,
        NO_REGISTRATION_FLAGS,
    );
}

/// C++ `GetLearnMoreFooterShownCount`.
pub fn get_learn_more_footer_shown_count(pref_service: &PrefService) -> i32 {
    pref_service.get_integer(TAB_GROUP_LEARN_MORE_FOOTER_SHOWN_COUNT)
}

/// C++ `IncrementLearnMoreFooterShownCountPref`.
pub fn increment_learn_more_footer_shown_count_pref(pref_service: &PrefService) {
    pref_service.set_integer(
        TAB_GROUP_LEARN_MORE_FOOTER_SHOWN_COUNT,
        get_learn_more_footer_shown_count(pref_service) + 1,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_match_cpp() {
        assert_eq!(
            TAB_GROUPS_DELETION_SKIP_DIALOG_ON_CLOSE_TAB,
            "tab_groups.deletion.skip_dialog_on_close_tab"
        );
        assert_eq!(
            TAB_GROUP_LEARN_MORE_FOOTER_SHOWN_COUNT,
            "tab_groups.editor_bubble.learn_more_footer_shown_count"
        );
    }
}
