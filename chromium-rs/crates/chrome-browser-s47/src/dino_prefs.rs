// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/dino/dino_prefs.h` and `.cc`.

use chromium_base::time::Time;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;

/// Maximum number of times the offline Dino game-over bookmark IPH may be shown
/// per profile before it is never displayed again. `kDinoBookmarkPromptMaxTimesShown`.
pub const DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN: i32 = 3;

// The default counter (0) is below the cap, so that the IPH can be shown.
const _: () = assert!(0 < DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN);

/// Preference paths. `dino::prefs` in C++.
pub mod prefs {
    /// Counter pref compared against `DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN` (3)
    /// to determine whether the Dino bookmark IPH has already reached its
    /// per-profile display cap.
    pub const DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN_COUNTER: &str =
        "dino.bookmark_prompt_max_times_shown_counter";

    /// Whether the user saved `chrome://dino/` through the Dino bookmark IPH.
    pub const DINO_GAME_BOOKMARKED_FROM_IPH: &str = "dino.bookmarked_from_iph";

    /// Time of the first save through the Dino bookmark IPH. Later saves do not
    /// overwrite it, so days-since-save metrics count from the first save.
    pub const DINO_GAME_BOOKMARK_SAVE_TIMESTAMP: &str = "dino.bookmark_save_timestamp";

    /// Whether `WebUI.Dino.Saver.BookmarkRetained28d` has already been recorded
    /// for this profile.
    pub const DINO_GAME_BOOKMARK_RETAINED_28D_LOGGED: &str = "dino.bookmark_retained_28d_logged";
}

/// Registers Dino profile preferences. `dino::RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    registry.register_integer_pref(
        prefs::DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN_COUNTER,
        0,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        prefs::DINO_GAME_BOOKMARKED_FROM_IPH,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        prefs::DINO_GAME_BOOKMARK_SAVE_TIMESTAMP,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        prefs::DINO_GAME_BOOKMARK_RETAINED_28D_LOGGED,
        false,
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::pref_value_map::PrefValueMap;
    use components_prefs_s2::value_conv::time_to_value;

    /// `DinoPrefsTest.RegisterProfilePrefsSetsDefaults`. The C++ test reads the
    /// values through a `PrefService`; here the defaults that the registry
    /// holds are read, since a `PrefService` needs an `Rc<PrefRegistry>` and the
    /// syncable registry owns its registry.
    #[test]
    fn register_profile_prefs_sets_defaults() {
        let registry = PrefRegistrySyncable::default();
        register_profile_prefs(&registry);
        let defaults: PrefValueMap = registry.registry().default_values();

        assert_eq!(
            defaults.get_integer(prefs::DINO_BOOKMARK_PROMPT_MAX_TIMES_SHOWN_COUNTER),
            Some(0)
        );
        assert_eq!(
            defaults.get_boolean(prefs::DINO_GAME_BOOKMARKED_FROM_IPH),
            Some(false)
        );
        assert_eq!(
            defaults.get_value(prefs::DINO_GAME_BOOKMARK_SAVE_TIMESTAMP),
            Some(&time_to_value(Time::default()))
        );
        assert_eq!(
            defaults.get_boolean(prefs::DINO_GAME_BOOKMARK_RETAINED_28D_LOGGED),
            Some(false)
        );
    }
}
