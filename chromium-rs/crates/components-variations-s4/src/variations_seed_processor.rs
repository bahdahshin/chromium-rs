// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_seed_processor.{h,cc}`.
//!
//! The processor creates the field trials of a variations seed for a client.
//! The C++ class reads the process globals `base::FieldTrialList`,
//! `base::FeatureList`, `base::CommandLine::ForCurrentProcess()` and the
//! field trial parameters, and writes to them. Here the caller passes them in
//! a [`SeedEnvironment`]. The feature list and the parameters are traits,
//! because no crate has them with the calls that the processor makes.
//!
//! The C++ `CreateTrialFromStudy` returns a `scoped_refptr` to a trial that is
//! shared with the field trial list. Here it returns a copy of the trial,
//! taken after the group choice is final and after the activation. The state
//! that is changed later is in the list, which the caller passes in.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::variations::proto::study::{
    Study, Study_Experiment, Study_Filter, Study_GoogleWebVisibility,
};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_segmentation_platform_s5::variations::active_field_trials as active;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::entropy_provider::EntropyProvider;
use components_variations_s1::experiment_group_ids::has_google_web_experiment_id_for_experiment;
use components_variations_s1::sticky_activation_manager::StickyActivationManager;
use components_variations_s3::processed_study::ProcessedStudy;
use components_variations_s3::study_filtering::filter_and_validate_studies;
use components_variations_s3::variations_associated_data::{
    associate_google_variation_id, IdCollectionKey, TimeWindow, VariationID,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::field_trial::{FieldTrial, FieldTrialList, OverrideType, Probability};
use crate::variations_layers::{EntropyProviderSet, VariationsLayers};

/// `internal::` constants of the header.
pub mod internal {
    /// `kFeatureConflictGroupName`: the group selected when a study specifies a
    /// feature that is already associated with another trial.
    pub const FEATURE_CONFLICT_GROUP_NAME: &str = "ClientSideFeatureConflict";

    /// `kGoogleGroupFeatureParamName`: the auto-generated feature parameter for
    /// studies that have a non-empty `google_groups` filter.
    pub const GOOGLE_GROUP_FEATURE_PARAM_NAME: &str = "__GGIDS";

    /// `kGoogleGroupFeatureParamSeparator`.
    pub const GOOGLE_GROUP_FEATURE_PARAM_SEPARATOR: &str = ",";
}

/// `base::FeatureList::OverrideState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideState {
    /// `OVERRIDE_USE_DEFAULT`.
    UseDefault,
    /// `OVERRIDE_ENABLE_FEATURE`.
    EnableFeature,
    /// `OVERRIDE_DISABLE_FEATURE`.
    DisableFeature,
}

/// The calls that the processor makes on `base::FeatureList`. No crate has the
/// feature overrides of the field trials, so the caller supplies them.
pub trait FeatureListOverrides {
    /// `FeatureList::RegisterFieldTrialOverride(feature_name, state, trial)`.
    fn register_field_trial_override(
        &mut self,
        feature_name: &str,
        state: OverrideState,
        trial: &FieldTrial,
    );

    /// `FeatureList::HasAssociatedFieldTrialByFeatureName(feature_name)`.
    fn has_associated_field_trial_by_feature_name(&self, feature_name: &str) -> bool;

    /// `FeatureList::AssociateReportingFieldTrial(feature_name, state, trial)`.
    fn associate_reporting_field_trial(
        &mut self,
        feature_name: &str,
        state: OverrideState,
        trial: &FieldTrial,
    );

    /// `FeatureList::IsFeatureOverriddenFromCommandLine(feature_name, state)`.
    fn is_feature_overridden_from_command_line(
        &self,
        feature_name: &str,
        state: OverrideState,
    ) -> bool;
}

/// `base::AssociateFieldTrialParams`: the parameters of a trial group. No crate
/// has the parameter store of the field trials, so the caller supplies it.
pub trait FieldTrialParams {
    /// Associates `params` with the group `group_name` of `trial_name`.
    fn associate_field_trial_params(
        &mut self,
        trial_name: &str,
        group_name: &str,
        params: BTreeMap<String, String>,
    );
}

