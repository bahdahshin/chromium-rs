// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `website_settings_info.{h,cc}` and `website_settings_registry.{h,cc}`.
//!
//! This is a private module: no other crate has these classes. The
//! registry is built for the Linux and ChromeOS side, with the `USE_BLINK`
//! branches included, as on a desktop build.

use std::collections::BTreeMap;

use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_prefs_s1::pref_registry::{LOSSY_PREF, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_registry_syncable::SYNCABLE_PREF;

const PREF_PREFIX: &str = "profile.content_settings.exceptions.";
const PARTITIONED_PREF_PREFIX: &str = "profile.content_settings.partitioned_exceptions.";
const DEFAULT_PREF_PREFIX: &str = "profile.default_content_setting_values.";

/// `GetPreferenceName`: the prefix, then the name with each `-` as `_`.
fn get_preference_name(name: &str, prefix: &str) -> String {
    let mut pref_name = prefix.to_string();
    pref_name.push_str(&name.replace('-', "_"));
    pref_name
}

/// `WebsiteSettingsInfo::SyncStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    Syncable,
    Unsyncable,
}

/// `WebsiteSettingsInfo::LossyStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LossyStatus {
    Lossy,
    NotLossy,
}

/// `WebsiteSettingsInfo::ScopingType`. The variant names are the C++ names.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopingType {
    RequestingOriginWithTopOriginExceptionsScope,
    RequestingAndTopSchemefulSiteScope,
    RequestingOriginOnlyScope,
    TopOriginOnlyScope,
    GenericSingleOriginScope,
    RequestingSchemefulSiteOnlyScope,
}

/// `WebsiteSettingsInfo::IncognitoBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncognitoBehavior {
    InheritInIncognito,
    DontInheritInIncognito,
}

/// `content_settings::WebsiteSettingsInfo`: the name, the preference names,
/// the initial default value and the scoping of one website setting.
#[derive(Clone, Debug, PartialEq)]
pub struct WebsiteSettingsInfo {
    type_: ContentSettingsType,
    name: String,
    pref_name: String,
    partitioned_pref_name: String,
    default_value_pref_name: String,
    initial_default_value: Value,
    sync_status: SyncStatus,
    lossy_status: LossyStatus,
    scoping_type: ScopingType,
    incognito_behavior: IncognitoBehavior,
}

impl WebsiteSettingsInfo {
    /// `WebsiteSettingsInfo::WebsiteSettingsInfo`.
    pub fn new(
        type_: ContentSettingsType,
        name: &str,
        initial_default_value: Value,
        sync_status: SyncStatus,
        lossy_status: LossyStatus,
        scoping_type: ScopingType,
        incognito_behavior: IncognitoBehavior,
    ) -> Self {
        Self {
            type_,
            name: name.to_string(),
            pref_name: get_preference_name(name, PREF_PREFIX),
            partitioned_pref_name: get_preference_name(name, PARTITIONED_PREF_PREFIX),
            default_value_pref_name: get_preference_name(name, DEFAULT_PREF_PREFIX),
            initial_default_value,
            sync_status,
            lossy_status,
            scoping_type,
            incognito_behavior,
        }
    }

