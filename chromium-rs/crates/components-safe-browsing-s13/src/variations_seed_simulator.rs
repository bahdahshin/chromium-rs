// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_seed_simulator.{h,cc}`.
//!
//! The C++ reads the process state (the active field trials, their params and
//! the histograms) from globals. Here the caller passes that state in:
//! the [`FieldTrialList`], a [`FieldTrialParamsRead`] and a [`Histograms`].

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_proto::components::variations::proto::study::{
    Study, Study_Consistency, Study_Experiment, Study_Experiment_Type,
};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::entropy_provider::EntropyProvider;
use components_variations_s3::processed_study::{Probability, ProcessedStudy};
use components_variations_s3::study_filtering::filter_and_validate_studies;
use components_variations_s4::field_trial::FieldTrialList;
use components_variations_s4::variations_layers::{EntropyProviderSet, VariationsLayers};

/// The result of variations seed simulation, counting the number of experiment
/// group changes of each type that are expected to occur on a restart with the
/// seed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeedSimulationResult {
    /// The number of expected group changes that do not fall into any special
    /// category. This is a lower bound due to session randomized studies.
    pub normal_group_change_count: i32,
    /// The number of expected group changes that fall in the category of killed
    /// experiments that should trigger the "best effort" restart mechanism.
    pub kill_best_effort_group_change_count: i32,
    /// The number of expected group changes that fall in the category of killed
    /// experiments that should trigger the "critical" restart mechanism.
    pub kill_critical_group_change_count: i32,
}

/// `base::GetFieldTrialParams`: the parameters of the active group of a trial.
/// The caller supplies them, since they are process state.
pub trait FieldTrialParamsRead {
    /// Returns the parameters of `trial_name`. An empty map means none.
    fn get_field_trial_params(&self, trial_name: &str) -> BTreeMap<String, String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangeType {
    NoChange,
    Changed,
    ChangedKillBestEffort,
    ChangedKillCritical,
}

/// Simulates the group assignment of a study with PERMANENT consistency.
/// Returns the experiment group that will be selected. Mirrors the logic in
/// `VariationsSeedProcessor::CreateTrialFromStudy()`.
fn simulate_group_assignment(
    entropy_provider: &dyn EntropyProvider,
    processed_study: &ProcessedStudy<'_>,
    study: &Study,
) -> String {
    let entropy_value =
        entropy_provider.get_entropy_for_trial(study.name(), study.randomization_seed());
    let mut trial = FieldTrialList::create_simulated_field_trial(
        study.name(),
        processed_study.total_probability(),
        processed_study.get_default_experiment_name(),
        entropy_value,
    );
    for experiment in &study.experiment {
        // This does not yet handle a group that was forced via forcing_flag in
        // the current state, so that it is not treated as changed.
        if !experiment.has_forcing_flag() && experiment.name() != study.default_experiment_name() {
            trial.append_group(
                experiment.name(),
                experiment.probability_weight() as Probability,
            );
        }
    }
    trial.finalize_group_choice();
    trial.group_name().to_string()
}

/// Finds the experiment of `study` named `experiment_name`.
fn find_experiment<'s>(study: &'s Study, experiment_name: &str) -> Option<&'s Study_Experiment> {
    study
        .experiment
        .iter()
        .find(|experiment| experiment.name() == experiment_name)
}

/// Checks whether the params set for `experiment` in `study` are exactly equal
/// to the params registered for the trial in the current process.
fn variation_params_are_equal(
    study: &Study,
    experiment: &Study_Experiment,
    params: &dyn FieldTrialParamsRead,
) -> bool {
    let current = params.get_field_trial_params(study.name());
    if current.len() != experiment.param.len() {
        return false;
    }
    experiment.param.iter().all(|param| {
        current
            .get(param.name())
            .is_some_and(|value| value == param.value())
    })
}

fn convert_experiment_type_to_change_type(experiment_type: Study_Experiment_Type) -> ChangeType {
    if experiment_type == Study_Experiment_Type::NORMAL {
        ChangeType::Changed
    } else if experiment_type == Study_Experiment_Type::IGNORE_CHANGE {
        ChangeType::NoChange
    } else if experiment_type == Study_Experiment_Type::KILL_BEST_EFFORT {
        ChangeType::ChangedKillBestEffort
    } else if experiment_type == Study_Experiment_Type::KILL_CRITICAL {
        ChangeType::ChangedKillCritical
    } else {
        ChangeType::Changed
    }
}

