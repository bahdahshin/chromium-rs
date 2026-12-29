// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/search_engine_choice/choice_completion_metadata_store.{h,cc}`.
//!
//! Differences from the C++:
//! - `base::Version` is the `Version` of `components-update-client-s1`, and the
//!   C++ `version_info::GetVersion()` is not ported. The store and the helpers
//!   that need the Chrome version take it as an argument: `current_version`.
//! - `base::Time::Now()` is not ported. The helpers that need the current time
//!   take a `now` argument.
//! - The C++ feature check reads the global `base::FeatureList`. Here the
//!   store takes the feature list it reads.
//! - A pref whose value has the wrong type is treated as an invalid program
//!   (`ParseError::InvalidProgram`).

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_policy_s2::search_engines::search_engine_choice::search_engine_choice_switches::REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS;
use components_policy_s2::search_engines::search_engines_pref_names::prefs;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_regional_capabilities_s1::program_settings::{
    is_valid_serialized_program, serialize_program, Program,
};
use components_regional_capabilities_s1::regional_capabilities_service::RegionalCapabilitiesService;
use components_update_client_s1::version::Version;

/// Per-program choice screen completion metadata stored as a dictionary mapping
/// stringified `regional_capabilities::Program` values to dictionaries with
/// `"version"` (Chrome version), `"timestamp"`, and optional
/// `"one_time_reminder_timestamp"` and `"last_recurring_reminder_timestamp"`.
/// All dictionary timestamps use `base::TimeToValue()` (Windows-epoch
/// microseconds), unlike the legacy flat pref which stores seconds.
const DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA: &str =
    "default_search_provider.choice_screen_completion_metadata";

/// Serialization keys for `DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA`
/// entries.
const COMPLETION_TIMESTAMP_KEY: &str = "timestamp";
const COMPLETION_VERSION_KEY: &str = "version";
const ONE_TIME_REMINDER_TIMESTAMP_KEY: &str = "one_time_reminder_timestamp";
const LAST_RECURRING_REMINDER_TIMESTAMP_KEY: &str = "last_recurring_reminder_timestamp";

/// Why a completion record could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Absent,
    MissingVersion,
    InvalidVersion,
    MissingTimestamp,
    NullTimestamp,
    InvalidProgram,
}

/// `ChoiceCompletionMetadata`: when a program's choice screen was completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceCompletionMetadata {
    pub timestamp: Time,
    pub version: Version,
    pub serialized_program: i32,
    /// Timestamps when the one-time post-choice reminder and the latest
    /// recurring reminder were shown, or `None` if not yet shown. Persisted
    /// only in the per-program dictionary pref when
    /// `REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS` is enabled.
    pub one_time_reminder_timestamp: Option<Time>,
    pub last_recurring_reminder_timestamp: Option<Time>,
}

/// Completion records, at most one per program, in the order of
/// `serialized_program`. Inserting a record for a program that has one keeps
/// the existing record, as the C++ `flat_set` does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChoiceCompletionMetadataSet {
    records: BTreeMap<i32, ChoiceCompletionMetadata>,
}

impl ChoiceCompletionMetadataSet {
    /// Builds the set from `records`. For a program that appears more than
    /// once, the first record is kept.
    pub fn from_records(records: impl IntoIterator<Item = ChoiceCompletionMetadata>) -> Self {
        let mut set = Self::default();
        for record in records {
            set.insert(record);
        }
        set
    }

