// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super`], ported from
//! `choice_completion_metadata_store_unittest.cc`.
//!
//! The C++ `version_info::GetVersion()` is replaced by [`CURRENT_VERSION`], and
//! `base::Time::Now()` by the clock of the fixture. The C++ global feature list
//! is replaced by a [`FeatureList`] that the fixture swaps where the C++ test
//! used `ScopedFeatureList`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_policy_s2::search_engines::search_engine_choice::search_engine_choice_switches::REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS;
use components_policy_s2::search_engines::search_engines_pref_names::prefs;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_regional_capabilities_s1::program_settings::{serialize_program, Program};
use components_update_client_s1::version::Version;

use super::*;
use crate::test_support::make_prefs;

/// The Chrome version of the tests, which replaces `version_info::GetVersion()`.
const CURRENT_VERSION: &str = "150.0.0.0";

/// Duplicated from the store to verify the persisted pref name without exposing
/// it outside the store.
const PERSISTED_METADATA_PREF: &str = "default_search_provider.choice_screen_completion_metadata";

fn current_version() -> Version {
    Version::parse(CURRENT_VERSION)
}

/// `base::Time` as `ToDeltaSinceWindowsEpoch().InSeconds()` gives it.
fn secs(time: Time) -> i64 {
    time.since_origin().in_secs()
}

/// `TruncateToSeconds()`: the legacy flat prefs keep seconds only.
fn truncate_to_seconds(time: Time) -> Time {
    Time::from_origin(TimeDelta::from_secs(time.since_origin().in_secs()))
}

fn sorted(mut records: Vec<ChoiceCompletionMetadata>) -> Vec<ChoiceCompletionMetadata> {
    records.sort_by_key(|record| record.serialized_program);
    records
}

fn valid_entry(version: &str, timestamp: Time) -> Value {
    Value::Dict(Dict::from([
        ("version".to_owned(), Value::String(version.to_owned())),
        ("timestamp".to_owned(), time_to_value(timestamp)),
    ]))
}

/// The C++ fixture `ChoiceCompletionMetadataStoreTest`.
struct Fixture {
    clock: TaskQueue,
    prefs: Rc<components_prefs_s2::pref_service::PrefService>,
    features: RefCell<Rc<FeatureList>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            clock: TaskQueue::default(),
            prefs: make_prefs(ChoiceCompletionMetadataStore::register_profile_prefs),
            features: RefCell::new(Rc::new(FeatureList::default())),
        }
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    fn store(&self) -> ChoiceCompletionMetadataStore<'_> {
        ChoiceCompletionMetadataStore::new(
            &self.prefs,
            self.features.borrow().clone(),
            current_version(),
        )
    }

    /// `ScopedFeatureList::InitAndEnableFeature` or `InitAndDisableFeature` of
    /// `kRememberChoiceCompletionsInOtherRegions`, after `Reset()`.
    fn set_remember_feature(&self, enabled: bool) {
        let mut list = FeatureList::default();
        list.set_enabled(&REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS, enabled);
        *self.features.borrow_mut() = Rc::new(list);
    }

    fn enable_feature(&self) {
        self.set_remember_feature(true);
    }

    fn disable_feature(&self) {
        self.set_remember_feature(false);
    }

    /// The C++ `MakeMetadata()`: a record `age` before now, truncated to seconds.
    fn make_metadata(
        &self,
        program: Program,
        version: &str,
        age: TimeDelta,
    ) -> ChoiceCompletionMetadata {
        ChoiceCompletionMetadata {
            timestamp: truncate_to_seconds(self.now() - age),
            version: Version::parse(version),
            serialized_program: serialize_program(program),
            one_time_reminder_timestamp: None,
            last_recurring_reminder_timestamp: None,
        }
    }

    /// `SetLegacyCompletionPrefs()`.
    fn set_legacy_completion_prefs(&self, metadata: &ChoiceCompletionMetadata) {
        self.prefs.set_int64(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
            secs(metadata.timestamp),
        );
        self.prefs.set_string(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION,
            &metadata.version.get_string(),
        );
        self.prefs.set_integer(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM,
            metadata.serialized_program,
        );
    }

    fn set_legacy_timestamp(&self, timestamp: i64) {
        self.prefs.set_int64(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
            timestamp,
        );
    }

    fn set_legacy_version(&self, version: &str) {
        self.prefs.set_string(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION,
            version,
        );
    }

    fn set_legacy_program(&self, program: i32) {
        self.prefs.set_integer(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM,
            program,
        );
    }

    fn legacy_program(&self) -> i32 {
        self.prefs
            .get_integer(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM)
    }

    fn legacy_version(&self) -> String {
        self.prefs
            .get_string(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION)
    }

    fn has_pref(&self, path: &str) -> bool {
        self.prefs.has_pref_path(path)
    }

    fn has_legacy_prefs(&self) -> (bool, bool, bool) {
        (
            self.has_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP),
            self.has_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION),
            self.has_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM),
        )
    }

    fn has_metadata_dict_pref(&self) -> bool {
        self.has_pref(PERSISTED_METADATA_PREF)
    }

    fn metadata_dict(&self) -> Dict {
        self.prefs.get_dict(PERSISTED_METADATA_PREF)
    }

    fn set_metadata_dict(&self, dict: Dict) {
        self.prefs.set_dict(PERSISTED_METADATA_PREF, dict);
    }
}

