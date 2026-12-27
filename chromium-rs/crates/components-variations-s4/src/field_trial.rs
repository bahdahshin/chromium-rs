// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base/metrics/field_trial.{h,cc}` that the field trial
//! internals and the seed processor of this crate use.
//!
//! The C++ `FieldTrialList` is a process global. Here it is a value that the
//! caller owns and passes in, as `chromium_base::feature::FeatureList` is. The
//! trials are not finalized by a random draw: only forced groups are created,
//! as `FieldTrialList::CreateFieldTrial` does. The string form of the trials
//! (`Name/Group/...`, with `*` before an activated name) is the C++ format.

use std::collections::BTreeMap;

/// `base::FieldTrial::OverrideType`: how a group was overridden by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverrideType {
    /// `kNone`: not manually overridden.
    #[default]
    None = 0,
    /// `kMetricsInternals`: overridden on the field trials page of the metrics
    /// internals.
    MetricsInternals = 1,
    /// `kCommandLine`: overridden by a command line flag.
    CommandLine = 2,
    /// `kAboutFlags`: overridden on the flags page.
    AboutFlags = 3,
}

/// `FieldTrial::State`: the names of a trial and its group, as they are read
/// from or written to a string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub trial_name: String,
    pub group_name: String,
    /// `activated`: whether the trial was used.
    pub activated: bool,
    pub override_type: OverrideType,
}

/// `kPersistentStringSeparator`.
const PERSISTENT_STRING_SEPARATOR: u8 = b'/';

/// `kActivationMarker`.
const ACTIVATION_MARKER: u8 = b'*';

/// `FieldTrial::ParseFieldTrialsString(trials_string, override_type, entries)`.
/// Parses `Name1/Group1/Name2/Group2`, where a name may start with `*` for an
/// activated trial. Returns false on a malformed string. The entries read
/// before the malformed part are kept in `entries`, as in the C++.
pub fn parse_field_trials_string(
    trials_string: &str,
    override_type: OverrideType,
    entries: &mut Vec<State>,
) -> bool {
    let bytes = trials_string.as_bytes();
    let length = bytes.len();
    let mut next_item = 0usize;
    while next_item < length {
        // Find the first delimiter starting at next_item, or quit.
        let Some(offset) = bytes[next_item..]
            .iter()
            .position(|&byte| byte == PERSISTENT_STRING_SEPARATOR)
        else {
            return false;
        };
        let trial_name_end = next_item + offset;
        if next_item == trial_name_end {
            return false;
        }
        // Find the second delimiter, or the end of the string.
        let group_name_end = bytes[trial_name_end + 1..]
            .iter()
            .position(|&byte| byte == PERSISTENT_STRING_SEPARATOR)
            .map_or(length, |offset| trial_name_end + 1 + offset);
        // Group names should not be empty, so quit if it is.
        if trial_name_end + 1 == group_name_end {
            return false;
        }
        let mut entry = State::default();
        let mut name_start = next_item;
        // Verify if the trial should be activated or not.
        if bytes[next_item] == ACTIVATION_MARKER {
            // The name cannot be only the indicator.
            if trial_name_end - next_item == 1 {
                return false;
            }
            name_start += 1;
            entry.activated = true;
        }
        entry.trial_name = trials_string[name_start..trial_name_end].to_owned();
        entry.group_name = trials_string[trial_name_end + 1..group_name_end].to_owned();
        entry.override_type = override_type;
        // The next item starts after the delimiter, if it exists.
        next_item = group_name_end + 1;
        entries.push(entry);
    }
    true
}

/// `AppendFieldTrialGroupToString`: appends one `[*]Name/Group` entry, with a
/// separator in front when the string is not empty.
fn append_field_trial_group_to_string(
    activated: bool,
    trial_name: &str,
    group_name: &str,
    field_trials_string: &mut String,
) {
    if !field_trials_string.is_empty() {
        field_trials_string.push('/');
    }
    if activated {
        field_trials_string.push('*');
    }
    field_trials_string.push_str(trial_name);
    field_trials_string.push('/');
    field_trials_string.push_str(group_name);
}

