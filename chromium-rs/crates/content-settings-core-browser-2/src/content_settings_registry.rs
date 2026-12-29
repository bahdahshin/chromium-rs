// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_registry.{h,cc}`: the registry of the
//! [`ContentSettingsInfo`] of every content setting of the platform.
//!
//! The C++ registry is a set of singletons that are read from any thread. The
//! port is a value: [`ContentSettingsRegistry::new`] registers the settings
//! into the website and permission registries that it owns. The sensor
//! features are read from the `FeatureList` that the caller gives.
//!
//! The platform is the Linux side, with the `USE_BLINK` branches included.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings::ContentSetting;
use components_content_settings_s1::content_settings_utils::content_setting_to_value;
use services_webnn_s1::device_features::{
    SENSORS_ALLOW_ASK_BLOCK_PERMISSION_MODEL, SENSORS_ASK_BY_DEFAULT,
};

use crate::content_settings_info::{
    ContentSettingsDelegate, ContentSettingsInfo, ContentSettingsInfoCore,
    IncognitoBehavior as ContentIncognito,
};
use crate::permission_settings::{OriginRestriction, PermissionSettingsRegistry};
use crate::website_settings::{
    ScopingType, SyncStatus, WebsiteSettingsRegistry, ALL_PLATFORMS, DESKTOP, PLATFORM_ANDROID,
    PLATFORM_CHROMEOS, PLATFORM_IOS, PLATFORM_WINDOWS,
};

/// `kChromeUIScheme`.
const CHROME_UI_SCHEME: &str = "chrome";
/// `kChromeDevToolsScheme`.
const CHROME_DEV_TOOLS_SCHEME: &str = "devtools";
/// `kExtensionScheme`.
const EXTENSION_SCHEME: &str = "chrome-extension";
/// `kChromeUIUntrustedScheme`.
const CHROME_UI_UNTRUSTED_SCHEME: &str = "chrome-untrusted";

/// One registration of the table of `ContentSettingsRegistry::Init`.
struct Row {
    type_: ContentSettingsType,
    name: &'static str,
    initial_default_value: ContentSetting,
    sync_status: SyncStatus,
    allowlisted_primary_schemes: &'static [&'static str],
    valid_settings: &'static [ContentSetting],
    scoping_type: ScopingType,
    platforms: u32,
    incognito_behavior: ContentIncognito,
    origin_restriction: OriginRestriction,
}

thread_local! {
    /// The registry of the thread that `ContentSettingsRegistry::get_instance`
    /// returns.
    static INSTANCE: Rc<ContentSettingsRegistry> =
        Rc::new(ContentSettingsRegistry::new(&FeatureList::default()));
}

/// `content_settings::ContentSettingsRegistry`.
pub struct ContentSettingsRegistry {
    content_settings_info: BTreeMap<ContentSettingsType, ContentSettingsInfo>,
    permission_settings_registry: PermissionSettingsRegistry,
    website_settings_registry: WebsiteSettingsRegistry,
}

impl Default for ContentSettingsRegistry {
    /// The default constructor. It uses the default feature list, as
    /// [`ContentSettingsRegistry::get_instance`] does.
    fn default() -> Self {
        Self::new(&FeatureList::default())
    }
}

impl ContentSettingsRegistry {
    /// The constructor. The website settings registry is made first, then the
    /// permission settings registry, as the C++ constructor does, and then the
    /// content settings are registered.
    pub fn new(features: &FeatureList) -> Self {
        let mut website_settings_registry = WebsiteSettingsRegistry::new();
        let permission_settings_registry =
            PermissionSettingsRegistry::new(&mut website_settings_registry);
        let mut registry = Self {
            content_settings_info: BTreeMap::new(),
            permission_settings_registry,
            website_settings_registry,
        };
        registry.init(features);
        registry
    }

    /// `ContentSettingsRegistry::GetInstance`: the registry of this thread. It
    /// is made once, with the default feature list, which has no overrides.
    /// The C++ singleton reads the global feature list. Chromium-base has no
    /// accessor for it, so the feature list is fixed here.
    pub fn get_instance() -> Rc<ContentSettingsRegistry> {
        INSTANCE.with(Rc::clone)
    }

    /// `ContentSettingsRegistry::ResetForTest`.
    pub fn reset_for_test(&mut self, features: &FeatureList) {
        self.content_settings_info.clear();
        self.permission_settings_registry
            .reset_for_testing(&mut self.website_settings_registry);
        self.init(features);
    }