/// `EXPECT_THAT(result, ValueIs(UnorderedElementsAre(...)))` for the set of
/// all persisted records.
fn assert_all_metadata(
    result: ChoiceCompletionMetadataSetOrError,
    expected: Vec<ChoiceCompletionMetadata>,
) {
    let set = result.expect("the records are valid");
    let got: Vec<ChoiceCompletionMetadata> = set.iter().cloned().collect();
    assert_eq!(sorted(expected), sorted(got));
}

#[test]
fn get_metadata_for_program_success() {
    let fx = Fixture::new();
    let now = fx.now();
    let version = current_version();

    fx.prefs.set_int64(
        prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
        secs(now),
    );
    fx.set_legacy_version(&version.get_string());
    fx.set_legacy_program(serialize_program(Program::Taiyaki));

    let metadata = fx
        .store()
        .get_metadata_for_program(serialize_program(Program::Taiyaki));
    let metadata = metadata.expect("the record of Taiyaki is valid");
    assert_eq!(secs(now), secs(metadata.timestamp));
    assert_eq!(version, metadata.version);
    assert_eq!(
        serialize_program(Program::Taiyaki),
        metadata.serialized_program
    );

    // Waffle is not the program of the record.
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
    // Also query a program that sorts before `Taiyaki`, so the lookup exercises
    // the ordering when the program is not found.
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Default))
            .err()
    );
}

#[test]
fn get_metadata_for_program_success_legacy() {
    let fx = Fixture::new();
    let now = fx.now();
    let version = current_version();

    fx.set_legacy_timestamp(secs(now));
    fx.set_legacy_version(&version.get_string());

    // The program pref is not set, so the record is Waffle, the only program
    // before the program was persisted.
    let metadata = fx
        .store()
        .get_metadata_for_program(serialize_program(Program::Waffle));
    let metadata = metadata.expect("the legacy record is valid");
    assert_eq!(secs(now), secs(metadata.timestamp));
    assert_eq!(version, metadata.version);
    assert_eq!(
        serialize_program(Program::Waffle),
        metadata.serialized_program
    );
}

