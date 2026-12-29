// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_info.{h,cc}`: the information about one content
//! setting, and the delegate that its permission information calls.
//!
//! This is a private module. The C++ delegate keeps a back pointer to the
//! `ContentSettingsInfo` that owns it. Here the delegate holds a copy of the
//! values it reads, which never change after the registration: the type, the
//! initial default setting, the valid settings and the incognito behaviour.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings::{ContentSetting, PermissionSetting};
use components_content_settings_s1::content_settings_utils::{
    content_setting_to_value, parse_content_setting_value, value_to_content_setting,
};

use crate::permission_settings::{
    is_more_permissive_content_setting, PermissionSettingsDelegate, PermissionSettingsInfo,
};
use crate::website_settings::WebsiteSettingsInfo;

/// `ContentSettingsInfo::IncognitoBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncognitoBehavior {
    /// The setting is inherited from the regular profile as it is.
    InheritInIncognito,
    /// The setting is inherited when it is less permissive than the initial
    /// default setting.
    InheritIfLessPermissive,
    /// The setting is not inherited, and the initial default setting is used.
    DontInheritInIncognito,
}

/// The values of a content setting that its delegate and its info both read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentSettingsInfoCore {
    type_: ContentSettingsType,
    initial_default_setting: ContentSetting,
    valid_settings: BTreeSet<ContentSetting>,
    incognito_behavior: IncognitoBehavior,
}

impl ContentSettingsInfoCore {
    /// Takes the initial default setting from the website setting's initial
    /// default value, as the C++ `GetInitialDefaultSetting` does.
    pub fn new(
        type_: ContentSettingsType,
        website_initial_default_value: &Value,
        valid_settings: &[ContentSetting],
        incognito_behavior: IncognitoBehavior,
    ) -> Self {
        Self {
            type_,
            initial_default_setting: value_to_content_setting(website_initial_default_value),
            valid_settings: valid_settings.iter().copied().collect(),
            incognito_behavior,
        }
    }

    /// `ContentSettingsInfo::GetInitialDefaultSetting`.
    pub fn get_initial_default_setting(&self) -> ContentSetting {
        self.initial_default_setting
    }

    /// `ContentSettingsInfo::IsSettingValid`.
    pub fn is_setting_valid(&self, setting: ContentSetting) -> bool {
        self.valid_settings.contains(&setting)
    }

    /// `ContentSettingsInfo::IsDefaultSettingValid`: the camera, microphone and
    /// file system guards cannot be allowed by default.
    pub fn is_default_setting_valid(&self, setting: ContentSetting) -> bool {
        let type_ = self.type_;
        if (type_ == ContentSettingsType::MEDIASTREAM_CAMERA
            || type_ == ContentSettingsType::MEDIASTREAM_MIC)
            && setting == ContentSetting::Allow
        {
            return false;
        }
        if (type_ == ContentSettingsType::FILE_SYSTEM_WRITE_GUARD
            || type_ == ContentSettingsType::FILE_SYSTEM_READ_GUARD)
            && setting == ContentSetting::Allow
        {
            return false;
        }
        self.valid_settings.contains(&setting)
    }
}

/// `content_settings::ContentSettingsInfo`.
pub struct ContentSettingsInfo {
    permission_settings_info: Rc<PermissionSettingsInfo>,
    core: ContentSettingsInfoCore,
    third_party_cookie_allowed_secondary_schemes: Vec<String>,
}

impl ContentSettingsInfo {
    /// The constructor. The delegate of `permission_settings_info` must have
    /// been made from the same `core`.
    pub fn new(
        permission_settings_info: Rc<PermissionSettingsInfo>,
        core: ContentSettingsInfoCore,
    ) -> Self {
        Self {
            permission_settings_info,
            core,
            third_party_cookie_allowed_secondary_schemes: Vec::new(),
        }
    }

    pub fn permission_settings_info(&self) -> &PermissionSettingsInfo {
        &self.permission_settings_info
    }

    pub fn website_settings_info(&self) -> &WebsiteSettingsInfo {
        self.permission_settings_info.website_settings_info()
    }

    pub fn set_third_party_cookie_allowed_secondary_schemes(
        &mut self,
        allowed_schemes: Vec<String>,
    ) {
        self.third_party_cookie_allowed_secondary_schemes = allowed_schemes;
    }

    pub fn third_party_cookie_allowed_secondary_schemes(&self) -> &[String] {
        &self.third_party_cookie_allowed_secondary_schemes
    }

    /// `ContentSettingsInfo::GetInitialDefaultSetting`.
    pub fn get_initial_default_setting(&self) -> ContentSetting {
        self.core.get_initial_default_setting()
    }

