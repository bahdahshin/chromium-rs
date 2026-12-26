// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/sticky_activation_manager.{h,cc}`.
//!
//! The field trial observer of the C++ is [`FieldTrialObserver`]. Registering it
//! with the field trial list is the caller's job, since no field trial list is in
//! the crates. `base::FieldTrial::ParseFieldTrialsString` is ported in part, in
//! [`parse_field_trials_string`], for the trial and group names. The UMA
//! histograms take the hashes from [`crate::hashing::hash_name`].
//!
//! The C++ `base::PassKey` and sequence checker are not here: the manager is
//! used on one thread, and the methods that the observer calls are public.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Weak;

use chromium_base::metrics::Histograms;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::hashing::hash_name;
use crate::pref_names::VARIATIONS_STICKY_STUDIES;

/// Used as the group name for studies that have STICKY_AFTER_QUERY activation,
/// but are not active yet. It is the separator of the pref, so it cannot appear
/// in a saved value.
pub const INACTIVE_STICKY_TRIAL_SENTINEL: &str = "/";

/// Map from trial name to group name. The sorted order gives a deterministic
/// serialization to string.
pub type TrialNameToGroupNameMap = BTreeMap<String, String>;

/// The marker that starts the name of an activated trial in the field trials
/// string.
const ACTIVATION_MARKER: char = '*';

/// The separator of the trial and group names in the field trials string.
const PERSISTENT_STRING_SEPARATOR: char = '/';

/// A trial name and group name read from a field trials string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrialState {
    pub trial_name: String,
    pub group_name: String,
    /// Whether the name had the activation marker.
    pub activated: bool,
}

/// `base::FieldTrial::ParseFieldTrialsString`, for the names of the entries.
/// Returns `None` if the string is malformed. An empty string has no entries.
pub fn parse_field_trials_string(trials_string: &str) -> Option<Vec<TrialState>> {
    let mut entries = Vec::new();
    let length = trials_string.len();
    let mut next_item = 0usize;
    while next_item < length {
        let rest = trials_string.get(next_item..)?;
        let trial_name_end = next_item + rest.find(PERSISTENT_STRING_SEPARATOR)?;
        if next_item == trial_name_end {
            return None;
        }
        let group_name_end = match trials_string
            .get(trial_name_end + 1..)?
            .find(PERSISTENT_STRING_SEPARATOR)
        {
            Some(offset) => trial_name_end + 1 + offset,
            None => length,
        };
        if trial_name_end + 1 == group_name_end {
            return None;
        }
        let mut name_start = next_item;
        let mut activated = false;
        if trials_string
            .get(next_item..)
            .and_then(|s| s.chars().next())
            == Some(ACTIVATION_MARKER)
        {
            if trial_name_end - next_item == 1 {
                return None;
            }
            name_start += 1;
            activated = true;
        }
        let trial_name = trials_string.get(name_start..trial_name_end)?;
        let group_name = trials_string.get(trial_name_end + 1..group_name_end)?;
        entries.push(TrialState {
            trial_name: trial_name.to_owned(),
            group_name: group_name.to_owned(),
            activated,
        });
        next_item = group_name_end + 1;
    }
    Some(entries)
}

/// `ParsePref`: parses the sticky studies pref, of the format
/// "Study1/Group1/Study2/Group2", into a map from trial names to group names.
fn parse_pref(
    primitives: &dyn ObsoletePrimitives,
    histograms: &Histograms,
    pref_value: &str,
) -> TrialNameToGroupNameMap {
    let mut result = TrialNameToGroupNameMap::new();
    // The C++ dumps a crash report for an invalid pref, to monitor it. That is
    // not ported. The result is empty, as in C++.
    let Some(entries) = parse_field_trials_string(pref_value) else {
        return result;
    };
    for entry in entries {
        let hash = hash_name(primitives, &entry.trial_name);
        histograms.record(
            "Variations.StickyAfterQuery.PrefParse",
            i64::from(hash as i32),
        );
        result.insert(entry.trial_name, entry.group_name);
    }
    result
}

/// `EncodePref`: encodes `trials` as "Study1/Group1/Study2/Group2". Inactive
/// entries are left out.
fn encode_pref(trials: &TrialNameToGroupNameMap) -> String {
    let mut pref_value = String::new();
    for (key, value) in trials {
        if value == INACTIVE_STICKY_TRIAL_SENTINEL {
            continue;
        }
        if !pref_value.is_empty() {
            pref_value.push('/');
        }
        pref_value.push_str(key);
        pref_value.push('/');
        pref_value.push_str(value);
    }
    pref_value
}

/// Manages the set of field trials with the activation type
/// STICKY_AFTER_QUERY. It persists the activated trials to Local State, and uses
/// that to decide whether a trial is activated on the next startup.
///
/// A sticky trial is activated on startup if it was active in the previous
/// session (including from stickiness on startup) and its group selection did not
/// change.
pub struct StickyActivationManager<'a> {
    primitives: &'a dyn ObsoletePrimitives,
    histograms: Histograms,
    /// Not owned. `None` in tests, where no prior stickiness is loaded or saved.
    local_state: Option<&'a PrefService>,
    /// Whether `start_monitoring` has been called.
    monitoring_started: bool,
    /// The trials loaded at startup from prefs. Cleared by `start_monitoring`.
    loaded_sticky_trials: TrialNameToGroupNameMap,
    /// The currently active trials, for persistence to prefs.
    active_sticky_trials: TrialNameToGroupNameMap,
}

