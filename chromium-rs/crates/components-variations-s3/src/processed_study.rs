// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/processed_study.{h,cc}`.

use crate::version_wildcard::{is_valid_feature_or_field_trial_name, is_valid_wildcard_string};
use chromium_base::metrics::Histograms;
use chromium_proto::components::variations::proto::study::{
    Study, Study_ActivationType, Study_Consistency, Study_Experiment,
};
use chromium_proto::wire::EnumType;
use components_variations_s1::experiment_group_ids::has_experiment_id;
use std::collections::BTreeSet;

/// The histogram that records why a study was rejected.
pub const INVALID_STUDY_REASON_HISTOGRAM: &str = "Variations.InvalidStudyReason";

/// `base::FieldTrial::Probability`, which is an `int` in C++.
pub type Probability = i32;

/// `InvalidStudyReason`. These values are persisted to logs. Entries should not
/// be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum InvalidStudyReason {
    InvalidMinVersion = 0,
    InvalidMaxVersion = 1,
    InvalidMinOsVersion = 2,
    InvalidMaxOsVersion = 3,
    MissingExperimentName = 4,
    RepeatedExperimentName = 5,
    TotalProbabilityOverflow = 6,
    MissingDefaultExperimentInList = 7,
    BlankStudyName = 8,
    ExperimentProbabilityOverflow = 9,
    TriggerAndNonTriggerExperimentId = 10,
    InvalidStudyName = 11,
    InvalidExperimentName = 12,
    InvalidFeatureName = 13,
    InvalidForcingFlag = 14,
    UnsupportedStudyConsistency = 15,
    UnsupportedStudyActivationType = 16,
    InvalidConsistencyForStickyStudy = 17,
    UnsupportedExpiryDate = 18,
    ExperimentIdInStickyStudy = 19,
    ExperimentIdInActivateOnQueryStudy = 20,
}

impl InvalidStudyReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: InvalidStudyReason =
        InvalidStudyReason::ExperimentIdInActivateOnQueryStudy;
}

/// The default group used when a study doesn't specify one. This is needed
/// because the field trial api requires a default group name.
pub const GENERIC_DEFAULT_EXPERIMENT_NAME: &str = "VariationsDefaultExperiment";

fn log_invalid_reason(histograms: &Histograms, reason: InvalidStudyReason) {
    histograms.record(INVALID_STUDY_REASON_HISTOGRAM, reason as i64);
}

/// `ValidateVersionNumbers`.
fn validate_version_numbers(histograms: &Histograms, study: &Study) -> bool {
    let filter = study.filter();
    if filter.has_min_version() && !is_valid_wildcard_string(filter.min_version()) {
        log_invalid_reason(histograms, InvalidStudyReason::InvalidMinVersion);
        return false;
    }
    if filter.has_max_version() && !is_valid_wildcard_string(filter.max_version()) {
        log_invalid_reason(histograms, InvalidStudyReason::InvalidMaxVersion);
        return false;
    }
    if filter.has_min_os_version() && !is_valid_wildcard_string(filter.min_os_version()) {
        log_invalid_reason(histograms, InvalidStudyReason::InvalidMinOsVersion);
        return false;
    }
    if filter.has_max_os_version() && !is_valid_wildcard_string(filter.max_os_version()) {
        log_invalid_reason(histograms, InvalidStudyReason::InvalidMaxOsVersion);
        return false;
    }
    true
}

/// `ValidateExperimentNames`.
fn validate_experiment_names(histograms: &Histograms, study: &Study) -> bool {
    let mut experiment_names: BTreeSet<&str> = BTreeSet::new();
    for experiment in &study.experiment {
        if experiment.name().is_empty() {
            log_invalid_reason(histograms, InvalidStudyReason::MissingExperimentName);
            return false;
        }
        if !ProcessedStudy::is_valid_experiment_name(experiment.name()) {
            log_invalid_reason(histograms, InvalidStudyReason::InvalidExperimentName);
            return false;
        }
        if !experiment_names.insert(experiment.name()) {
            log_invalid_reason(histograms, InvalidStudyReason::RepeatedExperimentName);
            return false;
        }
    }

    // Specifying a default experiment is optional, so finding it in the
    // experiment list is only required when it is specified.
    let default_name = study.default_experiment_name();
    if !default_name.is_empty() && !experiment_names.contains(default_name) {
        log_invalid_reason(
            histograms,
            InvalidStudyReason::MissingDefaultExperimentInList,
        );
        // The default group was not found in the list of groups. This study is
        // not valid.
        return false;
    }
    true
}