    /// Inserts `record` unless its program already has a record. Returns
    /// whether it was inserted.
    pub fn insert(&mut self, record: ChoiceCompletionMetadata) -> bool {
        use std::collections::btree_map::Entry;
        match self.records.entry(record.serialized_program) {
            Entry::Vacant(entry) => {
                entry.insert(record);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// The record of `serialized_program`, if any.
    pub fn find(&self, serialized_program: i32) -> Option<&ChoiceCompletionMetadata> {
        self.records.get(&serialized_program)
    }

    /// The records, in the order of `serialized_program`.
    pub fn iter(&self) -> impl Iterator<Item = &ChoiceCompletionMetadata> {
        self.records.values()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The record with the latest timestamp. For equal timestamps, the first
    /// in program order, as `std::ranges::max_element` gives.
    fn latest(&self) -> Option<&ChoiceCompletionMetadata> {
        let mut best: Option<&ChoiceCompletionMetadata> = None;
        for record in self.records.values() {
            match best {
                Some(current) if record.timestamp > current.timestamp => best = Some(record),
                None => best = Some(record),
                _ => {}
            }
        }
        best
    }
}

/// `ChoiceCompletionMetadataOrError`.
pub type ChoiceCompletionMetadataOrError = Result<ChoiceCompletionMetadata, ParseError>;

/// `ChoiceCompletionMetadataSetOrError`.
pub type ChoiceCompletionMetadataSetOrError = Result<ChoiceCompletionMetadataSet, ParseError>;

/// `CreateChoiceCompletionMetadataWithProgram`: a record for `serialized_program`
/// with the time `now` and the Chrome version `version`.
pub fn create_choice_completion_metadata_with_program(
    serialized_program: i32,
    now: Time,
    version: Version,
) -> ChoiceCompletionMetadata {
    ChoiceCompletionMetadata {
        timestamp: now,
        version,
        serialized_program,
        one_time_reminder_timestamp: None,
        last_recurring_reminder_timestamp: None,
    }
}

/// `CreateChoiceCompletionMetadataForCurrentState`: a record for the active
/// program of `regional_capabilities_service`.
pub fn create_choice_completion_metadata_for_current_state(
    regional_capabilities_service: &mut RegionalCapabilitiesService,
    clock: &dyn Clock,
    version: Version,
) -> ChoiceCompletionMetadata {
    create_choice_completion_metadata_with_program(
        regional_capabilities_service.get_serialized_active_program(),
        clock.now(),
        version,
    )
}

/// `SerializedProgramFromPreference`. A pref without a set value means the
/// choice was made before the program was persisted, when Waffle was the only
/// program.
fn serialized_program_from_preference(
    preference: &components_prefs_s2::pref_service::Preference,
) -> Option<i32> {
    if preference.is_default_value() {
        return Some(serialize_program(Program::Waffle));
    }
    let serialized_program = preference.get_value().as_int()?;
    is_valid_serialized_program(serialized_program).then_some(serialized_program)
}

/// `ValidateChoiceCompletionFields`. Missing, malformed, or null optional
/// reminder timestamps become `None`, so they never fail validation.
fn validate_choice_completion_fields(
    current_version: &Version,
    version_str: Option<&str>,
    timestamp: Option<Time>,
    serialized_program: Option<i32>,
    one_time_reminder_timestamp: Option<Time>,
    last_recurring_reminder_timestamp: Option<Time>,
) -> ChoiceCompletionMetadataOrError {
    let version_str = version_str.ok_or(ParseError::MissingVersion)?;
    let version = Version::parse(version_str);
    if !version.is_valid() || version.components().len() != current_version.components().len() {
        return Err(ParseError::InvalidVersion);
    }
    let timestamp = timestamp.ok_or(ParseError::MissingTimestamp)?;
    if timestamp.is_null() {
        return Err(ParseError::NullTimestamp);
    }
    let serialized_program = serialized_program.ok_or(ParseError::InvalidProgram)?;
    Ok(ChoiceCompletionMetadata {
        timestamp,
        version,
        serialized_program,
        one_time_reminder_timestamp: one_time_reminder_timestamp.filter(|t| !t.is_null()),
        last_recurring_reminder_timestamp: last_recurring_reminder_timestamp
            .filter(|t| !t.is_null()),
    })
}

/// `ToMetadataDict`.
fn to_metadata_dict(metadata: &ChoiceCompletionMetadata) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        COMPLETION_TIMESTAMP_KEY.to_owned(),
        time_to_value(metadata.timestamp),
    );
    dict.insert(
        COMPLETION_VERSION_KEY.to_owned(),
        Value::String(metadata.version.get_string()),
    );
    if let Some(time) = metadata.one_time_reminder_timestamp {
        assert!(!time.is_null(), "reminder timestamp is null");
        dict.insert(
            ONE_TIME_REMINDER_TIMESTAMP_KEY.to_owned(),
            time_to_value(time),
        );
    }
    if let Some(time) = metadata.last_recurring_reminder_timestamp {
        assert!(!time.is_null(), "reminder timestamp is null");
        dict.insert(
            LAST_RECURRING_REMINDER_TIMESTAMP_KEY.to_owned(),
            time_to_value(time),
        );
    }
    dict
}

/// `ParseChoiceCompletionEntry`: one entry of the dictionary pref.
fn parse_choice_completion_entry(
    current_version: &Version,
    program_key: &str,
    entry_value: &Value,
) -> ChoiceCompletionMetadataOrError {
    // Reject non-canonical keys (for example "+3" or "03") so that a key
    // always matches the text that `to_string()` writes, and no program is
    // stored twice.
    let serialized_program: i32 = program_key
        .parse()
        .map_err(|_| ParseError::InvalidProgram)?;
    if serialized_program.to_string() != program_key
        || !is_valid_serialized_program(serialized_program)
    {
        return Err(ParseError::InvalidProgram);
    }
    // A non-dictionary entry is an invalid program.
    let entry_dict = entry_value.as_dict().ok_or(ParseError::InvalidProgram)?;
    let time_at = |key: &str| entry_dict.get(key).and_then(value_to_time);
    validate_choice_completion_fields(
        current_version,
        entry_dict
            .get(COMPLETION_VERSION_KEY)
            .and_then(Value::as_str),
        time_at(COMPLETION_TIMESTAMP_KEY),
        Some(serialized_program),
        time_at(ONE_TIME_REMINDER_TIMESTAMP_KEY),
        time_at(LAST_RECURRING_REMINDER_TIMESTAMP_KEY),
    )
}

/// `SetLegacyMetadataInPrefs`: the flat prefs keep seconds, not microseconds.
fn set_legacy_metadata_in_prefs(prefs: &PrefService, metadata: &ChoiceCompletionMetadata) {
    prefs.set_int64(
        prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
        metadata.timestamp.since_origin().in_secs(),
    );
    prefs.set_string(
        prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION,
        &metadata.version.get_string(),
    );
    prefs.set_integer(
        prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM,
        metadata.serialized_program,
    );
}

/// `GetLegacyMetadataFromPrefs`: the single record of the flat prefs.
fn get_legacy_metadata_from_prefs(
    current_version: &Version,
    prefs: &PrefService,
) -> ChoiceCompletionMetadataOrError {
    let version_str = prefs
        .has_pref_path(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION)
        .then(|| prefs.get_string(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION));
    let timestamp = prefs
        .has_pref_path(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP)
        .then(|| {
            Time::from_origin(TimeDelta::from_secs(prefs.get_int64(
                prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
            )))
        });
    if version_str.is_none() && timestamp.is_none() {
        return Err(ParseError::Absent);
    }
    let program = prefs
        .find_preference(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM)
        .and_then(|preference| serialized_program_from_preference(&preference));
    validate_choice_completion_fields(
        current_version,
        version_str.as_deref(),
        timestamp,
        program,
        None,
        None,
    )
}

/// Manages reading and writing search engine choice completion metadata stored
/// in profile prefs.
///
/// This store is a stateless wrapper around a borrowed `PrefService`. It can be
/// made ad hoc, next to the instance owned by `SearchEngineChoiceService`. It
/// does not cache pref values, since other instances can write the same prefs
/// at any time.
pub struct ChoiceCompletionMetadataStore<'a> {
    prefs: &'a PrefService,
    features: Rc<FeatureList>,
    current_version: Version,
}

impl<'a> ChoiceCompletionMetadataStore<'a> {
    /// `prefs` must outlive this object. `features` is the feature list that
    /// decides whether completions of other regions are remembered, and
    /// `current_version` is the Chrome version.
    pub fn new(
        prefs: &'a PrefService,
        features: Rc<FeatureList>,
        current_version: Version,
    ) -> Self {
        Self {
            prefs,
            features,
            current_version,
        }
    }

