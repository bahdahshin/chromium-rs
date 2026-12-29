// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/public/cpp/tracked/pref_names.h` and
//! `pref_names.cc`.

/// `user_prefs::kPreferenceResetTime`.
pub const PREFERENCE_RESET_TIME: &str = "prefs.preference_reset_time";
/// `user_prefs::kTrackedPreferencesReset`.
pub const TRACKED_PREFERENCES_RESET: &str = "prefs.tracked_preferences_reset";
/// `user_prefs::kScheduleToFlushToDisk`.
pub const SCHEDULE_TO_FLUSH_TO_DISK: &str = "schedule_to_flush_to_disk";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names() {
        assert_eq!(PREFERENCE_RESET_TIME, "prefs.preference_reset_time");
        assert_eq!(TRACKED_PREFERENCES_RESET, "prefs.tracked_preferences_reset");
        assert_eq!(SCHEDULE_TO_FLUSH_TO_DISK, "schedule_to_flush_to_disk");
    }
}
