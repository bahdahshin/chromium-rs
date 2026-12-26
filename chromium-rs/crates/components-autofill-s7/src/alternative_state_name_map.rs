// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/geo/alternative_state_name_map.h`
//! and `.cc`.
//!
//! The C++ map is a process-wide singleton, guarded by a lock. The port keeps
//! one map per thread (`thread_local!`), so tests on different threads do not
//! share entries. The lock is a `RefCell`, because one thread uses it.
//!
//! `base::i18n::ToLower` is ICU's full Unicode lowercasing. The port uses
//! `str::to_lowercase`, which is the same for the state names of the tables.

use std::cell::RefCell;
use std::collections::BTreeMap;

use chromium_proto::components::autofill::core::browser::proto::states::StateEntry;

/// `AlternativeStateNameMap::kMaxMapSize`: the number of canonical entries a
/// map holds. Assuming a user can have at most 500 profiles, each with a
/// different state string.
const MAX_MAP_SIZE: usize = 500;

/// `AlternativeStateNameMap::CountryCode`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryCode(String);

impl CountryCode {
    /// `CountryCode(text)`.
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// `value()`.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// `AlternativeStateNameMap::StateName`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateName(String);

impl StateName {
    /// `StateName(text)`.
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// `value()`.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// `AlternativeStateNameMap::CanonicalStateName`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalStateName(String);

impl CanonicalStateName {
    /// `CanonicalStateName(text)`.
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// `value()`.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// `base::i18n::ToLower` on the key of the reverse lookup map.
fn to_lower(text: &str) -> String {
    text.to_lowercase()
}

/// `AlternativeStateNameMap`.
///
/// The C++ destructor is deleted, because the singleton lives forever. The
/// port drops the map with its thread.
#[derive(Debug, Default)]
pub struct AlternativeStateNameMap {
    /// Keyed by (country code, canonical name).
    localized_state_names_map: RefCell<BTreeMap<(CountryCode, CanonicalStateName), StateEntry>>,
    /// Keyed by (country code, lowercased state name). The C++ comparator is
    /// `CaseInsensitiveLessComparator`, which is the same for lowercased keys.
    localized_state_names_reverse_lookup_map:
        RefCell<BTreeMap<(CountryCode, String), CanonicalStateName>>,
}

thread_local! {
    static INSTANCE: AlternativeStateNameMap = AlternativeStateNameMap::default();
}

impl AlternativeStateNameMap {
    /// `GetInstance()`: runs `f` with the map of this thread.
    pub fn with_instance<R>(f: impl FnOnce(&AlternativeStateNameMap) -> R) -> R {
        INSTANCE.with(f)
    }

    /// `NormalizeStateName`: removes the characters ".", "-" and " " from the
    /// text.
    pub fn normalize_state_name(text: &StateName) -> StateName {
        StateName(
            text.0
                .chars()
                .filter(|c| !matches!(c, '.' | '-' | ' '))
                .collect(),
        )
    }

    /// The static `GetCanonicalStateName(country_code, state_name)`, which asks
    /// the map of this thread.
    pub fn canonical_state_name_for(
        country_code: &str,
        state_name: &str,
    ) -> Option<CanonicalStateName> {
        Self::with_instance(|map| {
            map.get_canonical_state_name(
                &CountryCode::new(country_code),
                &StateName::new(state_name),
                false,
            )
        })
    }

    /// `GetCanonicalStateName(country_code, state_name, is_state_name_normalized)`.
    pub fn get_canonical_state_name(
        &self,
        country_code: &CountryCode,
        state_name: &StateName,
        is_state_name_normalized: bool,
    ) -> Option<CanonicalStateName> {
        // Example: the entry ("DE", "Bavaria") with canonical name "Bayern" and
        // abbreviation "BY" puts ("DE", "Bayern"), ("DE", "BY") and ("DE",
        // "Bavaria") into the reverse lookup map. All three give
        // CanonicalStateName("Bayern").
        let normalized_state_name = if is_state_name_normalized {
            state_name.clone()
        } else {
            Self::normalize_state_name(state_name)
        };
        self.localized_state_names_reverse_lookup_map
            .borrow()
            .get(&(
                country_code.clone(),
                to_lower(normalized_state_name.value()),
            ))
            .cloned()
    }