/// `ValidateFeatureNames`.
fn validate_feature_names(histograms: &Histograms, study: &Study) -> bool {
    for experiment in &study.experiment {
        if !experiment.has_feature_association() {
            continue;
        }
        let association = experiment.feature_association();
        let names = association
            .enable_feature
            .iter()
            .chain(association.disable_feature.iter())
            .map(String::as_str)
            .chain([
                association.forcing_feature_on(),
                association.forcing_feature_off(),
            ]);
        for name in names {
            if !is_valid_feature_or_field_trial_name(name) {
                log_invalid_reason(histograms, InvalidStudyReason::InvalidFeatureName);
                return false;
            }
        }
    }
    true
}

/// `ValidateAndComputeTotalProbability`. On success returns the total
/// probability and whether all assignments are to one group.
fn validate_and_compute_total_probability(
    histograms: &Histograms,
    study: &Study,
) -> Option<(Probability, bool)> {
    let max = Probability::MAX as u64;
    let mut divisor: Probability = 0;
    let mut multiple_assigned_groups = false;

    for experiment in &study.experiment {
        if experiment.has_google_web_experiment_id()
            && experiment.has_google_web_trigger_experiment_id()
        {
            log_invalid_reason(
                histograms,
                InvalidStudyReason::TriggerAndNonTriggerExperimentId,
            );
            return None;
        }

        if has_experiment_id(experiment) {
            let activation = study.activation_type();
            if activation == Study_ActivationType::STICKY_AFTER_QUERY {
                log_invalid_reason(histograms, InvalidStudyReason::ExperimentIdInStickyStudy);
                return None;
            } else if activation == Study_ActivationType::ACTIVATE_ON_QUERY
                || activation == Study_ActivationType::ACTIVATE_ON_QUERY_RUNTIME_INHERIT
            {
                log_invalid_reason(
                    histograms,
                    InvalidStudyReason::ExperimentIdInActivateOnQueryStudy,
                );
                return None;
            }
        }

        if !experiment.has_forcing_flag() && experiment.probability_weight() > 0 {
            // If `divisor` is not 0, there was at least one prior non-zero group.
            if divisor != 0 {
                multiple_assigned_groups = true;
            }

            let weight = experiment.probability_weight() as u64;
            if weight > max {
                log_invalid_reason(
                    histograms,
                    InvalidStudyReason::ExperimentProbabilityOverflow,
                );
                return None;
            }

            if divisor as u64 + weight > max {
                log_invalid_reason(histograms, InvalidStudyReason::TotalProbabilityOverflow);
                return None;
            }
            divisor += weight as Probability;
        }
    }
    Some((divisor, !multiple_assigned_groups))
}

/// `ValidateStudyTypeEnums`.
fn validate_study_type_enums(histograms: &Histograms, study: &Study) -> bool {
    if study.has_consistency() && !EnumType::is_valid(study.consistency()) {
        log_invalid_reason(histograms, InvalidStudyReason::UnsupportedStudyConsistency);
        return false;
    }
    if study.has_activation_type() && !EnumType::is_valid(study.activation_type()) {
        log_invalid_reason(
            histograms,
            InvalidStudyReason::UnsupportedStudyActivationType,
        );
        return false;
    }
    if study.activation_type() == Study_ActivationType::STICKY_AFTER_QUERY
        && study.consistency() != Study_Consistency::PERMANENT
    {
        log_invalid_reason(
            histograms,
            InvalidStudyReason::InvalidConsistencyForStickyStudy,
        );
        return false;
    }
    true
}

/// `ValidateStudyAndComputeTotalProbability`.
fn validate_study_and_compute_total_probability(
    histograms: &Histograms,
    study: &Study,
) -> Option<(Probability, bool)> {
    if study.name().is_empty() {
        log_invalid_reason(histograms, InvalidStudyReason::BlankStudyName);
        return None;
    }

    if !is_valid_feature_or_field_trial_name(study.name()) {
        log_invalid_reason(histograms, InvalidStudyReason::InvalidStudyName);
        return None;
    }

    if study.has_expiry_date() {
        log_invalid_reason(histograms, InvalidStudyReason::UnsupportedExpiryDate);
        return None;
    }

    if !validate_version_numbers(histograms, study) {
        return None;
    }

    if !validate_experiment_names(histograms, study) {
        return None;
    }

    if !validate_feature_names(histograms, study) {
        return None;
    }

    if !validate_study_type_enums(histograms, study) {
        return None;
    }

    for experiment in &study.experiment {
        let flag = experiment.forcing_flag();
        // Forcing flags are passed to `CommandLine::HasSwitch()`, so validate
        // them here to avoid triggering the CHECK there.
        if !flag.is_ascii() || flag.bytes().any(|b| b.is_ascii_uppercase()) {
            log_invalid_reason(histograms, InvalidStudyReason::InvalidForcingFlag);
            return None;
        }
    }

    validate_and_compute_total_probability(histograms, study)
}

