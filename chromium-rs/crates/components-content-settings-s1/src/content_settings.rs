// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings.h` and
//! `content_settings.cc`.
//!
//! `content_settings_rules.h` is not ported. `RuleEntry`, which `SettingInfo`
//! reads, is a stand-in with only the fields that the port uses.

use std::fmt;

use chromium_base::time::Clock;
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use url_s2::gurl::GURL;

use crate::content_settings_pattern::ContentSettingsPattern;

/// Different settings that can be assigned for a particular content type. They
/// are given to the user on a global and per-origin basis.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentSetting {
    /// The default setting of the content type.
    Default = 0,
    /// The content is allowed.
    Allow = 1,
    /// The content is blocked.
    Block = 2,
    /// The user is asked.
    Ask = 3,
    /// The content is allowed for the session only.
    SessionOnly = 4,
    /// The number of settings.
    NumSettings = 5,
}

impl fmt::Display for ContentSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// Commonly used setting values for options of permission settings. Do not
/// modify this enum. If different/additional states are required, the
/// permission should define its own enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionOption {
    /// The permission is allowed.
    Allowed = 1,
    /// The permission is denied.
    Denied = 2,
    /// The user is asked.
    Ask = 3,
}

impl PermissionOption {
    /// `kMinValue`.
    pub const MIN_VALUE: PermissionOption = PermissionOption::Allowed;
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionOption = PermissionOption::Ask;
}

/// Returns true if `setting` is one of the permission options.
pub fn is_valid_permission_option(setting: PermissionOption) -> bool {
    setting >= PermissionOption::MIN_VALUE && setting <= PermissionOption::MAX_VALUE
}

/// The setting of geolocation, approximate and precise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GeolocationSetting {
    /// The approximate location setting.
    pub approximate: PermissionOption,
    /// The precise location setting.
    pub precise: PermissionOption,
}

impl Default for GeolocationSetting {
    fn default() -> Self {
        GeolocationSetting {
            approximate: PermissionOption::Ask,
            precise: PermissionOption::Ask,
        }
    }
}

impl fmt::Display for GeolocationSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GeolocationSetting{{approximate: {}, precise: {}}}",
            self.approximate as i32, self.precise as i32
        )
    }
}

/// A permission setting: a content setting, or the geolocation setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionSetting {
    /// A content setting.
    Content(ContentSetting),
    /// The geolocation setting.
    Geolocation(GeolocationSetting),
}

impl fmt::Display for PermissionSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PermissionSetting::Content(setting) => write!(f, "{setting}"),
            PermissionSetting::Geolocation(setting) => write!(f, "{setting}"),
        }
    }
}

/// Formats an optional permission setting, `<empty setting>` if there is none.
pub fn format_optional_permission_setting(setting: Option<&PermissionSetting>) -> String {
    match setting {
        None => "<empty setting>".to_string(),
        Some(setting) => setting.to_string(),
    }
}

/// Range-checked conversion of an int to a `ContentSetting`, for use when
/// reading prefs off disk.
pub fn int_to_content_setting(content_setting: i32) -> ContentSetting {
    match content_setting {
        1 => ContentSetting::Allow,
        2 => ContentSetting::Block,
        3 => ContentSetting::Ask,
        4 => ContentSetting::SessionOnly,
        _ => ContentSetting::Default,
    }
}

/// A rule of a content settings map, with the patterns and the value.
#[derive(Clone, Debug, PartialEq)]
pub struct ContentSettingPatternSource {
    /// The primary pattern of the rule.
    pub primary_pattern: ContentSettingsPattern,
    /// The secondary pattern of the rule.
    pub secondary_pattern: ContentSettingsPattern,
    /// The setting value.
    pub setting_value: Value,
    /// The metadata of the rule.
    pub metadata: RuleMetaData,
    /// The provider that holds the rule.
    pub source: ProviderType,
    /// True if the rule is for incognito.
    pub incognito: bool,
}

impl ContentSettingPatternSource {
    /// Creates a rule from its parts.
    pub fn new(
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        setting_value: Value,
        source: ProviderType,
        incognito: bool,
        metadata: RuleMetaData,
    ) -> Self {
        ContentSettingPatternSource {
            primary_pattern: primary_pattern.clone(),
            secondary_pattern: secondary_pattern.clone(),
            setting_value,
            metadata,
            source,
            incognito,
        }
    }

    /// Returns the content setting of the value.
    pub fn get_content_setting(&self) -> ContentSetting {
        crate::content_settings_utils::value_to_content_setting(&self.setting_value)
    }

    /// True if the rule has an expiration that is in the past, as of the time
    /// of `clock`. The C++ reads the global clock.
    pub fn is_expired(&self, clock: &dyn Clock) -> bool {
        let expiration = self.metadata.expiration();
        !expiration.is_null() && expiration < clock.now()
    }
}

impl Default for ContentSettingPatternSource {
    fn default() -> Self {
        ContentSettingPatternSource {
            primary_pattern: ContentSettingsPattern::new(),
            secondary_pattern: ContentSettingsPattern::new(),
            setting_value: Value::Null,
            metadata: RuleMetaData::default(),
            source: ProviderType::kNone,
            incognito: false,
        }
    }
}

impl fmt::Display for ContentSettingPatternSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[({}, {}) source={} value={}]",
            self.primary_pattern,
            self.secondary_pattern,
            self.source as i32,
            self.setting_value.to_json()
        )
    }
}

