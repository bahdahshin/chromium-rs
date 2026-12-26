// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/synthetic_trials.{h,cc}`.
//!
//! A synthetic trial group is a field trial group that the client registers
//! itself, rather than one from the server. The trial and group names are
//! hashed with `HashName`, which uses SHA-1. The caller supplies the SHA-1
//! implementation, through [`ObsoletePrimitives`].

use chromium_base::time::TimeTicks;
use components_segmentation_platform_s5::variations::active_field_trials::{
    ActiveGroup, ActiveGroupId, OverrideType,
};
use components_variations_s1::hashing::hash_name;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `SyntheticTrialAnnotationMode`: when UMA reports start to carry the trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntheticTrialAnnotationMode {
    /// The annotation starts after the next log opens. The UMA report from the
    /// log that is open at registration is not annotated with the trial.
    NextLog,
    /// The annotation starts immediately, including the report of the log that
    /// is open at registration.
    CurrentLog,
}

/// `SyntheticTrialGroup`: one synthetic field trial group.
#[derive(Clone, Debug)]
pub struct SyntheticTrialGroup {
    active_group: ActiveGroup,
    id: ActiveGroupId,
    start_time: TimeTicks,
    // When UMA reports start to carry this trial group.
    annotation_mode: SyntheticTrialAnnotationMode,
    // The external experiment ID the trial was registered with, if any. An
    // example is the Chrome updater randomly choosing which binary to update
    // to.
    external_experiment_id: Option<i32>,
}

impl SyntheticTrialGroup {
    /// `SyntheticTrialGroup(trial_name, group_name, annotation_mode)`.
    pub fn new(
        primitives: &dyn ObsoletePrimitives,
        trial_name: &str,
        group_name: &str,
        annotation_mode: SyntheticTrialAnnotationMode,
    ) -> Self {
        let mut group = Self {
            active_group: ActiveGroup {
                trial_name: String::new(),
                group_name: String::new(),
                override_type: OverrideType::None,
            },
            id: ActiveGroupId { name: 0, group: 0 },
            start_time: TimeTicks::default(),
            annotation_mode,
            external_experiment_id: None,
        };
        group.set_trial_name(primitives, trial_name);
        group.set_group_name(primitives, group_name);
        group
    }

    /// `active_group()`: the trial and group names.
    pub fn active_group(&self) -> &ActiveGroup {
        &self.active_group
    }

    /// `trial_name()`.
    pub fn trial_name(&self) -> &str {
        &self.active_group.trial_name
    }

    /// `group_name()`.
    pub fn group_name(&self) -> &str {
        &self.active_group.group_name
    }

    /// `id()`: the hashes of the trial and group names.
    pub fn id(&self) -> ActiveGroupId {
        self.id
    }

    /// `start_time()`.
    pub fn start_time(&self) -> TimeTicks {
        self.start_time
    }

    /// `annotation_mode()`.
    pub fn annotation_mode(&self) -> SyntheticTrialAnnotationMode {
        self.annotation_mode
    }

    /// `external_experiment_id()`: `None` when the trial was not registered
    /// through `SyntheticTrialRegistry::RegisterExternalExperiments()`.
    pub fn external_experiment_id(&self) -> Option<i32> {
        self.external_experiment_id
    }

    /// `SetTrialName(trial_name)`: sets the trial name and its hash.
    pub fn set_trial_name(&mut self, primitives: &dyn ObsoletePrimitives, trial_name: &str) {
        self.active_group.trial_name = trial_name.to_string();
        self.id.name = hash_name(primitives, trial_name);
    }

    /// `SetGroupName(group_name)`: sets the group name and its hash.
    pub fn set_group_name(&mut self, primitives: &dyn ObsoletePrimitives, group_name: &str) {
        self.active_group.group_name = group_name.to_string();
        self.id.group = hash_name(primitives, group_name);
    }

    /// `SetStartTime(start_time)`.
    pub fn set_start_time(&mut self, start_time: TimeTicks) {
        self.start_time = start_time;
    }

    /// `SetAnnotationMode(annotation_mode)`.
    pub fn set_annotation_mode(&mut self, annotation_mode: SyntheticTrialAnnotationMode) {
        self.annotation_mode = annotation_mode;
    }

    /// `set_external_experiment_id(external_experiment_id)`.
    pub fn set_external_experiment_id(&mut self, external_experiment_id: Option<i32>) {
        self.external_experiment_id = external_experiment_id;
    }
}

/// `SyntheticTrialObserver`: is told when the list of synthetic groups changes.
pub trait SyntheticTrialObserver {
    /// Called when the list of synthetic field trial groups has changed.
    ///
    /// `trials_updated` holds the trials that were updated or added.
    /// `trials_removed` holds the field trials that are no longer active.
    /// When a trial name is in both lists, `trials_updated` has the latest group.
    /// `groups` holds the final list of all active groups.
    fn on_synthetic_trials_changed(
        &self,
        trials_updated: &[SyntheticTrialGroup],
        trials_removed: &[SyntheticTrialGroup],
        groups: &[SyntheticTrialGroup],
    );
}
