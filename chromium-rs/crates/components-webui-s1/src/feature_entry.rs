// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The experiment entries of `chrome://flags`, `components/webui/flags/
//! feature_entry.{h,cc}`.
//!
//! The C++ `FeatureEntry` is one struct with a `union` of four members. Here
//! each member is a field, so reading a member that the entry type does not
//! use gives the empty value (`None`, an empty slice or the empty choice list)
//! and never another member's data. Every table entry sets only the fields of
//! its type, as the C++ aggregate initialisers do, with `..FeatureEntry::default()`.
//!
//! Where the C++ says `DCHECK` about an index or a type, the Rust accessor
//! returns `None` instead: the index is data from the caller, not a
//! precondition the port can trust. `NOTREACHED` in `GetVariations` is a panic.
//!
//! The `IS_CHROMEOS` entry types are in [`EntryType`] in every build, and the
//! code that handles them is the same as in the C++ `#if BUILDFLAG(IS_CHROMEOS)`
//! branches. The Linux build never creates them. The C++ build flag
//! `ENABLE_BANNED_BASE_FEATURE_PREFIX` is on only in the ChromeOS build, where
//! `BANNED_BASE_FEATURE_PREFIX` is `CrOSLateBoot` (`base/BUILD.gn`). The
//! [`FeatureEntry::is_valid`] argument is that flag: `Some(prefix)` when it is
//! on, with [`CHROMEOS_BANNED_BASE_FEATURE_PREFIX`] for the ChromeOS build, and
//! `None` when it is off.

use chromium_base::feature::Feature;
use chromium_base::strings::string_to_int;

/// `flags_ui::kMultiSeparatorChar`: `'@'`, which is also used in the HTML of
/// the flags page.
pub const MULTI_SEPARATOR_CHAR: char = '@';

/// `flags_ui::kGenericExperimentChoiceDefault`.
pub const GENERIC_EXPERIMENT_CHOICE_DEFAULT: &str = "Default";

/// `flags_ui::kGenericExperimentChoiceEnabled`.
pub const GENERIC_EXPERIMENT_CHOICE_ENABLED: &str = "Enabled";

/// `flags_ui::kGenericExperimentChoiceDisabled`.
pub const GENERIC_EXPERIMENT_CHOICE_DISABLED: &str = "Disabled";

/// `flags_ui::kGenericExperimentChoiceAutomatic`.
pub const GENERIC_EXPERIMENT_CHOICE_AUTOMATIC: &str = "Automatic";

/// `BANNED_BASE_FEATURE_PREFIX` in the ChromeOS build, where
/// `ENABLE_BANNED_BASE_FEATURE_PREFIX` is true (`base/BUILD.gn`).
pub const CHROMEOS_BANNED_BASE_FEATURE_PREFIX: &str = "CrOSLateBoot";

/// `flags_ui::testing`.
pub mod testing {
    /// `flags_ui::testing::kMultiSeparator`: the separator as a string, the
    /// same as [`super::MULTI_SEPARATOR_CHAR`].
    pub const MULTI_SEPARATOR: &str = "@";
}

/// `FeatureEntry::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EntryType {
    /// `SINGLE_VALUE`: a switch with one value. Disabled by default.
    #[default]
    SingleValue,
    /// `SINGLE_DISABLE_VALUE`: a switch that disables a feature on by default.
    SingleDisableValue,
    /// `MULTI_VALUE`: one of several choices.
    MultiValue,
    /// `ENABLE_DISABLE_VALUE`: default, enabled or disabled, by switches.
    EnableDisableValue,
    /// `FEATURE_VALUE`: a `base::Feature`, with three states.
    FeatureValue,
    /// `FEATURE_WITH_PARAMS_VALUE`: a `base::Feature` and its parameter variations.
    FeatureWithParamsValue,
    /// `ORIGIN_LIST_VALUE`: a switch whose value is a list of origins.
    OriginListValue,
    /// `STRING_VALUE`: a switch whose value is any string.
    StringValue,
    /// `PLATFORM_FEATURE_NAME_VALUE` (ChromeOS): a platform feature by name.
    PlatformFeatureNameValue,
    /// `PLATFORM_FEATURE_NAME_WITH_PARAMS_VALUE` (ChromeOS): a platform feature
    /// by name, with parameter variations.
    PlatformFeatureNameWithParamsValue,
}