/// `FieldTrial::BuildFieldTrialStateString(states)`.
pub fn build_field_trial_state_string(states: &[State]) -> String {
    let mut result = String::new();
    for state in states {
        append_field_trial_group_to_string(
            state.activated,
            &state.trial_name,
            &state.group_name,
            &mut result,
        );
    }
    result
}

/// `base::FieldTrial`: a trial with the group that was chosen for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTrial {
    /// `trial_name_`.
    trial_name: String,
    /// `group_name_`: the group chosen for the trial.
    group_name: String,
    /// `group_reported_`: whether the trial was activated.
    activated: bool,
    /// `override_type_`.
    override_type: OverrideType,
}

impl FieldTrial {
    /// `trial_name()`.
    pub fn trial_name(&self) -> &str {
        &self.trial_name
    }

    /// `group_name()`: the chosen group.
    pub fn group_name(&self) -> &str {
        &self.group_name
    }

    /// `override_type()`.
    pub fn override_type(&self) -> OverrideType {
        self.override_type
    }

    /// `IsOverridden()`: whether the trial was overridden by any source.
    pub fn is_overridden(&self) -> bool {
        self.override_type != OverrideType::None
    }

    /// `Activate()`: marks the trial as used. The name then has the `*` marker.
    pub fn activate(&mut self) {
        self.activated = true;
    }

    /// `group_reported_`, whether the trial was activated.
    pub fn is_activated(&self) -> bool {
        self.activated
    }
}

/// `base::FieldTrialList`: the registered trials, by name. The C++ keeps them
/// in a `std::map`, so the string form lists them in name order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldTrialList {
    registered: BTreeMap<String, FieldTrial>,
}

impl FieldTrialList {
    /// `FieldTrialList::Find(trial_name)`.
    pub fn find(&self, trial_name: &str) -> Option<&FieldTrial> {
        self.registered.get(trial_name)
    }

    /// `FieldTrialList::Find(trial_name)` for a trial that can be changed.
    pub fn find_mut(&mut self, trial_name: &str) -> Option<&mut FieldTrial> {
        self.registered.get_mut(trial_name)
    }

    /// `FieldTrialList::AllStatesToString(output)`: every trial and its group,
    /// activated ones with the `*` marker.
    pub fn all_states_to_string(&self) -> String {
        let mut output = String::new();
        for trial in self.registered.values() {
            append_field_trial_group_to_string(
                trial.activated,
                &trial.trial_name,
                &trial.group_name,
                &mut output,
            );
        }
        output
    }

    /// `FieldTrialList::CreateFieldTrial(name, group_name, is_low_anonymity,
    /// override_type)`: returns the trial with the forced group. An existing
    /// trial is returned when its group is the same. An empty name or group,
    /// or another group for a trial that exists, gives `None`.
    /// `is_low_anonymity` is not kept, since no caller reads it here.
    pub fn create_field_trial(
        &mut self,
        name: &str,
        group_name: &str,
        override_type: OverrideType,
    ) -> Option<&FieldTrial> {
        if name.is_empty() || group_name.is_empty() {
            return None;
        }
        if self
            .registered
            .get(name)
            .is_some_and(|existing| existing.group_name != group_name)
        {
            return None;
        }
        Some(
            self.registered
                .entry(name.to_owned())
                .or_insert_with(|| FieldTrial {
                    trial_name: name.to_owned(),
                    group_name: group_name.to_owned(),
                    activated: false,
                    override_type,
                }),
        )
    }

    /// `FieldTrialList::CreateTrialsFromString(trials_string, override_type)`.
    /// An empty string creates nothing and succeeds. A malformed string creates
    /// nothing and fails.
    pub fn create_trials_from_string(
        &mut self,
        trials_string: &str,
        override_type: OverrideType,
    ) -> bool {
        if trials_string.is_empty() {
            return true;
        }
        let mut entries = Vec::new();
        if !parse_field_trials_string(trials_string, override_type, &mut entries) {
            return false;
        }
        self.create_trials_from_states(&entries)
    }

