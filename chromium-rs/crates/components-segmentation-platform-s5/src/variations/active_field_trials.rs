// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/active_field_trials.{h,cc}`.
//!
//! The C++ code reads three pieces of global state, which are supplied by the
//! caller here:
//! - the field trial list (`base::FieldTrialList`), as [`FieldTrialList`],
//! - the synthetic trials (`SyntheticTrialsActiveGroupIdProvider`), as
//!   [`SyntheticTrialsActiveGroupIdProvider`],
//! - the SHA-1 digest of the hashes, which is a [`ObsoletePrimitives`] call.
//!
//! The seed version is process-wide state, kept in a `Mutex`.

use std::sync::Mutex;

use chromium_base::command_line::CommandLine;
use components_variations_s1::hashing::hash_name;
use components_variations_s1::variations_switches::VARIATIONS_SEED_VERSION;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// Suffix added to field trial group names when they are manually forced with
/// command line flags or the internals page. A suffix makes the consumers of
/// these names (or their hashes) treat manually forced groups as distinct from
/// the groups that are not forced.
pub const OVERRIDE_SUFFIX: &str = "_MANUALLY_FORCED";

/// `base::FieldTrial::OverrideType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideType {
    None,
    CommandLine,
    AboutFlags,
    MetricsInternals,
}

/// `base::FieldTrial::ActiveGroup`: a trial with its chosen group. The
/// `base::FieldTrial` class is not in any crate, so the type is defined here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveGroup {
    pub trial_name: String,
    pub group_name: String,
    pub override_type: OverrideType,
}

/// `variations::ShouldReportTrialAsOverridden`. Returns whether a field trial
/// with `override_type` should be treated as overridden for reporting and
/// variation ID purposes.
// Open in C++ (crbug.com/438734773): Also return true for `kCommandLine` once
// command-line field trial overrides are migrated.
pub fn should_report_trial_as_overridden(override_type: OverrideType) -> bool {
    match override_type {
        OverrideType::MetricsInternals => true,
        OverrideType::None | OverrideType::CommandLine | OverrideType::AboutFlags => false,
    }
}

/// `variations::ActiveGroupId`: the unique ID of a trial and its active group.
/// The name and group are hashes of the trial and group names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveGroupId {
    pub name: u32,
    pub group: u32,
}

/// `variations::ActiveGroupIdCompare`. The group and name fields are SHA-1
/// hashes, so they are compared as IDs. The group is compared first, because the
/// name is more likely to collide.
#[derive(Clone, Copy, Debug, Default)]
pub struct ActiveGroupIdCompare;

impl ActiveGroupIdCompare {
    /// Whether `lhs` is less than `rhs`.
    pub fn less(&self, lhs: &ActiveGroupId, rhs: &ActiveGroupId) -> bool {
        if lhs.group != rhs.group {
            return lhs.group < rhs.group;
        }
        lhs.name < rhs.name
    }
}

/// `SyntheticTrialsActiveGroupIdProvider`: the IDs of the synthetic trials that
/// have a chosen group. The singleton of C++ is supplied by the caller.
pub trait SyntheticTrialsActiveGroupIdProvider {
    /// Returns the IDs of the active synthetic trials.
    fn get_active_group_ids(&self) -> Vec<ActiveGroupId>;
}

/// The part of `base::FieldTrialList` that these functions use.
pub trait FieldTrialList {
    /// `base::FieldTrialList::GetActiveFieldTrialGroups`. Returns the trials
    /// with a chosen group. With `include_runtime_overrides`, the runtime
    /// overrides are included, as in C++.
    fn get_active_field_trial_groups(&self, include_runtime_overrides: bool) -> Vec<ActiveGroup>;
}

/// The part of the launch of a child process that
/// [`populate_launch_options_with_variations_info`] needs. It is
/// `base::FieldTrialList::PopulateLaunchOptionsWithFieldTrialState`, with the
/// shared memory switch and the launch options. Process launch is outside this
/// port.
pub trait FieldTrialLaunchState {
    /// Adds the field trial state of the process to `command_line`.
    fn populate_launch_options_with_field_trial_state(&self, command_line: &mut CommandLine);
}

/// `GetSeedVersionInternal()`: the seed version, which is process-wide.
static SEED_VERSION: Mutex<String> = Mutex::new(String::new());