impl EntryType {
    /// Whether the type has options that the user can choose
    /// (`NumOptions` is not zero for it).
    const fn has_options(self) -> bool {
        matches!(
            self,
            EntryType::MultiValue
                | EntryType::EnableDisableValue
                | EntryType::FeatureValue
                | EntryType::FeatureWithParamsValue
                | EntryType::PlatformFeatureNameValue
                | EntryType::PlatformFeatureNameWithParamsValue
        )
    }

    /// Whether the type is a feature with three states (`StateForOption`).
    const fn is_feature(self) -> bool {
        matches!(
            self,
            EntryType::FeatureValue
                | EntryType::FeatureWithParamsValue
                | EntryType::PlatformFeatureNameValue
                | EntryType::PlatformFeatureNameWithParamsValue
        )
    }
}

/// `FeatureEntry::FeatureState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeatureState {
    /// `DEFAULT`: the user did not override the feature.
    Default,
    /// `ENABLED`: the user enabled the feature.
    Enabled,
    /// `DISABLED`: the user disabled the feature.
    Disabled,
}

/// `FeatureEntry::Choice`, for `MULTI_VALUE` entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The text of the choice.
    pub description: &'static str,
    /// The switch of the choice. `None` is the C++ null pointer, which
    /// `IsValid` rejects for the first choice.
    pub command_line_switch: Option<&'static str>,
    /// The value of the switch. `""` for a switch without a value.
    pub command_line_value: &'static str,
}

/// `FeatureEntry::FeatureParam`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureParam {
    /// The name of the parameter.
    pub param_name: &'static str,
    /// The value of the parameter.
    pub param_value: &'static str,
}

/// `FeatureEntry::FeatureVariation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureVariation {
    /// The text that names the variation in `chrome://flags`.
    pub description_text: &'static str,
    /// The parameters of the variation.
    pub params: &'static [FeatureParam],
    /// The variation id, or `None` when no id is set.
    pub variation_id: Option<&'static str>,
}

/// The `switches` member of the C++ union.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// `command_line_switch`.
    pub command_line_switch: Option<&'static str>,
    /// `command_line_value`.
    pub command_line_value: Option<&'static str>,
    /// `disable_command_line_switch`.
    pub disable_command_line_switch: Option<&'static str>,
    /// `disable_command_line_value`.
    pub disable_command_line_value: Option<&'static str>,
}

/// The `feature` member of the C++ union.
#[derive(Clone, Copy, Debug, Default)]
pub struct FeatureBinding {
    /// The `base::Feature`. Each feature is in one entry only.
    pub feature: Option<&'static Feature>,
    /// The variations of `FEATURE_WITH_PARAMS_VALUE`.
    pub feature_variations: &'static [FeatureVariation],
    /// The field trial in which the parameters are registered.
    pub feature_trial_name: Option<&'static str>,
}

/// The `platform_feature_name` member of the C++ union (ChromeOS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatformFeatureName {
    /// The name of the platform feature.
    pub name: Option<&'static str>,
    /// The variations of `PLATFORM_FEATURE_NAME_WITH_PARAMS_VALUE`.
    pub feature_variations: &'static [FeatureVariation],
    /// The field trial in which the parameters are registered.
    pub feature_trial_name: Option<&'static str>,
}