fn permanent_study_group_changed(
    processed_study: &ProcessedStudy<'_>,
    study: &Study,
    selected_group: &str,
    entropy_provider: &dyn EntropyProvider,
    params: &dyn FieldTrialParamsRead,
) -> ChangeType {
    let simulated_group = simulate_group_assignment(entropy_provider, processed_study, study);
    // The current (old) group is checked for the type, since that group is the
    // one that should be annotated with the type when killing it.
    let experiment = find_experiment(study, selected_group);
    if simulated_group != selected_group {
        return match experiment {
            Some(experiment) => convert_experiment_type_to_change_type(experiment.r#type()),
            None => ChangeType::Changed,
        };
    }
    // If the group is unchanged, check whether its params may have changed.
    if let Some(experiment) = experiment {
        if !variation_params_are_equal(study, experiment, params) {
            return convert_experiment_type_to_change_type(experiment.r#type());
        }
    }
    // The group name has not changed and the params are either equal or the
    // experiment was not found (and thus there are none).
    ChangeType::NoChange
}

fn session_study_group_changed(
    study: &Study,
    selected_group: &str,
    params: &dyn FieldTrialParamsRead,
) -> ChangeType {
    let Some(experiment) = find_experiment(study, selected_group) else {
        return ChangeType::Changed;
    };
    if experiment.probability_weight() == 0 && !experiment.has_forcing_flag() {
        return convert_experiment_type_to_change_type(experiment.r#type());
    }
    // The current group exists in the study. Check whether its params changed.
    if !variation_params_are_equal(study, experiment, params) {
        return convert_experiment_type_to_change_type(experiment.r#type());
    }
    ChangeType::NoChange
}

/// `ComputeDifferences`: counts the group changes that the processed studies
/// would cause, compared with the trials that are active in `field_trials`.
pub fn compute_differences(
    processed_studies: &[ProcessedStudy<'_>],
    layers: &VariationsLayers,
    entropy_providers: &dyn EntropyProviderSet,
    field_trials: &FieldTrialList,
    params: &dyn FieldTrialParamsRead,
) -> SeedSimulationResult {
    // The active field trials, as a map from trial name to group name. The
    // `including low anonymity` variant is what the C++ uses.
    let current_state: BTreeMap<String, String> = field_trials
        .active_field_trial_groups(true)
        .into_iter()
        .collect();

    let mut result = SeedSimulationResult::default();
    for processed_study in processed_studies {
        // A processed study without its study is skipped.
        let Some(study) = processed_study.study() else {
            continue;
        };
        // Skip studies that are not activated in the current state.
        let Some(selected_group) = current_state.get(study.name()) else {
            continue;
        };
        // Skip if there is no suitable entropy provider to randomize the study.
        let Some(entropy_provider) =
            layers.select_entropy_provider_for_study(processed_study, entropy_providers)
        else {
            continue;
        };
        // The study exists in the current state. Check whether its group will
        // change. This does the right thing when the study consistency changed,
        // since it does not rely on the previous consistency.
        let change_type = if study.consistency() == Study_Consistency::PERMANENT {
            permanent_study_group_changed(
                processed_study,
                study,
                selected_group,
                entropy_provider,
                params,
            )
        } else if study.consistency() == Study_Consistency::SESSION {
            session_study_group_changed(study, selected_group, params)
        } else {
            ChangeType::NoChange
        };
        match change_type {
            ChangeType::NoChange => {}
            ChangeType::Changed => result.normal_group_change_count += 1,
            ChangeType::ChangedKillBestEffort => result.kill_best_effort_group_change_count += 1,
            ChangeType::ChangedKillCritical => result.kill_critical_group_change_count += 1,
        }
    }
    // Removed studies (those in the old seed but not in the new one) are not
    // counted. Counting them needs the set of studies that the original seed
    // created.
    result
}

/// `SimulateSeedStudies`: computes the differences between the current process'
/// field trial state and the result of evaluating `seed` with the given
/// parameters.
pub fn simulate_seed_studies(
    seed: &VariationsSeed,
    client_state: &ClientFilterableState,
    entropy_providers: &dyn EntropyProviderSet,
    histograms: &Histograms,
    field_trials: &FieldTrialList,
    params: &dyn FieldTrialParamsRead,
) -> SeedSimulationResult {
    let layers = VariationsLayers::new(seed, entropy_providers, histograms);
    let filtered_studies = filter_and_validate_studies(seed, client_state, &layers, histograms);
    compute_differences(
        &filtered_studies,
        &layers,
        entropy_providers,
        field_trials,
        params,
    )
}

#[cfg(test)]
mod tests;