/// Returns the hash of a name, with the suffixes appended first. Most of the
/// time the suffixes are empty, so the name is hashed as it is.
fn hash_name_and_suffix(
    primitives: &dyn ObsoletePrimitives,
    base_name: &str,
    optional_suffix: &str,
    optional_suffix2: &str,
) -> u32 {
    if optional_suffix.is_empty() && optional_suffix2.is_empty() {
        return hash_name(primitives, base_name);
    }
    let combined = format!("{base_name}{optional_suffix}{optional_suffix2}");
    hash_name(primitives, &combined)
}

/// `MakeActiveGroupIdWithSuffix`.
fn make_active_group_id_with_suffix(
    primitives: &dyn ObsoletePrimitives,
    trial_name: &str,
    group_name: &str,
    optional_suffix: &str,
    is_overridden: bool,
) -> ActiveGroupId {
    let name = hash_name_and_suffix(primitives, trial_name, optional_suffix, "");
    let group = hash_name_and_suffix(
        primitives,
        group_name,
        optional_suffix,
        if is_overridden { OVERRIDE_SUFFIX } else { "" },
    );
    ActiveGroupId { name, group }
}

/// `MakeActiveGroupId`. Returns the ID of the trial and the group. With
/// `is_overridden`, the group name has the override suffix.
pub fn make_active_group_id(
    primitives: &dyn ObsoletePrimitives,
    trial_name: &str,
    group_name: &str,
    is_overridden: bool,
) -> ActiveGroupId {
    let name = hash_name(primitives, trial_name);
    let group = if is_overridden {
        hash_name_and_suffix(primitives, group_name, OVERRIDE_SUFFIX, "")
    } else {
        hash_name(primitives, group_name)
    };
    ActiveGroupId { name, group }
}

/// `GetFieldTrialActiveGroupIdsForActiveGroups`. Returns the IDs of the active
/// groups, with `suffix` added to the trial names before hashing.
pub fn get_field_trial_active_group_ids_for_active_groups(
    primitives: &dyn ObsoletePrimitives,
    suffix: &str,
    active_groups: &[ActiveGroup],
) -> Vec<ActiveGroupId> {
    active_groups
        .iter()
        .map(|active_group| {
            make_active_group_id_with_suffix(
                primitives,
                &active_group.trial_name,
                &active_group.group_name,
                suffix,
                should_report_trial_as_overridden(active_group.override_type),
            )
        })
        .collect()
}

/// `GetFieldTrialActiveGroupIds` that reads the field trial list. Field trials
/// without a chosen group are not returned. Runtime overrides are included when
/// `include_runtime_overrides` is true. The trials that they override are left
/// out.
pub fn get_field_trial_active_group_ids(
    primitives: &dyn ObsoletePrimitives,
    trials: &dyn FieldTrialList,
    suffix: &str,
    include_runtime_overrides: bool,
) -> Vec<ActiveGroupId> {
    // C++ reads the list on the main sequence, when runtime overrides are
    // included. The caller chooses the sequence of `trials`.
    let active_groups = trials.get_active_field_trial_groups(include_runtime_overrides);
    get_field_trial_active_group_ids_for_active_groups(primitives, suffix, &active_groups)
}

/// `GetFieldTrialActiveGroupIds` for the given active groups.
pub fn get_field_trial_active_group_ids_for_groups(
    primitives: &dyn ObsoletePrimitives,
    suffix: &str,
    active_groups: &[ActiveGroup],
) -> Vec<ActiveGroupId> {
    get_field_trial_active_group_ids_for_active_groups(primitives, suffix, active_groups)
}

/// `AppendActiveGroupIdsAsStrings`: formats each ID as `"<name>-<group>"` in
/// lower case hex, which is `%x-%x` in C++.
fn active_group_ids_as_strings(name_group_ids: &[ActiveGroupId]) -> Vec<String> {
    name_group_ids
        .iter()
        .map(|id| format!("{:x}-{:x}", id.name, id.group))
        .collect()
}

/// `GetFieldTrialActiveGroupIdsAsStrings` that reads the field trial list.
pub fn get_field_trial_active_group_ids_as_strings(
    primitives: &dyn ObsoletePrimitives,
    trials: &dyn FieldTrialList,
    suffix: &str,
) -> Vec<String> {
    let name_group_ids = get_field_trial_active_group_ids(primitives, trials, suffix, false);
    active_group_ids_as_strings(&name_group_ids)
}

