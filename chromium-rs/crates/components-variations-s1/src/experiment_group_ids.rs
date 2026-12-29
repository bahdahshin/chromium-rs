// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/experiment_group_ids.{h,cc}`.

use chromium_proto::components::variations::proto::study::{
    Study, Study_Consistency, Study_Experiment,
};

/// Returns true if the experiment group sets `google_web_experiment_id` or
/// `google_web_trigger_experiment_id`.
pub fn has_google_web_experiment_id_for_experiment(experiment: &Study_Experiment) -> bool {
    experiment.has_google_web_experiment_id() || experiment.has_google_web_trigger_experiment_id()
}

/// Returns true if any experiment group in `study` sets
/// `google_web_experiment_id` or `google_web_trigger_experiment_id`.
pub fn has_google_web_experiment_id(study: &Study) -> bool {
    study
        .experiment
        .iter()
        .any(has_google_web_experiment_id_for_experiment)
}

/// Returns true if the experiment group sets `google_web_experiment_id`,
/// `google_web_trigger_experiment_id` or `google_app_experiment_id`.
pub fn has_experiment_id(experiment: &Study_Experiment) -> bool {
    has_google_web_experiment_id_for_experiment(experiment)
        || experiment.has_google_app_experiment_id()
}

/// Returns true if the experiment group has `probability_weight > 0` and has any
/// experiment ID (see [`has_experiment_id`]).
pub fn is_weighted_group_with_experiment_id(experiment: &Study_Experiment) -> bool {
    experiment.probability_weight() > 0 && has_experiment_id(experiment)
}

/// Returns true if any experiment group in `study` has `probability_weight > 0`
/// and sets `google_web_experiment_id` or `google_web_trigger_experiment_id`.
pub fn has_weighted_group_with_google_web_experiment_id(study: &Study) -> bool {
    study.experiment.iter().any(|experiment| {
        experiment.probability_weight() > 0
            && has_google_web_experiment_id_for_experiment(experiment)
    })
}

/// Returns true if any experiment group in `study` has `probability_weight > 0`
/// and has any experiment ID (see [`has_experiment_id`]).
pub fn has_weighted_group_with_experiment_id(study: &Study) -> bool {
    study
        .experiment
        .iter()
        .any(is_weighted_group_with_experiment_id)
}

