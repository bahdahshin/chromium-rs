// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/synthetic_trial_registry.{h,cc}`.
//!
//! The C++ class has a `base::PassKey` on several methods, so that only the
//! named callers can use them. The pass key is a compile-time check, so the
//! Rust methods have no key. The methods keep the names of the C++ overloads
//! where there is one; the overloads that differ only by pass key get names of
//! their own.
//!
//! The C++ `base::GetFieldTrialParamsByFeature`, `base::FeatureList` and the
//! `UMA` histograms are passed in: see [`FieldTrialParamsByFeature`] and
//! [`Histograms`]. The name hashes are `base::HashFieldTrialName`, which is
//! [`chromium_base::metrics_hashes::hash_field_trial_name`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::Feature;
use chromium_base::metrics::Histograms;
use chromium_base::metrics_hashes::hash_field_trial_name;
use chromium_base::time::{Clock, TimeTicks};
use components_safe_browsing_s4::synthetic_trials::{
    SyntheticTrialAnnotationMode, SyntheticTrialGroup, SyntheticTrialObserver,
};
use components_segmentation_platform_s5::variations::active_field_trials::{
    get_field_trial_active_group_ids_for_active_groups, ActiveGroup, ActiveGroupId,
};
use components_variations_s3::variations_associated_data::{
    associate_google_variation_id, IdCollectionKey, TimeWindow, VariationID,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `base::FieldTrialParams`: the params of a feature, by name.
pub type FieldTrialParams = BTreeMap<String, String>;

/// `variations::internal`.
pub mod internal {
    use chromium_base::feature::Feature;

    /// `kExternalExperimentAllowlist`. Its param is the allowlist: each key is
    /// an experiment id, and the value is "StudyName" or "StudyName,GroupName".
    /// Enabled by default. When disabled, the allowlist is empty.
    pub static EXTERNAL_EXPERIMENT_ALLOWLIST: Feature = Feature {
        name: "ExternalExperimentAllowlist",
        enabled_by_default: true,
    };
}

/// `base::GetFieldTrialParamsByFeature`. Returns the params of `feature`, and
/// an empty map when the feature is disabled or has no params.
pub trait FieldTrialParamsByFeature {
    /// Returns all params of `feature`.
    fn get_field_trial_params_by_feature(&self, feature: &Feature) -> FieldTrialParams;
}

/// `SyntheticTrialRegistry::OverrideMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideMode {
    /// Previously-registered external experiment ids are overridden (replaced)
    /// with the new list.
    OverrideExistingIds,
    /// Previously-registered external experiment ids are not overridden, but
    /// new experiment ids may be added.
    DoNotOverrideExistingIds,
}

/// `SyntheticTrialRegistry::ExternalExperiment`: the result of parsing an
/// external experiment from the allowlist. Empty when the id is not listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExternalExperiment<'a> {
    study_name: &'a str,
    group_name: &'a str,
}

/// Parses the allowlist entry for `experiment_id`.
///
/// The format of the value is "StudyName,GroupName". The study name is the part
/// before the first comma. The group name is the part between the first and the
/// second comma, if any, and anything after the second comma is ignored. An
/// empty group name, as in "StudyName" or "StudyName,", is replaced by the
/// experiment id.
fn get_external_experiment<'a>(
    params: &'a FieldTrialParams,
    experiment_id: &'a str,
) -> ExternalExperiment<'a> {
    let Some(full_value) = params.get(experiment_id) else {
        return ExternalExperiment {
            study_name: "",
            group_name: "",
        };
    };
    let full_value = full_value.as_str();

    match full_value.find(',') {
        None => ExternalExperiment {
            study_name: full_value,
            group_name: experiment_id,
        },
        Some(first_comma_pos) => {
            let study_name = &full_value[..first_comma_pos];
            let after_first = &full_value[first_comma_pos + 1..];
            let group_name = match after_first.find(',') {
                None => after_first,
                Some(second_comma_pos) => &after_first[..second_comma_pos],
            };
            ExternalExperiment {
                study_name,
                group_name: if group_name.is_empty() {
                    experiment_id
                } else {
                    group_name
                },
            }
        }
    }
}