/// The process state that the processor reads and writes, for one call.
pub struct SeedEnvironment<'e> {
    /// `base::FieldTrialList`.
    pub field_trials: &'e mut FieldTrialList,
    /// `base::FeatureList`.
    pub feature_list: &'e mut dyn FeatureListOverrides,
    /// The field trial parameters.
    pub field_trial_params: &'e mut dyn FieldTrialParams,
    /// `base::CommandLine::ForCurrentProcess()`.
    pub command_line: &'e CommandLine,
    /// The `base::UmaHistogram*` calls of the processor.
    pub histograms: &'e Histograms,
    /// `base::ShouldRecordSubsampledMetric(rate)`: the sampling decision.
    pub should_record_subsampled: &'e mut dyn FnMut(f64) -> bool,
    /// The primitives of the hashes of the active group IDs.
    pub primitives: &'e dyn ObsoletePrimitives,
}

/// `StudyIsLowAnonymity(study)`: whether the study is potentially low anonymity,
/// that is, filtered on Google group or enterprise group membership.
pub fn study_is_low_anonymity(study: &Study) -> bool {
    !study.filter().google_group.is_empty() || !study.filter().enterprise_group.is_empty()
}

/// `SerializeGoogleGroupsFilter(filter)`: the Google groups of the filter as a
/// string with the separator between them.
fn serialize_google_groups_filter(filter: &Study_Filter) -> String {
    let mut result = String::new();
    for group_id in &filter.google_group {
        if !result.is_empty() {
            result.push_str(internal::GOOGLE_GROUP_FEATURE_PARAM_SEPARATOR);
        }
        result.push_str(&group_id.to_string());
    }
    result
}

/// `base::Time::Min()`: the smallest time, which the time type has no constant
/// for.
const TIME_MIN: Time = Time::from_origin(TimeDelta::MIN);

/// `FromSecondsSinceUnixEpoch(seconds, default_value)`: `default_value` when the
/// seconds are not positive.
fn from_seconds_since_unix_epoch(seconds: i64, default_value: Time) -> Time {
    if seconds <= 0 {
        default_value
    } else {
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds as f64)
    }
}

/// `GetWebVisibilityTimeWindow(study)`: the time window in which the study may,
/// upon becoming active, be visible to Google web properties. An invalid or
/// empty window is `{Min, Min}`, which contains no time.
fn get_web_visibility_time_window(study: &Study) -> TimeWindow {
    let start_time = std::cmp::max(
        from_seconds_since_unix_epoch(study.filter().start_date(), TIME_MIN),
        from_seconds_since_unix_epoch(study.google_web_visibility_start_date(), TIME_MIN),
    );
    let end_time = std::cmp::min(
        from_seconds_since_unix_epoch(study.filter().end_date(), Time::MAX),
        from_seconds_since_unix_epoch(study.google_web_visibility_end_date(), Time::MAX),
    );
    if start_time >= end_time {
        return TimeWindow::new(TIME_MIN, TIME_MIN);
    }
    TimeWindow::new(start_time, end_time)
}

/// `RegisterExperimentParams(study, experiment)`: associates the parameters of
/// the experiment, if there are any.
fn register_experiment_params(
    study: &Study,
    experiment: &Study_Experiment,
    field_trial_params: &mut dyn FieldTrialParams,
) {
    let mut params = BTreeMap::new();
    for param in &experiment.param {
        if param.has_name() && param.has_value() {
            params.insert(param.name().to_owned(), param.value().to_owned());
        }
    }
    // A study with a `google_groups` filter writes its Google Group IDs into a
    // feature parameter, so that a feature's state can be traced to them.
    if !study.filter().google_group.is_empty() {
        params.insert(
            internal::GOOGLE_GROUP_FEATURE_PARAM_NAME.to_owned(),
            serialize_google_groups_filter(study.filter()),
        );
    }
    if !params.is_empty() {
        field_trial_params.associate_field_trial_params(study.name(), experiment.name(), params);
    }
}

