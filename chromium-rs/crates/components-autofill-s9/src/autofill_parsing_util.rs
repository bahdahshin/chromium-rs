// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/form_parsing/autofill_parsing_util.{h,cc}`.
//!
//! The C++ `constexpr` tables of `MatchingPattern`s are not built here, because
//! [`DenseSet`] holds a `Vec`. The types and the logic are all here, so that a
//! table can be written by the parsers that use them.

use chromium_base::feature::FeatureList;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s1::autofill_features as features;
use components_autofill_s2::dense_set::{DenseEnum, DenseSet, DenseSetBounds};
use std::iter;

/// `MatchAttribute`: the sources from which strings are matched: the field's
/// label or its name or id attribute value.
///
/// For example, in `<label for="mobile">Cellphone number:</label>
/// <input type="tel" id="mobile">` the label is "Cellphone number" and the name
/// is "mobile".
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchAttribute {
    kLabel = 0,
    kName = 1,
}

impl DenseEnum for MatchAttribute {
    const MAX: i128 = 1;

    fn to_i128(self) -> i128 {
        self as i128
    }

    fn from_i128(x: i128) -> Self {
        if x == 0 {
            Self::kLabel
        } else {
            Self::kName
        }
    }
}

/// `MatchInfo::MatchAttribute`. This is different from [`MatchAttribute`], since
/// it further distinguishes between high and low quality labels. Low quality
/// label matches are deprioritized during scoring (`AddClassification()`), so a
/// different parser can overwrite the label match with e.g. a name match. High
/// quality labels are labels for which we have high confidence that the label
/// value is visible to the user and associated with the form control. Low
/// quality labels are heuristically determined labels which may be incorrectly
/// attributed to the form control.
///
/// The C++ type is nested in `MatchInfo`, so it has a name of its own here.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchInfoAttribute {
    kName = 0,
    kHighQualityLabel = 1,
    kLowQualityLabel = 2,
}

/// `MatchInfo`. The C++ field has no default, so neither does this struct.
// The upstream bug 320965828 proposes adding the matched regex and its quality.
// Those details are not part of this port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchInfo {
    pub matched_attribute: MatchInfoAttribute,
}

/// The `DenseSet` bounds of `FormControlType`, the `DenseSet` traits of C++.
/// The C++ enum has `kMaxValue`, and its values are not contiguous, so
/// [`DenseSetBounds::is_valid`] checks membership in `FormControlType::ALL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormControlTypeBounds;

/// A set of form control types, `DenseSet<FormControlType>`.
pub type FormControlTypeSet = DenseSet<FormControlType, FormControlTypeBounds>;

impl DenseSetBounds<FormControlType> for FormControlTypeBounds {
    const MIN: i128 = 0;
    const MAX: i128 = FormControlType::kMaxValue as i128;

    fn to_underlying(x: FormControlType) -> i128 {
        x as i128
    }

    fn from_underlying(x: i128) -> FormControlType {
        // Only values that were inserted are converted back, and those are
        // members of `FormControlType::ALL`.
        FormControlType::from_i32(x as i32).unwrap_or_default()
    }

    fn is_valid(x: FormControlType) -> bool {
        FormControlType::ALL.contains(&x)
    }
}

/// `MatchParams`: a pair of sets of `MatchAttribute`s and `FormControlType`s.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchParams {
    pub attributes: DenseSet<MatchAttribute>,
    pub field_types: FormControlTypeSet,
}

impl MatchParams {
    pub fn new(attributes: DenseSet<MatchAttribute>, field_types: FormControlTypeSet) -> Self {
        Self {
            attributes,
            field_types,
        }
    }
}

/// `kDefaultMatchParamsWith<additional_match_field_types...>`: matches the
/// label and the name, for `<input type="text">` and the given additional
/// form control types.
pub fn default_match_params_with(additional_match_field_types: &[FormControlType]) -> MatchParams {
    MatchParams::new(
        DenseSet::from_values([MatchAttribute::kLabel, MatchAttribute::kName]),
        FormControlTypeSet::from_values(
            iter::once(FormControlType::kInputText)
                .chain(additional_match_field_types.iter().copied()),
        ),
    )
}

/// `kDefaultMatchParams`: `kDefaultMatchParamsWith<>`.
pub fn default_match_params() -> MatchParams {
    default_match_params_with(&[])
}

/// `RegexFeature`: references to `base::Feature`s that are used to gate regexes.
///
/// Renumbering existing items of this enum is safe because they are only used
/// for gating and not persisted across sessions or server-side.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegexFeature {
    /// This entry only exists to ensure that the enum never becomes empty as
    /// features are added and removed.
    kUnusedDummyFeature = 0,
    kAutofillGreekRegexes = 1,
    kAutofillSupportSplitZipCode = 2,
    kAutofillDisallowMoreHyphenLikeLabels = 3,
    kAutofillFixStateCountryMisclassification = 4,
    kAutofillSupportCombinedZipAndCityFR = 5,
    kAutofillEnableExpandIbanRegexPattern = 6,
    kAutofillStricterPhoneExtensionRegex = 7,
    kAutofillImproveZipCodeRegexPrecision = 8,
    kAutofillUseCOAddressModel = 9,
}

