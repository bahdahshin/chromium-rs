// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/field_trials_provider.{h,cc}`.
//!
//! The C++ class uses the global `base::FieldTrialList` and the global seed
//! version. Here the field trial list is passed in as a
//! [`FieldTrialList`] trait object, and the hashes use an
//! [`ObsoletePrimitives`] object. The process-wide flag that
//! `UpdateAppliedSeedHasActiveLimitedLayer` sets is kept in a `Mutex`.

use std::sync::Mutex;

use chromium_base::time::TimeTicks;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto, SystemProfileProto_FieldTrial,
};
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_metrics_s4::early_safe_metrics_provider::EarlySafeMetricsProvider;
use components_optimization_guide_s15::synthetic_trial_registry::SyntheticTrialRegistry;
use components_segmentation_platform_s5::variations::active_field_trials::{
    get_field_trial_active_group_ids, get_seed_version, ActiveGroupId, FieldTrialList,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `g_seed_has_active_limited_layer`. It is set once per process, and the
/// tests reset it with [`FieldTrialsProvider::clear_seed_has_active_limited_layer_for_testing`].
static SEED_HAS_ACTIVE_LIMITED_LAYER: Mutex<Option<bool>> = Mutex::new(None);

/// `WriteFieldTrials`: appends one `FieldTrial` entry for each ID.
fn write_field_trials(field_trial_ids: &[ActiveGroupId], system_profile: &mut SystemProfileProto) {
    for id in field_trial_ids {
        system_profile
            .field_trial
            .push(SystemProfileProto_FieldTrial {
                name_id: Some(id.name),
                group_id: Some(id.group),
                ..Default::default()
            });
    }
}

/// `variations::FieldTrialsProvider`: a metrics provider that writes the
/// active field trials and the synthetic trials into the system profile.
pub struct FieldTrialsProvider<'a> {
    emitted: bool,
    /// The most recent time passed to
    /// `ProvideSystemProfileMetricsWithLogCreationTime()`.
    log_creation_time: TimeTicks,
    /// `registry_`. `None` in tests where there is no registry.
    registry: Option<&'a SyntheticTrialRegistry>,
    /// Suffix used for the field trial names before they are hashed for uploads.
    suffix: String,
    primitives: &'a dyn ObsoletePrimitives,
    field_trials: &'a dyn FieldTrialList,
}

impl<'a> FieldTrialsProvider<'a> {
    /// `FieldTrialsProvider(registry, suffix)`. `registry` must outlive this
    /// metrics provider. `primitives` hashes the trial and group names, and
    /// `field_trials` gives the active groups.
    pub fn new(
        registry: Option<&'a SyntheticTrialRegistry>,
        suffix: &str,
        primitives: &'a dyn ObsoletePrimitives,
        field_trials: &'a dyn FieldTrialList,
    ) -> Self {
        Self {
            emitted: false,
            log_creation_time: TimeTicks::default(),
            registry,
            suffix: suffix.to_string(),
            primitives,
            field_trials,
        }
    }

    /// `UpdateAppliedSeedHasActiveLimitedLayer`. Sets the process-wide flag
    /// that says whether the applied seed has an active limited layer.
    ///
    /// # Panics
    ///
    /// Panics if the flag was set before and not cleared, as the C++ `CHECK`
    /// does.
    pub fn update_applied_seed_has_active_limited_layer(has_limited_layer: bool) {
        let mut flag = SEED_HAS_ACTIVE_LIMITED_LAYER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(
            flag.is_none(),
            "the applied seed's limited layer flag is set only once"
        );
        *flag = Some(has_limited_layer);
    }

    /// `ClearSeedHasActiveLimitedLayerForTesting`.
    pub fn clear_seed_has_active_limited_layer_for_testing() {
        let mut flag = SEED_HAS_ACTIVE_LIMITED_LAYER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *flag = None;
    }

    /// `SetLogCreationTimeForTesting`. Sets `log_creation_time_` to `time`.
    pub fn set_log_creation_time_for_testing(&mut self, time: TimeTicks) {
        self.log_creation_time = time;
    }

    /// `GetFieldTrialIds`. Returns the active field trial groups, with the
    /// trial and group names suffixed before they are hashed. Runtime overrides
    /// are included.
    fn get_field_trial_ids(&self) -> Vec<ActiveGroupId> {
        // As the trial groups are included in metrics reports, the low
        // anonymity trials are not included.
        get_field_trial_active_group_ids(
            self.primitives,
            self.field_trials,
            &self.suffix,
            /*include_runtime_overrides=*/ true,
        )
    }

    /// `GetAndWriteFieldTrials`. Clears the field trials of the profile, then
    /// writes the active field trials and the synthetic trials that are older
    /// than the log, or annotated for the current log.
    fn get_and_write_field_trials(&self, system_profile_proto: &mut SystemProfileProto) {
        system_profile_proto.field_trial.clear();

        let field_trials = self.get_field_trial_ids();
        write_field_trials(&field_trials, system_profile_proto);

        // May be null in tests.
        if let Some(registry) = self.registry {
            let synthetic_trials = registry
                .get_synthetic_field_trials_older_than(self.log_creation_time, &self.suffix);
            write_field_trials(&synthetic_trials, system_profile_proto);
        }
    }
}

impl MetricsProvider for FieldTrialsProvider<'_> {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// The C++ override is `NOTREACHED()`:
    /// [`MetricsProvider::provide_system_profile_metrics_with_log_creation_time`]
    /// must be called instead.
    ///
    /// # Panics
    ///
    /// Always panics.
    fn provide_system_profile_metrics(&mut self, _system_profile_proto: &mut SystemProfileProto) {
        panic!("ProvideSystemProfileMetricsWithLogCreationTime() should be called instead");
    }

    fn provide_system_profile_metrics_with_log_creation_time(
        &mut self,
        log_creation_time: TimeTicks,
        system_profile_proto: &mut SystemProfileProto,
    ) {
        self.log_creation_time = log_creation_time;

        let version = get_seed_version();
        if !version.is_empty() {
            system_profile_proto.variations_seed_version = Some(version);
        }

        let has_limited_layer = *SEED_HAS_ACTIVE_LIMITED_LAYER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(has_limited_layer) = has_limited_layer {
            system_profile_proto.seed_has_active_limited_layer = Some(has_limited_layer);
        }

        self.get_and_write_field_trials(system_profile_proto);
    }

    /// `ProvideCurrentSessionData`. Writes the field trials into the system
    /// profile of `uma_proto`. It replaces the default, so the histograms are
    /// not provided here.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the log creation time was not set, as the C++
    /// `DCHECK` does.
    fn provide_current_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        debug_assert!(!self.log_creation_time.is_null());
        let system_profile = uma_proto
            .system_profile
            .get_or_insert_with(Default::default);
        self.get_and_write_field_trials(system_profile);
    }
}

impl EarlySafeMetricsProvider for FieldTrialsProvider<'_> {}

#[cfg(test)]
mod tests;