    /// Registers the profile preferences managed by this store. The C++ takes
    /// a `PrefRegistrySimple`, which is a wrapper of this registry, so the
    /// caller passes `registry()` of it.
    pub fn register_profile_prefs(registry: &PrefRegistry) {
        registry.register_preference(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP,
            Value::String(0.to_string()),
            0,
            RegisteredPrefType::Int64,
        );
        registry.register_preference(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION,
            Value::String(String::new()),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM,
            Value::Int(0),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA,
            Value::Dict(Dict::new()),
            0,
            RegisteredPrefType::Other,
        );
    }

    fn remembers_other_regions(&self) -> bool {
        self.features
            .is_enabled(&REMEMBER_CHOICE_COMPLETIONS_IN_OTHER_REGIONS)
    }

    /// `GetMetadataForProgram`: the record of `serialized_program`, or
    /// `ParseError::Absent` if there is none, or the `ParseError` of
    /// [`Self::get_all_metadata`] if a persisted record is malformed.
    pub fn get_metadata_for_program(
        &self,
        serialized_program: i32,
    ) -> ChoiceCompletionMetadataOrError {
        let all_metadata = self.get_all_metadata()?;
        all_metadata
            .find(serialized_program)
            .cloned()
            .ok_or(ParseError::Absent)
    }