    pub fn type_(&self) -> ContentSettingsType {
        self.type_
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn pref_name(&self) -> &str {
        &self.pref_name
    }

    pub fn partitioned_pref_name(&self) -> &str {
        &self.partitioned_pref_name
    }

    pub fn default_value_pref_name(&self) -> &str {
        &self.default_value_pref_name
    }

    pub fn initial_default_value(&self) -> &Value {
        &self.initial_default_value
    }

    pub fn scoping_type(&self) -> ScopingType {
        self.scoping_type
    }

    pub fn incognito_behavior(&self) -> IncognitoBehavior {
        self.incognito_behavior
    }

    /// `WebsiteSettingsInfo::GetPrefRegistrationFlags`.
    pub fn get_pref_registration_flags(&self) -> u32 {
        let mut flags = NO_REGISTRATION_FLAGS;
        if self.sync_status == SyncStatus::Syncable {
            flags |= SYNCABLE_PREF;
        }
        if self.lossy_status == LossyStatus::Lossy {
            flags |= LOSSY_PREF;
        }
        flags
    }

    /// `WebsiteSettingsInfo::SupportsSecondaryPattern`.
    pub fn supports_secondary_pattern(&self) -> bool {
        match self.scoping_type {
            ScopingType::RequestingOriginWithTopOriginExceptionsScope
            | ScopingType::RequestingAndTopSchemefulSiteScope => true,
            ScopingType::RequestingOriginOnlyScope
            | ScopingType::TopOriginOnlyScope
            | ScopingType::GenericSingleOriginScope
            | ScopingType::RequestingSchemefulSiteOnlyScope => false,
        }
    }
}

/// `content_settings::WebsiteSettingsRegistry::Platforms`: a bit set.
pub type Platforms = u32;

pub const PLATFORM_WINDOWS: Platforms = 1 << 0;
pub const PLATFORM_LINUX: Platforms = 1 << 1;
pub const PLATFORM_CHROMEOS: Platforms = 1 << 2;
pub const PLATFORM_MAC: Platforms = 1 << 3;
pub const PLATFORM_ANDROID: Platforms = 1 << 4;
pub const PLATFORM_IOS: Platforms = 1 << 5;
pub const PLATFORM_FUCHSIA: Platforms = 1 << 6;
pub const DESKTOP: Platforms =
    PLATFORM_WINDOWS | PLATFORM_LINUX | PLATFORM_CHROMEOS | PLATFORM_MAC | PLATFORM_FUCHSIA;
pub const ALL_PLATFORMS: Platforms = DESKTOP | PLATFORM_ANDROID | PLATFORM_IOS | PLATFORM_FUCHSIA;

/// `content_settings::WebsiteSettingsRegistry`: every website setting of
/// the platform, by type.
#[derive(Debug)]
pub struct WebsiteSettingsRegistry {
    website_settings_info: BTreeMap<ContentSettingsType, WebsiteSettingsInfo>,
}

impl Default for WebsiteSettingsRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl WebsiteSettingsRegistry {
    /// The constructor, which registers every website setting.
    pub fn new() -> Self {
        let mut registry = Self {
            website_settings_info: BTreeMap::new(),
        };
        registry.init();
        registry
    }

    /// `WebsiteSettingsRegistry::ResetForTest`.
    pub fn reset_for_test(&mut self) {
        self.website_settings_info.clear();
        self.init();
    }

    /// `WebsiteSettingsRegistry::Get`.
    pub fn get(&self, type_: ContentSettingsType) -> Option<&WebsiteSettingsInfo> {
        self.website_settings_info.get(&type_)
    }

    /// `WebsiteSettingsRegistry::GetByName`: the first setting, in the order of
    /// the types, with this name.
    pub fn get_by_name(&self, name: &str) -> Option<&WebsiteSettingsInfo> {
        self.website_settings_info
            .values()
            .find(|info| info.name() == name)
    }

    /// `WebsiteSettingsRegistry::Register`. Returns `None` when the setting is
    /// not used on the Linux side. Otherwise the setting replaces any earlier
    /// one of the same type.
    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &mut self,
        type_: ContentSettingsType,
        name: &str,
        initial_default_value: Value,
        sync_status: SyncStatus,
        lossy_status: LossyStatus,
        scoping_type: ScopingType,
        platforms: Platforms,
        incognito_behavior: IncognitoBehavior,
    ) -> Option<&WebsiteSettingsInfo> {
        // The Linux side: the other platform branches of the C++ are left out.
        if platforms & PLATFORM_LINUX == 0 {
            return None;
        }
        let info = WebsiteSettingsInfo::new(
            type_,
            name,
            initial_default_value,
            sync_status,
            lossy_status,
            scoping_type,
            incognito_behavior,
        );
        self.website_settings_info.insert(type_, info);
        self.website_settings_info.get(&type_)
    }