/// `SyntheticTrialRegistry`: the field trial groups that map to Chrome
/// configuration states, which are reported in UMA and UKM.
///
/// The observers are held weakly, as the C++ list holds raw pointers: an
/// observer must be removed, or be dropped, before the registry is used again.
pub struct SyntheticTrialRegistry {
    primitives: Rc<dyn ObsoletePrimitives>,
    field_trial_params: Rc<dyn FieldTrialParamsByFeature>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    // Field trial groups that map to Chrome configuration states.
    synthetic_trial_groups: RefCell<Vec<SyntheticTrialGroup>>,
    // List of observers of `synthetic_trial_groups` changes.
    observers: RefCell<Vec<Weak<dyn SyntheticTrialObserver>>>,
}

impl SyntheticTrialRegistry {
    /// `SyntheticTrialRegistry()`. `primitives` hashes the names of the
    /// groups, `field_trial_params` reads the allowlist, `histograms` receives
    /// `UMA.ExternalExperiment.GroupCount`, and `clock` gives the start times
    /// (`base::TimeTicks::Now()` in C++).
    pub fn new(
        primitives: Rc<dyn ObsoletePrimitives>,
        field_trial_params: Rc<dyn FieldTrialParamsByFeature>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        SyntheticTrialRegistry {
            primitives,
            field_trial_params,
            histograms,
            clock,
            synthetic_trial_groups: RefCell::new(Vec::new()),
            observers: RefCell::new(Vec::new()),
        }
    }

    /// Adds an observer to be notified when the synthetic trials list changes.
    /// As in C++, an observer that was added already is not added again. If
    /// there are groups, the observer is told about them at once.
    pub fn add_observer(&self, observer: &Rc<dyn SyntheticTrialObserver>) {
        {
            let mut observers = self.observers.borrow_mut();
            observers.retain(|known| known.strong_count() > 0);
            let weak = Rc::downgrade(observer);
            if !observers.iter().any(|known| Weak::ptr_eq(known, &weak)) {
                observers.push(weak);
            }
        }
        let groups = self.synthetic_trial_groups.borrow().clone();
        if !groups.is_empty() {
            observer.on_synthetic_trials_changed(&groups, &[], &groups);
        }
    }

    /// Removes an existing observer of synthetic trials list changes.
    pub fn remove_observer(&self, observer: &Rc<dyn SyntheticTrialObserver>) {
        let weak = Rc::downgrade(observer);
        self.observers
            .borrow_mut()
            .retain(|known| known.strong_count() > 0 && !Weak::ptr_eq(known, &weak));
    }

    /// `RegisterExternalExperiments` for `UmaSessionStatsExternalExperimentRegistrar`:
    /// the trials are annotated for the next log.
    pub fn register_external_experiments_for_uma(
        &self,
        experiment_ids: &[i32],
        mode: OverrideMode,
    ) {
        self.register_external_experiments_internal(
            experiment_ids,
            mode,
            SyntheticTrialAnnotationMode::NextLog,
        );
    }

    /// `RegisterExternalExperiments` for `android_webview::AwMetricsServiceAccessor`.
    /// `annotation_mode` controls whether newly registered trials annotate the
    /// currently open log (`CurrentLog`) or only later logs (`NextLog`).
    pub fn register_external_experiments(
        &self,
        experiment_ids: &[i32],
        mode: OverrideMode,
        annotation_mode: SyntheticTrialAnnotationMode,
    ) {
        self.register_external_experiments_internal(experiment_ids, mode, annotation_mode);
    }

    /// `UnregisterExternalExperiments` for `android_webview::AwMetricsServiceAccessor`.
    /// Leaves the other external and non-external trials alone.
    pub fn unregister_external_experiments(&self, experiment_ids: &[i32]) {
        self.unregister_external_experiments_internal(experiment_ids);
    }