/// Wrapper over a `Study` with extra information computed during
/// pre-processing, such as whether the study is expired and its total
/// probability.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessedStudy<'a> {
    /// Corresponding `Study`. A weak reference in C++.
    study: Option<&'a Study>,
    /// Computed total group probability for the study.
    total_probability: Probability,
    /// Whether all assignments are to a single group.
    all_assignments_to_one_group: bool,
}

impl<'a> ProcessedStudy<'a> {
    /// `ProcessedStudy()`. Before `init`, there is no study.
    pub fn new() -> Self {
        ProcessedStudy::default()
    }

    /// `IsValidExperimentName`: ASCII, and none of `<` and `*`.
    pub fn is_valid_experiment_name(name: &str) -> bool {
        // C++ open item (crbug.com/41449497): switch to field trial name
        // validation once WebRTC trials with ',' in group names are removed.
        name.is_ascii() && !name.contains(['<', '*'])
    }

    /// `Init`. Validates `study`, and on success keeps the reference and the
    /// computed values. Invalid studies are reported with
    /// [`InvalidStudyReason`] in `histograms`, and return false.
    pub fn init(&mut self, study: &'a Study, histograms: &Histograms) -> bool {
        let Some((total_probability, all_assignments_to_one_group)) =
            validate_study_and_compute_total_probability(histograms, study)
        else {
            return false;
        };
        self.study = Some(study);
        self.total_probability = total_probability;
        self.all_assignments_to_one_group = all_assignments_to_one_group;
        true
    }