impl RegexFeature {
    /// `RegexFeature::kMaxValue`.
    #[allow(non_upper_case_globals)]
    pub const kMaxValue: Self = Self::kAutofillUseCOAddressModel;

    /// Every value, in order.
    pub const ALL: [RegexFeature; 10] = [
        Self::kUnusedDummyFeature,
        Self::kAutofillGreekRegexes,
        Self::kAutofillSupportSplitZipCode,
        Self::kAutofillDisallowMoreHyphenLikeLabels,
        Self::kAutofillFixStateCountryMisclassification,
        Self::kAutofillSupportCombinedZipAndCityFR,
        Self::kAutofillEnableExpandIbanRegexPattern,
        Self::kAutofillStricterPhoneExtensionRegex,
        Self::kAutofillImproveZipCodeRegexPrecision,
        Self::kAutofillUseCOAddressModel,
    ];
}

impl DenseEnum for RegexFeature {
    const MAX: i128 = RegexFeature::kMaxValue as i128;

    fn to_i128(self) -> i128 {
        self as i128
    }

    fn from_i128(x: i128) -> Self {
        // Only members are converted back, and those are in `ALL`.
        usize::try_from(x)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
            .unwrap_or(Self::kUnusedDummyFeature)
    }
}

// The C++ packs the feature of `OptionalRegexFeatureWithState` into 6 bits, so
// the enum must fit in them (the C++ `static_assert`).
const _: () = assert!((RegexFeature::kMaxValue as u8) < (1 << 6));

/// A `DenseSet` of the `RegexFeature`s whose `base::Feature` is active.
pub type RegexFeatureSet = DenseSet<RegexFeature>;

/// `GetFeatureOfRegexFeature`: maps a `RegexFeature` to its `base::Feature`.
/// `None` for the dummy entry.
fn get_feature_of_regex_feature(
    feature: RegexFeature,
) -> Option<&'static chromium_base::feature::Feature> {
    match feature {
        RegexFeature::kUnusedDummyFeature => None,
        RegexFeature::kAutofillGreekRegexes => Some(&features::AUTOFILL_GREEK_REGEXES),
        RegexFeature::kAutofillSupportSplitZipCode => {
            Some(&features::AUTOFILL_SUPPORT_SPLIT_ZIP_CODE)
        }
        RegexFeature::kAutofillDisallowMoreHyphenLikeLabels => {
            Some(&features::AUTOFILL_DISALLOW_MORE_HYPHEN_LIKE_LABELS)
        }
        RegexFeature::kAutofillFixStateCountryMisclassification => {
            Some(&features::AUTOFILL_FIX_STATE_COUNTRY_MISCLASSIFICATION)
        }
        RegexFeature::kAutofillSupportCombinedZipAndCityFR => {
            Some(&features::AUTOFILL_SUPPORT_COMBINED_ZIP_AND_CITY_FR)
        }
        RegexFeature::kAutofillEnableExpandIbanRegexPattern => {
            Some(&features::AUTOFILL_ENABLE_EXPAND_IBAN_REGEX_PATTERN)
        }
        RegexFeature::kAutofillStricterPhoneExtensionRegex => {
            Some(&features::AUTOFILL_STRICTER_PHONE_EXTENSION_REGEX)
        }
        RegexFeature::kAutofillImproveZipCodeRegexPrecision => {
            Some(&features::AUTOFILL_IMPROVE_ZIP_CODE_REGEX_PRECISION)
        }
        RegexFeature::kAutofillUseCOAddressModel => Some(&features::AUTOFILL_USE_CO_ADDRESS_MODEL),
    }
}

/// `GetActiveRegexFeatures()`: every `RegexFeature` whose `base::Feature` is
/// enabled in `feature_list`. The C++ reads the global `FeatureList`.
pub fn get_active_regex_features(feature_list: &FeatureList) -> RegexFeatureSet {
    let mut active_features = RegexFeatureSet::default();
    for regex_feature in RegexFeatureSet::all().iter() {
        if let Some(base_feature) = get_feature_of_regex_feature(regex_feature) {
            if feature_list.is_enabled(base_feature) {
                active_features.insert(regex_feature);
            }
        }
    }
    active_features
}

/// `OptionalRegexFeatureWithState`: a `RegexFeature` with the state it must
/// have, or nothing. Conceptually a `std::optional<std::pair<RegexFeature,
/// bool>>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionalRegexFeatureWithState {
    feature: RegexFeature,
    enabled: bool,
    engaged: bool,
}