/// Returns true if the study consumes entropy. A study consumes entropy if it has
/// permanent consistency and has a weighted group with an experiment ID.
pub fn consumes_entropy(study: &Study) -> bool {
    // The C++ notes that this logic could be refined (crbug.com/554002485), for a study
    // that targets 100% of the population.
    study.consistency() == Study_Consistency::PERMANENT
        && has_weighted_group_with_experiment_id(study)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERIC_ID: u64 = 1234;

    #[derive(Default)]
    struct ExperimentOptions {
        google_web: bool,
        google_web_trigger: bool,
        google_app: bool,
    }

    fn create_experiment(weight: u32, options: ExperimentOptions) -> Study_Experiment {
        Study_Experiment {
            probability_weight: Some(weight),
            google_web_experiment_id: options.google_web.then_some(GENERIC_ID),
            google_web_trigger_experiment_id: options.google_web_trigger.then_some(GENERIC_ID),
            google_app_experiment_id: options.google_app.then_some(GENERIC_ID),
            ..Default::default()
        }
    }

    fn create_study(groups: Vec<Study_Experiment>, consistency: Study_Consistency) -> Study {
        Study {
            consistency: Some(consistency),
            experiment: groups,
            ..Default::default()
        }
    }

    fn web() -> ExperimentOptions {
        ExperimentOptions {
            google_web: true,
            ..Default::default()
        }
    }

    fn web_trigger() -> ExperimentOptions {
        ExperimentOptions {
            google_web_trigger: true,
            ..Default::default()
        }
    }

    fn app() -> ExperimentOptions {
        ExperimentOptions {
            google_app: true,
            ..Default::default()
        }
    }

    #[test]
    fn weighted_group_without_id() {
        let group = create_experiment(100, ExperimentOptions::default());
        let study = create_study(vec![group.clone()], Study_Consistency::PERMANENT);
        assert!(!has_google_web_experiment_id_for_experiment(&group));
        assert!(!has_google_web_experiment_id(&study));
        assert!(!has_experiment_id(&group));
        assert!(!is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(!has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }

    #[test]
    fn weighted_group_with_google_web_experiment_id() {
        let group = create_experiment(100, web());
        let study = create_study(vec![group.clone()], Study_Consistency::PERMANENT);
        assert!(has_google_web_experiment_id_for_experiment(&group));
        assert!(has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(is_weighted_group_with_experiment_id(&group));
        assert!(has_weighted_group_with_google_web_experiment_id(&study));
        assert!(has_weighted_group_with_experiment_id(&study));
        assert!(consumes_entropy(&study));
    }

    #[test]
    fn weighted_group_with_google_web_trigger_experiment_id() {
        let group = create_experiment(100, web_trigger());
        let study = create_study(vec![group.clone()], Study_Consistency::PERMANENT);
        assert!(has_google_web_experiment_id_for_experiment(&group));
        assert!(has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(is_weighted_group_with_experiment_id(&group));
        assert!(has_weighted_group_with_google_web_experiment_id(&study));
        assert!(has_weighted_group_with_experiment_id(&study));
        assert!(consumes_entropy(&study));
    }

    #[test]
    fn weighted_group_with_google_app_experiment_id() {
        let group = create_experiment(100, app());
        let study = create_study(vec![group.clone()], Study_Consistency::PERMANENT);
        assert!(!has_google_web_experiment_id_for_experiment(&group));
        assert!(!has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(has_weighted_group_with_experiment_id(&study));
        assert!(consumes_entropy(&study));
    }

    #[test]
    fn zero_weight_group_without_id() {
        let group = create_experiment(0, ExperimentOptions::default());
        let study = create_study(
            vec![
                group.clone(),
                create_experiment(100, ExperimentOptions::default()),
            ],
            Study_Consistency::PERMANENT,
        );
        assert!(!has_google_web_experiment_id_for_experiment(&group));
        assert!(!has_google_web_experiment_id(&study));
        assert!(!has_experiment_id(&group));
        assert!(!is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(!has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }

    #[test]
    fn zero_weight_group_with_google_web_experiment_id() {
        let group = create_experiment(0, web());
        let study = create_study(
            vec![
                group.clone(),
                create_experiment(100, ExperimentOptions::default()),
            ],
            Study_Consistency::PERMANENT,
        );
        assert!(has_google_web_experiment_id_for_experiment(&group));
        assert!(has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(!is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(!has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }

    #[test]
    fn zero_weight_group_with_google_web_trigger_experiment_id() {
        let group = create_experiment(0, web_trigger());
        let study = create_study(
            vec![
                group.clone(),
                create_experiment(100, ExperimentOptions::default()),
            ],
            Study_Consistency::PERMANENT,
        );
        assert!(has_google_web_experiment_id_for_experiment(&group));
        assert!(has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(!is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(!has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }

    #[test]
    fn zero_weight_group_with_google_app_experiment_id() {
        let group = create_experiment(0, app());
        let study = create_study(
            vec![
                group.clone(),
                create_experiment(100, ExperimentOptions::default()),
            ],
            Study_Consistency::PERMANENT,
        );
        assert!(!has_google_web_experiment_id_for_experiment(&group));
        assert!(!has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(!is_weighted_group_with_experiment_id(&group));
        assert!(!has_weighted_group_with_google_web_experiment_id(&study));
        assert!(!has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }

    #[test]
    fn session_study_with_google_web_experiment_id() {
        let group = create_experiment(100, web());
        let study = create_study(vec![group.clone()], Study_Consistency::SESSION);
        assert!(has_google_web_experiment_id_for_experiment(&group));
        assert!(has_google_web_experiment_id(&study));
        assert!(has_experiment_id(&group));
        assert!(is_weighted_group_with_experiment_id(&group));
        assert!(has_weighted_group_with_google_web_experiment_id(&study));
        assert!(has_weighted_group_with_experiment_id(&study));
        assert!(!consumes_entropy(&study));
    }
}