    /// `RegisterExternalExperimentsForTesting`.
    pub fn register_external_experiments_for_testing(
        &self,
        experiment_ids: &[i32],
        mode: OverrideMode,
        annotation_mode: SyntheticTrialAnnotationMode,
    ) {
        self.register_external_experiments_internal(experiment_ids, mode, annotation_mode);
    }

    /// `UnregisterExternalExperimentsForTesting`.
    pub fn unregister_external_experiments_for_testing(&self, experiment_ids: &[i32]) {
        self.unregister_external_experiments_internal(experiment_ids);
    }

    /// `GetCurrentSyntheticFieldTrialsForTest`: the synthetic trials that are in
    /// the past or that specify `CurrentLog`. `is_test` is the `CHECK_IS_TEST()`
    /// of the C++, which must be true.
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false.
    pub fn get_current_synthetic_field_trials_for_test(&self, is_test: bool) -> Vec<ActiveGroupId> {
        assert!(is_test, "CHECK_IS_TEST() failed");
        self.get_synthetic_field_trials_older_than(self.clock.now_ticks(), "")
    }

    /// `SyntheticTrialGroups()`: the groups that `SyntheticTrialSyncer` needs
    /// after it launches child processes. A copy is returned, since the groups
    /// are kept in a `RefCell`.
    pub fn get_synthetic_trial_groups(&self) -> Vec<SyntheticTrialGroup> {
        self.synthetic_trial_groups.borrow().clone()
    }

    /// `RegisterSyntheticFieldTrial`. Registers a field trial name and group
    /// to annotate UMA and UKM reports with a Chrome configuration state. A
    /// group that is already registered for the trial name is replaced when its
    /// group or annotation mode differs. Synthetic trials are not registered
    /// again after a restart.
    pub fn register_synthetic_field_trial(&self, trial: &SyntheticTrialGroup) {
        let updated = {
            let mut groups = self.synthetic_trial_groups.borrow_mut();
            match groups
                .iter_mut()
                .find(|entry| entry.id().name == trial.id().name)
            {
                Some(entry) => {
                    if entry.id().group != trial.id().group
                        || entry.annotation_mode() != trial.annotation_mode()
                    {
                        entry.set_annotation_mode(trial.annotation_mode());
                        entry.set_group_name(&*self.primitives, trial.group_name());
                        entry.set_start_time(self.clock.now_ticks());
                        Some(entry.clone())
                    } else {
                        None
                    }
                }
                None => {
                    let mut trial_group = trial.clone();
                    trial_group.set_start_time(self.clock.now_ticks());
                    groups.push(trial_group.clone());
                    Some(trial_group)
                }
            }
        };
        if let Some(updated) = updated {
            self.notify_synthetic_trial_observers(&[updated], &[]);
        }
    }

    /// `GetSyntheticFieldTrialsOlderThan`. Returns the synthetic trials that are
    /// either older than `time`, or that specify `CurrentLog` as the annotation
    /// mode. The trial and group names are suffixed with `suffix` before they
    /// are hashed.
    pub fn get_synthetic_field_trials_older_than(
        &self,
        time: TimeTicks,
        suffix: &str,
    ) -> Vec<ActiveGroupId> {
        let active_groups: Vec<ActiveGroup> = self
            .synthetic_trial_groups
            .borrow()
            .iter()
            .filter(|entry| {
                entry.start_time() <= time
                    || entry.annotation_mode() == SyntheticTrialAnnotationMode::CurrentLog
            })
            .map(|entry| entry.active_group().clone())
            .collect();

        get_field_trial_active_group_ids_for_active_groups(
            &*self.primitives,
            suffix,
            &active_groups,
        )
    }

