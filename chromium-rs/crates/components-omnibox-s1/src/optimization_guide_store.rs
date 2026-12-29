// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `components/optimization_guide/core/hints/optimization_guide_store.h`
//! and `.cc` that the hint update data needs: the store entry types, the
//! metadata types, and the key prefixes.
//!
//! The rest of `OptimizationGuideStore` (the database, its status and its
//! loading) is not in this crate. Its key functions are static in C++, so they
//! are free functions here.
//!
//! Differences from the C++:
//! - `base::NumberToString(int)` is `to_string`, and `base::Version::GetString`
//!   is [`Version::get_string`].

use components_update_client_s1::version::Version;

/// `OptimizationGuideStore::EntryKey`. The keys are built from ASCII digits and
/// from the hint keys, which are UTF-8.
pub type EntryKey = String;

/// `OptimizationGuideStore::EntryKeyPrefix`.
pub type EntryKeyPrefix = String;

/// `kKeySectionDelimiter`.
const KEY_SECTION_DELIMITER: char = '_';

/// `OptimizationGuideStore::StoreEntryType`. The order and the values cannot be
/// changed, because they are stored in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StoreEntryType {
    Empty = 0,
    Metadata = 1,
    ComponentHint = 2,
    FetchedHint = 3,
    PredictionModel = 4,
    /// Deprecated.
    DeprecatedHostModelFeatures = 5,
}

impl StoreEntryType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DeprecatedHostModelFeatures;
}

/// `OptimizationGuideStore::MetadataType`. The order and the values cannot be
/// changed, because they are stored in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetadataType {
    Schema = 1,
    Component = 2,
    Fetched = 3,
    /// Deprecated.
    DeprecatedHostModelFeatures = 4,
}

/// `OptimizationGuideStore::GetMetadataEntryKeyPrefix()`: the prefix of every
/// metadata entry, "1_".
pub fn get_metadata_entry_key_prefix() -> EntryKeyPrefix {
    format!(
        "{}{}",
        StoreEntryType::Metadata as i32,
        KEY_SECTION_DELIMITER
    )
}

/// `OptimizationGuideStore::GetMetadataTypeEntryKey(MetadataType)`: "1_[MetadataType]".
pub fn get_metadata_type_entry_key(metadata_type: MetadataType) -> EntryKey {
    format!(
        "{}{}",
        get_metadata_entry_key_prefix(),
        metadata_type as i32
    )
}

/// `OptimizationGuideStore::GetComponentHintEntryKeyPrefixWithoutVersion()`: the
/// prefix of every component hint entry, "2_".
pub fn get_component_hint_entry_key_prefix_without_version() -> EntryKeyPrefix {
    format!(
        "{}{}",
        StoreEntryType::ComponentHint as i32,
        KEY_SECTION_DELIMITER
    )
}

/// `OptimizationGuideStore::GetComponentHintEntryKeyPrefix(base::Version)`:
/// "2_[component_version]_".
pub fn get_component_hint_entry_key_prefix(component_version: &Version) -> EntryKeyPrefix {
    format!(
        "{}{}{}",
        get_component_hint_entry_key_prefix_without_version(),
        component_version.get_string(),
        KEY_SECTION_DELIMITER
    )
}

/// `OptimizationGuideStore::GetFetchedHintEntryKeyPrefix()`: "3_".
pub fn get_fetched_hint_entry_key_prefix() -> EntryKeyPrefix {
    format!(
        "{}{}",
        StoreEntryType::FetchedHint as i32,
        KEY_SECTION_DELIMITER
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_prefixes_match_the_cpp_examples() {
        // The examples in optimization_guide_store.h.
        assert_eq!("1_1", get_metadata_type_entry_key(MetadataType::Schema));
        assert_eq!("1_2", get_metadata_type_entry_key(MetadataType::Component));
        assert_eq!("2_", get_component_hint_entry_key_prefix_without_version());
        assert_eq!(
            "2_55_",
            get_component_hint_entry_key_prefix(&Version::parse("55"))
        );
        assert_eq!("3_", get_fetched_hint_entry_key_prefix());
        assert_eq!("1_", get_metadata_entry_key_prefix());
    }
}