/// `GetFieldTrialActiveGroupIdsAsStrings` for the given active groups.
pub fn get_field_trial_active_group_ids_as_strings_for_groups(
    primitives: &dyn ObsoletePrimitives,
    suffix: &str,
    active_groups: &[ActiveGroup],
) -> Vec<String> {
    let name_group_ids =
        get_field_trial_active_group_ids_for_groups(primitives, suffix, active_groups);
    active_group_ids_as_strings(&name_group_ids)
}

/// `GetSyntheticTrialGroupIdsAsString`. Returns the active synthetic trials,
/// formatted as strings.
pub fn get_synthetic_trial_group_ids_as_string(
    synthetic: &dyn SyntheticTrialsActiveGroupIdProvider,
) -> Vec<String> {
    active_group_ids_as_strings(&synthetic.get_active_group_ids())
}

/// `HasSyntheticTrial`. Returns whether a synthetic trial with the name
/// `trial_name` is active, that is, has chosen a group.
pub fn has_synthetic_trial(
    primitives: &dyn ObsoletePrimitives,
    synthetic: &dyn SyntheticTrialsActiveGroupIdProvider,
    trial_name: &str,
) -> bool {
    let trial_hash = hash_name(primitives, trial_name);
    synthetic
        .get_active_group_ids()
        .iter()
        .any(|id| id.name == trial_hash)
}

/// `IsInSyntheticTrialGroup`. Returns whether a synthetic trial with the name
/// `trial_name` is active, with its chosen group `trial_group`.
pub fn is_in_synthetic_trial_group(
    primitives: &dyn ObsoletePrimitives,
    synthetic: &dyn SyntheticTrialsActiveGroupIdProvider,
    trial_name: &str,
    trial_group: &str,
) -> bool {
    let wanted = make_active_group_id(primitives, trial_name, trial_group, false);
    synthetic.get_active_group_ids().contains(&wanted)
}

/// `SetSeedVersion`. Sets the version of the seed that the current set of field
/// trials was generated from. The crash key that C++ also sets is not ported.
pub fn set_seed_version(seed_version: &str) {
    if let Ok(mut version) = SEED_VERSION.lock() {
        version.clear();
        version.push_str(seed_version);
    }
}

/// `GetSeedVersion`. Returns the version of the seed. C++ returns it only in
/// the browser process, and an empty string elsewhere. This port has no
/// process split, so the version is returned wherever it was set.
pub fn get_seed_version() -> String {
    SEED_VERSION
        .lock()
        .map(|version| version.clone())
        .unwrap_or_default()
}

/// `PopulateLaunchOptionsWithVariationsInfo`. Adds the variations state of the
/// field trials to `command_line`, with the seed version switch.
pub fn populate_launch_options_with_variations_info(
    launch_state: &dyn FieldTrialLaunchState,
    command_line: &mut CommandLine,
) {
    launch_state.populate_launch_options_with_field_trial_state(command_line);
    command_line.append_switch(VARIATIONS_SEED_VERSION, &get_seed_version());
}

/// `variations::test`: wrappers for the tests.
pub mod test {
    use super::*;

