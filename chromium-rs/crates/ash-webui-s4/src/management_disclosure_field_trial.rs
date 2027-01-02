// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/login/ui/management_disclosure_field_trial.{h,cc}`.
//!
//! The C++ code calls `base::FeatureList` and `base::FieldTrialList` directly,
//! which are process globals. Here the feature overrides are
//! [`FeatureListOverrides`], and the trials are the `FieldTrialList` of
//! `components_variations_s4`, both supplied by the caller.
//!
//! The C++ call `base::FeatureList::IsEnabled()` at the end of [`create`] only
//! activates the trial for reporting. [`FeatureListOverrides`] has no such call,
//! so the port omits it. The group has already been chosen by then.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::entropy_provider::EntropyProviders;
use components_variations_s4::field_trial::{FieldTrial, FieldTrialList, Probability};
use components_variations_s4::variations_seed_processor::{FeatureListOverrides, OverrideState};

use ash_constants_s1::ash_features::IMPROVED_MANAGEMENT_DISCLOSURE;
use ash_constants_s2::ash_pref_names::IMPROVED_MANAGEMENT_DISCLOSURE as IMPROVED_MANAGEMENT_DISCLOSURE_PREF;
use chromeos_ash_s16::channel_info::get_channel;
use chromeos_ash_s16::version_info_channel::Channel;

/// `kTrialName`: the field trial name.
const TRIAL_NAME: &str = "ManagementDisclosure";

/// `kEnabledGroup`.
const ENABLED_GROUP: &str = "Enabled";
/// `kDisabledGroup`.
const DISABLED_GROUP: &str = "Disabled";
/// `kDefaultGroup`.
const DEFAULT_GROUP: &str = "Default";

/// `kTotalProbability`: the probabilities of all groups add up to this.
const TOTAL_PROBABILITY: Probability = 100;

/// `RegisterLocalStatePrefs()`: registers the preference that keeps the trial
/// group between runs.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(
        IMPROVED_MANAGEMENT_DISCLOSURE_PREF,
        "",
        NO_REGISTRATION_FLAGS,
    );
}

/// `SetFeatureState()`: sets the feature state from the group. The default
/// group leaves the feature alone.
fn set_feature_state(
    feature_list: &mut dyn FeatureListOverrides,
    trial: &FieldTrial,
    group_name: &str,
) {
    if group_name == DEFAULT_GROUP {
        return;
    }
    let state = if group_name == ENABLED_GROUP {
        OverrideState::EnableFeature
    } else {
        OverrideState::DisableFeature
    };
    feature_list.register_field_trial_override(IMPROVED_MANAGEMENT_DISCLOSURE.name, state, trial);
}

/// `CreateFieldTrial()`: the trial, whose entropy is the default entropy of the
/// providers. Returns `None` if the trial name is not usable, which cannot
/// happen for the fixed name.
fn create_field_trial<'a>(
    field_trials: &'a mut FieldTrialList,
    entropy_providers: &EntropyProviders<'_>,
) -> Option<&'a mut FieldTrial> {
    let entropy = entropy_providers
        .default_entropy()
        .get_entropy_for_trial(TRIAL_NAME, 0);
    field_trials.factory_get_field_trial(
        TRIAL_NAME,
        TOTAL_PROBABILITY,
        DEFAULT_GROUP,
        entropy,
        false,
    )
}

/// The group percentages of the first run, for `channel`: (enabled, disabled,
/// default).
fn first_run_percents(channel: Channel) -> (Probability, Probability, Probability) {
    match channel {
        Channel::Unknown | Channel::Canary | Channel::Dev | Channel::Beta => (50, 50, 0),
        // Disable on stable.
        Channel::Stable => (0, 0, 100),
    }
}

/// `CreateFirstRunTrial()`: creates the trial with the group percentages of the
/// channel, and sets the feature state from the chosen group. Returns the group
/// name.
fn create_first_run_trial(
    feature_list: &mut dyn FeatureListOverrides,
    field_trials: &mut FieldTrialList,
    entropy_providers: &EntropyProviders<'_>,
) -> String {
    let (enabled_percent, disabled_percent, default_percent) = first_run_percents(get_channel());
    let Some(trial) = create_field_trial(field_trials, entropy_providers) else {
        return DEFAULT_GROUP.to_owned();
    };
    trial.append_group(ENABLED_GROUP, enabled_percent);
    trial.append_group(DISABLED_GROUP, disabled_percent);
    trial.append_group(DEFAULT_GROUP, default_percent);

    let group_name = trial.get_group_name_without_activation();
    set_feature_state(feature_list, trial, &group_name);
    group_name
}

/// `CreateSubsequentRunTrial()`: creates a trial with the single group that was
/// chosen on the first run, and sets the feature state from it.
fn create_subsequent_run_trial(
    feature_list: &mut dyn FeatureListOverrides,
    field_trials: &mut FieldTrialList,
    group_name: &str,
    entropy_providers: &EntropyProviders<'_>,
) {
    let Some(trial) = create_field_trial(field_trials, entropy_providers) else {
        return;
    };
    trial.append_group(group_name, TOTAL_PROBABILITY);
    set_feature_state(feature_list, trial, group_name);
}

/// `Create()`: creates the field trial for the improved management disclosure
/// feature. The group chosen on the first run is saved to `local_state`, and
/// reused on later runs.
pub fn create(
    feature_list: &mut dyn FeatureListOverrides,
    field_trials: &mut FieldTrialList,
    local_state: &PrefService,
    entropy_providers: &EntropyProviders<'_>,
) {
    let mut trial_group = local_state.get_string(IMPROVED_MANAGEMENT_DISCLOSURE_PREF);
    if trial_group.is_empty() {
        // No group assigned, this is the first run.
        trial_group = create_first_run_trial(feature_list, field_trials, entropy_providers);
        // Persist the assigned group for subsequent runs.
        local_state.set_string(IMPROVED_MANAGEMENT_DISCLOSURE_PREF, &trial_group);
    } else {
        // Group already assigned.
        create_subsequent_run_trial(feature_list, field_trials, &trial_group, entropy_providers);
    }
}