#[test]
fn get_metadata_for_program_error_absent() {
    let fx = Fixture::new();
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_metadata_for_program_error_missing_version() {
    let fx = Fixture::new();
    fx.set_legacy_timestamp(secs(fx.now()));
    assert_eq!(
        Some(ParseError::MissingVersion),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_metadata_for_program_error_invalid_version() {
    let fx = Fixture::new();
    fx.set_legacy_timestamp(secs(fx.now()));
    fx.set_legacy_version("invalid");
    assert_eq!(
        Some(ParseError::InvalidVersion),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_metadata_for_program_error_missing_timestamp() {
    let fx = Fixture::new();
    fx.set_legacy_version(&current_version().get_string());
    assert_eq!(
        Some(ParseError::MissingTimestamp),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_metadata_for_program_error_null_timestamp() {
    let fx = Fixture::new();
    fx.set_legacy_timestamp(0);
    fx.set_legacy_version(&current_version().get_string());
    assert_eq!(
        Some(ParseError::NullTimestamp),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_metadata_for_program_error_invalid_program() {
    let fx = Fixture::new();
    fx.set_legacy_timestamp(secs(fx.now()));
    fx.set_legacy_version(&current_version().get_string());
    fx.set_legacy_program(-1);
    assert_eq!(
        Some(ParseError::InvalidProgram),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Waffle))
            .err()
    );
}

#[test]
fn get_all_metadata() {
    let fx = Fixture::new();
    assert_eq!(
        Some(ParseError::Absent),
        fx.store().get_all_metadata().err()
    );

    let now = fx.now();
    let version = current_version();
    let taiyaki_program = serialize_program(Program::Taiyaki);
    fx.set_legacy_timestamp(secs(now));
    fx.set_legacy_version(&version.get_string());
    fx.set_legacy_program(taiyaki_program);

    let valid_metadata = fx
        .store()
        .get_all_metadata()
        .expect("the legacy record is valid");
    assert_eq!(1, valid_metadata.len());
    let persisted_entry = valid_metadata.iter().next().expect("one record");
    assert_eq!(secs(now), secs(persisted_entry.timestamp));
    assert_eq!(version, persisted_entry.version);
    assert_eq!(taiyaki_program, persisted_entry.serialized_program);

    fx.set_legacy_program(-1);
    assert_eq!(
        Some(ParseError::InvalidProgram),
        fx.store().get_all_metadata().err()
    );
}

#[test]
fn set_all_metadata() {
    let fx = Fixture::new();
    fx.disable_feature();

    // The newest timestamp is on the middle program in set order (`Default` <
    // `Taiyaki` < `Waffle`), so neither first-wins nor last-wins selection
    // passes.
    let now = fx.now();
    let older_metadata = ChoiceCompletionMetadata {
        timestamp: now - TimeDelta::from_days(3),
        version: Version::parse("1.0.0.0"),
        serialized_program: serialize_program(Program::Default),
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    };
    let newer_metadata = ChoiceCompletionMetadata {
        timestamp: now - TimeDelta::from_hours(1),
        version: current_version(),
        serialized_program: serialize_program(Program::Taiyaki),
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    };
    let middle_metadata = ChoiceCompletionMetadata {
        timestamp: now - TimeDelta::from_days(1),
        version: Version::parse("2.0.0.0"),
        serialized_program: serialize_program(Program::Waffle),
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    };

    assert!(older_metadata.serialized_program < newer_metadata.serialized_program);
    assert!(newer_metadata.serialized_program < middle_metadata.serialized_program);
    let records = ChoiceCompletionMetadataSet::from_records([
        older_metadata,
        newer_metadata.clone(),
        middle_metadata,
    ]);
    fx.store().set_all_metadata(&records);

    let persisted = fx
        .store()
        .get_all_metadata()
        .expect("the legacy record is valid");
    assert_eq!(1, persisted.len());
    let persisted_entry = persisted.iter().next().expect("one record");
    assert_eq!(
        secs(newer_metadata.timestamp),
        secs(persisted_entry.timestamp)
    );
    assert_eq!(newer_metadata.version, persisted_entry.version);
    assert_eq!(
        newer_metadata.serialized_program,
        persisted_entry.serialized_program
    );

    // Passing an empty set clears all completion metadata prefs.
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::default());
    assert_eq!(
        Some(ParseError::Absent),
        fx.store().get_all_metadata().err()
    );
    assert_eq!((false, false, false), fx.has_legacy_prefs());
}

#[test]
fn get_completion_timestamp() {
    let fx = Fixture::new();
    assert_eq!(None, fx.store().get_completion_timestamp());

    let now = fx.now();
    fx.store().set_metadata(&ChoiceCompletionMetadata {
        timestamp: now,
        version: current_version(),
        serialized_program: serialize_program(Program::Waffle),
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    });

    let timestamp = fx
        .store()
        .get_completion_timestamp()
        .expect("a completion is stored");
    assert_eq!(secs(now), secs(timestamp));
}

#[test]
fn get_latest_metadata() {
    let fx = Fixture::new();
    fx.disable_feature();

    assert_eq!(
        Some(ParseError::Absent),
        fx.store().get_latest_metadata().err()
    );

    let now = fx.now();
    let version = current_version();
    let taiyaki_program = serialize_program(Program::Taiyaki);
    fx.store().set_metadata(&ChoiceCompletionMetadata {
        timestamp: now,
        version: version.clone(),
        serialized_program: taiyaki_program,
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    });

    let latest = fx
        .store()
        .get_latest_metadata()
        .expect("the record is valid");
    assert_eq!(secs(now), secs(latest.timestamp));
    assert_eq!(version, latest.version);
    assert_eq!(taiyaki_program, latest.serialized_program);

    fx.set_legacy_program(-1);
    assert_eq!(
        Some(ParseError::InvalidProgram),
        fx.store().get_latest_metadata().err()
    );
}

#[test]
fn remember_choice_completions_legacy_fallback_and_lazy_migration() {
    let fx = Fixture::new();
    fx.enable_feature();
    let waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(1));
    let scone = fx.make_metadata(Program::Scone, "2.0.0.0", TimeDelta::from_days(2));

    // Pre-existing legacy completion stored only in flat prefs.
    fx.set_legacy_completion_prefs(&waffle);

    assert_eq!(
        Ok(waffle.clone()),
        fx.store()
            .get_metadata_for_program(waffle.serialized_program)
    );
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(scone.serialized_program)
            .err()
    );

    // Recording Scone lazily copies Waffle into the dictionary and dual-writes
    // Scone to legacy flat prefs.
    fx.store().set_metadata(&scone);
    assert_eq!(
        Ok(waffle.clone()),
        fx.store()
            .get_metadata_for_program(waffle.serialized_program)
    );
    assert_eq!(
        Ok(scone.clone()),
        fx.store()
            .get_metadata_for_program(scone.serialized_program)
    );
    assert_all_metadata(
        fx.store().get_all_metadata(),
        vec![waffle.clone(), scone.clone()],
    );
    assert_eq!(Ok(waffle.clone()), fx.store().get_latest_metadata());
    assert_eq!(
        Some(waffle.timestamp),
        fx.store().get_completion_timestamp()
    );
    assert_eq!(scone.serialized_program, fx.legacy_program());

    // Updating an existing program entry in the dictionary preserves other
    // programs' entries.
    let updated_waffle = fx.make_metadata(Program::Waffle, "3.0.0.0", TimeDelta::from_hours(1));
    fx.store().set_metadata(&updated_waffle);
    assert_all_metadata(fx.store().get_all_metadata(), vec![updated_waffle, scone]);
}

#[test]
fn remember_choice_completions_lazy_migration_edge_cases() {
    let fx = Fixture::new();
    fx.enable_feature();

    let old_waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(3));
    let new_waffle = fx.make_metadata(Program::Waffle, "2.0.0.0", TimeDelta::from_hours(1));

    // Same-program legacy entry is replaced by the new write.
    fx.set_legacy_completion_prefs(&old_waffle);
    fx.store().set_metadata(&new_waffle);
    assert_all_metadata(fx.store().get_all_metadata(), vec![new_waffle]);

    // Malformed legacy prefs with an empty dictionary are skipped on migration
    // and overwritten with the new completion.
    fx.store().clear_all_metadata();
    fx.set_legacy_timestamp(secs(old_waffle.timestamp));
    assert_eq!(
        Some(ParseError::MissingVersion),
        fx.store().get_all_metadata().err()
    );
    let scone = fx.make_metadata(Program::Scone, "3.0.0.0", TimeDelta::from_days(1));
    fx.store().set_metadata(&scone);
    assert_all_metadata(fx.store().get_all_metadata(), vec![scone]);
}

#[test]
fn remember_choice_completions_dict_is_authoritative_over_legacy() {
    let fx = Fixture::new();
    fx.enable_feature();

    let waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(2));
    let scone = fx.make_metadata(Program::Scone, "2.0.0.0", TimeDelta::from_days(1));
    let taiyaki = fx.make_metadata(Program::Taiyaki, "3.0.0.0", TimeDelta::from_hours(2));

    fx.store().set_metadata(&waffle);
    // Diverge legacy prefs from the dictionary. Reads and subsequent writes must
    // ignore legacy prefs once the dictionary is populated.
    fx.set_legacy_completion_prefs(&scone);
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(scone.serialized_program)
            .err()
    );
    assert_all_metadata(fx.store().get_all_metadata(), vec![waffle.clone()]);

    fx.store().set_metadata(&taiyaki);
    assert_all_metadata(fx.store().get_all_metadata(), vec![waffle, taiyaki]);
}

#[test]
fn remember_choice_completions_bulk_set_all_metadata_and_replacement() {
    let fx = Fixture::new();
    fx.enable_feature();

    // The newest timestamp is on the middle program in set order (`Taiyaki` <
    // `Waffle` < `Scone`), so neither first-wins nor last-wins selection passes
    // for the legacy dual-write.
    let taiyaki = fx.make_metadata(Program::Taiyaki, "1.0.0.0", TimeDelta::from_days(3));
    let waffle = fx.make_metadata(Program::Waffle, "2.0.0.0", TimeDelta::from_hours(1));
    let scone = fx.make_metadata(Program::Scone, "3.0.0.0", TimeDelta::from_days(1));

    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::from_records([
            taiyaki.clone(),
            waffle.clone(),
            scone.clone(),
        ]));
    assert_all_metadata(
        fx.store().get_all_metadata(),
        vec![taiyaki.clone(), waffle.clone(), scone],
    );
    assert_eq!(waffle.serialized_program, fx.legacy_program());
    assert_eq!(waffle.version.get_string(), fx.legacy_version());

    // Replacing with a different set removes previously stored programs.
    let taiyaki_updated = fx.make_metadata(Program::Taiyaki, "4.0.0.0", TimeDelta::from_hours(2));
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::from_records([
            taiyaki_updated.clone(),
        ]));
    assert_all_metadata(fx.store().get_all_metadata(), vec![taiyaki_updated]);
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(waffle.serialized_program)
            .err()
    );

    // Passing an empty set clears both dictionary and legacy completion prefs.
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::default());
    assert!(!fx.has_metadata_dict_pref());
    assert_eq!((false, false, false), fx.has_legacy_prefs());
    assert_eq!(
        Some(ParseError::Absent),
        fx.store().get_all_metadata().err()
    );
}

