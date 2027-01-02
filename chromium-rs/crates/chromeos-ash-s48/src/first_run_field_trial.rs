// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/public/cpp/first_run_field_trial.{h,cc}`.
//!
//! Differences from the C++: the C++ reads `base::SysInfo::HardwareModelName()`
//! itself, and here the caller passes it. The C++ `FieldTrialList` is passed
//! explicitly. The C++ `FeatureList` is the [`FeatureListOverrides`] trait, whose
//! `RegisterFieldTrialOverride` is the call that enables the feature through the
//! trial.

use ash_constants_s1::ash_features::INSTANT_TETHERING;
use components_variations_s4::field_trial::{FieldTrialList, OverrideType};
use components_variations_s4::variations_seed_processor::{FeatureListOverrides, OverrideState};

const INSTANT_TETHERING_TRIAL_NAME: &str = "Instant Tethering";
const INSTANT_TETHERING_GROUP_NAME: &str = "InstantTethering_FirstRunTrial";
const BOARDS_TO_ENABLE_INSTANT_TETHERING: [&str; 2] = ["eve", "nocturne"];

/// `CreateFirstRunFieldTrial`: on the boards in
/// `kBoardsToEnableInstantTethering`, creates the first-run trial, and enables
/// Instant Tethering through it in `feature_list` if the trial was created.
/// Does nothing on other boards.
pub fn create_first_run_field_trial(
    feature_list: &mut dyn FeatureListOverrides,
    field_trial_list: &mut FieldTrialList,
    hardware_model_name: &str,
) {
    // If the hardware name of the current device is not one of the board names
    // in `kBoardsToEnableInstantTethering`, nothing needs to be done.
    if !BOARDS_TO_ENABLE_INSTANT_TETHERING.contains(&hardware_model_name) {
        return;
    }

    // Instant Tethering is controlled by a flag which is off by default. The
    // flag is enabled via a server-side configuration for some devices, but
    // these configurations do not take effect on the first run. For those
    // devices, enable Instant Tethering for this first run; on subsequent runs,
    // the server-side configuration will be used instead.
    if let Some(trial) = field_trial_list.create_field_trial(
        INSTANT_TETHERING_TRIAL_NAME,
        INSTANT_TETHERING_GROUP_NAME,
        OverrideType::None,
    ) {
        feature_list.register_field_trial_override(
            INSTANT_TETHERING.name,
            OverrideState::EnableFeature,
            trial,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the calls of `RegisterFieldTrialOverride`: the feature name, the
    /// state, and the name of the trial.
    #[derive(Default)]
    struct FakeFeatureList {
        overrides: Vec<(String, OverrideState, String)>,
    }

    impl FeatureListOverrides for FakeFeatureList {
        fn register_field_trial_override(
            &mut self,
            feature_name: &str,
            state: OverrideState,
            trial: &components_variations_s4::field_trial::FieldTrial,
        ) {
            self.overrides.push((
                feature_name.to_owned(),
                state,
                trial.trial_name().to_owned(),
            ));
        }

        fn has_associated_field_trial_by_feature_name(&self, _feature_name: &str) -> bool {
            false
        }

        fn associate_reporting_field_trial(
            &mut self,
            _feature_name: &str,
            _state: OverrideState,
            _trial: &components_variations_s4::field_trial::FieldTrial,
        ) {
        }

        fn is_feature_overridden_from_command_line(
            &self,
            _feature_name: &str,
            _state: OverrideState,
        ) -> bool {
            false
        }
    }

    #[test]
    fn enables_instant_tethering_through_the_trial_on_a_listed_board() {
        let mut feature_list = FakeFeatureList::default();
        let mut field_trial_list = FieldTrialList::default();
        create_first_run_field_trial(&mut feature_list, &mut field_trial_list, "eve");
        assert_eq!(
            vec![(
                "InstantTethering".to_owned(),
                OverrideState::EnableFeature,
                INSTANT_TETHERING_TRIAL_NAME.to_owned(),
            )],
            feature_list.overrides
        );
        assert!(field_trial_list
            .find(INSTANT_TETHERING_TRIAL_NAME)
            .is_some());
    }

    #[test]
    fn does_nothing_on_other_board() {
        let mut feature_list = FakeFeatureList::default();
        let mut field_trial_list = FieldTrialList::default();
        create_first_run_field_trial(&mut feature_list, &mut field_trial_list, "other");
        assert!(feature_list.overrides.is_empty());
        assert!(field_trial_list
            .find(INSTANT_TETHERING_TRIAL_NAME)
            .is_none());
    }

    #[test]
    fn existing_trial_does_not_override_feature() {
        let mut feature_list = FakeFeatureList::default();
        let mut field_trial_list = FieldTrialList::default();
        // A trial with the same name already exists, so it is not created again.
        field_trial_list.create_field_trial(
            INSTANT_TETHERING_TRIAL_NAME,
            "OtherGroup",
            OverrideType::None,
        );
        create_first_run_field_trial(&mut feature_list, &mut field_trial_list, "nocturne");
        assert!(feature_list.overrides.is_empty());
    }
}