    /// `GetMetadataForActiveProgram`: the record of the active program of
    /// `regional_capabilities_service`.
    pub fn get_metadata_for_active_program(
        &self,
        regional_capabilities_service: &mut RegionalCapabilitiesService,
    ) -> ChoiceCompletionMetadataOrError {
        let serialized_program = regional_capabilities_service.get_serialized_active_program();
        self.get_metadata_for_program(serialized_program)
    }

    /// `GetAllMetadata`: all valid persisted records, which are never empty,
    /// `ParseError::Absent` if none exist, or the first `ParseError` if a
    /// record is malformed. With the feature on and a non-empty dictionary pref,
    /// this reads only the dictionary pref. Otherwise it reads the flat prefs.
    pub fn get_all_metadata(&self) -> ChoiceCompletionMetadataSetOrError {
        if self.remembers_other_regions() {
            let metadata_dict = self
                .prefs
                .get_dict(DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA);
            if !metadata_dict.is_empty() {
                let mut records = Vec::with_capacity(metadata_dict.len());
                for (program_key, entry_value) in &metadata_dict {
                    records.push(parse_choice_completion_entry(
                        &self.current_version,
                        program_key,
                        entry_value,
                    )?);
                }
                return Ok(ChoiceCompletionMetadataSet::from_records(records));
            }
        }
        let legacy = get_legacy_metadata_from_prefs(&self.current_version, self.prefs)?;
        Ok(ChoiceCompletionMetadataSet::from_records([legacy]))
    }

    /// `GetLatestMetadata`: the valid record with the latest timestamp,
    /// `ParseError::Absent` if none exist, or the first `ParseError` if a
    /// record is malformed.
    pub fn get_latest_metadata(&self) -> ChoiceCompletionMetadataOrError {
        let all_metadata = self.get_all_metadata()?;
        all_metadata.latest().cloned().ok_or(ParseError::Absent)
    }

