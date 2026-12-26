// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_ui_data.{h,cc}`.

use chromium_base::value::{Dict, Value};
use components_viz_s1::onc_constants::OncSource;

const KEY_ONC_SOURCE: &str = "onc_source";
const KEY_USER_SETTINGS: &str = "user_settings";
const ONC_SOURCE_USER_IMPORT: &str = "user_import";
const ONC_SOURCE_DEVICE_POLICY: &str = "device_policy";
const ONC_SOURCE_USER_POLICY: &str = "user_policy";

/// `kONCSourceTable`: the strings of the sources that have one.
const ONC_SOURCE_TABLE: [(&str, OncSource); 3] = [
    (ONC_SOURCE_USER_IMPORT, OncSource::UserImport),
    (ONC_SOURCE_DEVICE_POLICY, OncSource::DevicePolicy),
    (ONC_SOURCE_USER_POLICY, OncSource::UserPolicy),
];

/// `ash::NetworkUIData`: the UI data of a Shill network configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkUIData {
    onc_source: OncSource,
    user_settings: Option<Dict>,
}

impl Default for NetworkUIData {
    /// `NetworkUIData()`: the source is `ONC_SOURCE_NONE`.
    fn default() -> Self {
        Self {
            onc_source: OncSource::None,
            user_settings: None,
        }
    }
}

impl NetworkUIData {
    /// `explicit NetworkUIData(const base::DictValue& dict)`. An unknown or
    /// missing source is `ONC_SOURCE_NONE`. The user settings are kept only
    /// when they are a dictionary.
    pub fn from_dict(dict: &Dict) -> Self {
        let onc_source = dict
            .get(KEY_ONC_SOURCE)
            .and_then(Value::as_str)
            .map_or(OncSource::None, string_to_onc_source);
        let user_settings = dict
            .get(KEY_USER_SETTINGS)
            .and_then(Value::as_dict)
            .cloned();
        Self {
            onc_source,
            user_settings,
        }
    }

    /// `CreateFromONC`: UI data with only the source set.
    pub fn create_from_onc(onc_source: OncSource) -> Box<Self> {
        Box::new(Self {
            onc_source,
            user_settings: None,
        })
    }

    /// `GetUserSettingsDictionary`: the user settings, if there are any.
    pub fn get_user_settings_dictionary(&self) -> Option<&Dict> {
        self.user_settings.as_ref()
    }

    /// `SetUserSettingsDictionary`.
    pub fn set_user_settings_dictionary(&mut self, dict: Dict) {
        self.user_settings = Some(dict);
    }

    /// `onc_source()`.
    pub fn onc_source(&self) -> OncSource {
        self.onc_source
    }

    /// `operator=`: copies the source. The user settings are copied only when
    /// `other` has some, so the settings of `self` are kept otherwise.
    pub fn assign_from(&mut self, other: &NetworkUIData) {
        self.onc_source = other.onc_source;
        if let Some(user_settings) = &other.user_settings {
            self.user_settings = Some(user_settings.clone());
        }
    }

    /// `GetAsJson`: the source, when it has a name, and the user settings,
    /// as compact JSON.
    pub fn get_as_json(&self) -> String {
        let mut dict = Dict::new();
        let source_string = self.get_onc_source_as_string();
        if !source_string.is_empty() {
            dict.insert(
                KEY_ONC_SOURCE.to_owned(),
                Value::String(source_string.to_owned()),
            );
        }
        if let Some(user_settings) = &self.user_settings {
            dict.insert(
                KEY_USER_SETTINGS.to_owned(),
                Value::Dict(user_settings.clone()),
            );
        }
        Value::Dict(dict).to_json()
    }

    /// `GetONCSourceAsString`: the name of the source, or "" if it has none.
    fn get_onc_source_as_string(&self) -> &'static str {
        ONC_SOURCE_TABLE
            .iter()
            .find(|(_, source)| *source == self.onc_source)
            .map_or("", |(name, _)| *name)
    }
}

/// `StringToEnum` with the `ONC_SOURCE_NONE` fallback.
fn string_to_onc_source(text: &str) -> OncSource {
    ONC_SOURCE_TABLE
        .iter()
        .find(|(name, _)| *name == text)
        .map_or(OncSource::None, |(_, source)| *source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_from_keeps_user_settings_when_other_has_none() {
        let mut settings = Dict::new();
        settings.insert("key".to_owned(), Value::String("value".to_owned()));
        let mut target = NetworkUIData::default();
        target.set_user_settings_dictionary(settings.clone());

        let other = NetworkUIData::create_from_onc(OncSource::DevicePolicy);
        target.assign_from(&other);
        assert_eq!(OncSource::DevicePolicy, target.onc_source());
        assert_eq!(Some(&settings), target.get_user_settings_dictionary());

        let with_settings = NetworkUIData::from_dict(&{
            let mut dict = Dict::new();
            dict.insert(KEY_USER_SETTINGS.to_owned(), Value::Dict(Dict::new()));
            dict
        });
        target.assign_from(&with_settings);
        assert_eq!(Some(&Dict::new()), target.get_user_settings_dictionary());
    }

    #[test]
    fn onc_source() {
        let mut ui_data_dict = Dict::new();
        ui_data_dict.insert(
            KEY_ONC_SOURCE.to_owned(),
            Value::String("user_import".to_owned()),
        );
        assert_eq!(
            OncSource::UserImport,
            NetworkUIData::from_dict(&ui_data_dict).onc_source()
        );
        ui_data_dict.insert(
            KEY_ONC_SOURCE.to_owned(),
            Value::String("device_policy".to_owned()),
        );
        assert_eq!(
            OncSource::DevicePolicy,
            NetworkUIData::from_dict(&ui_data_dict).onc_source()
        );
        ui_data_dict.insert(
            KEY_ONC_SOURCE.to_owned(),
            Value::String("user_policy".to_owned()),
        );
        assert_eq!(
            OncSource::UserPolicy,
            NetworkUIData::from_dict(&ui_data_dict).onc_source()
        );
    }
}
