// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `user_prefs` names of `services/preferences/public/cpp/tracked/pref_names.cc`.
//!
//! `services-device-s2` has the same names, but it depends on this crate, so
//! they are copied here.

/// `user_prefs::kPreferenceResetTime`. A dotted path.
pub const PREFERENCE_RESET_TIME: &str = "prefs.preference_reset_time";

/// `user_prefs::kTrackedPreferencesReset`. A dictionary key, not a dotted path.
pub const TRACKED_PREFERENCES_RESET: &str = "prefs.tracked_preferences_reset";

/// `user_prefs::kScheduleToFlushToDisk`.
pub const SCHEDULE_TO_FLUSH_TO_DISK: &str = "schedule_to_flush_to_disk";