    /// The settings in the order of their types, like the C++ iteration.
    pub fn iter(&self) -> impl Iterator<Item = &WebsiteSettingsInfo> {
        self.website_settings_info.values()
    }

    /// `WebsiteSettingsRegistry::Init`: the table of website settings.
    fn init(&mut self) {
        use IncognitoBehavior::{
            DontInheritInIncognito as DontInherit, InheritInIncognito as Inherit,
        };
        use LossyStatus::{Lossy, NotLossy};
        use ScopingType::{
            GenericSingleOriginScope as Generic, RequestingOriginOnlyScope as ReqOrigin,
            RequestingSchemefulSiteOnlyScope as ReqSite, TopOriginOnlyScope as Top,
        };
        use SyncStatus::Unsyncable;

        let desktop_android = DESKTOP | PLATFORM_ANDROID;
        // With USE_BLINK, which is set on a desktop build.
        let desktop_android_ios = DESKTOP | PLATFORM_ANDROID | PLATFORM_IOS;

        let table: &[(
            ContentSettingsType,
            &str,
            SyncStatus,
            LossyStatus,
            ScopingType,
            Platforms,
            IncognitoBehavior,
        )] = &[
            (
                ContentSettingsType::AUTO_SELECT_CERTIFICATE,
                "auto-select-certificate",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                Inherit,
            ),
            (
                ContentSettingsType::SSL_CERT_DECISIONS,
                "ssl-cert-decisions",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                Inherit,
            ),
            (
                ContentSettingsType::APP_BANNER,
                "app-banner",
                Unsyncable,
                Lossy,
                Generic,
                desktop_android_ios,
                Inherit,
            ),
            (
                ContentSettingsType::SITE_ENGAGEMENT,
                "site-engagement",
                Unsyncable,
                Lossy,
                Generic,
                desktop_android_ios,
                Inherit,
            ),
            (
                ContentSettingsType::USB_CHOOSER_DATA,
                "usb-chooser-data",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::IMPORTANT_SITE_INFO,
                "important-site-info",
                Unsyncable,
                Lossy,
                Generic,
                desktop_android,
                Inherit,
            ),
            (
                ContentSettingsType::PERMISSION_AUTOBLOCKER_DATA,
                "permission-autoblocking-data",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::PASSWORD_PROTECTION,
                "password-protection",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                Inherit,
            ),
            (
                ContentSettingsType::ADS_DATA,
                "subresource-filter-data",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android_ios,
                Inherit,
            ),
            (
                ContentSettingsType::MEDIA_ENGAGEMENT,
                "media-engagement",
                Unsyncable,
                Lossy,
                Generic,
                desktop_android,
                Inherit,
            ),
            (
                ContentSettingsType::CLIENT_HINTS,
                "client-hints",
                Unsyncable,
                Lossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::INTENT_PICKER_DISPLAY,
                "intent-picker-auto-display",
                Unsyncable,
                NotLossy,
                Top,
                DESKTOP,
                DontInherit,
            ),
            (
                ContentSettingsType::SERIAL_CHOOSER_DATA,
                "serial-chooser-data",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::HID_CHOOSER_DATA,
                "hid-chooser-data",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::BLUETOOTH_CHOOSER_DATA,
                "bluetooth-chooser-data",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::SAFE_BROWSING_URL_CHECK_DATA,
                "safe-browsing-url-check-data",
                Unsyncable,
                Lossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::PERMISSION_AUTOREVOCATION_DATA,
                "permission-autorevocation-data",
                Unsyncable,
                NotLossy,
                ReqOrigin,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::FILE_SYSTEM_ACCESS_CHOOSER_DATA,
                "file-system-access-chooser-data",
                Unsyncable,
                NotLossy,
                Top,
                DESKTOP,
                DontInherit,
            ),
            (
                ContentSettingsType::FILE_SYSTEM_LAST_PICKED_DIRECTORY,
                "file-system-last-picked-directory",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::FEDERATED_IDENTITY_SHARING,
                "fedcm-share",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::HTTP_ALLOWED,
                "http-allowed",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::HTTPS_ENFORCED,
                "https-enforced",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                Inherit,
            ),
            (
                ContentSettingsType::FORMFILL_METADATA,
                "formfill-metadata",
                Unsyncable,
                Lossy,
                Generic,
                ALL_PLATFORMS,
                Inherit,
            ),
            (
                ContentSettingsType::NOTIFICATION_INTERACTIONS,
                "notification-interactions",
                Unsyncable,
                Lossy,
                ReqOrigin,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::NOTIFICATION_PERMISSION_REVIEW,
                "notification-permission-review",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_SIGNIN_STATUS,
                "fedcm-idp-signin",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::REVOKED_UNUSED_SITE_PERMISSIONS,
                "unused-site-permissions",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::FEDERATED_IDENTITY_IDENTITY_PROVIDER_REGISTRATION,
                "fedcm-idp-registration",
                Unsyncable,
                NotLossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::COOKIE_CONTROLS_METADATA,
                "cookie-controls-metadata",
                Unsyncable,
                Lossy,
                ReqSite,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::SMART_CARD_DATA,
                "smart-card-data",
                Unsyncable,
                NotLossy,
                Top,
                PLATFORM_CHROMEOS,
                DontInherit,
            ),
            (
                ContentSettingsType::REVOKED_ABUSIVE_NOTIFICATION_PERMISSIONS,
                "abusive-notification-permissions",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::ARE_SUSPICIOUS_NOTIFICATIONS_ALLOWLISTED_BY_USER,
                "are-suspicious-notifications-allowlisted-by-user",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::REVOKED_DISRUPTIVE_NOTIFICATION_PERMISSIONS,
                "disruptive-notification-permissions",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::ON_DEVICE_SPEECH_RECOGNITION_LANGUAGES_DOWNLOADED,
                "ondevice-languages-downloaded",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::INITIALIZED_TRANSLATIONS,
                "initialized-translations",
                Unsyncable,
                NotLossy,
                Top,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::SUSPICIOUS_NOTIFICATION_IDS,
                "suspicious-notification-ids",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::PERMISSION_ACTIONS_HISTORY,
                "permission-actions-history",
                Unsyncable,
                NotLossy,
                ReqOrigin,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::SUSPICIOUS_NOTIFICATION_SHOW_ORIGINAL,
                "suspicious-notification-show-original",
                Unsyncable,
                NotLossy,
                Generic,
                desktop_android,
                DontInherit,
            ),
            (
                ContentSettingsType::SUSPICIOUS_SITE_WARNING_DATA,
                "suspicious-site-warning-data",
                Unsyncable,
                Lossy,
                Generic,
                ALL_PLATFORMS,
                DontInherit,
            ),
            (
                ContentSettingsType::WEBAUTHN_AMBIENT_SIGNIN_DATA,
                "webauthn-ambient-signin-data",
                Unsyncable,
                Lossy,
                ReqSite,
                DESKTOP,
                DontInherit,
            ),
        ];
        for &(type_, name, sync, lossy, scoping, platforms, incognito) in table {
            self.register(
                type_,
                name,
                Value::Null,
                sync,
                lossy,
                scoping,
                platforms,
                incognito,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> WebsiteSettingsRegistry {
        WebsiteSettingsRegistry::new()
    }

    #[test]
    fn get() {
        let registry = registry();
        // ContentSettingsType::AUTO_SELECT_CERTIFICATE should be registered.
        let Some(info) = registry.get(ContentSettingsType::AUTO_SELECT_CERTIFICATE) else {
            panic!("auto-select-certificate is not registered");
        };
        assert_eq!(info.type_(), ContentSettingsType::AUTO_SELECT_CERTIFICATE);
        assert_eq!(info.name(), "auto-select-certificate");
    }

    #[test]
    fn get_by_name() {
        let mut registry = registry();
        // Random string shouldn't be registered.
        assert!(registry.get_by_name("abc").is_none());

        // "auto-select-certificate" should be registered.
        let Some(info) = registry.get_by_name("auto-select-certificate") else {
            panic!("auto-select-certificate is not registered by name");
        };
        assert_eq!(info.type_(), ContentSettingsType::AUTO_SELECT_CERTIFICATE);
        assert_eq!(info.name(), "auto-select-certificate");
        assert_eq!(
            registry.get(ContentSettingsType::AUTO_SELECT_CERTIFICATE),
            Some(info)
        );

        // Register a new setting. The C++ type 10 is MEDIASTREAM_CAMERA.
        let test_type = ContentSettingsType::MEDIASTREAM_CAMERA;
        registry.register(
            test_type,
            "test",
            Value::Null,
            SyncStatus::Unsyncable,
            LossyStatus::Lossy,
            ScopingType::TopOriginOnlyScope,
            ALL_PLATFORMS,
            IncognitoBehavior::InheritInIncognito,
        );
        let Some(info) = registry.get_by_name("test") else {
            panic!("test is not registered by name");
        };
        assert_eq!(info.type_(), test_type);
        assert_eq!(info.name(), "test");
        assert_eq!(registry.get(test_type), Some(info));
    }

    #[test]
    fn get_platform_dependent() {
        let registry = registry();
        // App banner should be registered on the desktop build.
        assert!(registry.get(ContentSettingsType::APP_BANNER).is_some());
        // Auto select certificate is registered on all platforms.
        assert!(registry
            .get(ContentSettingsType::AUTO_SELECT_CERTIFICATE)
            .is_some());
    }

    #[test]
    fn properties() {
        let mut registry = registry();
        // "auto-select-certificate" should be registered.
        let Some(info) = registry.get(ContentSettingsType::AUTO_SELECT_CERTIFICATE) else {
            panic!("auto-select-certificate is not registered");
        };
        assert_eq!(
            info.pref_name(),
            "profile.content_settings.exceptions.auto_select_certificate"
        );
        assert_eq!(
            info.default_value_pref_name(),
            "profile.default_content_setting_values.auto_select_certificate"
        );
        assert_eq!(info.initial_default_value(), &Value::Null);
        assert_eq!(info.get_pref_registration_flags(), NO_REGISTRATION_FLAGS);

        // Register a new setting.
        let test_type = ContentSettingsType::MEDIASTREAM_CAMERA;
        registry.register(
            test_type,
            "test",
            Value::Int(999),
            SyncStatus::Syncable,
            LossyStatus::Lossy,
            ScopingType::TopOriginOnlyScope,
            ALL_PLATFORMS,
            IncognitoBehavior::InheritInIncognito,
        );
        let Some(info) = registry.get(test_type) else {
            panic!("test is not registered");
        };
        assert_eq!(info.pref_name(), "profile.content_settings.exceptions.test");
        assert_eq!(
            info.default_value_pref_name(),
            "profile.default_content_setting_values.test"
        );
        assert_eq!(info.initial_default_value(), &Value::Int(999));
        assert_eq!(
            info.get_pref_registration_flags(),
            LOSSY_PREF | SYNCABLE_PREF
        );
        assert_eq!(info.scoping_type(), ScopingType::TopOriginOnlyScope);
        assert_eq!(
            info.incognito_behavior(),
            IncognitoBehavior::InheritInIncognito
        );
    }

    #[test]
    fn iteration() {
        let mut registry = registry();
        let test_type = ContentSettingsType::MEDIASTREAM_CAMERA;
        registry.register(
            test_type,
            "test",
            Value::Int(999),
            SyncStatus::Syncable,
            LossyStatus::Lossy,
            ScopingType::TopOriginOnlyScope,
            ALL_PLATFORMS,
            IncognitoBehavior::InheritInIncognito,
        );
        let mut found = false;
        for info in registry.iter() {
            assert_eq!(registry.get(info.type_()), Some(info));
            if info.type_() == test_type {
                assert!(!found);
                found = true;
            }
        }
        assert!(found);
    }
}