    /// `TestGetFieldTrialActiveGroupIds`.
    pub fn test_get_field_trial_active_group_ids(
        primitives: &dyn ObsoletePrimitives,
        suffix: &str,
        active_groups: &[ActiveGroup],
    ) -> Vec<ActiveGroupId> {
        get_field_trial_active_group_ids_for_active_groups(primitives, suffix, active_groups)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use crate::test_support::ReferencePrimitives;

    use super::*;

    fn hash(name: &str) -> u32 {
        hash_name(&ReferencePrimitives, name)
    }

    fn group(trial_name: &str, group_name: &str, override_type: OverrideType) -> ActiveGroup {
        ActiveGroup {
            trial_name: trial_name.to_string(),
            group_name: group_name.to_string(),
            override_type,
        }
    }

    /// A provider that holds the synthetic trial groups that the test sets. The
    /// C++ tests set them on the provider singleton, whose implementation is not
    /// in this slice, so the group IDs are given here.
    struct FakeSyntheticTrials {
        groups: RefCell<Vec<ActiveGroupId>>,
    }

    impl SyntheticTrialsActiveGroupIdProvider for FakeSyntheticTrials {
        fn get_active_group_ids(&self) -> Vec<ActiveGroupId> {
            self.groups.borrow().clone()
        }
    }

    #[test]
    fn get_field_trial_active_groups() {
        let active_groups = [
            group("trial one", "group one", OverrideType::None),
            group("trial two", "group two", OverrideType::None),
        ];
        let active_group_ids =
            test::test_get_field_trial_active_group_ids(&ReferencePrimitives, "", &active_groups);
        assert_eq!(active_group_ids.len(), 2);
        let expected = [
            ActiveGroupId {
                name: hash("trial one"),
                group: hash("group one"),
            },
            ActiveGroupId {
                name: hash("trial two"),
                group: hash("group two"),
            },
        ];
        for id in expected {
            assert!(active_group_ids.contains(&id));
        }
    }

    #[test]
    fn get_field_trial_active_groups_with_suffix() {
        let active_groups = [group("trial one", "group one", OverrideType::None)];
        let active_group_ids = test::test_get_field_trial_active_group_ids(
            &ReferencePrimitives,
            "some_suffix",
            &active_groups,
        );
        assert_eq!(active_group_ids.len(), 1);
        assert_eq!(active_group_ids[0].name, hash("trial onesome_suffix"));
        assert_eq!(active_group_ids[0].group, hash("group onesome_suffix"));
    }

    #[test]
    fn get_field_trial_active_groups_provides_different_hashes_for_overridden_trials() {
        let mut active_group = group("trial one", "group one", OverrideType::MetricsInternals);
        let active_group_ids = test::test_get_field_trial_active_group_ids(
            &ReferencePrimitives,
            "",
            &[active_group.clone()],
        );
        assert_eq!(active_group_ids.len(), 1);
        assert_eq!(active_group_ids[0].name, hash("trial one"));
        assert_eq!(active_group_ids[0].group, hash("group one_MANUALLY_FORCED"));

        let active_group_ids = test::test_get_field_trial_active_group_ids(
            &ReferencePrimitives,
            "_suffix",
            &[active_group.clone()],
        );
        assert_eq!(active_group_ids.len(), 1);
        assert_eq!(active_group_ids[0].name, hash("trial one_suffix"));
        assert_eq!(
            active_group_ids[0].group,
            hash("group one_suffix_MANUALLY_FORCED")
        );

        // Command-line overrides do not get the suffix yet (crbug.com/438734773).
        active_group.override_type = OverrideType::CommandLine;
        let active_group_ids = test::test_get_field_trial_active_group_ids(
            &ReferencePrimitives,
            "",
            &[active_group.clone()],
        );
        assert_eq!(active_group_ids[0].name, hash("trial one"));
        assert_eq!(active_group_ids[0].group, hash("group one"));

        // about://flags overrides do not get the suffix.
        active_group.override_type = OverrideType::AboutFlags;
        let active_group_ids =
            test::test_get_field_trial_active_group_ids(&ReferencePrimitives, "", &[active_group]);
        assert_eq!(active_group_ids[0].name, hash("trial one"));
        assert_eq!(active_group_ids[0].group, hash("group one"));
    }

    #[test]
    fn has_synthetic_trial() {
        let synthetic = FakeSyntheticTrials {
            groups: RefCell::new(Vec::new()),
        };
        assert!(!super::has_synthetic_trial(
            &ReferencePrimitives,
            &synthetic,
            "SyntheticTrialA"
        ));
        synthetic.groups.borrow_mut().push(make_active_group_id(
            &ReferencePrimitives,
            "SyntheticTrialA",
            "GroupA",
            false,
        ));
        assert!(super::has_synthetic_trial(
            &ReferencePrimitives,
            &synthetic,
            "SyntheticTrialA"
        ));
        assert!(!super::has_synthetic_trial(
            &ReferencePrimitives,
            &synthetic,
            "SyntheticTrialB"
        ));
    }

    #[test]
    fn is_in_synthetic_trial_group() {
        let synthetic = FakeSyntheticTrials {
            groups: RefCell::new(Vec::new()),
        };
        let check = |trial: &str, group: &str| {
            super::is_in_synthetic_trial_group(&ReferencePrimitives, &synthetic, trial, group)
        };
        assert!(!check("SyntheticTrialA", "GroupA"));
        synthetic.groups.borrow_mut().push(make_active_group_id(
            &ReferencePrimitives,
            "SyntheticTrialA",
            "GroupA",
            false,
        ));
        assert!(check("SyntheticTrialA", "GroupA"));
        assert!(!check("SyntheticTrialA", "GroupB"));
        assert!(!check("SyntheticTrialB", "GroupA"));
        assert!(!check("SyntheticTrialB", "GroupB"));
    }
}