    /// `study()`. None until `init` has succeeded.
    pub fn study(&self) -> Option<&'a Study> {
        self.study
    }

    /// `total_probability()`.
    pub fn total_probability(&self) -> Probability {
        self.total_probability
    }

    /// `all_assignments_to_one_group()`.
    pub fn all_assignments_to_one_group(&self) -> bool {
        self.all_assignments_to_one_group
    }

    /// `GetExperimentIndexByName`. The index of the first experiment with
    /// `name`, or -1. Without a study, this is -1.
    pub fn get_experiment_index_by_name(&self, name: &str) -> i32 {
        let Some(study) = self.study else {
            return -1;
        };
        study
            .experiment
            .iter()
            .position(|experiment: &Study_Experiment| experiment.name() == name)
            .map_or(-1, |index| index as i32)
    }

    /// `GetDefaultExperimentName`. The study's default name, or the generic one
    /// if the study has none. Without a study, the generic one.
    pub fn get_default_experiment_name(&self) -> &'a str {
        match self.study {
            Some(study) if !study.default_experiment_name().is_empty() => {
                study.default_experiment_name()
            }
            _ => GENERIC_DEFAULT_EXPERIMENT_NAME,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::variations::proto::study::{
        Study_Experiment, Study_Experiment_FeatureAssociation, Study_Filter,
    };
    use chromium_proto::wire::Message;

    const HISTOGRAM: &str = INVALID_STUDY_REASON_HISTOGRAM;

    fn add_experiment(name: &str, probability: u32, study: &mut Study) -> usize {
        study.experiment.push(Study_Experiment {
            name: Some(name.to_string()),
            probability_weight: Some(probability),
            ..Study_Experiment::default()
        });
        study.experiment.len() - 1
    }

    fn create_study(name: &str) -> Study {
        Study {
            name: Some(name.to_string()),
            ..Study::default()
        }
    }

    fn create_valid_study() -> Study {
        let mut study = create_study("Study");
        study.filter = Some(Study_Filter {
            min_version: Some("1.1.*".to_string()),
            max_version: Some("2.2.2.2".to_string()),
            min_os_version: Some("1".to_string()),
            max_os_version: Some("2.*".to_string()),
            ..Study_Filter::default()
        });
        let default_experiment = add_experiment("Default", 0, &mut study);
        let enabled = add_experiment("Enabled", 50, &mut study);
        study.experiment[enabled].google_web_experiment_id = Some(1);
        let disabled = add_experiment("Disabled", 50, &mut study);
        study.experiment[disabled].google_web_experiment_id = Some(2);
        study.default_experiment_name =
            Some(study.experiment[default_experiment].name().to_string());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        study
    }

    /// Init with a fresh `ProcessedStudy`, as the C++ tests check the return value.
    fn init(study: &Study, histograms: &Histograms) -> bool {
        ProcessedStudy::new().init(study, histograms)
    }

    fn expect_invalid_study_reason(histograms: &Histograms, reason: InvalidStudyReason) {
        assert_eq!(histograms.samples(HISTOGRAM), vec![reason as i64]);
    }

    fn expect_no_invalid_study_reason(histograms: &Histograms) {
        assert!(histograms.samples(HISTOGRAM).is_empty());
    }

    #[test]
    fn default_name_without_study() {
        let processed = ProcessedStudy::new();
        assert_eq!(
            processed.get_default_experiment_name(),
            GENERIC_DEFAULT_EXPERIMENT_NAME
        );
        assert_eq!(processed.get_experiment_index_by_name("x"), -1);
        assert!(processed.study().is_none());
    }

    #[test]
    fn init_valid_study() {
        let histograms = Histograms::default();
        let study = create_valid_study();
        assert!(init(&study, &histograms));
        expect_no_invalid_study_reason(&histograms);
    }

    #[test]
    fn init_invalid_study_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.name = Some("Not,Valid".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidStudyName);
    }

    #[test]
    fn init_invalid_experiment_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.experiment[0].name = Some("Not<Valid".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidExperimentName);
    }

    #[test]
    fn is_valid_experiment_name_checks() {
        assert!(ProcessedStudy::is_valid_experiment_name("Enabled"));
        assert!(ProcessedStudy::is_valid_experiment_name(
            "Enabled,max_queue_time:75ms.V4"
        ));
        assert!(!ProcessedStudy::is_valid_experiment_name("Not<Valid"));
        assert!(!ProcessedStudy::is_valid_experiment_name("Not*Valid"));
        assert!(!ProcessedStudy::is_valid_experiment_name("Not\u{e9}Valid"));
    }

    #[test]
    fn init_invalid_enable_feature_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.experiment[0]
            .feature_association
            .get_or_insert_with(Study_Experiment_FeatureAssociation::default)
            .enable_feature
            .push("Not,Valid".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidFeatureName);
    }

    #[test]
    fn init_invalid_disable_feature_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.experiment[0]
            .feature_association
            .get_or_insert_with(Study_Experiment_FeatureAssociation::default)
            .disable_feature
            .push("Not\u{ea}Valid".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidFeatureName);
    }

    fn study_with_forcing_feature(on: Option<&str>, off: Option<&str>) -> Study {
        let mut study = create_valid_study();
        let index = add_experiment("Forced", 0, &mut study);
        let association = study.experiment[index]
            .feature_association
            .get_or_insert_with(Study_Experiment_FeatureAssociation::default);
        association.forcing_feature_on = on.map(str::to_string);
        association.forcing_feature_off = off.map(str::to_string);
        study
    }

    #[test]
    fn init_invalid_forcing_feature_on_name() {
        let histograms = Histograms::default();
        let study = study_with_forcing_feature(Some("Not*Valid"), None);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidFeatureName);
    }

    #[test]
    fn init_invalid_forcing_feature_off_name() {
        let histograms = Histograms::default();
        let study = study_with_forcing_feature(None, Some("Not,Valid"));
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidFeatureName);
    }

    #[test]
    fn init_invalid_forcing_flag() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        let index = add_experiment("Forced", 0, &mut study);
        study.experiment[index].forcing_flag = Some("Not,Valid".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidForcingFlag);
    }

    #[test]
    fn init_non_ascii_utf8_forcing_flag() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        let index = add_experiment("Forced", 0, &mut study);
        study.experiment[index].forcing_flag = Some("flag-\u{e9}".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidForcingFlag);
    }

    #[test]
    fn init_unsupported_expiry_date() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.expiry_date = Some(1_234_567_890);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::UnsupportedExpiryDate);
    }

    fn set_filter_version(study: &mut Study, set: impl FnOnce(&mut Study_Filter)) {
        let filter = study.filter.get_or_insert_with(Study_Filter::default);
        set(filter);
    }

    #[test]
    fn init_invalid_min_version() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        set_filter_version(&mut study, |f| f.min_version = Some("invalid".to_string()));
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidMinVersion);
    }

    #[test]
    fn init_invalid_max_version() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        set_filter_version(&mut study, |f| {
            f.max_version = Some("1.invalid.1".to_string())
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidMaxVersion);
    }

    #[test]
    fn init_invalid_min_os_version() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        set_filter_version(&mut study, |f| f.min_os_version = Some("0.*.0".to_string()));
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidMinOsVersion);
    }

    #[test]
    fn init_invalid_max_os_version() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        // Control characters are not a version.
        set_filter_version(&mut study, |f| {
            f.max_os_version = Some("\u{1}\u{0}\u{0}\u{3}".to_string())
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::InvalidMaxOsVersion);
    }

    #[test]
    fn init_blank_study_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.name = Some(String::new());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::BlankStudyName);
    }

    #[test]
    fn init_missing_experiment_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        add_experiment("", 100, &mut study);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::MissingExperimentName);
    }

    #[test]
    fn init_repeated_experiment_name() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        add_experiment("Group", 50, &mut study);
        add_experiment("Group", 50, &mut study);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::RepeatedExperimentName);
    }

    #[test]
    fn init_trigger_and_non_trigger_experiment_id() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        let index = add_experiment("Group", 100, &mut study);
        study.experiment[index].google_web_experiment_id = Some(123);
        study.experiment[index].google_web_trigger_experiment_id = Some(123);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::TriggerAndNonTriggerExperimentId,
        );
    }

    /// A permanent study with one experiment that has the given ID field set.
    fn study_with_experiment_id(
        activation: Study_ActivationType,
        set_id: impl FnOnce(&mut Study_Experiment),
    ) -> Study {
        let mut study = create_valid_study();
        study.consistency = Some(Study_Consistency::PERMANENT);
        study.activation_type = Some(activation);
        let index = add_experiment("Group", 100, &mut study);
        set_id(&mut study.experiment[index]);
        study
    }

    #[test]
    fn sticky_study_with_experiment_id() {
        let histograms = Histograms::default();
        let study = study_with_experiment_id(Study_ActivationType::STICKY_AFTER_QUERY, |e| {
            e.google_web_experiment_id = Some(123)
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::ExperimentIdInStickyStudy);
    }

    #[test]
    fn active_on_query_study_with_experiment_id() {
        let histograms = Histograms::default();
        let study = study_with_experiment_id(Study_ActivationType::ACTIVATE_ON_QUERY, |e| {
            e.google_web_experiment_id = Some(123)
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::ExperimentIdInActivateOnQueryStudy,
        );
    }

    #[test]
    fn activate_on_query_runtime_inherit_study_with_experiment_id() {
        let histograms = Histograms::default();
        let study = study_with_experiment_id(
            Study_ActivationType::ACTIVATE_ON_QUERY_RUNTIME_INHERIT,
            |e| e.google_web_experiment_id = Some(123),
        );
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::ExperimentIdInActivateOnQueryStudy,
        );
    }

    #[test]
    fn sticky_study_with_trigger_experiment_id() {
        let histograms = Histograms::default();
        let study = study_with_experiment_id(Study_ActivationType::STICKY_AFTER_QUERY, |e| {
            e.google_web_trigger_experiment_id = Some(123)
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::ExperimentIdInStickyStudy);
    }

    #[test]
    fn sticky_study_with_app_experiment_id() {
        let histograms = Histograms::default();
        let study = study_with_experiment_id(Study_ActivationType::STICKY_AFTER_QUERY, |e| {
            e.google_app_experiment_id = Some(123)
        });
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::ExperimentIdInStickyStudy);
    }

    #[test]
    fn sticky_study_with_invalid_consistency() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.activation_type = Some(Study_ActivationType::STICKY_AFTER_QUERY);
        study.consistency = Some(Study_Consistency::SESSION);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::InvalidConsistencyForStickyStudy,
        );
    }

    #[test]
    fn init_experiment_probability_overflow() {
        let histograms = Histograms::default();
        let mut study = create_study("Study");
        add_experiment("Group", i32::MAX as u32 + 1, &mut study);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::ExperimentProbabilityOverflow,
        );
    }

    #[test]
    fn init_total_probability_overflow() {
        let histograms = Histograms::default();
        let mut study = create_study("Study");
        add_experiment("Group1", i32::MAX as u32, &mut study);
        add_experiment("Group2", 1, &mut study);
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::TotalProbabilityOverflow);
    }

    #[test]
    fn init_missing_default_experiment_in_list() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.default_experiment_name = Some("NonExistentGroup".to_string());
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::MissingDefaultExperimentInList,
        );
    }

    #[test]
    fn validate_study() {
        let histograms = Histograms::default();
        let mut study = Study {
            name: Some("study".to_string()),
            default_experiment_name: Some("def".to_string()),
            ..Study::default()
        };
        add_experiment("abc", 100, &mut study);
        let default_group = add_experiment("def", 200, &mut study);
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study, &histograms));
        assert_eq!(300, processed.total_probability());
        assert!(!processed.all_assignments_to_one_group());

        // Min version checks.
        set_filter_version(&mut study, |f| f.min_version = Some("1.2.3.*".to_string()));
        assert!(init(&study, &histograms));
        set_filter_version(&mut study, |f| f.min_version = Some("1.*.3".to_string()));
        assert!(!init(&study, &histograms));
        set_filter_version(&mut study, |f| f.min_version = Some("1.2.3".to_string()));
        assert!(init(&study, &histograms));

        // Max version checks.
        set_filter_version(&mut study, |f| f.max_version = Some("2.3.4.*".to_string()));
        assert!(init(&study, &histograms));
        set_filter_version(&mut study, |f| f.max_version = Some("*.3".to_string()));
        assert!(!init(&study, &histograms));
        set_filter_version(&mut study, |f| f.max_version = Some("2.3.4".to_string()));
        assert!(init(&study, &histograms));

        // A blank default study is allowed.
        study.default_experiment_name = None;
        assert!(init(&study, &histograms));
        study.default_experiment_name = Some("xyz".to_string());
        assert!(!init(&study, &histograms));
        study.default_experiment_name = Some("def".to_string());
        study.experiment[default_group].name = None;
        assert!(!init(&study, &histograms));
        study.experiment[default_group].name = Some("def".to_string());
        assert!(init(&study, &histograms));

        let repeated = add_experiment("abc", 1, &mut study);
        assert_eq!(repeated, 2);
        assert!(!init(&study, &histograms));
    }

    #[test]
    fn processed_study_all_assignments_to_one_group() {
        let histograms = Histograms::default();
        let mut study = create_study("study1");
        study.default_experiment_name = Some("def".to_string());
        add_experiment("def", 100, &mut study);
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study, &histograms));
        assert!(processed.all_assignments_to_one_group());

        add_experiment("abc", 0, &mut study);
        let flag = add_experiment("flag", 0, &mut study);
        study.experiment[flag].forcing_flag = Some("flag_test1".to_string());
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study, &histograms));
        assert!(processed.all_assignments_to_one_group());

        add_experiment("xyz", 1, &mut study);
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study, &histograms));
        assert!(!processed.all_assignments_to_one_group());

        // Try with default group and first group being at 0.
        let mut study2 = create_study("study2");
        study2.default_experiment_name = Some("def".to_string());
        add_experiment("def", 0, &mut study2);
        add_experiment("xyz", 34, &mut study2);
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study2, &histograms));
        assert!(processed.all_assignments_to_one_group());

        add_experiment("abc", 12, &mut study2);
        let mut processed = ProcessedStudy::new();
        assert!(processed.init(&study2, &histograms));
        assert!(!processed.all_assignments_to_one_group());
    }

    #[test]
    fn init_with_invalid_study_consistency() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        // 100 is not a valid enum value.
        study.consistency = Some(Study_Consistency(100));
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(&histograms, InvalidStudyReason::UnsupportedStudyConsistency);
    }

    #[test]
    fn init_with_invalid_study_activation_type() {
        let histograms = Histograms::default();
        let mut study = create_valid_study();
        study.activation_type = Some(Study_ActivationType(100));
        assert!(!init(&study, &histograms));
        expect_invalid_study_reason(
            &histograms,
            InvalidStudyReason::UnsupportedStudyActivationType,
        );
    }

    #[test]
    fn invalid_enum_values_are_preserved() {
        // The proto keeps unknown values of these enums as integers, so they
        // survive a round trip through the wire format.
        let mut study = create_valid_study();
        study.consistency = Some(Study_Consistency(100));
        study.activation_type = Some(Study_ActivationType(100));
        let serialized = study.encode();
        let parsed = Study::decode(&serialized).unwrap();
        assert_eq!(parsed.consistency().0, 100);
        assert!(!EnumType::is_valid(parsed.consistency()));
        assert_eq!(parsed.activation_type().0, 100);
        assert!(!EnumType::is_valid(parsed.activation_type()));
    }
}
