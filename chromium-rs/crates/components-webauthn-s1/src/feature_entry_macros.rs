// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webui/flags/feature_entry_macros.h`.
//!
//! The C++ macros expand to the type and the value of a `flags_ui::FeatureEntry`
//! with designated initializers. Here each macro is a function that returns the
//! type and the value, as [`EntryTypeAndValue`], for the `FeatureEntry` of
//! `components-webui-s1`. Unused fields are `None` or empty, as in the C++.
//!
//! The ChromeOS-only `PLATFORM_FEATURE_*` macros are ported here too. The C++
//! defines them only on ChromeOS, and nothing in this port depends on that.

use chromium_base::feature::Feature;
use components_webui_s1::feature_entry::{
    Choice, EntryType, FeatureBinding, FeatureVariation, PlatformFeatureName, Switches,
};

/// The `.switches`, `.choices`, `.feature` or `.platform_feature_name` member
/// of a `FeatureEntry`, as the macro sets it.
#[derive(Clone, Copy, Debug)]
pub enum EntryValue {
    /// `.switches`.
    Switches(Switches),
    /// `.choices`.
    Choices(&'static [Choice]),
    /// `.feature`.
    Feature(FeatureBinding),
    /// `.platform_feature_name`.
    PlatformFeatureName(PlatformFeatureName),
}

impl PartialEq for EntryValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Switches(a), Self::Switches(b)) => a == b,
            (Self::Choices(a), Self::Choices(b)) => a == b,
            (Self::Feature(a), Self::Feature(b)) => {
                let same_feature = match (a.feature, b.feature) {
                    (Some(x), Some(y)) => std::ptr::eq(x, y),
                    (None, None) => true,
                    _ => false,
                };
                same_feature
                    && a.feature_variations == b.feature_variations
                    && a.feature_trial_name == b.feature_trial_name
            }
            (Self::PlatformFeatureName(a), Self::PlatformFeatureName(b)) => a == b,
            _ => false,
        }
    }
}

/// The type and the value that a macro expands to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryTypeAndValue {
    pub entry_type: EntryType,
    pub value: EntryValue,
}

fn switch_pair(command_line_switch: &'static str, switch_value: &'static str) -> EntryValue {
    EntryValue::Switches(Switches {
        command_line_switch: Some(command_line_switch),
        command_line_value: Some(switch_value),
        disable_command_line_switch: None,
        disable_command_line_value: None,
    })
}

/// `SINGLE_VALUE_TYPE_AND_VALUE`.
pub fn single_value_type_and_value(
    command_line_switch: &'static str,
    switch_value: &'static str,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::SingleValue,
        value: switch_pair(command_line_switch, switch_value),
    }
}

/// `SINGLE_VALUE_TYPE`: the switch with an empty value.
pub fn single_value_type(command_line_switch: &'static str) -> EntryTypeAndValue {
    single_value_type_and_value(command_line_switch, "")
}

/// `ORIGIN_LIST_VALUE_TYPE`.
pub fn origin_list_value_type(
    command_line_switch: &'static str,
    switch_value: &'static str,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::OriginListValue,
        value: switch_pair(command_line_switch, switch_value),
    }
}

/// `SINGLE_DISABLE_VALUE_TYPE_AND_VALUE`.
pub fn single_disable_value_type_and_value(
    command_line_switch: &'static str,
    switch_value: &'static str,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::SingleDisableValue,
        value: switch_pair(command_line_switch, switch_value),
    }
}

/// `SINGLE_DISABLE_VALUE_TYPE`: the switch with an empty value.
pub fn single_disable_value_type(command_line_switch: &'static str) -> EntryTypeAndValue {
    single_disable_value_type_and_value(command_line_switch, "")
}

/// `ENABLE_DISABLE_VALUE_TYPE_AND_VALUE`.
pub fn enable_disable_value_type_and_value(
    enable_switch: &'static str,
    enable_value: &'static str,
    disable_switch: &'static str,
    disable_value: &'static str,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::EnableDisableValue,
        value: EntryValue::Switches(Switches {
            command_line_switch: Some(enable_switch),
            command_line_value: Some(enable_value),
            disable_command_line_switch: Some(disable_switch),
            disable_command_line_value: Some(disable_value),
        }),
    }
}

/// `ENABLE_DISABLE_VALUE_TYPE`: both switches with empty values.
pub fn enable_disable_value_type(
    enable_switch: &'static str,
    disable_switch: &'static str,
) -> EntryTypeAndValue {
    enable_disable_value_type_and_value(enable_switch, "", disable_switch, "")
}

/// `MULTI_VALUE_TYPE`.
pub fn multi_value_type(choices_list: &'static [Choice]) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::MultiValue,
        value: EntryValue::Choices(choices_list),
    }
}

/// `FEATURE_VALUE_TYPE`: a feature with no variations and no trial.
pub fn feature_value_type(feature_entry: &'static Feature) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::FeatureValue,
        value: EntryValue::Feature(FeatureBinding {
            feature: Some(feature_entry),
            feature_variations: &[],
            feature_trial_name: None,
        }),
    }
}