    /// `GetEntry(country_code, state_string_from_profile)`.
    pub fn get_entry(
        &self,
        country_code: &CountryCode,
        state_string_from_profile: &StateName,
    ) -> Option<StateEntry> {
        let normalized = Self::normalize_state_name(state_string_from_profile);
        let canonical = self.get_canonical_state_name(country_code, &normalized, true)?;
        self.localized_state_names_map
            .borrow()
            .get(&(country_code.clone(), canonical))
            .cloned()
    }

    /// `AddEntry`. Does nothing if the normalized state name is already known,
    /// or if the map is full.
    pub fn add_entry(
        &self,
        country_code: &CountryCode,
        normalized_state_value_from_profile: &StateName,
        state_entry: &StateEntry,
        normalized_alternative_state_names: &[StateName],
        normalized_canonical_state_name: &CanonicalStateName,
    ) {
        // Example: AddEntry("DE", "Bavaria", {canonical "Bayern", abbreviation
        // "BY", alternative "Bavaria"}, {"Bavaria", "BY", "Bayern"}, "Bayern")
        // stores ("DE", "Bayern") -> the entry, and the three names above in
        // the reverse lookup map.
        if self
            .get_canonical_state_name(country_code, normalized_state_value_from_profile, true)
            .is_some()
        {
            return;
        }
        let mut map = self.localized_state_names_map.borrow_mut();
        if map.len() == MAX_MAP_SIZE {
            return;
        }
        map.insert(
            (
                country_code.clone(),
                normalized_canonical_state_name.clone(),
            ),
            state_entry.clone(),
        );
        let mut reverse = self.localized_state_names_reverse_lookup_map.borrow_mut();
        for alternative_name in normalized_alternative_state_names {
            reverse.insert(
                (country_code.clone(), to_lower(alternative_name.value())),
                normalized_canonical_state_name.clone(),
            );
        }
    }

    /// `IsLocalisedStateNamesMapEmpty`.
    pub fn is_localised_state_names_map_empty(&self) -> bool {
        self.localized_state_names_map.borrow().is_empty()
    }

    /// `ClearAlternativeStateNameMapForTesting`. Clears both maps.
    pub fn clear_alternative_state_name_map_for_testing(&self) {
        self.clear_alternative_state_name_map();
    }

    /// `ClearAlternativeStateNameMap`.
    fn clear_alternative_state_name_map(&self) {
        self.localized_state_names_map.borrow_mut().clear();
        self.localized_state_names_reverse_lookup_map
            .borrow_mut()
            .clear();
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    //! `alternative_state_name_map_test_util.cc`: the helpers that the tests
    //! of this module use. The default data is the German state Bavaria.

    use super::*;

    /// `test::TestStateEntry`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct TestStateEntry {
        pub canonical_name: String,
        pub abbreviations: Vec<String>,
        pub alternative_names: Vec<String>,
    }

    impl Default for TestStateEntry {
        fn default() -> Self {
            Self {
                canonical_name: "Bavaria".to_owned(),
                abbreviations: vec!["BY".to_owned()],
                alternative_names: vec!["Bayern".to_owned()],
            }
        }
    }

    /// `test::PopulateStateEntry`.
    pub fn populate_state_entry(test_state_entry: &TestStateEntry) -> StateEntry {
        StateEntry {
            canonical_name: Some(test_state_entry.canonical_name.clone()),
            abbreviations: test_state_entry.abbreviations.clone(),
            alternative_names: test_state_entry.alternative_names.clone(),
            ..Default::default()
        }
    }

    /// `test::ClearAlternativeStateNameMapForTesting`.
    pub fn clear_alternative_state_name_map_for_testing() {
        AlternativeStateNameMap::with_instance(|map| {
            map.clear_alternative_state_name_map_for_testing()
        });
    }

    /// `test::NormalizeAndConvertToUTF16`.
    pub fn normalize_and_convert(text: &str) -> StateName {
        AlternativeStateNameMap::normalize_state_name(&StateName::new(text))
    }