#[test]
fn remember_choice_completions_rollback_to_legacy() {
    let fx = Fixture::new();
    let waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(1));
    let scone = fx.make_metadata(Program::Scone, "2.0.0.0", TimeDelta::from_days(2));

    fx.enable_feature();
    fx.store().set_metadata(&waffle);
    fx.store().set_metadata(&scone);

    // Rolling back keeps the most recently written completion in legacy prefs.
    fx.disable_feature();
    assert_eq!(
        Ok(scone.clone()),
        fx.store()
            .get_metadata_for_program(scone.serialized_program)
    );
    assert_eq!(
        Some(ParseError::Absent),
        fx.store()
            .get_metadata_for_program(waffle.serialized_program)
            .err()
    );
}

#[test]
fn remember_choice_completions_flag_disabled_writes_clear_dict() {
    let fx = Fixture::new();
    let waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(1));
    let scone = fx.make_metadata(Program::Scone, "2.0.0.0", TimeDelta::from_days(2));
    let taiyaki = fx.make_metadata(Program::Taiyaki, "3.0.0.0", TimeDelta::from_hours(2));

    // Non-empty `SetAllMetadata()` while disabled clears the dictionary pref and
    // persists only the newest record to legacy prefs.
    fx.enable_feature();
    fx.store().set_metadata(&waffle);
    assert!(fx.has_metadata_dict_pref());
    fx.disable_feature();
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::from_records([
            scone.clone(),
            taiyaki.clone(),
        ]));
    assert!(!fx.has_metadata_dict_pref());
    fx.enable_feature();
    assert_all_metadata(fx.store().get_all_metadata(), vec![taiyaki]);

    // `SetMetadata()` while disabled clears a populated dictionary pref so
    // re-enabling reads only the newly persisted legacy record.
    fx.store().set_metadata(&waffle);
    assert!(fx.has_metadata_dict_pref());
    fx.disable_feature();
    fx.store().set_metadata(&scone);
    assert!(!fx.has_metadata_dict_pref());
    fx.enable_feature();
    assert_all_metadata(fx.store().get_all_metadata(), vec![scone]);

    // Clearing with an empty set while disabled clears both dictionary and legacy
    // prefs.
    fx.store().set_metadata(&waffle);
    assert!(fx.has_metadata_dict_pref());
    fx.disable_feature();
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::default());
    assert!(!fx.has_metadata_dict_pref());
    assert_eq!((false, false, false), fx.has_legacy_prefs());
}