/// `flags_ui::FeatureEntry`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FeatureEntry {
    /// The internal name. Stored in the prefs file, so it does not change.
    pub internal_name: &'static str,
    /// The name shown to the user.
    pub visible_name: &'static str,
    /// The description shown to the user.
    pub visible_description: &'static str,
    /// The platforms the feature is available on, as a bit mask.
    pub supported_platforms: u16,
    /// The type of the entry.
    pub entry_type: EntryType,
    /// The `switches` member.
    pub switches: Switches,
    /// The `feature` member.
    pub feature: FeatureBinding,
    /// The `platform_feature_name` member.
    pub platform_feature_name: PlatformFeatureName,
    /// The `choices` member, for `MULTI_VALUE`.
    pub choices: &'static [Choice],
    /// The links that the flags page renders as `<a>`.
    pub links: &'static [&'static str],
}

/// `ASCIIToUTF16`. Each byte is one code unit; the inputs are ASCII.
fn ascii_to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl FeatureEntry {
    /// `InternalNameMatches`: whether `name` names this entry or one of its
    /// options. `name` is bytes, since the C++ takes a `string_view`.
    pub fn internal_name_matches(&self, name: &[u8]) -> bool {
        let internal = self.internal_name.as_bytes();
        if !name.starts_with(internal) {
            return false;
        }
        let internal_len = internal.len();
        match self.entry_type {
            EntryType::SingleValue
            | EntryType::SingleDisableValue
            | EntryType::OriginListValue
            | EntryType::StringValue => name.len() == internal_len,
            _ => {
                // The pattern that NameForOption produces: name@index.
                if name.len() <= internal_len + 1 {
                    return false;
                }
                if name.get(internal_len) != Some(&(MULTI_SEPARATOR_CHAR as u8)) {
                    return false;
                }
                let Some(digits) = name.get(internal_len + 1..) else {
                    return false;
                };
                let Some(index) = std::str::from_utf8(digits)
                    .ok()
                    .and_then(string_to_int::<i32>)
                else {
                    return false;
                };
                index >= 0 && (index as usize) < self.num_options()
            }
        }
    }

    /// `NumOptions`: the number of options to choose from.
    pub fn num_options(&self) -> usize {
        match self.entry_type {
            EntryType::EnableDisableValue
            | EntryType::FeatureValue
            | EntryType::PlatformFeatureNameValue => 3,
            EntryType::MultiValue => self.choices.len(),
            EntryType::FeatureWithParamsValue | EntryType::PlatformFeatureNameWithParamsValue => {
                3 + self.get_variations().len()
            }
            _ => 0,
        }
    }

    /// `NameForOption`: the name used in prefs for the option at `index`, of the
    /// form `internal_name@index`. `None` for a type without options, or an
    /// index that is not below [`FeatureEntry::num_options`].
    pub fn name_for_option(&self, index: usize) -> Option<String> {
        if !self.entry_type.has_options() || index >= self.num_options() {
            return None;
        }
        Some(format!(
            "{}{}{}",
            self.internal_name,
            testing::MULTI_SEPARATOR,
            index
        ))
    }

    /// `DescriptionForOption`: the text for the option at `index`, as UTF-16.
    /// `None` for a type without options, or an index out of range.
    pub fn description_for_option(&self, index: usize) -> Option<Vec<u16>> {
        if !self.entry_type.has_options() || index >= self.num_options() {
            return None;
        }
        let num = self.num_options();
        let description: String = match self.entry_type {
            EntryType::EnableDisableValue
            | EntryType::FeatureValue
            | EntryType::PlatformFeatureNameValue => [
                GENERIC_EXPERIMENT_CHOICE_DEFAULT,
                GENERIC_EXPERIMENT_CHOICE_ENABLED,
                GENERIC_EXPERIMENT_CHOICE_DISABLED,
            ]
            .get(index)?
            .to_string(),
            EntryType::FeatureWithParamsValue | EntryType::PlatformFeatureNameWithParamsValue => {
                if index == 0 {
                    GENERIC_EXPERIMENT_CHOICE_DEFAULT.to_string()
                } else if index == 1 {
                    GENERIC_EXPERIMENT_CHOICE_ENABLED.to_string()
                } else if index < num - 1 {
                    // The first two options have no variation parameters.
                    let variation = self.get_variations().get(index - 2)?;
                    format!(
                        "{} {}",
                        GENERIC_EXPERIMENT_CHOICE_ENABLED, variation.description_text
                    )
                } else {
                    GENERIC_EXPERIMENT_CHOICE_DISABLED.to_string()
                }
            }
            _ => self.choices.get(index)?.description.to_string(),
        };
        Some(ascii_to_utf16(&description))
    }

    /// `ChoiceForOption`: the choice at `index`, for `MULTI_VALUE` only.
    pub fn choice_for_option(&self, index: usize) -> Option<&Choice> {
        if self.entry_type != EntryType::MultiValue {
            return None;
        }
        self.choices.get(index)
    }

    /// `StateForOption`: the state of the feature at `index`, for the feature
    /// types only. Index 0 is the default, the last index is disabled, and the
    /// others are enabled.
    pub fn state_for_option(&self, index: usize) -> Option<FeatureState> {
        if !self.entry_type.is_feature() {
            return None;
        }
        let num = self.num_options();
        if index >= num {
            return None;
        }
        Some(if index == 0 {
            FeatureState::Default
        } else if index == num - 1 {
            FeatureState::Disabled
        } else {
            FeatureState::Enabled
        })
    }

    /// `VariationForOption`: the variation at `index`, or `None` when there is
    /// none. Only the feature types have variations, and only with parameters.
    pub fn variation_for_option(&self, index: usize) -> Option<&FeatureVariation> {
        if !self.entry_type.is_feature() {
            return None;
        }
        let num = self.num_options();
        if index >= num {
            return None;
        }
        let has_params_variations = matches!(
            self.entry_type,
            EntryType::FeatureWithParamsValue | EntryType::PlatformFeatureNameWithParamsValue
        );
        if has_params_variations && index > 1 && index < num - 1 {
            // The list starts with "Default" and "Enabled", with the default
            // parameters, so option `index` is variation `index - 2`.
            return self.get_variations().get(index - 2);
        }
        None
    }

    /// `IsValid`: whether the entry is complete. `banned_base_feature_prefix` is
    /// `Some(prefix)` when `ENABLE_BANNED_BASE_FEATURE_PREFIX` is on, with
    /// `BANNED_BASE_FEATURE_PREFIX` set to `prefix`, and `None` otherwise.
    pub fn is_valid(&self, banned_base_feature_prefix: Option<&str>) -> bool {
        match self.entry_type {
            EntryType::SingleValue
            | EntryType::SingleDisableValue
            | EntryType::OriginListValue
            | EntryType::StringValue => true,
            EntryType::MultiValue => {
                let Some(first) = self.choices.first() else {
                    // "no choice is found"
                    return false;
                };
                match first.command_line_switch {
                    // "command_line_swtich is null"
                    None => false,
                    // "The command line value of the first item must be empty"
                    Some(switch) => switch.is_empty(),
                }
            }
            EntryType::EnableDisableValue => {
                let s = &self.switches;
                s.command_line_switch.is_some()
                    && s.command_line_value.is_some()
                    && s.disable_command_line_switch.is_some()
                    && s.disable_command_line_value.is_some()
            }
            EntryType::FeatureValue => self.feature.feature.is_some(),
            EntryType::FeatureWithParamsValue => {
                self.feature.feature.is_some()
                    && !self.feature.feature_variations.is_empty()
                    && self.feature.feature_trial_name.is_some()
            }
            EntryType::PlatformFeatureNameValue => {
                let Some(name) = self.platform_feature_name.name else {
                    return false;
                };
                prefix_ok(name, banned_base_feature_prefix)
            }
            EntryType::PlatformFeatureNameWithParamsValue => {
                let Some(name) = self.platform_feature_name.name else {
                    return false;
                };
                if self.platform_feature_name.feature_variations.is_empty()
                    || self.platform_feature_name.feature_trial_name.is_none()
                {
                    return false;
                }
                prefix_ok(name, banned_base_feature_prefix)
            }
        }
    }

    /// `GetVariations`: the variations of a `WITH_PARAMS` type.
    ///
    /// # Panics
    ///
    /// For any other type, as the C++ NOTREACHED does.
    pub fn get_variations(&self) -> &'static [FeatureVariation] {
        match self.entry_type {
            EntryType::FeatureWithParamsValue => self.feature.feature_variations,
            EntryType::PlatformFeatureNameWithParamsValue => {
                self.platform_feature_name.feature_variations
            }
            _ => panic!("NOTREACHED: GetVariations for a type without variations"),
        }
    }
}