    /// `test::PopulateAlternativeStateNameMapForTesting`.
    pub fn populate_alternative_state_name_map_for_testing(
        country_code: &str,
        key: &str,
        test_state_entries: &[TestStateEntry],
    ) {
        AlternativeStateNameMap::with_instance(|map| {
            for test_state_entry in test_state_entries {
                let state_entry = populate_state_entry(test_state_entry);
                let mut alternatives =
                    vec![normalize_and_convert(&test_state_entry.canonical_name)];
                let canonical = CanonicalStateName::new(alternatives[0].value());
                for abbr in &test_state_entry.abbreviations {
                    alternatives.push(normalize_and_convert(abbr));
                }
                for alternative_name in &test_state_entry.alternative_names {
                    alternatives.push(normalize_and_convert(alternative_name));
                }
                map.add_entry(
                    &CountryCode::new(country_code),
                    &StateName::new(key),
                    &state_entry,
                    &alternatives,
                    &canonical,
                );
            }
        });
    }

    /// `test::PopulateAlternativeStateNameMapForTesting()` with the default
    /// arguments: ("DE", "Bavaria", {TestStateEntry()}).
    pub fn populate_default() {
        populate_alternative_state_name_map_for_testing(
            "DE",
            "Bavaria",
            &[TestStateEntry::default()],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;

    #[test]
    fn is_entry_added_to_map() {
        clear_alternative_state_name_map_for_testing();
        populate_default();
        assert!(!AlternativeStateNameMap::with_instance(|map| {
            map.is_localised_state_names_map_empty()
        }));
    }

    #[test]
    fn state_canonical_string() {
        clear_alternative_state_name_map_for_testing();
        populate_default();
        for valid_match in [
            "Bavaria", "BY", "Bayern", "by", "BAVARIA", "B.Y", "BAYern", "B-Y",
        ] {
            assert!(
                AlternativeStateNameMap::canonical_state_name_for("DE", valid_match).is_some(),
                "{valid_match}"
            );
        }
        assert_eq!(
            AlternativeStateNameMap::canonical_state_name_for("US", "Bavaria"),
            None
        );
        assert_eq!(
            AlternativeStateNameMap::canonical_state_name_for("DE", ""),
            None
        );
        assert_eq!(
            AlternativeStateNameMap::canonical_state_name_for("", ""),
            None
        );
    }

    #[test]
    fn separate_entry_for_different_countries() {
        clear_alternative_state_name_map_for_testing();
        populate_alternative_state_name_map_for_testing(
            "DE",
            "Bavaria",
            &[TestStateEntry::default()],
        );
        populate_alternative_state_name_map_for_testing(
            "US",
            "Bavaria",
            &[TestStateEntry::default()],
        );
        assert!(AlternativeStateNameMap::canonical_state_name_for("DE", "Bavaria").is_some());
        assert!(AlternativeStateNameMap::canonical_state_name_for("US", "Bavaria").is_some());
    }

    #[test]
    fn strip_text() {
        for (input, expected) in [
            ("B.Y", "BY"),
            ("The Golden Sun", "TheGoldenSun"),
            ("Bavaria - BY", "BavariaBY"),
        ] {
            assert_eq!(
                AlternativeStateNameMap::normalize_state_name(&StateName::new(input)).value(),
                expected
            );
        }
    }

    #[test]
    fn get_entry() {
        clear_alternative_state_name_map_for_testing();
        populate_default();
        AlternativeStateNameMap::with_instance(|map| {
            assert_eq!(
                map.get_entry(&CountryCode::new("DE"), &StateName::new("Random")),
                None
            );
            let entry = map
                .get_entry(&CountryCode::new("DE"), &StateName::new("Bavaria"))
                .expect("entry");
            assert!(entry.canonical_name.is_some());
            assert_eq!(entry.canonical_name(), "Bavaria");
            assert_eq!(entry.abbreviations, vec!["BY".to_owned()]);
            assert_eq!(entry.alternative_names, vec!["Bayern".to_owned()]);
        });
    }
}