#[test]
fn remember_choice_completions_dict_parse_errors() {
    let fx = Fixture::new();
    fx.enable_feature();
    let valid_version = current_version().get_string();
    let now = fx.now();
    let waffle_program = serialize_program(Program::Waffle);
    let waffle_key = waffle_program.to_string();
    let scone_key = serialize_program(Program::Scone).to_string();

    let cases: Vec<(&str, Dict, ParseError)> = vec![
        (
            "unknown_program_id",
            Dict::from([("999".to_owned(), valid_entry(&valid_version, now))]),
            ParseError::InvalidProgram,
        ),
        (
            "non_numeric_key",
            Dict::from([("not_a_number".to_owned(), valid_entry(&valid_version, now))]),
            ParseError::InvalidProgram,
        ),
        (
            "leading_plus_key",
            Dict::from([(format!("+{waffle_key}"), valid_entry(&valid_version, now))]),
            ParseError::InvalidProgram,
        ),
        (
            "leading_zero_key",
            Dict::from([(format!("0{waffle_key}"), valid_entry(&valid_version, now))]),
            ParseError::InvalidProgram,
        ),
        (
            "non_dict_entry",
            Dict::from([(waffle_key.clone(), Value::Int(42))]),
            ParseError::InvalidProgram,
        ),
        (
            "missing_version",
            Dict::from([(waffle_key.clone(), Value::Dict(Dict::new()))]),
            ParseError::MissingVersion,
        ),
        (
            "missing_timestamp",
            Dict::from([(
                waffle_key.clone(),
                Value::Dict(Dict::from([(
                    "version".to_owned(),
                    Value::String(valid_version.clone()),
                )])),
            )]),
            ParseError::MissingTimestamp,
        ),
        (
            "null_timestamp",
            Dict::from([(
                waffle_key.clone(),
                valid_entry(&valid_version, Time::default()),
            )]),
            ParseError::NullTimestamp,
        ),
        (
            "non_int64_timestamp",
            Dict::from([(
                waffle_key.clone(),
                Value::Dict(Dict::from([
                    ("version".to_owned(), Value::String(valid_version.clone())),
                    (
                        "timestamp".to_owned(),
                        Value::String("not_a_timestamp".to_owned()),
                    ),
                ])),
            )]),
            ParseError::MissingTimestamp,
        ),
        (
            "valid_entry_with_malformed_sibling",
            Dict::from([
                (waffle_key.clone(), valid_entry(&valid_version, now)),
                (scone_key, Value::Int(42)),
            ]),
            ParseError::InvalidProgram,
        ),
    ];

    for (label, dict, expected_error) in cases {
        fx.set_metadata_dict(dict);
        assert_eq!(
            Some(expected_error),
            fx.store().get_all_metadata().err(),
            "case {label}"
        );
        assert_eq!(
            Some(expected_error),
            fx.store().get_metadata_for_program(waffle_program).err(),
            "case {label}"
        );
    }
}