/// The rules of one content settings type.
pub type ContentSettingsForOneType = Vec<ContentSettingPatternSource>;

/// The rules of the content settings that the renderer needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RendererContentSettingRules {
    /// The rules for mixed content.
    pub mixed_content_rules: ContentSettingsForOneType,
}

impl RendererContentSettingRules {
    /// Returns true if `content_type` is a type that is contained in this
    /// class. Any new type added below must also update this method.
    pub fn is_renderer_content_setting(content_type: ContentSettingsType) -> bool {
        content_type == ContentSettingsType::IMAGES
            || content_type == ContentSettingsType::JAVASCRIPT
            || content_type == ContentSettingsType::POPUPS
            || content_type == ContentSettingsType::MIXEDSCRIPT
            || content_type == ContentSettingsType::AUTO_DARK_WEB_CONTENT
    }

    /// Filters all the rules by matching the primary pattern with
    /// `outermost_main_frame_url`. Any new type added below that needs to match
    /// the primary pattern with the outermost main frame's url should also
    /// update this method.
    pub fn filter_rules_by_outermost_main_frame_url(&mut self, outermost_main_frame_url: &GURL) {
        filter_rules_for_type(&mut self.mixed_content_rules, outermost_main_frame_url);
    }
}

/// Removes the rules whose primary pattern does not match `primary_url`.
fn filter_rules_for_type(settings: &mut ContentSettingsForOneType, primary_url: &GURL) {
    settings.retain(|source| source.primary_pattern.matches(primary_url));
    // We should have at least one rule remaining (the default rule).
    debug_assert!(!settings.is_empty());
}

/// Enum containing the various source for content settings. Settings can be set
/// by policy, extension, the user or by the custodian of a supervised user.
/// Certain (internal) origins are allowlisted. For these origins the source is
/// `SettingSource::AllowList`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingSource {
    /// No source.
    #[default]
    None,
    /// Set by policy.
    Policy,
    /// Set by an extension.
    Extension,
    /// Set by the user.
    User,
    /// Set by the allowlist of internal origins.
    AllowList,
    /// Set by the custodian of a supervised user.
    Supervised,
    /// Set by an installed web app.
    InstalledWebApp,
    /// Set by the OS JavaScript optimizer.
    OsJavascriptOptimizer,
    /// Set by a test.
    Test,
}

/// `SettingInfo` provides meta data for content setting values. `source`
/// contains the source of a value. `primary_pattern` and `secondary_pattern`
/// contains the patterns of the applying rule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingInfo {
    /// The source of the value.
    pub source: SettingSource,
    /// The primary pattern of the applying rule.
    pub primary_pattern: ContentSettingsPattern,
    /// The secondary pattern of the applying rule.
    pub secondary_pattern: ContentSettingsPattern,
    /// The metadata of the applying rule.
    pub metadata: RuleMetaData,
}

impl SettingInfo {
    /// Sets the patterns and the metadata from a rule entry.
    pub fn set_attributes_from_rule_entry(&mut self, rule_entry: &RuleEntry) {
        self.primary_pattern = rule_entry.first.primary_pattern.clone();
        self.secondary_pattern = rule_entry.first.secondary_pattern.clone();
        self.metadata = rule_entry.second.metadata.clone();
    }

    /// Sets the patterns and the metadata from a content setting rule.
    pub fn set_attributes_from_pattern_source(
        &mut self,
        content_setting: &ContentSettingPatternSource,
    ) {
        self.primary_pattern = content_setting.primary_pattern.clone();
        self.secondary_pattern = content_setting.secondary_pattern.clone();
        self.metadata = content_setting.metadata.clone();
    }
}

/// The key of a rule: its two patterns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleKey {
    /// The primary pattern.
    pub primary_pattern: ContentSettingsPattern,
    /// The secondary pattern.
    pub secondary_pattern: ContentSettingsPattern,
}

/// The value of a rule, with the parts that `SettingInfo` reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleValue {
    /// The metadata of the rule.
    pub metadata: RuleMetaData,
}

/// The `content_settings::RuleEntry` of `content_settings_rules.h`, which is
/// not ported. It holds the key and the value of a rule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleEntry {
    /// The key of the rule.
    pub first: RuleKey,
    /// The value of the rule.
    pub second: RuleValue,
}

/// Returns the `SettingSource` that is associated with `provider_type`.
pub const fn get_setting_source_from_provider_type(provider_type: ProviderType) -> SettingSource {
    match provider_type {
        ProviderType::kWebuiAllowlistProvider | ProviderType::kComponentExtensionProvider => {
            SettingSource::AllowList
        }
        ProviderType::kPolicyProvider => SettingSource::Policy,
        ProviderType::kSupervisedProvider => SettingSource::Supervised,
        ProviderType::kCustomExtensionProvider
        | ProviderType::kExtensionInstallTimePermissionProvider => SettingSource::Extension,
        ProviderType::kInstalledWebappProvider => SettingSource::InstalledWebApp,
        ProviderType::kJavascriptOptimizerAndroidProvider => SettingSource::OsJavascriptOptimizer,
        ProviderType::kNotificationAndroidProvider
        | ProviderType::kOneTimePermissionProvider
        | ProviderType::kPrefProvider
        | ProviderType::kDefaultProvider => SettingSource::User,
        ProviderType::kProviderForTests | ProviderType::kOtherProviderForTests => {
            SettingSource::Test
        }
        ProviderType::kNone => SettingSource::None,
    }
}