/// The `BANNED_BASE_FEATURE_PREFIX` check of `IsValid`.
fn prefix_ok(name: &str, banned_base_feature_prefix: Option<&str>) -> bool {
    match banned_base_feature_prefix {
        None => true,
        Some(prefix) => name.starts_with(prefix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_FEATURE: Feature = Feature {
        name: "TestFeature",
        enabled_by_default: false,
    };

    static PARAMS: [FeatureParam; 1] = [FeatureParam {
        param_name: "p",
        param_value: "1",
    }];

    static VARIATIONS: [FeatureVariation; 2] = [
        FeatureVariation {
            description_text: "fast",
            params: &PARAMS,
            variation_id: None,
        },
        FeatureVariation {
            description_text: "slow",
            params: &[],
            variation_id: Some("1234"),
        },
    ];

    static CHOICES: [Choice; 3] = [
        Choice {
            description: "Default",
            command_line_switch: Some(""),
            command_line_value: "",
        },
        Choice {
            description: "Alpha",
            command_line_switch: Some("alpha"),
            command_line_value: "1",
        },
        Choice {
            description: "Beta",
            command_line_switch: Some("beta"),
            command_line_value: "",
        },
    ];

    fn single(name: &'static str) -> FeatureEntry {
        FeatureEntry {
            internal_name: name,
            visible_name: "Visible",
            visible_description: "Description",
            supported_platforms: 1,
            entry_type: EntryType::SingleValue,
            switches: Switches {
                command_line_switch: Some("sw"),
                command_line_value: Some(""),
                ..Switches::default()
            },
            ..FeatureEntry::default()
        }
    }

    fn with_params() -> FeatureEntry {
        FeatureEntry {
            internal_name: "exp",
            entry_type: EntryType::FeatureWithParamsValue,
            feature: FeatureBinding {
                feature: Some(&TEST_FEATURE),
                feature_variations: &VARIATIONS,
                feature_trial_name: Some("Trial"),
            },
            ..FeatureEntry::default()
        }
    }

    fn enable_disable() -> FeatureEntry {
        FeatureEntry {
            internal_name: "ed",
            entry_type: EntryType::EnableDisableValue,
            switches: Switches {
                command_line_switch: Some("on"),
                command_line_value: Some(""),
                disable_command_line_switch: Some("off"),
                disable_command_line_value: Some(""),
            },
            ..FeatureEntry::default()
        }
    }

    fn multi() -> FeatureEntry {
        FeatureEntry {
            internal_name: "multi",
            entry_type: EntryType::MultiValue,
            choices: &CHOICES,
            ..FeatureEntry::default()
        }
    }

    #[test]
    fn constants_have_the_cc_values() {
        assert_eq!(MULTI_SEPARATOR_CHAR, '@');
        assert_eq!(testing::MULTI_SEPARATOR, "@");
        assert_eq!(GENERIC_EXPERIMENT_CHOICE_DEFAULT, "Default");
        assert_eq!(GENERIC_EXPERIMENT_CHOICE_ENABLED, "Enabled");
        assert_eq!(GENERIC_EXPERIMENT_CHOICE_DISABLED, "Disabled");
        assert_eq!(GENERIC_EXPERIMENT_CHOICE_AUTOMATIC, "Automatic");
    }

    #[test]
    fn single_value_matches_only_the_whole_name() {
        let e = single("foo");
        assert!(e.internal_name_matches(b"foo"));
        assert!(!e.internal_name_matches(b"foo2"));
        assert!(!e.internal_name_matches(b"fo"));
        assert!(!e.internal_name_matches(b"foo@0"));
        assert_eq!(e.num_options(), 0);
        assert_eq!(e.name_for_option(0), None);
    }

    #[test]
    fn enable_disable_names_and_options() {
        let e = enable_disable();
        assert_eq!(e.num_options(), 3);
        assert!(e.internal_name_matches(b"ed@0"));
        assert!(e.internal_name_matches(b"ed@2"));
        assert!(!e.internal_name_matches(b"ed@3"));
        assert!(!e.internal_name_matches(b"ed@-1"));
        assert!(!e.internal_name_matches(b"ed@"));
        assert!(!e.internal_name_matches(b"ed"));
        assert!(!e.internal_name_matches(b"edx@1"));
        assert_eq!(e.name_for_option(1).as_deref(), Some("ed@1"));
        assert_eq!(e.name_for_option(3), None);
        assert_eq!(
            e.description_for_option(0),
            Some("Default".encode_utf16().collect())
        );
        assert_eq!(
            e.description_for_option(2),
            Some("Disabled".encode_utf16().collect())
        );
        // StateForOption is for the feature types only: ENABLE_DISABLE_VALUE
        // has no state, as the C++ DCHECK lists.
        assert_eq!(e.state_for_option(0), None);
        assert_eq!(e.variation_for_option(1), None);
    }

    #[test]
    fn name_parsing_accepts_plus_and_leading_zeros_like_stringtoint() {
        let e = multi();
        assert!(e.internal_name_matches(b"multi@01"));
        assert!(e.internal_name_matches(b"multi@+1"));
        assert!(!e.internal_name_matches(b"multi@ 1"));
        assert!(!e.internal_name_matches(b"multi@99999999999999"));
        assert!(!e.internal_name_matches(&[b'm', b'u', b'l', b't', b'i', b'@', 0xFF]));
    }

    #[test]
    fn multi_value_choices() {
        let e = multi();
        assert_eq!(e.num_options(), 3);
        assert_eq!(e.choice_for_option(1).map(|c| c.description), Some("Alpha"));
        assert_eq!(e.choice_for_option(3), None);
        assert_eq!(e.state_for_option(0), None);
        assert_eq!(
            e.description_for_option(2),
            Some("Beta".encode_utf16().collect())
        );
        assert_eq!(e.description_for_option(9), None);
        assert_eq!(single("x").choice_for_option(0), None);
    }

    #[test]
    fn feature_with_params_options() {
        let e = with_params();
        // Default, Enabled, one per variation, Disabled.
        assert_eq!(e.num_options(), 5);
        let text = |i| {
            e.description_for_option(i)
                .map(|v| String::from_utf16(&v).unwrap_or_default())
        };
        assert_eq!(text(0).as_deref(), Some("Default"));
        assert_eq!(text(1).as_deref(), Some("Enabled"));
        assert_eq!(text(2).as_deref(), Some("Enabled fast"));
        assert_eq!(text(3).as_deref(), Some("Enabled slow"));
        assert_eq!(text(4).as_deref(), Some("Disabled"));
        assert_eq!(text(5), None);

        assert_eq!(e.state_for_option(0), Some(FeatureState::Default));
        assert_eq!(e.state_for_option(3), Some(FeatureState::Enabled));
        assert_eq!(e.state_for_option(4), Some(FeatureState::Disabled));

        assert_eq!(e.variation_for_option(0), None);
        assert_eq!(e.variation_for_option(1), None);
        assert_eq!(
            e.variation_for_option(2).map(|v| v.description_text),
            Some("fast")
        );
        assert_eq!(
            e.variation_for_option(3).map(|v| v.variation_id),
            Some(Some("1234"))
        );
        assert_eq!(e.variation_for_option(4), None);
        assert!(e.name_for_option(4).is_some());
        assert!(e.internal_name_matches(b"exp@4"));
        assert!(!e.internal_name_matches(b"exp@5"));
    }

    #[test]
    fn feature_value_has_three_states() {
        let e = FeatureEntry {
            internal_name: "fv",
            entry_type: EntryType::FeatureValue,
            feature: FeatureBinding {
                feature: Some(&TEST_FEATURE),
                ..FeatureBinding::default()
            },
            ..FeatureEntry::default()
        };
        assert_eq!(e.num_options(), 3);
        assert_eq!(e.state_for_option(1), Some(FeatureState::Enabled));
        assert_eq!(e.state_for_option(2), Some(FeatureState::Disabled));
        assert_eq!(e.variation_for_option(1), None);
        assert!(e.is_valid(None));
    }

    #[test]
    fn is_valid_checks_each_type() {
        assert!(single("s").is_valid(None));
        assert!(enable_disable().is_valid(None));
        assert!(multi().is_valid(None));
        assert!(with_params().is_valid(None));

        let mut no_switch = enable_disable();
        no_switch.switches.disable_command_line_value = None;
        assert!(!no_switch.is_valid(None));

        let empty_multi = FeatureEntry {
            entry_type: EntryType::MultiValue,
            ..FeatureEntry::default()
        };
        assert!(!empty_multi.is_valid(None));

        let mut first_with_value = multi();
        first_with_value.choices = &CHOICES[1..];
        assert!(!first_with_value.is_valid(None));

        let mut no_feature = with_params();
        no_feature.feature.feature = None;
        assert!(!no_feature.is_valid(None));

        let mut no_variations = with_params();
        no_variations.feature.feature_variations = &[];
        assert!(!no_variations.is_valid(None));

        let mut no_trial = with_params();
        no_trial.feature.feature_trial_name = None;
        assert!(!no_trial.is_valid(None));
    }

    fn platform(name: &'static str) -> FeatureEntry {
        FeatureEntry {
            internal_name: "platform",
            entry_type: EntryType::PlatformFeatureNameValue,
            platform_feature_name: PlatformFeatureName {
                name: Some(name),
                ..PlatformFeatureName::default()
            },
            ..FeatureEntry::default()
        }
    }

    #[test]
    fn platform_feature_name_checks_the_banned_prefix() {
        assert_eq!(CHROMEOS_BANNED_BASE_FEATURE_PREFIX, "CrOSLateBoot");
        let prefix = Some(CHROMEOS_BANNED_BASE_FEATURE_PREFIX);
        assert!(platform("CrOSLateBootFoo").is_valid(None));
        assert!(platform("CrOSLateBootFoo").is_valid(prefix));
        assert!(!platform("Foo").is_valid(prefix));
        let mut no_name = platform("x");
        no_name.platform_feature_name.name = None;
        assert!(!no_name.is_valid(None));
    }

    #[test]
    fn platform_feature_name_with_params_options() {
        let e = FeatureEntry {
            internal_name: "pf",
            entry_type: EntryType::PlatformFeatureNameWithParamsValue,
            platform_feature_name: PlatformFeatureName {
                name: Some("CrOSLateBootX"),
                feature_variations: &VARIATIONS,
                feature_trial_name: Some("Trial"),
            },
            ..FeatureEntry::default()
        };
        assert_eq!(e.num_options(), 5);
        assert_eq!(e.state_for_option(4), Some(FeatureState::Disabled));
        assert_eq!(
            e.variation_for_option(2).map(|v| v.description_text),
            Some("fast")
        );
        assert!(e.is_valid(Some("CrOSLateBoot")));
        assert!(!e.is_valid(Some("Other")));
    }

    #[test]
    #[should_panic(expected = "GetVariations")]
    fn get_variations_is_not_reached_for_a_plain_type() {
        let _ = single("s").get_variations();
    }

    #[test]
    fn get_variations_returns_the_list() {
        assert_eq!(with_params().get_variations().len(), 2);
    }
}