    /// `RegisterExternalExperimentsInternal`.
    fn register_external_experiments_internal(
        &self,
        experiment_ids: &[i32],
        mode: OverrideMode,
        annotation_mode: SyntheticTrialAnnotationMode,
    ) {
        let params = self
            .field_trial_params
            .get_field_trial_params_by_feature(&internal::EXTERNAL_EXPERIMENT_ALLOWLIST);
        // If no params (empty allowlist or feature disabled), no external
        // experiments are allowed.
        if params.is_empty() {
            return;
        }

        let mut trials_updated: Vec<SyntheticTrialGroup> = Vec::new();
        let mut trials_removed: Vec<SyntheticTrialGroup> = Vec::new();

        // When overriding previous external experiments, remove them now.
        if mode == OverrideMode::OverrideExistingIds {
            self.synthetic_trial_groups.borrow_mut().retain(|group| {
                if group.external_experiment_id().is_some() {
                    trials_removed.push(group.clone());
                    false
                } else {
                    true
                }
            });
        }

        let start_time = self.clock.now_ticks();
        for &experiment_id in experiment_ids {
            let experiment_id_str = experiment_id.to_string();
            let experiment = get_external_experiment(&params, &experiment_id_str);
            if experiment.study_name.is_empty() {
                continue;
            }

            let trial_hash = hash_field_trial_name(experiment.study_name);
            // If existing ids shouldn't be overridden, skip entries whose study
            // names are already registered.
            if mode == OverrideMode::DoNotOverrideExistingIds
                && self
                    .synthetic_trial_groups
                    .borrow()
                    .iter()
                    .any(|group| group.id().name == trial_hash)
            {
                continue;
            }
            let group_hash = hash_field_trial_name(experiment.group_name);

            // External experiments are not based on Chrome's low or limited
            // entropy sources, so they are sent to Google web properties only
            // for signed-in users.
            associate_google_variation_id(
                IdCollectionKey::GoogleWebPropertiesSignedIn,
                ActiveGroupId {
                    name: trial_hash,
                    group: group_hash,
                },
                experiment_id as VariationID,
                TimeWindow::default(),
            );
            let mut entry = SyntheticTrialGroup::new(
                &*self.primitives,
                experiment.study_name,
                experiment.group_name,
                annotation_mode,
            );
            entry.set_start_time(start_time);
            entry.set_external_experiment_id(Some(experiment_id));
            self.synthetic_trial_groups.borrow_mut().push(entry.clone());
            trials_updated.push(entry);
        }

        self.histograms.record(
            "UMA.ExternalExperiment.GroupCount",
            trials_updated.len() as i64,
        );

        if !trials_updated.is_empty() || !trials_removed.is_empty() {
            self.notify_synthetic_trial_observers(&trials_updated, &trials_removed);
        }
    }

    /// `UnregisterExternalExperimentsInternal`.
    fn unregister_external_experiments_internal(&self, experiment_ids: &[i32]) {
        if experiment_ids.is_empty() {
            return;
        }

        let mut trials_removed: Vec<SyntheticTrialGroup> = Vec::new();
        self.synthetic_trial_groups.borrow_mut().retain(|group| {
            match group.external_experiment_id() {
                Some(id) if experiment_ids.contains(&id) => {
                    trials_removed.push(group.clone());
                    false
                }
                _ => true,
            }
        });

        // The `AssociateGoogleVariationID` mappings are left intact. The
        // observers rebuild the active ids from the groups, so the removed
        // trials drop out at once.
        if !trials_removed.is_empty() {
            self.notify_synthetic_trial_observers(&[], &trials_removed);
        }
    }

    /// `NotifySyntheticTrialObservers`. The observers and the groups are copied
    /// first, so that an observer may add or remove observers in its callback.
    fn notify_synthetic_trial_observers(
        &self,
        trials_updated: &[SyntheticTrialGroup],
        trials_removed: &[SyntheticTrialGroup],
    ) {
        let groups = self.synthetic_trial_groups.borrow().clone();
        let observers: Vec<Rc<dyn SyntheticTrialObserver>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            observer.on_synthetic_trials_changed(trials_updated, trials_removed, &groups);
        }
    }
}

#[cfg(test)]
mod tests;