#[test]
fn reminder_timestamps_round_trip_migration_and_malformed_values() {
    let fx = Fixture::new();
    fx.enable_feature();

    // Lazy migration from legacy flat prefs preserves the prior record when
    // writing a record with a reminder timestamp, while unset reminder fields are
    // omitted from the serialized dictionary.
    let legacy_waffle = fx.make_metadata(Program::Waffle, "1.0.0.0", TimeDelta::from_days(30));
    fx.set_legacy_completion_prefs(&legacy_waffle);

    let mut scone = fx.make_metadata(Program::Scone, "1.0.0.0", TimeDelta::from_days(400));
    // The dictionary preserves subsecond precision, unlike the legacy pref.
    scone.timestamp = scone.timestamp + TimeDelta::from_micros(123);
    scone.one_time_reminder_timestamp = Some(scone.timestamp + TimeDelta::from_days(14));
    fx.store().set_metadata(&scone);

    let scone_key = serialize_program(Program::Scone).to_string();
    let dict_after_set = fx.metadata_dict();
    let scone_dict_after_set = dict_after_set
        .get(&scone_key)
        .and_then(Value::as_dict)
        .expect("the Scone entry is in the dictionary");
    assert_eq!(
        Some(scone.timestamp),
        scone_dict_after_set
            .get("timestamp")
            .and_then(value_to_time)
    );
    assert_eq!(
        scone.one_time_reminder_timestamp,
        scone_dict_after_set
            .get("one_time_reminder_timestamp")
            .and_then(value_to_time)
    );
    assert!(!scone_dict_after_set.contains_key("last_recurring_reminder_timestamp"));

    assert_all_metadata(
        fx.store().get_all_metadata(),
        vec![legacy_waffle.clone(), scone.clone()],
    );

    // Round-trip both reminder slots via `SetAllMetadata()` (used by cross-profile
    // `ChoiceData` propagation).
    scone.last_recurring_reminder_timestamp = Some(scone.timestamp + TimeDelta::from_days(365));
    fx.store()
        .set_all_metadata(&ChoiceCompletionMetadataSet::from_records([
            legacy_waffle,
            scone.clone(),
        ]));
    assert_eq!(
        Ok(scone.clone()),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Scone))
    );

    // Nonnumeric or null ("0") optional reminder keys degrade cleanly to `None`
    // without failing completion parsing.
    let mut dict = fx.metadata_dict();
    let Some(Value::Dict(scone_dict)) = dict.get_mut(&scone_key) else {
        panic!("the Scone entry is in the dictionary");
    };
    scone_dict.insert(
        "one_time_reminder_timestamp".to_owned(),
        Value::String("not_a_timestamp".to_owned()),
    );
    scone_dict.insert(
        "last_recurring_reminder_timestamp".to_owned(),
        time_to_value(Time::default()),
    );
    fx.set_metadata_dict(dict);

    let mut expected_degraded = scone.clone();
    expected_degraded.one_time_reminder_timestamp = None;
    expected_degraded.last_recurring_reminder_timestamp = None;
    assert_eq!(
        Ok(expected_degraded.clone()),
        fx.store()
            .get_metadata_for_program(serialize_program(Program::Scone))
    );

    // When `kRememberChoiceCompletionsInOtherRegions` is disabled, `SetMetadata`
    // clears the dict pref and drops optional reminder timestamps.
    fx.disable_feature();
    fx.store().set_metadata(&scone);
    fx.enable_feature();
    expected_degraded.timestamp = truncate_to_seconds(scone.timestamp);
    assert_all_metadata(fx.store().get_all_metadata(), vec![expected_degraded]);
}
