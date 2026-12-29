// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/public/cpp/tracked/tracked_preference_histogram_names.cc`.
//!
//! The crate `services-device-s5` has the same names, but it depends on this
//! crate, so the names are copied here.

pub const TRACKED_PREF_HISTOGRAM_AUTH_DATA_CALCULATED: &str =
    "Settings.TrackedPreferences.AuthDataCalculated";
pub const TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED: &str =
    "Settings.TrackedPreferences.NewValueSerialized";
pub const TRACKED_PREF_HISTOGRAM_UNCHANGED: &str = "Settings.TrackedPreferenceUnchanged";
pub const TRACKED_PREF_HISTOGRAM_CLEARED: &str = "Settings.TrackedPreferenceCleared";
pub const TRACKED_PREF_HISTOGRAM_CHANGED: &str = "Settings.TrackedPreferenceChanged";
pub const TRACKED_PREF_HISTOGRAM_INITIALIZED: &str = "Settings.TrackedPreferenceInitialized";
pub const TRACKED_PREF_HISTOGRAM_TRUSTED_INITIALIZED: &str =
    "Settings.TrackedPreferenceTrustedInitialized";
pub const TRACKED_PREF_HISTOGRAM_NULL_INITIALIZED: &str =
    "Settings.TrackedPreferenceNullInitialized";
pub const TRACKED_PREF_HISTOGRAM_WANTED_RESET: &str = "Settings.TrackedPreferenceWantedReset";
pub const TRACKED_PREF_HISTOGRAM_RESET: &str = "Settings.TrackedPreferenceReset";
pub const TRACKED_PREF_HISTOGRAM_RESET_ENCRYPTED: &str = "Settings.TrackedPreferenceResetEncrypted";
pub const TRACKED_PREF_REGISTRY_VALIDATION_SUFFIX: &str = "FromRegistry";
pub const TRACKED_PREF_HISTOGRAM_WANTED_RESET_ENCRYPTED: &str =
    "Settings.TrackedPreferenceWantedResetEncrypted";
pub const TRACKED_PREF_HISTOGRAM_UNCHANGED_ENCRYPTED: &str =
    "Settings.TrackedPreferenceUnchangedEncrypted";
pub const TRACKED_PREF_HISTOGRAM_CLEARED_ENCRYPTED: &str =
    "Settings.TrackedPreferenceClearedEncrypted";
pub const TRACKED_PREF_HISTOGRAM_CHANGED_ENCRYPTED: &str =
    "Settings.TrackedPreferenceChangedEncrypted";
pub const TRACKED_PREF_HISTOGRAM_UNCHANGED_VIA_HMAC_FALLBACK: &str =
    "Settings.TrackedPreferenceUnchangedViaHmacFallback";
pub const TRACKED_PREF_HISTOGRAM_CLEARED_VIA_HMAC_FALLBACK: &str =
    "Settings.TrackedPreferenceClearedViaHmacFallback";
pub const TRACKED_PREF_HISTOGRAM_CHANGED_VIA_HMAC_FALLBACK: &str =
    "Settings.TrackedPreferenceChangedViaHmacFallback";