/// `GetKeyForWebExperiment(experiment)`: the collection of the Google web
/// experiment ID of the experiment, or `None` when it has none.
///
/// # Panics
///
/// Panics when the experiment has both a Google web experiment ID and a Google
/// web trigger experiment ID, as the C++ `CHECK` does. The processed study
/// rejects such an experiment before it gets here.
fn get_key_for_web_experiment(experiment: &Study_Experiment) -> Option<IdCollectionKey> {
    if !has_google_web_experiment_id_for_experiment(experiment) {
        return None;
    }
    let has_web_experiment_id = experiment.has_google_web_experiment_id();
    let has_web_trigger_experiment_id = experiment.has_google_web_trigger_experiment_id();
    assert!(
        !(has_web_experiment_id && has_web_trigger_experiment_id),
        "an experiment cannot have both a web and a web trigger experiment ID"
    );

    let visibility = experiment.google_web_visibility();
    if visibility == Study_GoogleWebVisibility::FIRST_PARTY {
        Some(if has_web_trigger_experiment_id {
            IdCollectionKey::GoogleWebPropertiesTriggerFirstParty
        } else {
            IdCollectionKey::GoogleWebPropertiesFirstParty
        })
    } else {
        Some(if has_web_trigger_experiment_id {
            IdCollectionKey::GoogleWebPropertiesTriggerAnyContext
        } else {
            IdCollectionKey::GoogleWebPropertiesAnyContext
        })
    }
}

/// `RegisterVariationIds(experiment, study, is_trial_overridden)`: registers the
/// variation IDs of the experiment, unless the trial is overridden. An
/// overridden trial keeps its app variation ID, but not its web experiment ID.
fn register_variation_ids(
    primitives: &dyn ObsoletePrimitives,
    experiment: &Study_Experiment,
    study: &Study,
    is_trial_overridden: bool,
) {
    if is_trial_overridden && experiment.has_google_web_experiment_id() {
        let mut updated_experiment = experiment.clone();
        updated_experiment.google_web_experiment_id = None;
        register_variation_ids(primitives, &updated_experiment, study, false);
        return;
    }

    let trial_name = study.name();
    let web_visibility_time_window = get_web_visibility_time_window(study);
    if experiment.has_google_app_experiment_id() {
        // `static_cast<VariationID>`: the value wraps to the 32-bit type.
        let variation_id = experiment.google_app_experiment_id() as VariationID;
        associate_google_variation_id(
            IdCollectionKey::GoogleApp,
            active::make_active_group_id(primitives, trial_name, experiment.name(), false),
            variation_id,
            web_visibility_time_window,
        );
    }

    let Some(key) = get_key_for_web_experiment(experiment) else {
        return;
    };

    // An experiment has either a web experiment ID or a web trigger experiment
    // ID, never both. See `get_key_for_web_experiment`.
    let variation_id = if experiment.has_google_web_trigger_experiment_id() {
        experiment.google_web_trigger_experiment_id() as VariationID
    } else {
        experiment.google_web_experiment_id() as VariationID
    };

    associate_google_variation_id(
        key,
        active::make_active_group_id(primitives, trial_name, experiment.name(), false),
        variation_id,
        web_visibility_time_window,
    );
}

/// `ShouldActivateOnStartup(study, group_name, sticky_activation_manager)`.
fn should_activate_on_startup(
    study: &Study,
    group_name: &str,
    sticky_activation_manager: &mut StickyActivationManager<'_>,
) -> bool {
    let activation_type = study.activation_type();
    if activation_type == chromium_proto::components::variations::proto::study::Study_ActivationType::ACTIVATE_ON_STARTUP {
        true
    } else if activation_type == chromium_proto::components::variations::proto::study::Study_ActivationType::STICKY_AFTER_QUERY {
        sticky_activation_manager.should_activate(study.name(), group_name)
    } else {
        // ACTIVATE_ON_QUERY, ACTIVATE_ON_QUERY_RUNTIME_INHERIT, and the sentinel
        // values that are not seen in practice.
        false
    }
}

