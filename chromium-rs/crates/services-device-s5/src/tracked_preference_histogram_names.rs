// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/public/cpp/tracked/tracked_preference_histogram_names.h`
//! and `tracked_preference_histogram_names.cc`. The C++ names are in
//! `user_prefs::tracked`.

// Tracked pref histogram names.
pub const kTrackedPrefHistogramAuthDataCalculated: &str =
    "Settings.TrackedPreferences.AuthDataCalculated";
pub const kTrackedPrefHistogramNewValueSerialized: &str =
    "Settings.TrackedPreferences.NewValueSerialized";
pub const kTrackedPrefHistogramUnchanged: &str = "Settings.TrackedPreferenceUnchanged";
pub const kTrackedPrefHistogramCleared: &str = "Settings.TrackedPreferenceCleared";
pub const kTrackedPrefHistogramChanged: &str = "Settings.TrackedPreferenceChanged";
pub const kTrackedPrefHistogramInitialized: &str = "Settings.TrackedPreferenceInitialized";
pub const kTrackedPrefHistogramTrustedInitialized: &str =
    "Settings.TrackedPreferenceTrustedInitialized";
pub const kTrackedPrefHistogramNullInitialized: &str = "Settings.TrackedPreferenceNullInitialized";
pub const kTrackedPrefHistogramWantedReset: &str = "Settings.TrackedPreferenceWantedReset";
pub const kTrackedPrefHistogramReset: &str = "Settings.TrackedPreferenceReset";
pub const kTrackedPrefHistogramResetEncrypted: &str = "Settings.TrackedPreferenceResetEncrypted";
pub const kTrackedPrefRegistryValidationSuffix: &str = "FromRegistry";
pub const kTrackedPrefHistogramWantedResetEncrypted: &str =
    "Settings.TrackedPreferenceWantedResetEncrypted";

// Histograms for encrypted hash validation.
pub const kTrackedPrefHistogramUnchangedEncrypted: &str =
    "Settings.TrackedPreferenceUnchangedEncrypted";
pub const kTrackedPrefHistogramClearedEncrypted: &str =
    "Settings.TrackedPreferenceClearedEncrypted";
pub const kTrackedPrefHistogramChangedEncrypted: &str =
    "Settings.TrackedPreferenceChangedEncrypted";

// Histograms for HMAC validation fallback.
pub const kTrackedPrefHistogramUnchangedViaHmacFallback: &str =
    "Settings.TrackedPreferenceUnchangedViaHmacFallback";
pub const kTrackedPrefHistogramClearedViaHmacFallback: &str =
    "Settings.TrackedPreferenceClearedViaHmacFallback";
pub const kTrackedPrefHistogramChangedViaHmacFallback: &str =
    "Settings.TrackedPreferenceChangedViaHmacFallback";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cpp_strings() {
        assert_eq!(
            kTrackedPrefHistogramAuthDataCalculated,
            "Settings.TrackedPreferences.AuthDataCalculated"
        );
        assert_eq!(kTrackedPrefRegistryValidationSuffix, "FromRegistry");
        assert_eq!(
            kTrackedPrefHistogramChangedViaHmacFallback,
            "Settings.TrackedPreferenceChangedViaHmacFallback"
        );
    }
}