impl Default for OptionalRegexFeatureWithState {
    fn default() -> Self {
        Self {
            feature: RegexFeature::kUnusedDummyFeature,
            enabled: false,
            engaged: false,
        }
    }
}

impl OptionalRegexFeatureWithState {
    /// Engaged with `feature` in the state `enabled`.
    ///
    /// # Panics
    ///
    /// Panics if `feature` is the dummy entry, as the C++ `CHECK_NE` does.
    pub const fn new(feature: RegexFeature, enabled: bool) -> Self {
        assert!(!matches!(feature, RegexFeature::kUnusedDummyFeature));
        Self {
            feature,
            enabled,
            engaged: true,
        }
    }

    pub const fn has_value(&self) -> bool {
        self.engaged
    }

    /// # Panics
    ///
    /// Panics if there is no value, as the C++ `CHECK` does.
    pub fn feature(&self) -> RegexFeature {
        assert!(
            self.has_value(),
            "OptionalRegexFeatureWithState has no value"
        );
        self.feature
    }

    /// # Panics
    ///
    /// Panics if there is no value, as the C++ `CHECK` does.
    pub fn enabled(&self) -> bool {
        assert!(
            self.has_value(),
            "OptionalRegexFeatureWithState has no value"
        );
        self.enabled
    }
}

/// `MatchingPattern`: a regex that is applied to a field, with the attributes
/// and control types it applies to.
///
/// The C++ patterns are `char16_t` arrays of valid text, so they are `&str`.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchingPattern {
    pub positive_pattern: &'static str,
    pub negative_pattern: &'static str,
    pub match_field_attributes: DenseSet<MatchAttribute>,
    pub form_control_types: FormControlTypeSet,
    pub feature: OptionalRegexFeatureWithState,
}

impl MatchingPattern {
    /// `MatchingPattern::IsActive`: true if the pattern should be applied based
    /// on `feature` and `active_features`.
    pub fn is_active(&self, active_features: &RegexFeatureSet) -> bool {
        if self.feature.has_value() {
            active_features.contains(self.feature.feature()) == self.feature.enabled()
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn default_match_params_has_label_name_and_text_input() {
        let params = default_match_params();
        assert_eq!(
            params.attributes.iter().collect::<Vec<_>>(),
            vec![MatchAttribute::kLabel, MatchAttribute::kName]
        );
        assert_eq!(
            params.field_types.iter().collect::<Vec<_>>(),
            vec![FormControlType::kInputText]
        );
    }

    #[test]
    fn default_match_params_with_adds_types() {
        let params = default_match_params_with(&[FormControlType::kTextArea]);
        assert!(params.field_types.contains(FormControlType::kInputText));
        assert!(params.field_types.contains(FormControlType::kTextArea));
        assert_eq!(params.field_types.size(), 2);
    }

    #[test]
    fn active_regex_features_follow_the_feature_list() {
        let mut features = FeatureList::default();
        // Each regex feature is active exactly when its base feature is enabled
        // in the list, whatever its default is.
        features.set_enabled(&features::AUTOFILL_GREEK_REGEXES, true);
        let active = get_active_regex_features(&features);
        assert!(active.contains(RegexFeature::kAutofillGreekRegexes));
        assert!(!active.contains(RegexFeature::kUnusedDummyFeature));
        features.set_enabled(&features::AUTOFILL_GREEK_REGEXES, false);
        assert!(!get_active_regex_features(&features).contains(RegexFeature::kAutofillGreekRegexes));
    }

    #[test]
    fn matching_pattern_without_feature_is_always_active() {
        let pattern = MatchingPattern {
            positive_pattern: "a",
            negative_pattern: "",
            match_field_attributes: DenseSet::default(),
            form_control_types: FormControlTypeSet::default(),
            feature: OptionalRegexFeatureWithState::default(),
        };
        assert!(pattern.is_active(&RegexFeatureSet::default()));
    }

    #[test]
    fn matching_pattern_with_feature_checks_state() {
        let pattern = MatchingPattern {
            positive_pattern: "a",
            negative_pattern: "",
            match_field_attributes: DenseSet::default(),
            form_control_types: FormControlTypeSet::default(),
            feature: OptionalRegexFeatureWithState::new(RegexFeature::kAutofillGreekRegexes, true),
        };
        let mut active = RegexFeatureSet::default();
        assert!(!pattern.is_active(&active));
        active.insert(RegexFeature::kAutofillGreekRegexes);
        assert!(pattern.is_active(&active));
        let disabled_when_on = MatchingPattern {
            feature: OptionalRegexFeatureWithState::new(RegexFeature::kAutofillGreekRegexes, false),
            ..pattern
        };
        assert!(!disabled_when_on.is_active(&active));
    }
}
