// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `chrome_labs_model.rs`, ported from `chrome_labs_model_unittest.cc`.
//!
//! The C++ tests look up each lab in `about_flags`, which is not in this tree.
//! The lookup is a fake table here, and it is used by the loops over the labs.
//! The product has no labs, so the loops of the two C++ tests do nothing. The
//! tests after them set labs with [`ScopedChromeLabsModelDataForTesting`] so
//! that the loops run.

use chromium_base::strings::trim_ascii_whitespace;
use components_variations_s2::channel::Channel;

use crate::chrome_labs_model::{
    ChromeLabsModel, LabInfo, ScopedChromeLabsModelDataForTesting, U16String,
};

/// `flags_ui::FeatureEntry::Type`, for the two kinds the tests check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryType {
    FeatureValue,
    FeatureWithParamsValue,
    /// Any other kind, which the tests reject.
    Other,
}

/// The entry of one feature in the flags list.
#[derive(Clone, Debug)]
struct FakeFeatureEntry {
    entry_type: EntryType,
    /// `feature.feature_variations[i].description_text`.
    variation_descriptions: Vec<&'static str>,
}

/// `about_flags::GetCurrentFlagsState()->FindFeatureEntryByName()`, as a fake
/// table.
fn find_feature_entry_by_name(name: &str) -> Option<FakeFeatureEntry> {
    match name {
        "feature-value" => Some(FakeFeatureEntry {
            entry_type: EntryType::FeatureValue,
            variation_descriptions: Vec::new(),
        }),
        "feature-with-params" => Some(FakeFeatureEntry {
            entry_type: EntryType::FeatureWithParamsValue,
            variation_descriptions: vec!["Fast - mode", "Slow mode"],
        }),
        "other" => Some(FakeFeatureEntry {
            entry_type: EntryType::Other,
            variation_descriptions: Vec::new(),
        }),
        _ => None,
    }
}

/// `CanonicalizeString`: removes the `-`, trims the whitespace, and lowers the
/// ASCII letters.
fn canonicalize_string(original_string: &str) -> String {
    let new_string: String = original_string.chars().filter(|c| *c != '-').collect();
    trim_ascii_whitespace(&new_string).to_ascii_lowercase()
}

/// `base::UTF16ToUTF8` for the test data, which is valid text.
fn utf16_to_utf8(text: &U16String) -> String {
    String::from_utf16(text).unwrap_or_default()
}

fn utf16(text: &str) -> U16String {
    text.encode_utf16().collect()
}

/// The lab of the test data, for `internal_name`.
fn lab(internal_name: &str, variations: &[&str]) -> LabInfo {
    LabInfo::new(
        internal_name,
        utf16("Visible name"),
        utf16("Visible description"),
        "feedback",
        Channel::Beta,
        variations.iter().map(|text| utf16(text)).collect(),
    )
}

#[test]
fn check_features_have_supported_types() {
    let model = ChromeLabsModel::new();
    for lab in model.get_lab_info() {
        let entry = find_feature_entry_by_name(&lab.internal_name)
            .unwrap_or_else(|| panic!("no flag named {}", lab.internal_name));
        assert!(
            entry.entry_type == EntryType::FeatureValue
                || entry.entry_type == EntryType::FeatureWithParamsValue
        );
    }
}

#[test]
fn check_feature_with_params_variations() {
    let model = ChromeLabsModel::new();
    for lab in model.get_lab_info() {
        let entry = find_feature_entry_by_name(&lab.internal_name)
            .unwrap_or_else(|| panic!("no flag named {}", lab.internal_name));
        if entry.entry_type == EntryType::FeatureWithParamsValue {
            let translated_descriptions = &lab.translated_feature_variation_descriptions;
            assert_eq!(
                entry.variation_descriptions.len(),
                translated_descriptions.len()
            );
            for (translated, original) in translated_descriptions
                .iter()
                .zip(entry.variation_descriptions.iter())
            {
                assert_eq!(
                    canonicalize_string(&utf16_to_utf8(translated)),
                    canonicalize_string(original)
                );
            }
        }
    }
}

/// The checks of the two tests above, on labs that a test sets. They must pass
/// for a correct lab, and fail for a wrong one.
#[test]
fn checks_run_on_the_labs_of_the_test_data() {
    let mut scoped = ScopedChromeLabsModelDataForTesting::new();
    scoped.set_model_data_for_testing(&[
        lab("feature-value", &[]),
        lab("feature-with-params", &["Fast - mode", "Slow mode"]),
    ]);
    let model = ChromeLabsModel::get_instance();
    let labs = model.get_lab_info();
    assert_eq!(labs.len(), 2);

    for lab in &labs {
        let entry = find_feature_entry_by_name(&lab.internal_name);
        assert!(entry.is_some());
        let Some(entry) = entry else { continue };
        assert_ne!(entry.entry_type, EntryType::Other);
        if entry.entry_type == EntryType::FeatureWithParamsValue {
            for (translated, original) in lab
                .translated_feature_variation_descriptions
                .iter()
                .zip(entry.variation_descriptions.iter())
            {
                assert_eq!(
                    canonicalize_string(&utf16_to_utf8(translated)),
                    canonicalize_string(original)
                );
            }
        }
    }
}

#[test]
fn canonicalize_removes_dashes_and_case() {
    // The dash is removed, and the spaces around it stay.
    assert_eq!(canonicalize_string(" Fast - Mode "), "fast  mode");
    assert_eq!(canonicalize_string(" Slow-Mode "), "slowmode");
}

/// The test data is removed when the scope ends.
#[test]
fn test_data_is_removed_when_the_scope_ends() {
    {
        let mut scoped = ScopedChromeLabsModelDataForTesting::new();
        scoped.set_model_data_for_testing(&[lab("feature-value", &[])]);
        assert_eq!(ChromeLabsModel::new().get_lab_info().len(), 1);
    }
    assert!(ChromeLabsModel::new().get_lab_info().is_empty());
}
