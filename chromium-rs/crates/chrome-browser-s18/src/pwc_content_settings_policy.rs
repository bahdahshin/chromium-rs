// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/pwc/pwc_content_settings_policy.h` and
//! `pwc_content_settings_policy.cc`.

use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;

/// `pwc::PwcContentSettingPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PwcContentSettingPolicy {
    /// Web platform permissions handled and overridden by the component's
    /// permission delegate. If unhandled by the delegate,
    /// `GetPermissionStatus()` defaults to DENIED with FEATURE_POLICY.
    Delegated,
    /// Blocked or denied in `PrivilegedWebContents::GetPermissionStatus()`.
    Blocked,
}

/// `pwc::GetPwcContentSettingPolicy`.
pub fn get_pwc_content_setting_policy(setting: ContentSettingsType) -> PwcContentSettingPolicy {
    match setting {
        ContentSettingsType::GEOLOCATION
        | ContentSettingsType::GEOLOCATION_WITH_OPTIONS
        | ContentSettingsType::NOTIFICATIONS
        | ContentSettingsType::MIDI
        | ContentSettingsType::MIDI_SYSEX
        | ContentSettingsType::PERSISTENT_STORAGE
        | ContentSettingsType::MEDIASTREAM_CAMERA
        | ContentSettingsType::MEDIASTREAM_MIC
        | ContentSettingsType::BACKGROUND_SYNC
        | ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER
        | ContentSettingsType::SENSORS
        | ContentSettingsType::CLIPBOARD_READ_WRITE
        | ContentSettingsType::CLIPBOARD_SANITIZED_WRITE
        | ContentSettingsType::PAYMENT_HANDLER
        | ContentSettingsType::BACKGROUND_FETCH
        | ContentSettingsType::PERIODIC_BACKGROUND_SYNC
        | ContentSettingsType::WAKE_LOCK_SCREEN
        | ContentSettingsType::WAKE_LOCK_SYSTEM
        | ContentSettingsType::NFC
        | ContentSettingsType::VR
        | ContentSettingsType::AR
        | ContentSettingsType::HAND_TRACKING
        | ContentSettingsType::SMART_CARD_DATA
        | ContentSettingsType::STORAGE_ACCESS
        | ContentSettingsType::CAMERA_PAN_TILT_ZOOM
        | ContentSettingsType::WINDOW_MANAGEMENT
        | ContentSettingsType::LOCAL_FONTS
        | ContentSettingsType::IDLE_DETECTION
        | ContentSettingsType::DISPLAY_CAPTURE
        | ContentSettingsType::CAPTURED_SURFACE_CONTROL
        | ContentSettingsType::WEB_PRINTING
        | ContentSettingsType::SPEAKER_SELECTION
        | ContentSettingsType::KEYBOARD_LOCK
        | ContentSettingsType::POINTER_LOCK
        | ContentSettingsType::AUTOMATIC_FULLSCREEN
        | ContentSettingsType::WEB_APP_INSTALLATION
        | ContentSettingsType::LOCAL_NETWORK_ACCESS
        | ContentSettingsType::LOCAL_NETWORK
        | ContentSettingsType::LOOPBACK_NETWORK
        | ContentSettingsType::PUBLIC_KEY_CREDENTIALS_REMOTE_CLIENT_DATA_JSON
        | ContentSettingsType::GPU => PwcContentSettingPolicy::Delegated,
        ContentSettingsType::COOKIES
        | ContentSettingsType::IMAGES
        | ContentSettingsType::JAVASCRIPT
        | ContentSettingsType::JAVASCRIPT_JIT
        | ContentSettingsType::JAVASCRIPT_OPTIMIZER
        | ContentSettingsType::ANTI_ABUSE
        | ContentSettingsType::POPUPS
        | ContentSettingsType::AUTOMATIC_DOWNLOADS
        | ContentSettingsType::PROTOCOL_HANDLERS
        | ContentSettingsType::BLUETOOTH_GUARD
        | ContentSettingsType::USB_GUARD
        | ContentSettingsType::SERIAL_GUARD
        | ContentSettingsType::HID_GUARD
        | ContentSettingsType::BLUETOOTH_SCANNING
        | ContentSettingsType::FILE_SYSTEM_WRITE_GUARD
        | ContentSettingsType::FILE_SYSTEM_READ_GUARD
        | ContentSettingsType::DISPLAY_MEDIA_SYSTEM_AUDIO
        | ContentSettingsType::ALL_SCREEN_CAPTURE
        | ContentSettingsType::SMART_CARD_GUARD
        | ContentSettingsType::SUB_APP_INSTALLATION_PROMPTS
        | ContentSettingsType::SUB_APPS_WITHOUT_PROMPTS
        | ContentSettingsType::DIRECT_SOCKETS
        | ContentSettingsType::CONTROLLED_FRAME
        | ContentSettingsType::AUTO_PICTURE_IN_PICTURE
        | ContentSettingsType::AUTOPLAY
        | ContentSettingsType::MIXEDSCRIPT
        | ContentSettingsType::SOUND
        | ContentSettingsType::ADS
        | ContentSettingsType::AUTO_DARK_WEB_CONTENT
        | ContentSettingsType::REQUEST_DESKTOP_SITE
        | ContentSettingsType::DEVICE_ATTRIBUTES
        | ContentSettingsType::INLINE_CUE_MENU
        | ContentSettingsType::FILE_SYSTEM_ACCESS_EXTENDED_PERMISSION
        | ContentSettingsType::FILE_SYSTEM_ACCESS_RESTORE_PERMISSION
        | ContentSettingsType::FEDERATED_IDENTITY_API
        | ContentSettingsType::FEDERATED_IDENTITY_AUTO_REAUTHN_PERMISSION
        | ContentSettingsType::DEFAULT
        | ContentSettingsType::AUTO_SELECT_CERTIFICATE
        | ContentSettingsType::SSL_CERT_DECISIONS
        | ContentSettingsType::APP_BANNER
        | ContentSettingsType::SITE_ENGAGEMENT
        | ContentSettingsType::USB_CHOOSER_DATA
        | ContentSettingsType::IMPORTANT_SITE_INFO
        | ContentSettingsType::PERMISSION_AUTOBLOCKER_DATA
        | ContentSettingsType::ADS_DATA
        | ContentSettingsType::PASSWORD_PROTECTION
        | ContentSettingsType::MEDIA_ENGAGEMENT
        | ContentSettingsType::CLIENT_HINTS
        | ContentSettingsType::INTENT_PICKER_DISPLAY
        | ContentSettingsType::SERIAL_CHOOSER_DATA
        | ContentSettingsType::HID_CHOOSER_DATA
        | ContentSettingsType::LEGACY_COOKIE_ACCESS
        | ContentSettingsType::BLUETOOTH_CHOOSER_DATA
        | ContentSettingsType::SAFE_BROWSING_URL_CHECK_DATA
        | ContentSettingsType::PERMISSION_AUTOREVOCATION_DATA
        | ContentSettingsType::FILE_SYSTEM_LAST_PICKED_DIRECTORY
        | ContentSettingsType::FILE_SYSTEM_ACCESS_CHOOSER_DATA
        | ContentSettingsType::FEDERATED_IDENTITY_SHARING
        | ContentSettingsType::HTTP_ALLOWED
        | ContentSettingsType::FORMFILL_METADATA
        | ContentSettingsType::NOTIFICATION_INTERACTIONS
        | ContentSettingsType::NOTIFICATION_PERMISSION_REVIEW
        | ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_SIGNIN_STATUS
        | ContentSettingsType::REVOKED_UNUSED_SITE_PERMISSIONS
        | ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_REGISTRATION
        | ContentSettingsType::HTTPS_ENFORCED
        | ContentSettingsType::COOKIE_CONTROLS_METADATA
        | ContentSettingsType::REVOKED_ABUSIVE_NOTIFICATION_PERMISSIONS
        | ContentSettingsType::LEGACY_COOKIE_SCOPE
        | ContentSettingsType::ARE_SUSPICIOUS_NOTIFICATIONS_ALLOWLISTED_BY_USER
        | ContentSettingsType::REVOKED_DISRUPTIVE_NOTIFICATION_PERMISSIONS
        | ContentSettingsType::ON_DEVICE_SPEECH_RECOGNITION_LANGUAGES_DOWNLOADED
        | ContentSettingsType::INITIALIZED_TRANSLATIONS
        | ContentSettingsType::SUSPICIOUS_NOTIFICATION_IDS
        | ContentSettingsType::PERMISSION_ACTIONS_HISTORY
        | ContentSettingsType::SUSPICIOUS_NOTIFICATION_SHOW_ORIGINAL
        | ContentSettingsType::SUSPICIOUS_SITE_WARNING_DATA
        | ContentSettingsType::WEBAUTHN_AMBIENT_SIGNIN_DATA => PwcContentSettingPolicy::Blocked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_are_delegated() {
        assert_eq!(
            get_pwc_content_setting_policy(ContentSettingsType::GEOLOCATION),
            PwcContentSettingPolicy::Delegated
        );
        assert_eq!(
            get_pwc_content_setting_policy(ContentSettingsType::NOTIFICATIONS),
            PwcContentSettingPolicy::Delegated
        );
    }

    #[test]
    fn site_settings_are_blocked() {
        assert_eq!(
            get_pwc_content_setting_policy(ContentSettingsType::COOKIES),
            PwcContentSettingPolicy::Blocked
        );
        assert_eq!(
            get_pwc_content_setting_policy(ContentSettingsType::POPUPS),
            PwcContentSettingPolicy::Blocked
        );
        assert_eq!(
            get_pwc_content_setting_policy(ContentSettingsType::DEFAULT),
            PwcContentSettingPolicy::Blocked
        );
    }

    /// `permissions::PermissionUtil::IsPermission(type)`, which is
    /// `GetPermissionType(type, &permission)`. That function is in
    /// `components/permissions/permission_util.cc`, which no crate ports, so
    /// the types for which it maps to a `PermissionType` are listed here from
    /// its `case` labels. The geolocation feature
    /// `kApproximateGeolocationPermission` is disabled by default on Linux and
    /// ChromeOS, so `GEOLOCATION` maps and `GEOLOCATION_WITH_OPTIONS` does not.
    /// `PROTECTED_MEDIA_IDENTIFIER` has a case only on ChromeOS, Android,
    /// Windows and Fuchsia, so `chromeos` selects it.
    fn is_permission_reference(setting: ContentSettingsType, chromeos: bool) -> bool {
        match setting {
            ContentSettingsType::GEOLOCATION
            | ContentSettingsType::NOTIFICATIONS
            | ContentSettingsType::MIDI
            | ContentSettingsType::MIDI_SYSEX
            | ContentSettingsType::PERSISTENT_STORAGE
            | ContentSettingsType::MEDIASTREAM_CAMERA
            | ContentSettingsType::MEDIASTREAM_MIC
            | ContentSettingsType::BACKGROUND_SYNC
            | ContentSettingsType::SENSORS
            | ContentSettingsType::CLIPBOARD_READ_WRITE
            | ContentSettingsType::CLIPBOARD_SANITIZED_WRITE
            | ContentSettingsType::PAYMENT_HANDLER
            | ContentSettingsType::BACKGROUND_FETCH
            | ContentSettingsType::PERIODIC_BACKGROUND_SYNC
            | ContentSettingsType::WAKE_LOCK_SCREEN
            | ContentSettingsType::WAKE_LOCK_SYSTEM
            | ContentSettingsType::NFC
            | ContentSettingsType::VR
            | ContentSettingsType::AR
            | ContentSettingsType::HAND_TRACKING
            | ContentSettingsType::SMART_CARD_DATA
            | ContentSettingsType::STORAGE_ACCESS
            | ContentSettingsType::CAMERA_PAN_TILT_ZOOM
            | ContentSettingsType::WINDOW_MANAGEMENT
            | ContentSettingsType::LOCAL_FONTS
            | ContentSettingsType::IDLE_DETECTION
            | ContentSettingsType::DISPLAY_CAPTURE
            | ContentSettingsType::CAPTURED_SURFACE_CONTROL
            | ContentSettingsType::WEB_PRINTING
            | ContentSettingsType::SPEAKER_SELECTION
            | ContentSettingsType::KEYBOARD_LOCK
            | ContentSettingsType::POINTER_LOCK
            | ContentSettingsType::AUTOMATIC_FULLSCREEN
            | ContentSettingsType::WEB_APP_INSTALLATION
            | ContentSettingsType::LOCAL_NETWORK_ACCESS
            | ContentSettingsType::LOCAL_NETWORK
            | ContentSettingsType::LOOPBACK_NETWORK
            | ContentSettingsType::PUBLIC_KEY_CREDENTIALS_REMOTE_CLIENT_DATA_JSON
            | ContentSettingsType::GPU => true,
            ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER => chromeos,
            _ => false,
        }
    }

    /// `AllWebPlatformPermissionsAreDelegated`, in `privileged_web_contents_unittest.cc`.
    #[test]
    fn all_web_platform_permissions_are_delegated() {
        for &setting in ContentSettingsType::ALL {
            for chromeos in [false, true] {
                if is_permission_reference(setting, chromeos) {
                    assert_eq!(
                        get_pwc_content_setting_policy(setting),
                        PwcContentSettingPolicy::Delegated,
                        "permission type {setting:?} must be delegated (chromeos: {chromeos})"
                    );
                }
            }
        }
    }

    #[test]
    fn the_reference_has_the_permission_types_of_the_c_plus_plus_switch() {
        let permissions: Vec<ContentSettingsType> = ContentSettingsType::ALL
            .iter()
            .copied()
            .filter(|&setting| is_permission_reference(setting, false))
            .collect();
        assert_eq!(permissions.len(), 39);
        assert!(permissions.contains(&ContentSettingsType::GEOLOCATION));
        assert!(!permissions.contains(&ContentSettingsType::GEOLOCATION_WITH_OPTIONS));
        assert!(!permissions.contains(&ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER));
        assert!(permissions.contains(&ContentSettingsType::GPU));
    }
}