/// `ShouldReportTrialAsOverridden(override_type)`, for the override type of the
/// field trial.
fn should_report_trial_as_overridden(override_type: OverrideType) -> bool {
    let override_type = match override_type {
        OverrideType::None => active::OverrideType::None,
        OverrideType::MetricsInternals => active::OverrideType::MetricsInternals,
        OverrideType::CommandLine => active::OverrideType::CommandLine,
        OverrideType::AboutFlags => active::OverrideType::AboutFlags,
    };
    active::should_report_trial_as_overridden(override_type)
}

/// `ForceExperimentState(study, experiment, trial)`: registers the parameters
/// and the variation IDs of a forced experiment.
fn force_experiment_state(
    primitives: &dyn ObsoletePrimitives,
    study: &Study,
    experiment: &Study_Experiment,
    field_trial_params: &mut dyn FieldTrialParams,
    trial: &FieldTrial,
) {
    register_experiment_params(study, experiment, field_trial_params);
    register_variation_ids(
        primitives,
        experiment,
        study,
        should_report_trial_as_overridden(trial.override_type()),
    );
}

/// `AssociateDefaultFeatures(study, trial, feature_list)`: associates the
/// features of the study with the trial, for the groups that do not specify
/// them.
fn associate_default_features(
    study: &Study,
    trial: &FieldTrial,
    feature_list: &mut dyn FeatureListOverrides,
) {
    // Computed for all studies, including ACTIVATE_ON_STARTUP, so that the trial
    // is activated when a feature of the study is queried, and so that the
    // feature list knows which startup trial controls each feature.
    for feature_name in get_study_feature_names(study) {
        feature_list.register_field_trial_override(feature_name, OverrideState::UseDefault, trial);
    }
}

/// `RegisterFeatureOverrides(study, experiment, trial, feature_list)`.
fn register_feature_overrides(
    study: &Study,
    experiment: &Study_Experiment,
    trial: &FieldTrial,
    feature_list: &mut dyn FeatureListOverrides,
) {
    let feature_association = experiment.feature_association();
    for feature_name in &feature_association.enable_feature {
        feature_list.register_field_trial_override(
            feature_name,
            OverrideState::EnableFeature,
            trial,
        );
    }
    for feature_name in &feature_association.disable_feature {
        feature_list.register_field_trial_override(
            feature_name,
            OverrideState::DisableFeature,
            trial,
        );
    }

    // A group that does not specify its features (such as "Default") still
    // reports the features of the study.
    if !experiment.has_feature_association() {
        associate_default_features(study, trial, feature_list);
    }
}

/// `ShouldForceExperiment(experiment, command_line, feature_list)`: whether the
/// experiment is forced by a feature or a flag that is set.
fn should_force_experiment(
    experiment: &Study_Experiment,
    command_line: &CommandLine,
    feature_list: &dyn FeatureListOverrides,
) -> bool {
    let feature_association = experiment.feature_association();
    if feature_association.has_forcing_feature_on() {
        return feature_list.is_feature_overridden_from_command_line(
            feature_association.forcing_feature_on(),
            OverrideState::EnableFeature,
        );
    }
    if feature_association.has_forcing_feature_off() {
        return feature_list.is_feature_overridden_from_command_line(
            feature_association.forcing_feature_off(),
            OverrideState::DisableFeature,
        );
    }
    if experiment.has_forcing_flag() {
        return command_line.has_switch(experiment.forcing_flag());
    }
    false
}

/// `CreateTrialWithFeatureConflictGroup(study)`: a trial with the feature
/// conflict group, activated at once so that the conflict is visible in the
/// metrics. Returns `None` when the trial cannot be created.
fn create_trial_with_feature_conflict_group(
    study: &Study,
    field_trials: &mut FieldTrialList,
) -> Option<FieldTrial> {
    let created = field_trials.create_field_trial_with_low_anonymity(
        study.name(),
        internal::FEATURE_CONFLICT_GROUP_NAME,
        study_is_low_anonymity(study),
        OverrideType::None,
    );
    debug_assert!(
        created.is_some(),
        "the feature conflict trial was not created"
    );
    let trial = field_trials.find_mut(study.name())?;
    trial.activate();
    Some(snapshot(trial))
}

