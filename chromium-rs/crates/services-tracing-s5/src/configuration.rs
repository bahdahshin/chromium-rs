// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/public/cpp/tracked/configuration.{h,cc}`.

use std::borrow::Borrow;

use chromium_mojom::services::preferences::public::mojom::preferences as mojom;

/// `prefs::TrackedPreferenceMetadata`: one entry of a tracked configuration.
/// `name` is the C++ `const char*`, which every caller passes as a literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackedPreferenceMetadata {
    pub reporting_id: usize,
    pub name: &'static str,
    pub enforcement_level: mojom::TrackedPreferenceMetadata_EnforcementLevel,
    pub strategy: mojom::TrackedPreferenceMetadata_PrefTrackingStrategy,
    pub value_type: mojom::TrackedPreferenceMetadata_ValueType,
}

/// `mojom::TrackedPreferenceMetadataPtr`. A null pointer is `None`.
pub type TrackedPreferenceMetadataPtr = Option<Box<mojom::TrackedPreferenceMetadata>>;

/// `ConstructTrackedMetadata()`: copies one entry into a new mojom struct.
/// The C++ `New()` never gives a null pointer, so this never returns `None`.
pub fn construct_tracked_metadata(
    metadata: &TrackedPreferenceMetadata,
) -> TrackedPreferenceMetadataPtr {
    Some(Box::new(mojom::TrackedPreferenceMetadata {
        // `size_t` to `uint64_t`: the same width on every 64-bit target.
        reporting_id: metadata.reporting_id as u64,
        name: metadata.name.to_owned(),
        enforcement_level: metadata.enforcement_level,
        strategy: metadata.strategy,
        value_type: metadata.value_type,
    }))
}

/// `ConstructTrackedConfiguration()`: converts each entry, in order.
pub fn construct_tracked_configuration<I>(configuration: I) -> Vec<TrackedPreferenceMetadataPtr>
where
    I: IntoIterator,
    I::Item: Borrow<TrackedPreferenceMetadata>,
{
    configuration
        .into_iter()
        .map(|metadata| construct_tracked_metadata(metadata.borrow()))
        .collect()
}

/// `CloneTrackedConfiguration()`: clones each entry. A null entry stays null,
/// as the C++ `StructPtr::Clone()` keeps it.
pub fn clone_tracked_configuration(
    configuration: &[TrackedPreferenceMetadataPtr],
) -> Vec<TrackedPreferenceMetadataPtr> {
    configuration.iter().map(Clone::clone).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: TrackedPreferenceMetadata = TrackedPreferenceMetadata {
        reporting_id: 7,
        name: "browser.homepage",
        enforcement_level: mojom::TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD,
        strategy: mojom::TrackedPreferenceMetadata_PrefTrackingStrategy::SPLIT,
        value_type: mojom::TrackedPreferenceMetadata_ValueType::PERSONAL,
    };

    const OTHER: TrackedPreferenceMetadata = TrackedPreferenceMetadata {
        reporting_id: 0,
        name: "",
        enforcement_level: mojom::TrackedPreferenceMetadata_EnforcementLevel::NO_ENFORCEMENT,
        strategy: mojom::TrackedPreferenceMetadata_PrefTrackingStrategy::ATOMIC,
        value_type: mojom::TrackedPreferenceMetadata_ValueType::IMPERSONAL,
    };

    #[test]
    fn construct_copies_every_field() {
        let made = construct_tracked_metadata(&SAMPLE).expect("New() never gives null");
        assert_eq!(made.reporting_id, 7);
        assert_eq!(made.name, "browser.homepage");
        assert_eq!(
            made.enforcement_level,
            mojom::TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD
        );
        assert_eq!(
            made.strategy,
            mojom::TrackedPreferenceMetadata_PrefTrackingStrategy::SPLIT
        );
        assert_eq!(
            made.value_type,
            mojom::TrackedPreferenceMetadata_ValueType::PERSONAL
        );
    }

    #[test]
    fn construct_keeps_the_order_and_the_empty_name() {
        let made = construct_tracked_configuration([SAMPLE, OTHER]);
        assert_eq!(made.len(), 2);
        assert_eq!(
            made[0].as_deref().map(|m| m.name.as_str()),
            Some("browser.homepage")
        );
        let second = made[1].as_deref().expect("non-null");
        assert_eq!(second.reporting_id, 0);
        assert_eq!(second.name, "");
        assert_eq!(
            second.enforcement_level,
            mojom::TrackedPreferenceMetadata_EnforcementLevel::NO_ENFORCEMENT
        );
        assert_eq!(
            second.value_type,
            mojom::TrackedPreferenceMetadata_ValueType::IMPERSONAL
        );
    }

    #[test]
    fn construct_takes_references_too() {
        let table = [SAMPLE];
        let made = construct_tracked_configuration(table.iter());
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].as_deref().map(|m| m.reporting_id), Some(7));
    }

    #[test]
    fn construct_of_nothing_is_empty() {
        let made = construct_tracked_configuration(std::iter::empty::<TrackedPreferenceMetadata>());
        assert!(made.is_empty());
    }

    #[test]
    fn clone_makes_equal_copies() {
        let original = construct_tracked_configuration([SAMPLE, OTHER]);
        let cloned = clone_tracked_configuration(&original);
        assert_eq!(cloned, original);
    }

    #[test]
    fn clone_keeps_null_entries_null() {
        let original: Vec<TrackedPreferenceMetadataPtr> =
            vec![None, construct_tracked_metadata(&SAMPLE)];
        let cloned = clone_tracked_configuration(&original);
        assert_eq!(cloned.len(), 2);
        assert!(cloned[0].is_none());
        assert_eq!(cloned[1].as_deref().map(|m| m.reporting_id), Some(7));
    }

    #[test]
    fn clone_is_independent_of_the_original() {
        let original = construct_tracked_configuration([SAMPLE]);
        let mut cloned = clone_tracked_configuration(&original);
        if let Some(entry) = cloned[0].as_deref_mut() {
            entry.name = "changed".to_owned();
        }
        assert_eq!(
            original[0].as_deref().map(|m| m.name.as_str()),
            Some("browser.homepage")
        );
    }
}
