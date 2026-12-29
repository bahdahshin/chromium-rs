// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_uma_constants.h`.
//!
//! The values are the buckets of the `ContentType` histogram in `enums.xml`:
//! they must match it exactly, and a value is never reused. A new type gets the
//! next free value, at the end of the table.

use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;

/// `kContentSettingsTypeToHistogramValue`: the histogram value of each content
/// settings type. `COOKIES` has 100, because 0 is not a valid bucket for linear
/// histograms.
pub const CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE: &[(ContentSettingsType, i32)] = &[
    (ContentSettingsType::COOKIES, 100),
    (ContentSettingsType::IMAGES, 1),
    (ContentSettingsType::JAVASCRIPT, 2),
    (ContentSettingsType::POPUPS, 4),
    (ContentSettingsType::GEOLOCATION, 5),
    (ContentSettingsType::NOTIFICATIONS, 6),
    (ContentSettingsType::AUTO_SELECT_CERTIFICATE, 7),
    (ContentSettingsType::MIXEDSCRIPT, 10),
    (ContentSettingsType::MEDIASTREAM_MIC, 12),
    (ContentSettingsType::MEDIASTREAM_CAMERA, 13),
    (ContentSettingsType::PROTOCOL_HANDLERS, 14),
    (ContentSettingsType::AUTOMATIC_DOWNLOADS, 16),
    (ContentSettingsType::MIDI_SYSEX, 17),
    (ContentSettingsType::SSL_CERT_DECISIONS, 19),
    (ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER, 21),
    (ContentSettingsType::APP_BANNER, 22),
    (ContentSettingsType::SITE_ENGAGEMENT, 23),
    (ContentSettingsType::PERSISTENT_STORAGE, 24),
    (ContentSettingsType::BLUETOOTH_GUARD, 26),
    (ContentSettingsType::BACKGROUND_SYNC, 27),
    (ContentSettingsType::AUTOPLAY, 28),
    (ContentSettingsType::IMPORTANT_SITE_INFO, 30),
    (ContentSettingsType::PERMISSION_AUTOBLOCKER_DATA, 31),
    (ContentSettingsType::ADS, 32),
    (ContentSettingsType::ADS_DATA, 33),
    (ContentSettingsType::PASSWORD_PROTECTION, 34),
    (ContentSettingsType::MEDIA_ENGAGEMENT, 35),
    (ContentSettingsType::SOUND, 36),
    (ContentSettingsType::CLIENT_HINTS, 37),
    (ContentSettingsType::SENSORS, 38),
    (ContentSettingsType::PAYMENT_HANDLER, 43),
    (ContentSettingsType::USB_GUARD, 44),
    (ContentSettingsType::BACKGROUND_FETCH, 45),
    (ContentSettingsType::INTENT_PICKER_DISPLAY, 46),
    (ContentSettingsType::IDLE_DETECTION, 47),
    (ContentSettingsType::SERIAL_GUARD, 48),
    (ContentSettingsType::SERIAL_CHOOSER_DATA, 49),
    (ContentSettingsType::PERIODIC_BACKGROUND_SYNC, 50),
    (ContentSettingsType::BLUETOOTH_SCANNING, 51),
    (ContentSettingsType::HID_GUARD, 52),
    (ContentSettingsType::HID_CHOOSER_DATA, 53),
    (ContentSettingsType::WAKE_LOCK_SCREEN, 54),
    (ContentSettingsType::WAKE_LOCK_SYSTEM, 55),
    (ContentSettingsType::LEGACY_COOKIE_ACCESS, 56),
    (ContentSettingsType::FILE_SYSTEM_WRITE_GUARD, 57),
    (ContentSettingsType::NFC, 59),
    (ContentSettingsType::BLUETOOTH_CHOOSER_DATA, 60),
    (ContentSettingsType::CLIPBOARD_READ_WRITE, 61),
    (ContentSettingsType::CLIPBOARD_SANITIZED_WRITE, 62),
    (ContentSettingsType::SAFE_BROWSING_URL_CHECK_DATA, 63),
    (ContentSettingsType::VR, 64),
    (ContentSettingsType::AR, 65),
    (ContentSettingsType::FILE_SYSTEM_READ_GUARD, 66),
    (ContentSettingsType::STORAGE_ACCESS, 67),
    (ContentSettingsType::CAMERA_PAN_TILT_ZOOM, 68),
    (ContentSettingsType::WINDOW_MANAGEMENT, 69),
    (ContentSettingsType::LOCAL_FONTS, 71),
    (ContentSettingsType::PERMISSION_AUTOREVOCATION_DATA, 72),
    (ContentSettingsType::FILE_SYSTEM_LAST_PICKED_DIRECTORY, 73),
    (ContentSettingsType::DISPLAY_CAPTURE, 74),
    (ContentSettingsType::FILE_SYSTEM_ACCESS_CHOOSER_DATA, 76),
    (ContentSettingsType::FEDERATED_IDENTITY_SHARING, 77),
    (ContentSettingsType::JAVASCRIPT_JIT, 79),
    (ContentSettingsType::HTTP_ALLOWED, 80),
    (ContentSettingsType::FORMFILL_METADATA, 81),
    (ContentSettingsType::AUTO_DARK_WEB_CONTENT, 83),
    (ContentSettingsType::REQUEST_DESKTOP_SITE, 84),
    (ContentSettingsType::FEDERATED_IDENTITY_API, 85),
    (ContentSettingsType::NOTIFICATION_INTERACTIONS, 86),
    (ContentSettingsType::NOTIFICATION_PERMISSION_REVIEW, 88),
    (
        ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_SIGNIN_STATUS,
        91,
    ),
    (ContentSettingsType::REVOKED_UNUSED_SITE_PERMISSIONS, 92),
    (
        ContentSettingsType::FEDERATED_IDENTITY_AUTO_REAUTHN_PERMISSION,
        94,
    ),
    (
        ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_REGISTRATION,
        95,
    ),
    (ContentSettingsType::ANTI_ABUSE, 96),
    (ContentSettingsType::HTTPS_ENFORCED, 98),
    (ContentSettingsType::USB_CHOOSER_DATA, 99),
    (ContentSettingsType::MIDI, 102),
    (ContentSettingsType::ALL_SCREEN_CAPTURE, 103),
    (ContentSettingsType::COOKIE_CONTROLS_METADATA, 104),
    (ContentSettingsType::AUTO_PICTURE_IN_PICTURE, 106),
    (
        ContentSettingsType::FILE_SYSTEM_ACCESS_EXTENDED_PERMISSION,
        108,
    ),
    (
        ContentSettingsType::FILE_SYSTEM_ACCESS_RESTORE_PERMISSION,
        110,
    ),
    (ContentSettingsType::CAPTURED_SURFACE_CONTROL, 111),
    (ContentSettingsType::SMART_CARD_GUARD, 112),
    (ContentSettingsType::SMART_CARD_DATA, 113),
    (ContentSettingsType::WEB_PRINTING, 114),
    (ContentSettingsType::AUTOMATIC_FULLSCREEN, 116),
    (ContentSettingsType::SUB_APP_INSTALLATION_PROMPTS, 117),
    (ContentSettingsType::SPEAKER_SELECTION, 118),
    (ContentSettingsType::DIRECT_SOCKETS, 119),
    (ContentSettingsType::KEYBOARD_LOCK, 120),
    (ContentSettingsType::POINTER_LOCK, 121),
    (
        ContentSettingsType::REVOKED_ABUSIVE_NOTIFICATION_PERMISSIONS,
        122,
    ),
    (ContentSettingsType::DISPLAY_MEDIA_SYSTEM_AUDIO, 125),
    (ContentSettingsType::JAVASCRIPT_OPTIMIZER, 126),
    (ContentSettingsType::HAND_TRACKING, 128),
    (ContentSettingsType::WEB_APP_INSTALLATION, 129),
    (ContentSettingsType::LEGACY_COOKIE_SCOPE, 131),
    (
        ContentSettingsType::ARE_SUSPICIOUS_NOTIFICATIONS_ALLOWLISTED_BY_USER,
        132,
    ),
    (ContentSettingsType::CONTROLLED_FRAME, 133),
    (
        ContentSettingsType::REVOKED_DISRUPTIVE_NOTIFICATION_PERMISSIONS,
        134,
    ),
    (ContentSettingsType::LOCAL_NETWORK_ACCESS, 135),
    (
        ContentSettingsType::ON_DEVICE_SPEECH_RECOGNITION_LANGUAGES_DOWNLOADED,
        136,
    ),
    (ContentSettingsType::INITIALIZED_TRANSLATIONS, 137),
    (ContentSettingsType::SUSPICIOUS_NOTIFICATION_IDS, 138),
    (ContentSettingsType::GEOLOCATION_WITH_OPTIONS, 139),
    (ContentSettingsType::DEVICE_ATTRIBUTES, 140),
    (ContentSettingsType::PERMISSION_ACTIONS_HISTORY, 141),
    (
        ContentSettingsType::SUSPICIOUS_NOTIFICATION_SHOW_ORIGINAL,
        142,
    ),
    (ContentSettingsType::LOCAL_NETWORK, 143),
    (ContentSettingsType::LOOPBACK_NETWORK, 144),
    (ContentSettingsType::SUB_APPS_WITHOUT_PROMPTS, 145),
    (ContentSettingsType::INLINE_CUE_MENU, 146),
    (ContentSettingsType::SUSPICIOUS_SITE_WARNING_DATA, 147),
    (ContentSettingsType::WEBAUTHN_AMBIENT_SIGNIN_DATA, 148),
    (
        ContentSettingsType::PUBLIC_KEY_CREDENTIALS_REMOTE_CLIENT_DATA_JSON,
        149,
    ),
    (ContentSettingsType::GPU, 150),
];