/// A copy of a trial, after its group choice is final.
fn snapshot(trial: &mut FieldTrial) -> FieldTrial {
    trial.finalize_group_choice();
    trial.clone()
}

/// `GetStudyFeatureNames(study)`: the names of the features that are enabled or
/// disabled by any experiment of the study, in order, without repeats.
pub fn get_study_feature_names(study: &Study) -> BTreeSet<&str> {
    let mut feature_names = BTreeSet::new();
    for experiment in &study.experiment {
        let feature_association = experiment.feature_association();
        feature_names.extend(
            feature_association
                .enable_feature
                .iter()
                .map(String::as_str),
        );
        feature_names.extend(
            feature_association
                .disable_feature
                .iter()
                .map(String::as_str),
        );
    }
    feature_names
}

/// `VariationsSeedProcessor`: creates field trials from a variations seed.
pub struct VariationsSeedProcessor<'m, 's> {
    /// `sticky_activation_manager_`, which must outlive the processor.
    sticky_activation_manager: &'m mut StickyActivationManager<'s>,
}

impl<'m, 's> VariationsSeedProcessor<'m, 's> {
    /// `VariationsSeedProcessor(sticky_activation_manager)`.
    pub fn new(sticky_activation_manager: &'m mut StickyActivationManager<'s>) -> Self {
        VariationsSeedProcessor {
            sticky_activation_manager,
        }
    }

    /// `CreateTrialsFromSeed(seed, client_state, entropy_providers, layers,
    /// feature_list)`: creates the trials of the studies of `seed` that apply to
    /// the client. For a sample of the trials, the group that the simulation
    /// selects is compared with the group that is used.
    pub fn create_trials_from_seed(
        &mut self,
        seed: &VariationsSeed,
        client_state: &ClientFilterableState,
        entropy_providers: &dyn EntropyProviderSet,
        layers: &VariationsLayers,
        env: &mut SeedEnvironment<'_>,
    ) {
        env.histograms
            .record("Variations.AppliedSeed.StudyCount", seed.study.len() as i64);
        let filtered_studies =
            filter_and_validate_studies(seed, client_state, layers, env.histograms);

        for study in &filtered_studies {
            let Some(study_proto) = study.study() else {
                continue;
            };
            let run_simulation = (env.should_record_subsampled)(0.01)
                && env.field_trials.find(study_proto.name()).is_none();

            let actual_trial =
                self.create_trial_from_study_impl(study, entropy_providers, layers, env, false);

            if run_simulation {
                let simulated_trial =
                    self.create_trial_from_study_impl(study, entropy_providers, layers, env, true);

                // The simulation is checked only when no feature conflict
                // occurs. The simulation skips the conflict check, so it can
                // differ in that case.
                let is_feature_conflict = actual_trial.as_ref().is_some_and(|trial| {
                    trial.group_name_internal() == internal::FEATURE_CONFLICT_GROUP_NAME
                });
                if actual_trial.is_none() || !is_feature_conflict {
                    let matches = match (&simulated_trial, &actual_trial) {
                        (Some(simulated), Some(actual)) => {
                            simulated.group_name_internal() == actual.group_name_internal()
                        }
                        (None, None) => true,
                        _ => false,
                    };
                    env.histograms.record(
                        "Variations.CreateTrial.SimulationMatches",
                        i64::from(matches),
                    );
                }
            }
        }
    }

    /// `CreateTrialFromStudy(processed_study, entropy_providers, layers,
    /// feature_list, simulated)`. The C++ `base::PassKey<VariationsService>`
    /// is a compile-time check only, so it is not here.
    pub fn create_trial_from_study(
        &mut self,
        processed_study: &ProcessedStudy<'_>,
        entropy_providers: &dyn EntropyProviderSet,
        layers: &VariationsLayers,
        env: &mut SeedEnvironment<'_>,
        simulated: bool,
    ) -> Option<FieldTrial> {
        self.create_trial_from_study_impl(
            processed_study,
            entropy_providers,
            layers,
            env,
            simulated,
        )
    }

