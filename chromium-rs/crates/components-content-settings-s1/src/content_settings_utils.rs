// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_utils.h`
//! and `content_settings_utils.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_history_s1::content_settings_features::APPROXIMATE_GEOLOCATION_PERMISSION;

use crate::content_settings::{int_to_content_setting, ContentSetting, PermissionOption};
use crate::content_settings_pattern::ContentSettingsPattern;

/// Converts a `Value` to a `ContentSetting`. Returns a result if `value`
/// encodes a valid content setting, `None` otherwise. Note that
/// `ContentSetting::Default` is encoded as a null value, so it is not allowed
/// as an integer value.
pub fn parse_content_setting_value(value: &Value) -> Option<ContentSetting> {
    match value {
        Value::Null => Some(ContentSetting::Default),
        Value::Int(number) => {
            let setting = int_to_content_setting(*number);
            if setting == ContentSetting::Default {
                None
            } else {
                Some(setting)
            }
        }
        _ => None,
    }
}

/// Converts `value` to a `ContentSetting`. The value must encode a valid
/// content setting, otherwise the result is `ContentSetting::Default`.
pub fn value_to_content_setting(value: &Value) -> ContentSetting {
    let setting = parse_content_setting_value(value);
    debug_assert!(setting.is_some(), "{}", value.to_json());
    setting.unwrap_or(ContentSetting::Default)
}

/// Returns a `Value` representation of `setting` if `setting` is a valid
/// content setting. Otherwise, returns a null value.
pub fn content_setting_to_value(setting: ContentSetting) -> Value {
    if setting <= ContentSetting::Default || setting >= ContentSetting::NumSettings {
        return Value::Null;
    }
    Value::Int(setting as i32)
}

/// Adaptor for converting from the new way of `Value` to the old one. Like
/// `Value::to_unique_ptr_value` but converts none-type values to `None`.
pub fn to_nullable_unique_ptr_value(value: Value) -> Option<Box<Value>> {
    if value == Value::Null {
        return None;
    }
    Some(Box::new(value))
}

/// Adaptor for converting from the old way of `Value` to the new one. Like
/// `Value::from_unique_ptr_value` but converts `None` to a none-type value.
pub fn from_nullable_unique_ptr_value(value: Option<Box<Value>>) -> Value {
    match value {
        None => Value::Null,
        Some(value) => *value,
    }
}

/// Whether `primary_pattern` and `secondary_pattern` pair applies to a single
/// origin.
pub fn pattern_applies_to_single_origin(
    primary_pattern: &ContentSettingsPattern,
    secondary_pattern: &ContentSettingsPattern,
) -> bool {
    // Default settings and other patterns apply to multiple origins.
    if !primary_pattern.matches_single_origin() {
        return false;
    }
    // Embedded content settings only match when |url| is embedded in another
    // origin, so ignore non-wildcard secondary patterns.
    if *secondary_pattern != ContentSettingsPattern::wildcard() {
        return false;
    }
    true
}

/// Converts a `PermissionOption` to a `ContentSetting`.
pub fn to_content_setting(option: PermissionOption) -> ContentSetting {
    match option {
        PermissionOption::Allowed => ContentSetting::Allow,
        PermissionOption::Denied => ContentSetting::Block,
        PermissionOption::Ask => ContentSetting::Ask,
    }
}

/// Converts a `ContentSetting` to a `PermissionOption`. The C++ has
/// `NOTREACHED` for the other settings. This port returns `PermissionOption::Ask`
/// for them, since the C++ gives no value there.
pub fn to_permission_option(setting: ContentSetting) -> PermissionOption {
    match setting {
        ContentSetting::Allow => PermissionOption::Allowed,
        ContentSetting::Block => PermissionOption::Denied,
        ContentSetting::Ask => PermissionOption::Ask,
        _ => PermissionOption::Ask,
    }
}

/// Returns the `ContentSettingsType` for the geolocation permission. The C++
/// reads the global feature list; here it is passed in.
pub fn geolocation_content_settings_type(features: &FeatureList) -> ContentSettingsType {
    if features.is_enabled(&APPROXIMATE_GEOLOCATION_PERMISSION) {
        ContentSettingsType::GEOLOCATION_WITH_OPTIONS
    } else {
        ContentSettingsType::GEOLOCATION
    }
}