/// `FEATURE_WITH_PARAMS_VALUE_TYPE`.
pub fn feature_with_params_value_type(
    feature_entry: &'static Feature,
    feature_variations: &'static [FeatureVariation],
    feature_trial: Option<&'static str>,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::FeatureWithParamsValue,
        value: EntryValue::Feature(FeatureBinding {
            feature: Some(feature_entry),
            feature_variations,
            feature_trial_name: feature_trial,
        }),
    }
}

/// `STRING_VALUE_TYPE`.
pub fn string_value_type(
    command_line_switch: &'static str,
    switch_value: &'static str,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::StringValue,
        value: switch_pair(command_line_switch, switch_value),
    }
}

/// `PLATFORM_FEATURE_NAME_TYPE`.
pub fn platform_feature_name_type(name: &'static str) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::PlatformFeatureNameValue,
        value: EntryValue::PlatformFeatureName(PlatformFeatureName {
            name: Some(name),
            feature_variations: &[],
            feature_trial_name: None,
        }),
    }
}

/// `PLATFORM_FEATURE_WITH_PARAMS_VALUE_TYPE`.
pub fn platform_feature_with_params_value_type(
    name: &'static str,
    feature_variations: &'static [FeatureVariation],
    feature_trial: Option<&'static str>,
) -> EntryTypeAndValue {
    EntryTypeAndValue {
        entry_type: EntryType::PlatformFeatureNameWithParamsValue,
        value: EntryValue::PlatformFeatureName(PlatformFeatureName {
            name: Some(name),
            feature_variations,
            feature_trial_name: feature_trial,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static FEATURE: Feature = Feature {
        name: "TestFeature",
        enabled_by_default: false,
    };

    static CHOICES: [Choice; 1] = [Choice {
        description: "Choice",
        command_line_switch: None,
        command_line_value: "value",
    }];

    #[test]
    fn single_value_sets_the_first_switch_only() {
        let entry = single_value_type("switch");
        assert_eq!(entry.entry_type, EntryType::SingleValue);
        assert_eq!(
            entry.value,
            EntryValue::Switches(Switches {
                command_line_switch: Some("switch"),
                command_line_value: Some(""),
                disable_command_line_switch: None,
                disable_command_line_value: None,
            })
        );
    }

    #[test]
    fn enable_disable_sets_both_switches() {
        let entry = enable_disable_value_type_and_value("on", "1", "off", "2");
        assert_eq!(entry.entry_type, EntryType::EnableDisableValue);
        assert_eq!(
            entry.value,
            EntryValue::Switches(Switches {
                command_line_switch: Some("on"),
                command_line_value: Some("1"),
                disable_command_line_switch: Some("off"),
                disable_command_line_value: Some("2"),
            })
        );
    }

    #[test]
    fn string_and_origin_and_disable_types() {
        assert_eq!(
            string_value_type("s", "v").entry_type,
            EntryType::StringValue
        );
        assert_eq!(
            origin_list_value_type("o", "v").entry_type,
            EntryType::OriginListValue
        );
        assert_eq!(
            single_disable_value_type("d").entry_type,
            EntryType::SingleDisableValue
        );
    }

    #[test]
    fn multi_value_keeps_the_choices() {
        let entry = multi_value_type(&CHOICES);
        assert_eq!(entry.entry_type, EntryType::MultiValue);
        assert_eq!(entry.value, EntryValue::Choices(&CHOICES));
    }

    #[test]
    fn feature_values() {
        let entry = feature_value_type(&FEATURE);
        assert_eq!(entry.entry_type, EntryType::FeatureValue);
        assert_eq!(
            entry.value,
            EntryValue::Feature(FeatureBinding {
                feature: Some(&FEATURE),
                feature_variations: &[],
                feature_trial_name: None,
            })
        );
        let with_params = feature_with_params_value_type(&FEATURE, &[], Some("Trial"));
        assert_eq!(with_params.entry_type, EntryType::FeatureWithParamsValue);
        assert_eq!(
            with_params.value,
            EntryValue::Feature(FeatureBinding {
                feature: Some(&FEATURE),
                feature_variations: &[],
                feature_trial_name: Some("Trial"),
            })
        );
    }

    #[test]
    fn platform_feature_names() {
        let entry = platform_feature_name_type("Name");
        assert_eq!(entry.entry_type, EntryType::PlatformFeatureNameValue);
        assert_eq!(
            entry.value,
            EntryValue::PlatformFeatureName(PlatformFeatureName {
                name: Some("Name"),
                feature_variations: &[],
                feature_trial_name: None,
            })
        );
        let with_params = platform_feature_with_params_value_type("Name", &[], None);
        assert_eq!(
            with_params.entry_type,
            EntryType::PlatformFeatureNameWithParamsValue
        );
    }
}