    /// `CreateTrialFromStudyImpl(processed_study, entropy_providers, layers,
    /// feature_list, simulated)`. A simulation has no side effects: the trial is
    /// not registered, no feature overrides, parameters or variation IDs are
    /// registered, and the trial is not activated.
    ///
    /// Returns `None` when the trial is not created: a trial that is already
    /// known with a group that the study does not have, a study with no
    /// probability, or no entropy provider for the study. It also returns
    /// `None` for a processed study without its study, which does not occur for
    /// the studies of [`filter_and_validate_studies`].
    fn create_trial_from_study_impl(
        &mut self,
        processed_study: &ProcessedStudy<'_>,
        entropy_providers: &dyn EntropyProviderSet,
        layers: &VariationsLayers,
        env: &mut SeedEnvironment<'_>,
        simulated: bool,
    ) -> Option<FieldTrial> {
        // Trials and features can come from several sources (the seed, flags and
        // the command line). The conflicts between them are described in the
        // design document that the C++ cites.
        let study = processed_study.study()?;
        let primitives = env.primitives;

        // A trial that already exists (for example, forced by a command line
        // flag) keeps its group. If the group is in the processed study, its
        // parameters, features and variation IDs are picked up. A simulation
        // ignores the existing trial, since the simulated groups may differ.
        let existing_trial = env.field_trials.find_mut(study.name()).map(|trial| {
            (
                trial.get_group_name_without_activation(),
                trial.override_type(),
            )
        });
        let existing_override_type = existing_trial
            .as_ref()
            .map(|(_, override_type)| *override_type);
        if !simulated {
            if let Some((existing_group, _)) = &existing_trial {
                let experiment_index = processed_study.get_experiment_index_by_name(existing_group);
                if experiment_index == -1 {
                    return None;
                }
            } else {
                // A trial that does not exist yet must not specify a feature that
                // is already associated with another trial. A conflict forces the
                // feature conflict group. This check is not made for a trial that
                // already exists, because that trial cannot get the group.
                for experiment in &study.experiment {
                    let feature_association = experiment.feature_association();
                    for feature_name in feature_association
                        .enable_feature
                        .iter()
                        .chain(feature_association.disable_feature.iter())
                    {
                        if env
                            .feature_list
                            .has_associated_field_trial_by_feature_name(feature_name)
                        {
                            return create_trial_with_feature_conflict_group(
                                study,
                                env.field_trials,
                            );
                        }
                    }
                }
            }
        }

        // An experiment that is forced by a flag or a feature is chosen first.
        // The first experiment whose forcing condition holds is forced.
        for experiment in &study.experiment {
            if !should_force_experiment(experiment, env.command_line, &*env.feature_list) {
                continue;
            }

            let mut simulated_trial: Option<FieldTrial> = None;
            let trial: &mut FieldTrial = if simulated {
                // A simulated trial is not registered. It has the experiment as its
                // default group, and a total probability of 100 with an entropy of 0.
                simulated_trial.insert(FieldTrialList::create_simulated_field_trial(
                    study.name(),
                    100,
                    experiment.name(),
                    0.0,
                ))
            } else {
                // The trial is created with the forced group. If it already exists
                // with another group (for example, from --force-fieldtrials), the
                // group cannot be forced. The loop stops here, but the variation
                // IDs and parameters of the selected group are still picked up.
                if env
                    .field_trials
                    .create_field_trial_with_low_anonymity(
                        study.name(),
                        experiment.name(),
                        study_is_low_anonymity(study),
                        OverrideType::None,
                    )
                    .is_none()
                {
                    break;
                }
                let Some(trial) = env.field_trials.find_mut(study.name()) else {
                    break;
                };
                let feature_association = experiment.feature_association();
                if feature_association.has_forcing_feature_on() {
                    env.feature_list.associate_reporting_field_trial(
                        feature_association.forcing_feature_on(),
                        OverrideState::EnableFeature,
                        trial,
                    );
                } else if feature_association.has_forcing_feature_off() {
                    env.feature_list.associate_reporting_field_trial(
                        feature_association.forcing_feature_off(),
                        OverrideState::DisableFeature,
                        trial,
                    );
                }
                // Forced groups only need the parameters and the variation IDs.
                // The feature state was already overridden by the flag or the
                // command line.
                force_experiment_state(
                    primitives,
                    study,
                    experiment,
                    env.field_trial_params,
                    trial,
                );
                trial
            };

            // A simulation is never activated: activation has side effects on the
            // sticky activation state, which must not change.
            if !simulated
                && should_activate_on_startup(
                    study,
                    experiment.name(),
                    self.sticky_activation_manager,
                )
            {
                // Activation must come after the parameters are registered, because
                // they are looked up by the trial and group name.
                trial.activate();
            }
            return Some(snapshot(trial));
        }

        // The study has no randomized experiment, and no experiment was forced,
        // so no field trial is created.
        if processed_study.total_probability() <= 0 {
            return None;
        }

        let entropy_provider: &dyn EntropyProvider =
            layers.select_entropy_provider_for_study(processed_study, entropy_providers)?;

        let mut simulated_trial: Option<FieldTrial> = None;
        let trial: &mut FieldTrial = if simulated {
            let entropy_value =
                entropy_provider.get_entropy_for_trial(study.name(), study.randomization_seed());
            // A simulated trial is not registered.
            simulated_trial.insert(FieldTrialList::create_simulated_field_trial(
                study.name(),
                processed_study.total_probability(),
                processed_study.get_default_experiment_name(),
                entropy_value,
            ))
        } else {
            // The factory registers the trial, or returns the trial that exists.
            let entropy_value =
                entropy_provider.get_entropy_for_trial(study.name(), study.randomization_seed());
            env.field_trials.factory_get_field_trial(
                study.name(),
                processed_study.total_probability(),
                processed_study.get_default_experiment_name(),
                entropy_value,
                study_is_low_anonymity(study),
            )?
        };

        let mut enables_or_disables_features = false;
        // Append the groups of the experiments to the trial.
        for experiment in &study.experiment {
            let feature_association = experiment.feature_association();
            // The experiments with a forcing condition have no probability, and
            // are never selected.
            if experiment.has_forcing_flag()
                || feature_association.has_forcing_feature_on()
                || feature_association.has_forcing_feature_off()
            {
                continue;
            }

            if experiment.name() != study.default_experiment_name() {
                trial.append_group(
                    experiment.name(),
                    experiment.probability_weight() as Probability,
                );
            }

            // Register the variation IDs, unless this is a simulation.
            if !simulated {
                let is_trial_overridden =
                    existing_override_type.is_some_and(should_report_trial_as_overridden);
                register_variation_ids(primitives, experiment, study, is_trial_overridden);
            }

            if !feature_association.enable_feature.is_empty()
                || !feature_association.disable_feature.is_empty()
            {
                enables_or_disables_features = true;
            }
        }
        // Finalize the group choice.
        trial.set_forced();

        let group_name = trial.get_group_name_without_activation();
        // Register the parameters and the feature overrides, unless this is a
        // simulation.
        if !simulated {
            let experiment_index = processed_study.get_experiment_index_by_name(&group_name);
            // A trial that was forced on the command line may not have the group.
            let experiment = usize::try_from(experiment_index)
                .ok()
                .and_then(|index| study.experiment.get(index));
            if let Some(experiment) = experiment {
                register_experiment_params(study, experiment, env.field_trial_params);
                if enables_or_disables_features {
                    register_feature_overrides(study, experiment, trial, env.feature_list);
                }
            }
        }

        // A simulation is never activated. See the note above.
        if !simulated
            && should_activate_on_startup(study, &group_name, self.sticky_activation_manager)
        {
            // Activation must come after the parameters are registered.
            trial.activate();
        }
        Some(snapshot(trial))
    }
}

#[cfg(test)]
mod tests;