    /// `CreateTrialsFromFieldTrialStatesInternal`: creates each trial with its
    /// forced group, and activates the ones that were activated. Returns false
    /// when a trial cannot be created, and then the trials before it stay.
    pub fn create_trials_from_states(&mut self, entries: &[State]) -> bool {
        for entry in entries {
            if self
                .create_field_trial(&entry.trial_name, &entry.group_name, entry.override_type)
                .is_none()
            {
                return false;
            }
            if entry.activated {
                if let Some(trial) = self.registered.get_mut(&entry.trial_name) {
                    trial.activate();
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(trial: &str, group: &str) -> State {
        State {
            trial_name: trial.to_owned(),
            group_name: group.to_owned(),
            ..State::default()
        }
    }

    #[test]
    fn parses_pairs_and_activation_markers() {
        let mut entries = Vec::new();
        assert!(parse_field_trials_string(
            "*Blue/On/Red/Off",
            OverrideType::MetricsInternals,
            &mut entries
        ));
        assert_eq!(
            entries,
            vec![
                State {
                    trial_name: "Blue".into(),
                    group_name: "On".into(),
                    activated: true,
                    override_type: OverrideType::MetricsInternals,
                },
                State {
                    trial_name: "Red".into(),
                    group_name: "Off".into(),
                    activated: false,
                    override_type: OverrideType::MetricsInternals,
                },
            ]
        );
    }

    #[test]
    fn malformed_strings_fail() {
        for text in ["Blue", "/On", "Blue/", "*/On"] {
            let mut entries = Vec::new();
            assert!(
                !parse_field_trials_string(text, OverrideType::None, &mut entries),
                "{text}"
            );
            assert!(entries.is_empty(), "{text}");
        }
        // The entry before the malformed name is kept.
        let mut entries = Vec::new();
        assert!(!parse_field_trials_string(
            "Blue/On/Red",
            OverrideType::None,
            &mut entries
        ));
        assert_eq!(entries, vec![state("Blue", "On")]);
    }

    #[test]
    fn empty_string_has_no_entries() {
        let mut entries = Vec::new();
        assert!(parse_field_trials_string(
            "",
            OverrideType::None,
            &mut entries
        ));
        assert!(entries.is_empty());
    }

    #[test]
    fn build_then_parse_round_trips() {
        let states = vec![
            State {
                activated: true,
                ..state("Blue", "On")
            },
            state("Red", "Off"),
        ];
        let text = build_field_trial_state_string(&states);
        assert_eq!(text, "*Blue/On/Red/Off");
        let mut entries = Vec::new();
        assert!(parse_field_trials_string(
            &text,
            OverrideType::None,
            &mut entries
        ));
        assert_eq!(entries[0].trial_name, "Blue");
        assert!(entries[0].activated);
    }

    #[test]
    fn create_trials_from_string_forces_groups_in_name_order() {
        let mut trials = FieldTrialList::default();
        assert!(trials.create_trials_from_string("Red/Off/*Blue/On", OverrideType::CommandLine));
        assert_eq!(trials.all_states_to_string(), "*Blue/On/Red/Off");
        let blue = trials.find("Blue").expect("Blue exists");
        assert_eq!(blue.override_type(), OverrideType::CommandLine);
        assert!(blue.is_overridden());
        assert_eq!(blue.group_name(), "On");
    }

    #[test]
    fn a_trial_with_another_group_is_refused() {
        let mut trials = FieldTrialList::default();
        assert!(trials.create_trials_from_string("Blue/On", OverrideType::None));
        assert!(!trials.create_trials_from_string("Blue/Off", OverrideType::None));
        assert_eq!(trials.all_states_to_string(), "Blue/On");
    }

    #[test]
    fn empty_names_are_refused_by_create_field_trial() {
        let mut trials = FieldTrialList::default();
        assert!(trials
            .create_field_trial("", "On", OverrideType::None)
            .is_none());
        assert!(trials
            .create_field_trial("Blue", "", OverrideType::None)
            .is_none());
    }
}