/// `kContentSettingsTypeToHistogramValueMax`: the largest histogram value in
/// the table.
pub const CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE_MAX: i32 = {
    let mut max = i32::MIN;
    let mut i = 0;
    while i < CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE.len() {
        if CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE[i].1 > max {
            max = CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE[i].1;
        }
        i += 1;
    }
    max
};

/// The histogram value of `content_type`, or `None` when the table has no entry
/// for it (`base::MakeFixedFlatMap` lookup).
pub fn content_settings_type_to_histogram_value(content_type: ContentSettingsType) -> Option<i32> {
    CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE
        .iter()
        .find(|(key, _)| *key == content_type)
        .map(|&(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_values_are_unique() {
        for (i, (_, a)) in CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE.iter().enumerate() {
            for (_, b) in &CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn keys_are_unique() {
        for (i, (a, _)) in CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE.iter().enumerate() {
            for (b, _) in &CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn cookies_is_bucket_100() {
        assert_eq!(
            content_settings_type_to_histogram_value(ContentSettingsType::COOKIES),
            Some(100)
        );
    }

    #[test]
    fn table_has_every_entry_of_the_cpp() {
        // The C++ table has 118 entries (`{ContentSettingsType::...}`).
        assert_eq!(CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE.len(), 118);
        assert_eq!(
            content_settings_type_to_histogram_value(
                ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_SIGNIN_STATUS
            ),
            Some(91)
        );
    }

    #[test]
    fn max_is_the_largest_value() {
        assert_eq!(
            CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE_MAX,
            CONTENT_SETTINGS_TYPE_TO_HISTOGRAM_VALUE
                .iter()
                .map(|&(_, value)| value)
                .max()
                .unwrap_or(i32::MIN)
        );
    }
}