    /// `ContentSettingsRegistry::Get`.
    pub fn get(&self, type_: ContentSettingsType) -> Option<&ContentSettingsInfo> {
        self.content_settings_info.get(&type_)
    }

    /// `ContentSettingsRegistry::website_settings_registry` in the C++ is the
    /// pointer that the registry keeps. It is read-only here.
    pub fn website_settings_registry(&self) -> &WebsiteSettingsRegistry {
        &self.website_settings_registry
    }

    /// The permission settings registry, which the C++ keeps as a pointer.
    pub fn permission_settings_registry(&self) -> &PermissionSettingsRegistry {
        &self.permission_settings_registry
    }

    /// The content settings, in the order of their types.
    pub fn iter(&self) -> impl Iterator<Item = &ContentSettingsInfo> {
        self.content_settings_info.values()
    }

    /// `ContentSettingsRegistry::Init`: the table of content settings.
    fn init(&mut self, features: &FeatureList) {
        use ContentIncognito::{
            DontInheritInIncognito as DontIn, InheritIfLessPermissive as IfLess,
            InheritInIncognito as In,
        };
        use ContentSetting::{Allow, Ask, Block, Default as NoSetting, SessionOnly};
        use OriginRestriction::{
            ExceptionsOnSecureAndInsecureOrigins as SecInsec,
            ExceptionsOnSecureOriginsOnly as SecOnly,
        };
        use ScopingType::{
            GenericSingleOriginScope as Generic, RequestingAndTopSchemefulSiteScope as ReqTopSite,
            RequestingOriginOnlyScope as ReqOrigin,
            RequestingOriginWithTopOriginExceptionsScope as ReqTopOrigin,
            RequestingSchemefulSiteOnlyScope as ReqSite, TopOriginOnlyScope as Top,
        };
        use SyncStatus::{Syncable, Unsyncable};

        // USE_BLINK is set on a desktop build.
        let desktop_android = DESKTOP | PLATFORM_ANDROID;
        let desktop_android_ios = DESKTOP | PLATFORM_ANDROID | PLATFORM_IOS;
        let android_ios = PLATFORM_ANDROID | PLATFORM_IOS;

        // The sensors start as ASK only when both features are on.
        let sensors_initial_default = if features
            .is_enabled(&SENSORS_ALLOW_ASK_BLOCK_PERMISSION_MODEL)
            && features.is_enabled(&SENSORS_ASK_BY_DEFAULT)
        {
            Ask
        } else {
            Allow
        };

        // The schemes of the image and JavaScript settings.
        const UI_SCHEMES: &[&str] = &[
            CHROME_UI_SCHEME,
            CHROME_DEV_TOOLS_SCHEME,
            EXTENSION_SCHEME,
            CHROME_UI_UNTRUSTED_SCHEME,
        ];
        const NO_SCHEMES: &[&str] = &[];
        const ALLOW_BLOCK: &[ContentSetting] = &[Allow, Block];
        const ALLOW_BLOCK_ASK: &[ContentSetting] = &[Allow, Block, Ask];
        const ALLOW_ASK_BLOCK: &[ContentSetting] = &[Allow, Ask, Block];
        const ASK_BLOCK: &[ContentSetting] = &[Ask, Block];

        let rows = [
            Row {
                type_: ContentSettingsType::COOKIES,
                name: "cookies",
                initial_default_value: Allow,
                sync_status: Syncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME, CHROME_DEV_TOOLS_SCHEME],
                valid_settings: &[Allow, Block, SessionOnly],
                scoping_type: ReqTopOrigin,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::IMAGES,
                name: "images",
                initial_default_value: Allow,
                sync_status: Syncable,
                allowlisted_primary_schemes: UI_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::JAVASCRIPT,
                name: "javascript",
                initial_default_value: Allow,
                sync_status: Syncable,
                allowlisted_primary_schemes: UI_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android_ios,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::ALL_SCREEN_CAPTURE,
                name: "access-to-get-all-screens-media-in-session",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqOrigin,
                platforms: ALL_PLATFORMS,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::POPUPS,
                name: "popups",
                initial_default_value: Block,
                sync_status: Syncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME, EXTENSION_SCHEME],
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::GEOLOCATION,
                name: "geolocation",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android_ios,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::NOTIFICATIONS,
                name: "notifications",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: ReqOrigin,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::MEDIASTREAM_MIC,
                name: "media-stream-mic",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME],
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android_ios,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::MEDIASTREAM_CAMERA,
                name: "media-stream-camera",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME],
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android_ios,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::AUTOMATIC_DOWNLOADS,
                name: "automatic-downloads",
                initial_default_value: Ask,
                sync_status: Syncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME, EXTENSION_SCHEME],
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: ReqOrigin,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::MIDI_SYSEX,
                name: "midi-sysex",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            // Not Android, so the valid settings are ALLOW and BLOCK.
            Row {
                type_: ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER,
                name: "protected-media-identifier",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: PLATFORM_ANDROID | PLATFORM_CHROMEOS | PLATFORM_WINDOWS,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::PERSISTENT_STORAGE,
                name: "durable-storage",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::BACKGROUND_SYNC,
                name: "background-sync",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::AUTOPLAY,
                name: "autoplay",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::SOUND,
                name: "sound",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::ADS,
                name: "subresource-filter",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android_ios,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::LEGACY_COOKIE_ACCESS,
                name: "legacy-cookie-access",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqOrigin,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::LEGACY_COOKIE_SCOPE,
                name: "legacy-cookie-scope",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqSite,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::PROTOCOL_HANDLERS,
                name: "protocol-handler",
                initial_default_value: NoSetting,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: &[],
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::MIXEDSCRIPT,
                name: "mixed-script",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::BLUETOOTH_GUARD,
                name: "bluetooth-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::SENSORS,
                name: "sensors",
                initial_default_value: sensors_initial_default,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::CLIPBOARD_READ_WRITE,
                name: "clipboard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: &[CHROME_UI_SCHEME],
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::PAYMENT_HANDLER,
                name: "payment-handler",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::USB_GUARD,
                name: "usb-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::SERIAL_GUARD,
                name: "serial-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::BLUETOOTH_SCANNING,
                name: "bluetooth-scanning",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::HID_GUARD,
                name: "hid-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::FILE_SYSTEM_ACCESS_EXTENDED_PERMISSION,
                name: "file-system-access-extended-permission",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::FILE_SYSTEM_ACCESS_RESTORE_PERMISSION,
                name: "file-system-access-restore-permission",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::FILE_SYSTEM_WRITE_GUARD,
                name: "file-system-write-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::FILE_SYSTEM_READ_GUARD,
                name: "file-system-read-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::NFC,
                name: "nfc-devices",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::VR,
                name: "vr",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::AR,
                name: "ar",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::HAND_TRACKING,
                name: "hand-tracking",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::STORAGE_ACCESS,
                name: "storage-access",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: ReqTopSite,
                platforms: ALL_PLATFORMS,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::CAMERA_PAN_TILT_ZOOM,
                name: "camera-pan-tilt-zoom",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::WINDOW_MANAGEMENT,
                name: "window-placement",
                initial_default_value: Ask,
                sync_status: Syncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::LOCAL_FONTS,
                name: "local-fonts",
                initial_default_value: Ask,
                sync_status: Syncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::IDLE_DETECTION,
                name: "idle-detection",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: ALL_PLATFORMS,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::JAVASCRIPT_JIT,
                name: "javascript-jit",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::JAVASCRIPT_OPTIMIZER,
                name: "javascript-optimizer",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            // On Android the setting depends on a checkbox. The Linux side allows it.
            Row {
                type_: ContentSettingsType::AUTO_DARK_WEB_CONTENT,
                name: "auto-dark-web-content",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: android_ios,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::REQUEST_DESKTOP_SITE,
                name: "request-desktop-site",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: android_ios,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::FEDERATED_IDENTITY_API,
                name: "webid-api",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Generic,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::FEDERATED_IDENTITY_AUTO_REAUTHN_PERMISSION,
                name: "webid-auto-reauthn",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqSite,
                platforms: ALL_PLATFORMS,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::ANTI_ABUSE,
                name: "anti-abuse",
                initial_default_value: Allow,
                sync_status: Syncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::AUTO_PICTURE_IN_PICTURE,
                name: "auto-picture-in-picture",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::CAPTURED_SURFACE_CONTROL,
                name: "captured-surface-control",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::SMART_CARD_GUARD,
                name: "smart-card-guard",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: PLATFORM_CHROMEOS,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::WEB_PRINTING,
                name: "web-printing",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: PLATFORM_CHROMEOS,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::AUTOMATIC_FULLSCREEN,
                name: "automatic-fullscreen",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: ALL_PLATFORMS,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::SPEAKER_SELECTION,
                name: "speaker-selection",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: ALL_PLATFORMS,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::DIRECT_SOCKETS,
                name: "direct-sockets",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::KEYBOARD_LOCK,
                name: "keyboard-lock",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::POINTER_LOCK,
                name: "pointer-lock",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::DISPLAY_MEDIA_SYSTEM_AUDIO,
                name: "display-media-system-audio",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqOrigin,
                platforms: DESKTOP,
                incognito_behavior: DontIn,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::WEB_APP_INSTALLATION,
                name: "web-app-installation",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::CONTROLLED_FRAME,
                name: "controlled-frame",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::LOCAL_NETWORK_ACCESS,
                name: "local-network-access",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::LOCAL_NETWORK,
                name: "local-network",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::LOOPBACK_NETWORK,
                name: "loopback-network",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: desktop_android,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::DEVICE_ATTRIBUTES,
                name: "device-attributes",
                initial_default_value: Allow,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: PLATFORM_CHROMEOS,
                incognito_behavior: In,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::SUB_APPS_WITHOUT_PROMPTS,
                name: "sub-apps-without-prompts",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK_ASK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: DontIn,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::INLINE_CUE_MENU,
                name: "inline-cue-menu",
                initial_default_value: Allow,
                sync_status: Syncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: In,
                origin_restriction: SecInsec,
            },
            Row {
                type_: ContentSettingsType::PUBLIC_KEY_CREDENTIALS_REMOTE_CLIENT_DATA_JSON,
                name: "publickey-credentials-remote-client-data-json",
                initial_default_value: Block,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_BLOCK,
                scoping_type: ReqOrigin,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecOnly,
            },
            Row {
                type_: ContentSettingsType::GPU,
                name: "gpu",
                initial_default_value: Ask,
                sync_status: Unsyncable,
                allowlisted_primary_schemes: NO_SCHEMES,
                valid_settings: ALLOW_ASK_BLOCK,
                scoping_type: Top,
                platforms: DESKTOP,
                incognito_behavior: IfLess,
                origin_restriction: SecInsec,
            },
        ];

        for row in rows {
            self.register(row);
        }
    }

    /// `ContentSettingsRegistry::Register`. Nothing is registered when the
    /// permission settings registry does not use the type on this platform.
    fn register(&mut self, row: Row) {
        let type_ = row.type_;
        // Ensure that nothing has been registered yet for the given type.
        debug_assert!(self.permission_settings_registry.get(type_).is_none());
        debug_assert!(self.website_settings_registry.get(type_).is_none());
        debug_assert!(!self.content_settings_info.contains_key(&type_));

        let core = ContentSettingsInfoCore::new(
            type_,
            &content_setting_to_value(row.initial_default_value),
            row.valid_settings,
            row.incognito_behavior,
        );
        let delegate = Box::new(ContentSettingsDelegate::new(core.clone()));
        let Some(permission_setting_info) = self.permission_settings_registry.register(
            &mut self.website_settings_registry,
            type_,
            row.name,
            components_content_settings_s1::content_settings::PermissionSetting::Content(
                row.initial_default_value,
            ),
            row.sync_status,
            row.allowlisted_primary_schemes,
            row.scoping_type,
            row.platforms,
            row.origin_restriction,
            delegate,
        ) else {
            return;
        };

        let mut info = ContentSettingsInfo::new(permission_setting_info, core);
        if type_ == ContentSettingsType::COOKIES {
            info.set_third_party_cookie_allowed_secondary_schemes(vec![
                CHROME_DEV_TOOLS_SCHEME.to_string(),
                EXTENSION_SCHEME.to_string(),
            ]);
        }
        self.content_settings_info.insert(type_, info);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::content_settings_info::IncognitoBehavior;
    use chromium_base::feature::FeatureList;
    use chromium_base::value::Value;
    use components_autofill_s14::content_settings_uma_constants::content_settings_type_to_histogram_value;
    use components_content_settings_s1::content_settings::PermissionSetting;
    use components_prefs_s2::pref_registry_syncable::SYNCABLE_PREF;

    use super::*;

    fn registry() -> ContentSettingsRegistry {
        ContentSettingsRegistry::new(&FeatureList::default())
    }

    fn strings(values: &[String]) -> Vec<&str> {
        values.iter().map(String::as_str).collect()
    }

    fn schemes(info: &ContentSettingsInfo) -> Vec<&str> {
        strings(
            info.permission_settings_info()
                .allowlisted_primary_schemes(),
        )
    }

    fn content(setting: ContentSetting) -> PermissionSetting {
        PermissionSetting::Content(setting)
    }

    fn expect_info(
        registry: &ContentSettingsRegistry,
        type_: ContentSettingsType,
    ) -> &ContentSettingsInfo {
        let Some(info) = registry.get(type_) else {
            panic!("{type_:?} is not registered");
        };
        info
    }

    #[test]
    fn get_platform_dependent() {
        let registry = registry();
        // USE_BLINK is set on the desktop build, so JAVASCRIPT is registered.
        assert!(registry.get(ContentSettingsType::JAVASCRIPT).is_some());
        // The protected media identifier is for Android, ChromeOS and Windows.
        assert!(registry
            .get(ContentSettingsType::PROTECTED_MEDIA_IDENTIFIER)
            .is_none());
        assert!(registry.get(ContentSettingsType::COOKIES).is_some());
    }

    #[test]
    fn properties() {
        let registry = registry();
        let info = expect_info(&registry, ContentSettingsType::COOKIES);
        assert_eq!(schemes(info), ["chrome", "devtools"]);
        assert_eq!(
            strings(info.third_party_cookie_allowed_secondary_schemes()),
            ["devtools", "chrome-extension"]
        );
        assert!(info.is_setting_valid(ContentSetting::SessionOnly));
        assert!(!info.is_setting_valid(ContentSetting::Ask));
        assert_eq!(
            info.incognito_behavior(),
            IncognitoBehavior::InheritInIncognito
        );

        let website_settings_info = info.website_settings_info();
        assert_eq!(website_settings_info.name(), "cookies");
        assert_eq!(
            website_settings_info.pref_name(),
            "profile.content_settings.exceptions.cookies"
        );
        assert_eq!(
            website_settings_info.default_value_pref_name(),
            "profile.default_content_setting_values.cookies"
        );
        assert_eq!(
            website_settings_info.initial_default_value(),
            &Value::Int(ContentSetting::Allow as i32)
        );
        assert_eq!(
            website_settings_info.get_pref_registration_flags(),
            SYNCABLE_PREF
        );
        assert_eq!(
            registry
                .website_settings_registry()
                .get(ContentSettingsType::COOKIES),
            Some(website_settings_info)
        );

        let popups_info = expect_info(&registry, ContentSettingsType::POPUPS);
        assert_eq!(schemes(popups_info), ["chrome", "chrome-extension"]);
        let mic_info = expect_info(&registry, ContentSettingsType::MEDIASTREAM_MIC);
        assert_eq!(schemes(mic_info), ["chrome"]);
        let camera_info = expect_info(&registry, ContentSettingsType::MEDIASTREAM_CAMERA);
        assert_eq!(schemes(camera_info), ["chrome"]);
        let downloads_info = expect_info(&registry, ContentSettingsType::AUTOMATIC_DOWNLOADS);
        assert_eq!(schemes(downloads_info), ["chrome", "chrome-extension"]);
        let clipboard_info = expect_info(&registry, ContentSettingsType::CLIPBOARD_READ_WRITE);
        assert_eq!(schemes(clipboard_info), ["chrome"]);
        let file_system_write_info =
            expect_info(&registry, ContentSettingsType::FILE_SYSTEM_WRITE_GUARD);
        assert!(schemes(file_system_write_info).is_empty());
    }

    #[test]
    fn iteration() {
        let registry = registry();
        let mut cookies_found = false;
        for info in registry.iter() {
            let type_ = info.website_settings_info().type_();
            assert!(registry
                .get(type_)
                .is_some_and(|found| std::ptr::eq(found, info)));
            if type_ == ContentSettingsType::COOKIES {
                assert!(!cookies_found);
                cookies_found = true;
            }
        }
        assert!(cookies_found);
    }

    #[test]
    fn inheritance() {
        let safe_types = [
            ContentSettingsType::POPUPS,
            ContentSettingsType::AUTOMATIC_DOWNLOADS,
            ContentSettingsType::ADS,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            ContentSettingsType::REQUEST_DESKTOP_SITE,
            ContentSettingsType::KEYBOARD_LOCK,
            ContentSettingsType::POINTER_LOCK,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
        ];
        let registry = registry();
        for info in registry.iter() {
            let type_ = info.website_settings_info().type_();
            if info.is_setting_valid(ContentSetting::Allow)
                && info.get_initial_default_setting() == ContentSetting::Allow
            {
                assert_eq!(
                    info.incognito_behavior(),
                    IncognitoBehavior::InheritInIncognito
                );
                continue;
            }
            if info.incognito_behavior() == IncognitoBehavior::InheritInIncognito {
                assert!(safe_types.contains(&type_), "{type_:?} is not a safe type");
            }
        }
    }

    #[test]
    fn is_default_setting_valid() {
        let registry = registry();
        let info = expect_info(&registry, ContentSettingsType::COOKIES);
        assert!(info.is_default_setting_valid(ContentSetting::Allow));
        let info = expect_info(&registry, ContentSettingsType::MEDIASTREAM_MIC);
        assert!(!info.is_default_setting_valid(ContentSetting::Allow));
        let info = expect_info(&registry, ContentSettingsType::MEDIASTREAM_CAMERA);
        assert!(!info.is_default_setting_valid(ContentSetting::Allow));
        let info = expect_info(&registry, ContentSettingsType::FILE_SYSTEM_WRITE_GUARD);
        assert!(!info.is_default_setting_valid(ContentSetting::Allow));
    }

    #[test]
    fn get_initial_default_setting() {
        let registry = registry();
        let notifications = expect_info(&registry, ContentSettingsType::NOTIFICATIONS);
        assert_eq!(
            notifications.get_initial_default_setting(),
            ContentSetting::Ask
        );
        let cookies = expect_info(&registry, ContentSettingsType::COOKIES);
        assert_eq!(cookies.get_initial_default_setting(), ContentSetting::Allow);
        let popups = expect_info(&registry, ContentSettingsType::POPUPS);
        assert_eq!(popups.get_initial_default_setting(), ContentSetting::Block);
        let federated_identity =
            expect_info(&registry, ContentSettingsType::FEDERATED_IDENTITY_API);
        assert_eq!(
            federated_identity.get_initial_default_setting(),
            ContentSetting::Allow
        );
        let federated_identity_auto_reauthn = expect_info(
            &registry,
            ContentSettingsType::FEDERATED_IDENTITY_AUTO_REAUTHN_PERMISSION,
        );
        assert_eq!(
            federated_identity_auto_reauthn.get_initial_default_setting(),
            ContentSetting::Allow
        );
    }

    #[test]
    fn settings_have_a_histogram_mapping() {
        let registry = registry();
        let mut count = 0;
        let mut values = BTreeSet::new();
        for info in registry.website_settings_registry().iter() {
            let Some(value) = content_settings_type_to_histogram_value(info.type_()) else {
                panic!("{:?} has no histogram value", info.type_());
            };
            assert!(value > 0);
            count += 1;
            values.insert(value);
        }
        assert_eq!(count, values.len());
    }

    #[test]
    fn delegate_state_checks() {
        let registry = registry();
        let info = expect_info(&registry, ContentSettingsType::MEDIASTREAM_MIC);
        let delegate = info.permission_settings_info().delegate();
        assert!(!delegate.is_any_permission_allowed(&content(ContentSetting::Ask)));
        assert!(delegate.is_any_permission_allowed(&content(ContentSetting::Allow)));
        assert!(!delegate.is_any_permission_allowed(&content(ContentSetting::Block)));
        assert!(delegate.is_any_permission_allowed(&content(ContentSetting::SessionOnly)));
        assert!(delegate.is_undecided(&content(ContentSetting::Ask)));
        assert!(!delegate.is_undecided(&content(ContentSetting::Allow)));
        assert!(!delegate.is_undecided(&content(ContentSetting::Block)));
        assert!(!delegate.is_undecided(&content(ContentSetting::SessionOnly)));
        assert!(!delegate.is_blocked(&content(ContentSetting::Ask)));
        assert!(!delegate.is_blocked(&content(ContentSetting::Allow)));
        assert!(delegate.is_blocked(&content(ContentSetting::Block)));
        assert!(!delegate.is_blocked(&content(ContentSetting::SessionOnly)));
    }
}