    /// `ContentSettingsInfo::IsSettingValid`.
    pub fn is_setting_valid(&self, setting: ContentSetting) -> bool {
        self.core.is_setting_valid(setting)
    }

    /// `ContentSettingsInfo::IsDefaultSettingValid`.
    pub fn is_default_setting_valid(&self, setting: ContentSetting) -> bool {
        self.core.is_default_setting_valid(setting)
    }

    pub fn incognito_behavior(&self) -> IncognitoBehavior {
        self.core.incognito_behavior
    }
}

/// `ContentSettingsInfo::Delegate`: the delegate of a content setting's
/// permission information.
#[derive(Clone, Debug)]
pub struct ContentSettingsDelegate {
    core: ContentSettingsInfoCore,
}

impl ContentSettingsDelegate {
    pub fn new(core: ContentSettingsInfoCore) -> Self {
        Self { core }
    }
}

/// The content setting of a `PermissionSetting`. Panics on a geolocation
/// setting, as the C++ `std::get` does.
fn content_of(setting: &PermissionSetting) -> ContentSetting {
    match setting {
        PermissionSetting::Content(content) => *content,
        PermissionSetting::Geolocation(_) => {
            unreachable!("the content setting delegate got a geolocation setting")
        }
    }
}

impl PermissionSettingsDelegate for ContentSettingsDelegate {
    fn is_valid(&self, setting: &PermissionSetting) -> bool {
        self.core.is_setting_valid(content_of(setting))
    }

    fn is_default_setting_valid(&self, setting: &PermissionSetting) -> bool {
        self.core.is_default_setting_valid(content_of(setting))
    }

    fn inherit_in_incognito(&self, setting: &PermissionSetting) -> PermissionSetting {
        let content_setting = content_of(setting);
        let result = match self.core.incognito_behavior {
            IncognitoBehavior::InheritInIncognito => content_setting,
            IncognitoBehavior::DontInheritInIncognito => self.core.get_initial_default_setting(),
            IncognitoBehavior::InheritIfLessPermissive => {
                let initial_setting = self.core.get_initial_default_setting();
                if is_more_permissive_content_setting(content_setting, initial_setting) {
                    initial_setting
                } else {
                    content_setting
                }
            }
        };
        PermissionSetting::Content(result)
    }

    fn is_any_permission_allowed(&self, setting: &PermissionSetting) -> bool {
        let content_setting = content_of(setting);
        content_setting == ContentSetting::Allow || content_setting == ContentSetting::SessionOnly
    }

    fn is_undecided(&self, setting: &PermissionSetting) -> bool {
        let content_setting = content_of(setting);
        debug_assert!(content_setting != ContentSetting::Default);
        content_setting == ContentSetting::Ask
    }

    fn can_track_last_visit(&self) -> bool {
        let type_ = self.core.type_;
        if type_ == ContentSettingsType::NOTIFICATIONS {
            return false;
        }
        if type_ == ContentSettingsType::PROTOCOL_HANDLERS {
            return false;
        }
        self.core.get_initial_default_setting() == ContentSetting::Ask
    }

    fn should_coalesce_ephemeral_state(&self) -> bool {
        false
    }

    fn apply_permission_embargo(&self, setting: &PermissionSetting) -> PermissionSetting {
        if self.core.type_ == ContentSettingsType::FEDERATED_IDENTITY_API {
            return PermissionSetting::Content(ContentSetting::Block);
        }
        if content_of(setting) == ContentSetting::Ask {
            return PermissionSetting::Content(ContentSetting::Block);
        }
        *setting
    }

    fn remove_blocked_permissions_for_ephemeral_grant(
        &self,
        setting: &PermissionSetting,
        new_ephemeral_setting: &PermissionSetting,
    ) -> PermissionSetting {
        if content_of(new_ephemeral_setting) != ContentSetting::Allow {
            return *setting;
        }
        let content_setting = content_of(setting);
        if content_setting == ContentSetting::Block {
            return PermissionSetting::Content(ContentSetting::Ask);
        }
        PermissionSetting::Content(content_setting)
    }

    fn to_permission_setting(&self, setting: ContentSetting) -> PermissionSetting {
        PermissionSetting::Content(setting)
    }

    fn to_value(&self, setting: &PermissionSetting) -> Value {
        content_setting_to_value(content_of(setting))
    }

    fn from_value(&self, value: &Value) -> Option<PermissionSetting> {
        if *value == Value::Null {
            return None;
        }
        parse_content_setting_value(value).map(PermissionSetting::Content)
    }
}