    /// `SetMetadata`: persists `metadata`. With the feature on, this creates or
    /// replaces the program's entry in the dictionary pref. It first migrates a
    /// valid legacy record into an empty dictionary. The flat prefs always get
    /// `metadata`. With the feature off, the dictionary pref is cleared and only
    /// the flat prefs are written, which drops the optional reminder timestamps.
    ///
    /// # Panics
    ///
    /// Panics if `metadata.serialized_program` is not a valid program.
    pub fn set_metadata(&self, metadata: &ChoiceCompletionMetadata) {
        assert!(
            is_valid_serialized_program(metadata.serialized_program),
            "invalid program"
        );
        if self.remembers_other_regions() {
            // Read the legacy record before the update scope opens. The scope
            // holds the pref store while its closure runs, so the closure must
            // not read prefs.
            let legacy = if self
                .prefs
                .get_dict(DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA)
                .is_empty()
            {
                // Migrate a record from before the feature was enabled, before
                // the flat prefs are overwritten below.
                get_legacy_metadata_from_prefs(&self.current_version, self.prefs).ok()
            } else {
                None
            };
            let mut update = ScopedDictPrefUpdate::new(
                self.prefs,
                DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA,
            );
            update.get(|dict| {
                if let Some(legacy) = &legacy {
                    if dict.is_empty() {
                        dict.insert(
                            legacy.serialized_program.to_string(),
                            Value::Dict(to_metadata_dict(legacy)),
                        );
                    }
                }
                dict.insert(
                    metadata.serialized_program.to_string(),
                    Value::Dict(to_metadata_dict(metadata)),
                );
            });
        } else {
            self.prefs
                .clear_pref(DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA);
        }
        // The flat prefs always get `metadata`, so that rolling back the feature
        // does not prompt users again for that program.
        set_legacy_metadata_in_prefs(self.prefs, metadata);
    }

    /// `SetAllMetadata`: replaces all persisted records with `metadata_records`,
    /// or clears them if it is empty.
    ///
    /// # Panics
    ///
    /// Panics if a record's `serialized_program` is not a valid program.
    pub fn set_all_metadata(&self, metadata_records: &ChoiceCompletionMetadataSet) {
        if metadata_records.is_empty() {
            self.clear_all_metadata();
            return;
        }
        for metadata in metadata_records.iter() {
            assert!(
                is_valid_serialized_program(metadata.serialized_program),
                "invalid program"
            );
        }
        if self.remembers_other_regions() {
            let mut metadata_dict = Dict::new();
            for metadata in metadata_records.iter() {
                metadata_dict.insert(
                    metadata.serialized_program.to_string(),
                    Value::Dict(to_metadata_dict(metadata)),
                );
            }
            self.prefs.set_dict(
                DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA,
                metadata_dict,
            );
        } else {
            self.prefs
                .clear_pref(DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA);
        }
        // The flat prefs keep the latest completion, so that rolling back the
        // feature does not prompt users again for that program.
        if let Some(latest) = metadata_records.latest() {
            set_legacy_metadata_in_prefs(self.prefs, latest);
        }
    }

    /// `ClearAllMetadata`: clears all persisted completion records.
    pub fn clear_all_metadata(&self) {
        self.prefs
            .clear_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_TIMESTAMP);
        self.prefs
            .clear_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_VERSION);
        self.prefs
            .clear_pref(prefs::DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_PROGRAM);
        self.prefs
            .clear_pref(DEFAULT_SEARCH_PROVIDER_CHOICE_SCREEN_COMPLETION_METADATA);
    }

    /// `GetCompletionTimestamp`: the latest completion time across the persisted
    /// regional programs, or `None` if there is no completion or a persisted
    /// completion is malformed.
    pub fn get_completion_timestamp(&self) -> Option<Time> {
        self.get_latest_metadata()
            .ok()
            .map(|latest| latest.timestamp)
    }
}

#[cfg(test)]
mod tests;