impl<'a> StickyActivationManager<'a> {
    /// Creates the manager. `local_state` may be `None`, in which case no prior
    /// stickiness is loaded and none is saved.
    pub fn new(
        primitives: &'a dyn ObsoletePrimitives,
        histograms: Histograms,
        local_state: Option<&'a PrefService>,
    ) -> Self {
        let loaded_sticky_trials = match local_state {
            Some(state) => parse_pref(
                primitives,
                &histograms,
                &state.get_string(VARIATIONS_STICKY_STUDIES),
            ),
            None => TrialNameToGroupNameMap::new(),
        };
        StickyActivationManager {
            primitives,
            histograms,
            local_state,
            monitoring_started: false,
            loaded_sticky_trials,
            active_sticky_trials: TrialNameToGroupNameMap::new(),
        }
    }

    /// Registers the prefs used by this class.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(VARIATIONS_STICKY_STUDIES, "", NO_REGISTRATION_FLAGS);
    }

    /// Checks whether the trial should be activated on startup, from the saved
    /// stickiness. Call it before `start_monitoring`, and only for sticky trials.
    /// The trial is marked as sticky for the monitoring of its activation.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has started, as the C++ `CHECK` does.
    pub fn should_activate(&mut self, trial_name: &str, group_name: &str) -> bool {
        assert!(
            !self.monitoring_started,
            "should_activate after start_monitoring"
        );
        if let Some(loaded) = self.loaded_sticky_trials.get(trial_name) {
            if loaded == group_name {
                self.active_sticky_trials
                    .insert(trial_name.to_owned(), group_name.to_owned());
                return true;
            }
        }
        // The trial is sticky but not active yet. Reserve a slot, so that its
        // activation is recognized when it is observed.
        self.active_sticky_trials.insert(
            trial_name.to_owned(),
            INACTIVE_STICKY_TRIAL_SENTINEL.to_owned(),
        );
        false
    }

    /// Starts monitoring the field trial activations. It may be called only once.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has already started, as the C++ `CHECK` does.
    pub fn start_monitoring(&mut self) {
        assert!(!self.monitoring_started, "start_monitoring called twice");
        self.monitoring_started = true;
        // The loaded trials are no longer needed: the activated ones were copied
        // to `active_sticky_trials`.
        self.loaded_sticky_trials.clear();
        self.update_pref();
    }

    /// Called when a field trial group is finalized, to update the active sticky
    /// trials. The field trial observer calls it.
    ///
    /// # Panics
    ///
    /// Panics if monitoring has not started, as the C++ `CHECK` does.
    pub fn on_field_trial_group_finalized(&mut self, trial_name: &str, group_name: &str) {
        assert!(
            self.monitoring_started,
            "a group was finalized before start_monitoring"
        );
        // Only trials with STICKY_AFTER_QUERY activation are in the map.
        let Some(entry) = self.active_sticky_trials.get_mut(trial_name) else {
            return;
        };
        // A trial is not expected to be finalized twice, so the entry is the
        // sentinel. This is a DCHECK in C++.
        debug_assert_eq!(entry, INACTIVE_STICKY_TRIAL_SENTINEL);
        *entry = group_name.to_owned();
        // Recorded only on the first activation. A sticky activation on a later
        // startup does not record it, since `start_monitoring` runs after those.
        let hash = hash_name(self.primitives, trial_name);
        self.histograms.record(
            "Variations.StickyAfterQuery.Activation",
            i64::from(hash as i32),
        );
        self.update_pref();
    }

    fn update_pref(&self) {
        assert!(
            self.monitoring_started,
            "update_pref before start_monitoring"
        );
        // The C++ plans to batch these updates (crbug.com/435630455).
        let Some(state) = self.local_state else {
            return;
        };
        state.set_string(
            VARIATIONS_STICKY_STUDIES,
            &encode_pref(&self.active_sticky_trials),
        );
    }
}

/// The field trial observer of the C++, which forwards the finalized groups to
/// the manager. It holds a weak reference, so it does nothing once the manager is
/// dropped.
pub struct FieldTrialObserver<'a> {
    manager: Weak<RefCell<StickyActivationManager<'a>>>,
}

impl<'a> FieldTrialObserver<'a> {
    pub fn new(manager: Weak<RefCell<StickyActivationManager<'a>>>) -> Self {
        FieldTrialObserver { manager }
    }

    /// `OnFieldTrialGroupFinalized`: forwards the group to the manager, if it is
    /// still alive.
    pub fn on_field_trial_group_finalized(&self, trial_name: &str, group_name: &str) {
        if let Some(manager) = self.manager.upgrade() {
            manager
                .borrow_mut()
                .on_field_trial_group_finalized(trial_name, group_name);
        }
    }
}
