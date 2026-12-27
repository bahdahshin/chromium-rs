// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The first tests of `variations_seed_processor_unittest.cc`: the forcing
//! flags, the variation IDs of forced groups, and the layers.

use super::*;
use chromium_base::time::TimeDelta;
use chromium_proto::components::variations::proto::layer::Layer_EntropyMode as LayerEntropyMode;
use chromium_proto::components::variations::proto::study::{
    Study_ActivationType, Study_Consistency, Study_Experiment_Param, Study_Platform,
};
use components_variations_s3::variations_associated_data::{
    get_next_time_window_event, IdCollectionKey, EMPTY_ID,
};

use crate::field_trial::OverrideType;
use crate::variations_layers::InvalidLayerReason;

typed_test!(emit_study_count_metric, |f| {
    let zero_study_seed = VariationsSeed::default();
    let mut one_study_seed = VariationsSeed::default();
    let mut study = new_study("MyStudy");
    add_plain_experiment(&mut study, "Enabled", 1);
    one_study_seed.study.push(study);

    let cases = [(zero_study_seed, 0), (one_study_seed, 1)];
    for (seed, expected_study_count) in cases {
        f.reset_histograms();
        f.create(&seed);
        assert_eq!(
            f.histograms.samples("Variations.AppliedSeed.StudyCount"),
            vec![expected_study_count]
        );
    }
});

typed_test!(ignore_expiry_date_study, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    // Set an expiry far in the future.
    seed.study[index].expiry_date = Some(i64::MAX);
    f.create(&seed);
    // No trial should be created, since expiry_date is not supported.
    assert_eq!(f.find_full_name(FLAG_STUDY_NAME), "");
});

typed_test!(allow_force_group_and_variation_id, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    let study = &mut seed.study[index];
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    exp(study, 1).google_web_experiment_id = Some(EXPERIMENT_ID);
    f.create(&seed);
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));
    let id = f.variation_id(
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        FLAG_STUDY_NAME,
        FLAG_GROUP1_NAME,
    );
    assert_eq!(EXPERIMENT_ID as i32, id);
});

typed_test!(allow_force_group_and_variation_id_first_party, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    let study = &mut seed.study[index];
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let experiment1 = exp(study, 1);
    experiment1.google_web_experiment_id = Some(EXPERIMENT_ID);
    experiment1.google_web_visibility = Some(Study_GoogleWebVisibility::FIRST_PARTY);
    f.create(&seed);
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));
    let id = f.variation_id(
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        FLAG_STUDY_NAME,
        FLAG_GROUP1_NAME,
    );
    assert_eq!(EXPERIMENT_ID as i32, id);
});

// Test that the group for kForcingFlag1 is forced.
typed_test!(force_group_with_flag1, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    create_study_with_flag_groups(100, 0, 0, &mut seed);
    f.create(&seed);
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

// Test that the group for kForcingFlag1 is forced.
typed_test!(force_group_with_flag1_low_anonymity, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    add_google_group_filter(&mut seed.study[index]);
    f.create(&seed);
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));

    // This study should be marked as low anonymity, and therefore only returned
    // by `FieldTrialListIncludingLowAnonymity`.
    assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 0);
    assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 1);
});

// Test that the group for kForcingFlag2 is forced.
typed_test!(force_group_with_flag2, |f| {
    f.append_switch(FORCING_FLAG2);
    let mut seed = VariationsSeed::default();
    create_study_with_flag_groups(100, 0, 0, &mut seed);
    f.create(&seed);
    assert_eq!(FLAG_GROUP2_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

typed_test!(field_trial_override, |f| {
    struct Case {
        name: &'static str,
        experiment_id: Option<u64>,
        triggering_experiment_id: Option<u64>,
        override_type: OverrideType,
        expected_experiment_id: i32,
        expected_triggering_id: i32,
    }
    let id = EXPERIMENT_ID as i32;
    let cases = [
        Case {
            name: "Metrics internals override Enabled with experiment id",
            experiment_id: Some(EXPERIMENT_ID),
            triggering_experiment_id: None,
            override_type: OverrideType::MetricsInternals,
            expected_experiment_id: 0,
            expected_triggering_id: 0,
        },
        Case {
            name: "Command line override Enabled with experiment id",
            experiment_id: Some(EXPERIMENT_ID),
            triggering_experiment_id: None,
            override_type: OverrideType::CommandLine,
            expected_experiment_id: id,
            expected_triggering_id: 0,
        },
        Case {
            name: "About flags override Enabled with experiment id",
            experiment_id: Some(EXPERIMENT_ID),
            triggering_experiment_id: None,
            override_type: OverrideType::AboutFlags,
            expected_experiment_id: id,
            expected_triggering_id: 0,
        },
        Case {
            name: "Enabled with experiment id",
            experiment_id: Some(EXPERIMENT_ID),
            triggering_experiment_id: None,
            override_type: OverrideType::None,
            expected_experiment_id: id,
            expected_triggering_id: 0,
        },
        Case {
            name: "Metrics internals override Enabled with triggering id",
            experiment_id: None,
            triggering_experiment_id: Some(EXPERIMENT_ID),
            override_type: OverrideType::MetricsInternals,
            expected_experiment_id: 0,
            expected_triggering_id: id,
        },
        Case {
            name: "Enabled with triggering id",
            experiment_id: None,
            triggering_experiment_id: Some(EXPERIMENT_ID),
            override_type: OverrideType::None,
            expected_experiment_id: 0,
            expected_triggering_id: id,
        },
    ];
    for c in cases {
        let _ = c.name;
        // ScopedFeatureList::InitWithEmptyFeatureAndFieldTrialLists.
        f.field_trials = FieldTrialList::default();
        let mut seed = VariationsSeed::default();
        let mut study = new_study(K_REPEATED.name);
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        let index = add_plain_experiment(&mut study, "Enabled", 1);
        feature_association(exp(&mut study, index))
            .enable_feature
            .push(K_REPEATED.name.to_owned());
        if let Some(experiment_id) = c.experiment_id {
            exp(&mut study, index).google_web_experiment_id = Some(experiment_id);
        }
        if let Some(triggering_id) = c.triggering_experiment_id {
            exp(&mut study, index).google_web_trigger_experiment_id = Some(triggering_id);
        }
        seed.study.push(study);

        create_field_trial(&mut f.field_trials, "Repeated", "Enabled", c.override_type);
        let mut features = FakeFeatures::default();
        f.create_trials_from_seed(&seed, &mut features);
        assert_eq!(
            c.expected_experiment_id,
            f.variation_id(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                "Repeated",
                "Enabled"
            )
        );
        assert_eq!(
            c.expected_triggering_id,
            f.variation_id(
                IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
                "Repeated",
                "Enabled"
            )
        );
        assert!(features.is_enabled(&mut f.field_trials, K_REPEATED));
        f.clear_variation_state();
    }
});

typed_test!(force_group_choose_first_group_with_flag, |f| {
    // Add the flag to the command line arguments so the flag group is forced.
    f.append_switch(FORCING_FLAG1);
    f.append_switch(FORCING_FLAG2);
    let mut seed = VariationsSeed::default();
    create_study_with_flag_groups(100, 0, 0, &mut seed);
    f.create(&seed);
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

typed_test!(force_group_dont_choose_group_with_flag, |f| {
    // The two flag groups are given high probability, which would normally make
    // them very likely to be chosen. They won't be chosen since flag groups are
    // never chosen when their flag isn't present.
    let mut seed = VariationsSeed::default();
    create_study_with_flag_groups(1, 999, 999, &mut seed);
    f.create(&seed);
    assert_eq!(NON_FLAG_GROUP_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

typed_test!(create_trial_for_registered_group, |f| {
    create_field_trial(
        &mut f.field_trials,
        FLAG_STUDY_NAME,
        OTHER_GROUP_NAME,
        OverrideType::None,
    );
    // Create an arbitrary study that does not have group named OTHER_GROUP_NAME.
    let mut seed = VariationsSeed::default();
    create_study_with_flag_groups(100, 0, 0, &mut seed);
    // Creating the trial should not crash.
    f.create(&seed);
    // And the previous group should still be selected.
    assert_eq!(OTHER_GROUP_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

typed_test!(variation_params, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    study.default_experiment_name = Some("B".to_owned());
    let experiment1 = add_plain_experiment(&mut study, "A", 1);
    exp(&mut study, experiment1)
        .param
        .push(Study_Experiment_Param {
            name: Some("x".to_owned()),
            value: Some("y".to_owned()),
            ..Study_Experiment_Param::default()
        });
    let experiment2 = add_plain_experiment(&mut study, "B", 0);
    seed.study.push(study);
    f.create(&seed);
    assert_eq!("y", f.param_value("Study1", "x"));

    seed.study[0].name = Some("Study2".to_owned());
    exp(&mut seed.study[0], experiment1).probability_weight = Some(0);
    exp(&mut seed.study[0], experiment2).probability_weight = Some(1);
    f.create(&seed);
    assert_eq!("", f.param_value("Study2", "x"));
});

typed_test!(variation_params_with_forcing_flag, |f| {
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    assert_eq!(
        Some(FORCING_FLAG1),
        seed.study[index].experiment[1].forcing_flag.as_deref()
    );
    exp(&mut seed.study[index], 1)
        .param
        .push(Study_Experiment_Param {
            name: Some("x".to_owned()),
            value: Some("y".to_owned()),
            ..Study_Experiment_Param::default()
        });
    f.append_switch(FORCING_FLAG1);
    f.create(&seed);
    let name = seed.study[index].name().to_owned();
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(&name));
    assert_eq!("y", f.param_value(&name, "x"));
});

typed_test!(starts_active, |f| {
    let mut seed = VariationsSeed::default();

    let mut study1 = new_study("A");
    study1.default_experiment_name = Some("Default".to_owned());
    add_plain_experiment(&mut study1, "AA", 100);
    add_plain_experiment(&mut study1, "Default", 0);
    seed.study.push(study1);

    let mut study2 = new_study("B");
    study2.default_experiment_name = Some("Default".to_owned());
    add_plain_experiment(&mut study2, "BB", 100);
    add_plain_experiment(&mut study2, "Default", 0);
    study2.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    seed.study.push(study2);

    let mut study3 = new_study("C");
    study3.default_experiment_name = Some("Default".to_owned());
    add_plain_experiment(&mut study3, "CC", 100);
    add_plain_experiment(&mut study3, "Default", 0);
    study3.activation_type = Some(Study_ActivationType::ACTIVATE_ON_QUERY);
    seed.study.push(study3);

    f.create(&seed);
    // Non-specified and ACTIVATE_ON_QUERY should not start active, but
    // ACTIVATE_ON_STARTUP should.
    assert!(!f.is_trial_active("A"));
    assert!(f.is_trial_active("B"));
    assert!(!f.is_trial_active("C"));
    assert_eq!("AA", f.find_full_name("A"));
    assert_eq!("BB", f.find_full_name("B"));
    assert_eq!("CC", f.find_full_name("C"));
    // Now, all studies should be active.
    assert!(f.is_trial_active("A"));
    assert!(f.is_trial_active("B"));
    assert!(f.is_trial_active("C"));
});

typed_test!(starts_active_with_flag, |f| {
    f.append_switch(FORCING_FLAG1);
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    seed.study[index].activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    f.create(&seed);
    assert!(f.is_trial_active(FLAG_STUDY_NAME));
    assert_eq!(FLAG_GROUP1_NAME, f.find_full_name(FLAG_STUDY_NAME));
});

typed_test!(forcing_flag_already_forced, |f| {
    let mut seed = VariationsSeed::default();
    let index = create_study_with_flag_groups(100, 0, 0, &mut seed);
    let study = &mut seed.study[index];
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    assert_eq!(NON_FLAG_GROUP_NAME, study.experiment[0].name());
    exp(study, 0).param.push(Study_Experiment_Param {
        name: Some("x".to_owned()),
        value: Some("y".to_owned()),
        ..Study_Experiment_Param::default()
    });
    exp(study, 0).google_web_experiment_id = Some(EXPERIMENT_ID);
    create_field_trial(
        &mut f.field_trials,
        FLAG_STUDY_NAME,
        NON_FLAG_GROUP_NAME,
        OverrideType::None,
    );
    f.append_switch(FORCING_FLAG1);
    f.create(&seed);
    // The previously forced experiment should still hold.
    assert_eq!(
        NON_FLAG_GROUP_NAME,
        f.find_full_name(seed.study[index].name())
    );
    // Check that params and experiment ids correspond.
    assert_eq!("y", f.param_value(FLAG_STUDY_NAME, "x"));
    let id = f.variation_id(
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        FLAG_STUDY_NAME,
        NON_FLAG_GROUP_NAME,
    );
    assert_eq!(EXPERIMENT_ID as i32, id);
});

typed_test!(feature_enabled_or_disable_by_trial, |f| {
    const FEATURE_OFF_BY_DEFAULT: Feature = Feature {
        name: "kOff",
        default_enabled: false,
    };
    const FEATURE_ON_BY_DEFAULT: Feature = Feature {
        name: "kOn",
        default_enabled: true,
    };
    const UNRELATED_FEATURE: Feature = Feature {
        name: "kUnrelated",
        default_enabled: false,
    };
    struct TestCase {
        enable_feature: Option<&'static str>,
        disable_feature: Option<&'static str>,
        expected_feature_off_state: bool,
        expected_feature_on_state: bool,
    }
    let cases = [
        TestCase {
            enable_feature: None,
            disable_feature: None,
            expected_feature_off_state: false,
            expected_feature_on_state: true,
        },
        TestCase {
            enable_feature: Some(FEATURE_ON_BY_DEFAULT.name),
            disable_feature: None,
            expected_feature_off_state: false,
            expected_feature_on_state: true,
        },
        TestCase {
            enable_feature: Some(FEATURE_OFF_BY_DEFAULT.name),
            disable_feature: None,
            expected_feature_off_state: true,
            expected_feature_on_state: true,
        },
        TestCase {
            enable_feature: None,
            disable_feature: Some(FEATURE_ON_BY_DEFAULT.name),
            expected_feature_off_state: false,
            expected_feature_on_state: false,
        },
        TestCase {
            enable_feature: None,
            disable_feature: Some(FEATURE_OFF_BY_DEFAULT.name),
            expected_feature_off_state: false,
            expected_feature_on_state: true,
        },
    ];
    for test_case in cases {
        let mut seed = VariationsSeed::default();
        let mut study = new_study("Study1");
        study.default_experiment_name = Some("B".to_owned());
        add_plain_experiment(&mut study, "B", 0);
        let index = add_plain_experiment(&mut study, "A", 1);
        let association = feature_association(exp(&mut study, index));
        if let Some(name) = test_case.enable_feature {
            association.enable_feature.push(name.to_owned());
        } else if let Some(name) = test_case.disable_feature {
            association.disable_feature.push(name.to_owned());
        }
        seed.study.push(study);

        let mut features = FakeFeatures::default();
        f.create_trials_from_seed(&seed, &mut features);

        // kUnrelatedFeature should not be affected.
        assert!(!features.is_enabled(&mut f.field_trials, UNRELATED_FEATURE));
        // Before the associated feature is queried, the trial shouldn't be active.
        assert!(!f.is_trial_active("Study1"));
        assert_eq!(
            test_case.expected_feature_off_state,
            features.is_enabled(&mut f.field_trials, FEATURE_OFF_BY_DEFAULT)
        );
        assert_eq!(
            test_case.expected_feature_on_state,
            features.is_enabled(&mut f.field_trials, FEATURE_ON_BY_DEFAULT)
        );
        // The field trial should get activated if it had a feature association.
        let expected_field_trial_active =
            test_case.enable_feature.is_some() || test_case.disable_feature.is_some();
        assert_eq!(expected_field_trial_active, f.is_trial_active("Study1"));
        f.field_trials = FieldTrialList::default();
    }
});

typed_test!(feature_association_and_forcing, |f| {
    const FEATURE_OFF_BY_DEFAULT: Feature = Feature {
        name: "kFeatureOffByDefault",
        default_enabled: false,
    };
    const FEATURE_ON_BY_DEFAULT: Feature = Feature {
        name: "kFeatureOnByDefault",
        default_enabled: true,
    };
    #[derive(Clone, Copy, PartialEq)]
    enum OneHundredPercentGroup {
        Default,
        Enable,
        Disable,
    }
    const TEST_DEFAULT_GROUP: &str = "Default";
    const ENABLED_GROUP: &str = "Enabled";
    const DISABLED_GROUP: &str = "Disabled";
    const FORCED_ON_GROUP: &str = "ForcedOn";
    const FORCED_OFF_GROUP: &str = "ForcedOff";

    struct TestCase {
        feature: Feature,
        enable_features_command_line: &'static str,
        disable_features_command_line: &'static str,
        one_hundred_percent_group: OneHundredPercentGroup,
        expected_group: &'static str,
        expected_feature_state: bool,
        expected_trial_activated: bool,
    }
    use OneHundredPercentGroup::{Default as DefaultGroup, Disable, Enable};
    let off = FEATURE_OFF_BY_DEFAULT;
    let on = FEATURE_ON_BY_DEFAULT;
    let cases = [
        // Without command-line forcing flags, the one hundred percent group is
        // selected and affects the feature and the activation of the trial.
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: DefaultGroup,
            expected_group: TEST_DEFAULT_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: Enable,
            expected_group: ENABLED_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: Disable,
            expected_group: DISABLED_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        // The same for kFeatureOnByDefault.
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: DefaultGroup,
            expected_group: TEST_DEFAULT_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: Enable,
            expected_group: ENABLED_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "",
            one_hundred_percent_group: Disable,
            expected_group: DISABLED_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        // Forcing each feature on and off from the command line selects the
        // associated experiment.
        TestCase {
            feature: off,
            enable_features_command_line: "kFeatureOffByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: DefaultGroup,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOffByDefault",
            one_hundred_percent_group: DefaultGroup,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "kFeatureOnByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: DefaultGroup,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOnByDefault",
            one_hundred_percent_group: DefaultGroup,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        // The forcing flag association takes precedence over the probabilities.
        TestCase {
            feature: off,
            enable_features_command_line: "kFeatureOffByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: Enable,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOffByDefault",
            one_hundred_percent_group: Enable,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "kFeatureOnByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: Enable,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOnByDefault",
            one_hundred_percent_group: Enable,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "kFeatureOffByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: Disable,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: off,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOffByDefault",
            one_hundred_percent_group: Disable,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "kFeatureOnByDefault",
            disable_features_command_line: "",
            one_hundred_percent_group: Disable,
            expected_group: FORCED_ON_GROUP,
            expected_feature_state: true,
            expected_trial_activated: true,
        },
        TestCase {
            feature: on,
            enable_features_command_line: "",
            disable_features_command_line: "kFeatureOnByDefault",
            one_hundred_percent_group: Disable,
            expected_group: FORCED_OFF_GROUP,
            expected_feature_state: false,
            expected_trial_activated: true,
        },
    ];
    for test_case in cases {
        let group = test_case.one_hundred_percent_group;
        let mut features = FakeFeatures::default();
        features.init_from_command_line(
            test_case.enable_features_command_line,
            test_case.disable_features_command_line,
        );
        let mut seed = VariationsSeed::default();
        let mut study = new_study("Study1");
        study.default_experiment_name = Some(TEST_DEFAULT_GROUP.to_owned());
        add_plain_experiment(
            &mut study,
            TEST_DEFAULT_GROUP,
            if group == OneHundredPercentGroup::Default {
                1
            } else {
                0
            },
        );
        let feature_enable = add_plain_experiment(
            &mut study,
            ENABLED_GROUP,
            if group == OneHundredPercentGroup::Enable {
                1
            } else {
                0
            },
        );
        feature_association(exp(&mut study, feature_enable))
            .enable_feature
            .push(test_case.feature.name.to_owned());
        let feature_disable = add_plain_experiment(
            &mut study,
            DISABLED_GROUP,
            if group == OneHundredPercentGroup::Disable {
                1
            } else {
                0
            },
        );
        feature_association(exp(&mut study, feature_disable))
            .disable_feature
            .push(test_case.feature.name.to_owned());
        let forced_on = add_plain_experiment(&mut study, FORCED_ON_GROUP, 0);
        feature_association(exp(&mut study, forced_on)).forcing_feature_on =
            Some(test_case.feature.name.to_owned());
        let forced_off = add_plain_experiment(&mut study, FORCED_OFF_GROUP, 0);
        feature_association(exp(&mut study, forced_off)).forcing_feature_off =
            Some(test_case.feature.name.to_owned());
        seed.study.push(study);

        f.create_trials_from_seed(&seed, &mut features);
        // The trial is not activated at first, but may be later.
        assert!(!f.is_trial_active("Study1"));
        assert_eq!(
            test_case.expected_feature_state,
            features.is_enabled(&mut f.field_trials, test_case.feature)
        );
        assert_eq!(
            test_case.expected_trial_activated,
            f.is_trial_active("Study1")
        );
        assert_eq!(
            test_case.expected_group,
            trial_group(&mut f.field_trials, "Study1")
        );
        f.field_trials = FieldTrialList::default();
    }
});

typed_test!(default_associated_features, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    {
        let index = add_plain_experiment(&mut study, "NotSelected1", 0);
        let association = feature_association(exp(&mut study, index));
        association.disable_feature.push(K_ENABLED.name.to_owned());
        association.enable_feature.push(K_DISABLED.name.to_owned());
        association.disable_feature.push(K_REPEATED.name.to_owned());
    }
    {
        let index = add_plain_experiment(&mut study, "NotSelected2", 0);
        feature_association(exp(&mut study, index))
            .enable_feature
            .push(K_REPEATED.name.to_owned());
    }
    add_plain_experiment(&mut study, "Expected", 100);
    seed.study.push(study);

    let mut features = FakeFeatures::default();
    f.create_trials_from_seed(&seed, &mut features);

    // All features should be associated with the group with no features, but
    // none should have their state changed.
    assert!(!features.is_enabled(&mut f.field_trials, K_DISABLED));
    assert_eq!("Expected", f.associated_study_group(&features, K_DISABLED));
    assert!(features.is_enabled(&mut f.field_trials, K_ENABLED));
    assert_eq!("Expected", f.associated_study_group(&features, K_ENABLED));
    assert!(!features.is_enabled(&mut f.field_trials, K_REPEATED));
    assert_eq!("Expected", f.associated_study_group(&features, K_REPEATED));
});

typed_test!(non_default_associated_features, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    {
        let index = add_plain_experiment(&mut study, "NotSelected1", 0);
        let association = feature_association(exp(&mut study, index));
        association.disable_feature.push(K_ENABLED.name.to_owned());
        association.enable_feature.push(K_DISABLED.name.to_owned());
        association.disable_feature.push(K_REPEATED.name.to_owned());
    }
    {
        let index = add_plain_experiment(&mut study, "Expected", 100);
        feature_association(exp(&mut study, index))
            .enable_feature
            .push(K_REPEATED.name.to_owned());
    }
    add_plain_experiment(&mut study, "Default", 0);
    seed.study.push(study);

    let mut features = FakeFeatures::default();
    f.create_trials_from_seed(&seed, &mut features);

    // Only the feature explicitly associated with the group should be enabled
    // or have its state changed.
    assert!(!features.is_enabled(&mut f.field_trials, K_DISABLED));
    assert_eq!("", f.associated_study_group(&features, K_DISABLED));
    assert!(features.is_enabled(&mut f.field_trials, K_ENABLED));
    assert_eq!("", f.associated_study_group(&features, K_ENABLED));
    assert!(features.is_enabled(&mut f.field_trials, K_REPEATED));
    assert_eq!("Expected", f.associated_study_group(&features, K_REPEATED));
});

typed_test!(default_associated_features_on_startup, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    {
        let index = add_plain_experiment(&mut study, "NotSelected1", 0);
        let association = feature_association(exp(&mut study, index));
        association.disable_feature.push(K_ENABLED.name.to_owned());
        association.enable_feature.push(K_DISABLED.name.to_owned());
        association.disable_feature.push(K_REPEATED.name.to_owned());
    }
    {
        let index = add_plain_experiment(&mut study, "NotSelected2", 0);
        feature_association(exp(&mut study, index))
            .enable_feature
            .push(K_REPEATED.name.to_owned());
    }
    add_plain_experiment(&mut study, "Expected", 100);
    seed.study.push(study);

    let mut features = FakeFeatures::default();
    f.create_trials_from_seed(&seed, &mut features);

    // Even for an ACTIVATE_ON_STARTUP trial, all features should be associated
    // with the group with no features, while none should have their state
    // changed.
    assert!(!features.is_enabled(&mut f.field_trials, K_DISABLED));
    assert_eq!("Expected", f.associated_study_group(&features, K_DISABLED));
    assert!(features.is_enabled(&mut f.field_trials, K_ENABLED));
    assert_eq!("Expected", f.associated_study_group(&features, K_ENABLED));
    assert!(!features.is_enabled(&mut f.field_trials, K_REPEATED));
    assert_eq!("Expected", f.associated_study_group(&features, K_REPEATED));
});

typed_test!(low_entropy_study_test, |f| {
    const TRIAL1_NAME: &str = "A";
    const TRIAL2_NAME: &str = "B";
    const GROUP1_NAME: &str = "AA";
    const DEFAULT_NAME: &str = "Default";
    let mut seed = VariationsSeed::default();

    let mut study1 = new_study(TRIAL1_NAME);
    study1.consistency = Some(Study_Consistency::PERMANENT);
    study1.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study1.default_experiment_name = Some(DEFAULT_NAME.to_owned());
    add_plain_experiment(&mut study1, GROUP1_NAME, 50);
    add_plain_experiment(&mut study1, DEFAULT_NAME, 50);
    seed.study.push(study1);

    let mut study2 = new_study(TRIAL2_NAME);
    study2.consistency = Some(Study_Consistency::PERMANENT);
    study2.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study2.default_experiment_name = Some(DEFAULT_NAME.to_owned());
    add_plain_experiment(&mut study2, GROUP1_NAME, 50);
    add_plain_experiment(&mut study2, DEFAULT_NAME, 50);
    exp(&mut study2, 0).google_web_experiment_id = Some(EXPERIMENT_ID);
    seed.study.push(study2);

    f.create(&seed);
    // The environment creates a low entropy source that always picks the last
    // group, and a high entropy provider that always uses the first group, when
    // it has one. Study 1 sends no experiment IDs, so it uses the high entropy
    // provider when there is one, which selects the non-default group.
    if f.has_high_entropy() {
        assert_eq!(GROUP1_NAME, f.find_full_name(TRIAL1_NAME));
    } else {
        assert_eq!(DEFAULT_NAME, f.find_full_name(TRIAL1_NAME));
    }
    // Study 2 has a google_web_experiment_id, so it uses the low entropy
    // provider, which selects the default group.
    assert_eq!(DEFAULT_NAME, f.find_full_name(TRIAL2_NAME));
});

typed_test!(limited_entropy_study_test, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 100);
    layer.entropy_mode = entropy_mode(LayerEntropyMode::LIMITED);
    let mut member = new_member(82);
    member.slots.push(slot(0, 99));
    layer.members.push(member);
    seed.layers.push(layer);

    let today = reference_now();
    let tomorrow = today + TimeDelta::from_days(1);
    let in_two_days = today + TimeDelta::from_days(2);

    let mut study = new_study("MyStudy");
    study.consistency = Some(Study_Consistency::PERMANENT);
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.default_experiment_name = Some("Default".to_owned());
    study.google_web_visibility_start_date = Some(tomorrow.to_time_t());
    study.google_web_visibility_end_date = Some(in_two_days.to_time_t());
    add_experiment(&mut study, "Group1", 50, Some(EXPERIMENT_ID));
    add_plain_experiment(&mut study, "Default", 50);
    study.layer = Some(layer_reference(42, &[82]));
    seed.study.push(study);

    f.create(&seed);
    let name = "MyStudy";
    if f.has_limited_entropy() {
        // The first group is selected by the limited entropy provider.
        assert_eq!("Group1", f.find_full_name(name));
        // The time box of the experiment is associated with the study and group.
        // Query before, during, and after the visibility window.
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                name,
                "Group1",
                today + TimeDelta::from_hours(1)
            )
        );
        assert_eq!(
            EXPERIMENT_ID as i32,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                name,
                "Group1",
                tomorrow + TimeDelta::from_hours(1)
            )
        );
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                name,
                "Group1",
                in_two_days + TimeDelta::from_hours(1)
            )
        );
    } else {
        // The study is dropped on clients without a limited entropy provider.
        assert!(!f.is_trial_active(name));
    }
});

typed_test!(web_visibility_time_window_intersects_filter_dates, |f| {
    let now = reference_now();
    let yesterday = now - TimeDelta::from_days(1);
    let tomorrow = now + TimeDelta::from_days(1);
    let in_two_days = now + TimeDelta::from_days(2);

    let mut seed = VariationsSeed::default();
    let mut study = new_study("FilterBoundedStudy");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.default_experiment_name = Some("Default".to_owned());
    {
        let filter = filter(&mut study);
        filter.platform.push(Study_Platform::PLATFORM_ANDROID);
        filter
            .platform
            .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
        filter.start_date = Some(yesterday.to_time_t());
        filter.end_date = Some(tomorrow.to_time_t());
    }
    // The GWS visibility extends beyond the filter dates, so the effective
    // visibility is clamped to the filter window.
    study.google_web_visibility_start_date =
        Some((yesterday - TimeDelta::from_days(1)).to_time_t());
    study.google_web_visibility_end_date = Some(in_two_days.to_time_t());
    add_experiment(&mut study, "Group1", 100, Some(EXPERIMENT_ID));
    add_plain_experiment(&mut study, "Default", 0);
    seed.study.push(study);

    f.create(&seed);
    assert_eq!("Group1", f.find_full_name("FilterBoundedStudy"));
    assert_eq!(
        EMPTY_ID,
        f.variation_id_at(
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            "FilterBoundedStudy",
            "Group1",
            yesterday - TimeDelta::from_hours(1)
        )
    );
    assert_eq!(
        EXPERIMENT_ID as i32,
        f.variation_id_at(
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            "FilterBoundedStudy",
            "Group1",
            now
        )
    );
    assert_eq!(
        EMPTY_ID,
        f.variation_id_at(
            IdCollectionKey::GoogleWebPropertiesAnyContext,
            "FilterBoundedStudy",
            "Group1",
            tomorrow + TimeDelta::from_hours(1)
        )
    );
});

typed_test!(
    web_visibility_time_window_empty_on_disjoint_filter_and_gws_dates,
    |f| {
        let now = reference_now();
        let yesterday = now - TimeDelta::from_days(1);
        let tomorrow = now + TimeDelta::from_days(1);
        let in_two_days = now + TimeDelta::from_days(2);
        let in_three_days = now + TimeDelta::from_days(3);

        let mut seed = VariationsSeed::default();

        // The GWS window begins after `filter.end_date`.
        let mut gws_after_filter = new_study("GwsAfterFilterStudy");
        gws_after_filter.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        gws_after_filter.default_experiment_name = Some("Default".to_owned());
        {
            let filter1 = filter(&mut gws_after_filter);
            filter1.platform.push(Study_Platform::PLATFORM_ANDROID);
            filter1
                .platform
                .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
            filter1.start_date = Some(yesterday.to_time_t());
            filter1.end_date = Some(tomorrow.to_time_t());
        }
        gws_after_filter.google_web_visibility_start_date = Some(in_two_days.to_time_t());
        gws_after_filter.google_web_visibility_end_date = Some(in_three_days.to_time_t());
        add_experiment(&mut gws_after_filter, "Group1", 100, Some(EXPERIMENT_ID));
        add_plain_experiment(&mut gws_after_filter, "Default", 0);
        seed.study.push(gws_after_filter);

        // The GWS window ends before `filter.start_date`.
        let mut gws_before_filter = new_study("GwsBeforeFilterStudy");
        gws_before_filter.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        gws_before_filter.default_experiment_name = Some("Default".to_owned());
        {
            let filter2 = filter(&mut gws_before_filter);
            filter2.platform.push(Study_Platform::PLATFORM_ANDROID);
            filter2
                .platform
                .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
            filter2.start_date = Some(yesterday.to_time_t());
            filter2.end_date = Some(tomorrow.to_time_t());
        }
        gws_before_filter.google_web_visibility_start_date =
            Some((yesterday - TimeDelta::from_days(2)).to_time_t());
        gws_before_filter.google_web_visibility_end_date =
            Some((yesterday - TimeDelta::from_days(1)).to_time_t());
        add_experiment(
            &mut gws_before_filter,
            "Group1",
            100,
            Some(EXPERIMENT_ID + 1),
        );
        add_plain_experiment(&mut gws_before_filter, "Default", 0);
        seed.study.push(gws_before_filter);

        f.create(&seed);
        assert_eq!("Group1", f.find_full_name("GwsAfterFilterStudy"));
        assert_eq!("Group1", f.find_full_name("GwsBeforeFilterStudy"));
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                "GwsAfterFilterStudy",
                "Group1",
                now
            )
        );
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                "GwsAfterFilterStudy",
                "Group1",
                in_two_days + TimeDelta::from_hours(1)
            )
        );
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                "GwsBeforeFilterStudy",
                "Group1",
                now
            )
        );
        assert_eq!(
            EMPTY_ID,
            f.variation_id_at(
                IdCollectionKey::GoogleWebPropertiesAnyContext,
                "GwsBeforeFilterStudy",
                "Group1",
                yesterday - TimeDelta::from_hours(36)
            )
        );
        // Empty windows must not schedule a future refresh event.
        assert_eq!(Time::MAX, get_next_time_window_event(now));
    }
);

typed_test!(study_with_invalid_layer, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The study references a layer that does not exist, so it selects the
    // default group.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_invalid_layer_member, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 1);
    let mut member = new_member(2);
    member.slots.push(slot(0, 0));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[88]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The study references a layer member that does not exist, so it is not
    // active.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_selected, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 1);
    let mut member = new_member(82);
    member.slots.push(slot(0, 0));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The layer only has the single member, which is what should be chosen.
    assert!(f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_member_with_no_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    layer.members.push(new_member(82));
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The layer member has no slots, so it is never chosen.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_member_with_unset_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    let mut member = new_member(82);
    // One slot range with neither start nor end set. This is the same as
    // start = end = 0, which includes slot 0 only.
    member.slots.push(Layer_LayerMember_SlotRange::default());
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    if f.has_high_entropy() {
        // High entropy selects slot 0, which activates the study.
        assert!(f.is_trial_active("Study1"));
    } else {
        // Low entropy selects slot 9, which does not activate the study.
        assert!(!f.is_trial_active("Study1"));
    }
});

typed_test!(study_with_layer_with_duplicate_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 1);
    let mut member = new_member(82);
    member.slots.push(slot(0, 0));
    // A second overlapping slot.
    member.slots.push(slot(0, 0));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    // The layer is rejected because of its duplicated slot bounds.
    assert_eq!(
        vec![InvalidLayerReason::InvalidSlotBounds as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
    // Two duplicate slot ranges within the member do not crash.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_member_with_out_of_range_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    let mut member = new_member(82);
    member.slots.push(slot(20, 50));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    // The layer is rejected because of its invalid slot bounds.
    assert_eq!(
        vec![InvalidLayerReason::InvalidSlotBounds as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
    // The layer member has slots out of range, so it is never chosen.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_member_with_reversed_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    let mut member = new_member(82);
    member.slots.push(slot(8, 2));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    // The layer is rejected because of its invalid slot bounds.
    assert_eq!(
        vec![InvalidLayerReason::InvalidSlotBounds as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
    // The slots are in the wrong order (end < start), so the slot is never
    // chosen, and nothing crashes.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_layer_member_with_out_of_order_slots, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    let mut member = new_member(82);
    member.slots.push(slot(8, 9));
    // A second range that is not increasing from the first one.
    member.slots.push(slot(1, 2));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    // The layer is rejected because its slots are out of order.
    assert_eq!(
        vec![InvalidLayerReason::InvalidSlotBounds as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
    // The layer is rejected, so the study is not active.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_interleaved_layer_member, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    {
        let mut member = new_member(82);
        member.slots.push(slot(0, 2));
        member.slots.push(slot(8, 9));
        layer.members.push(member);
    }
    // A second member that is interleaved with the first one.
    {
        let mut member = new_member(100);
        member.slots.push(slot(4, 5));
        layer.members.push(member);
    }
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // High entropy selects slot 0, and low entropy selects slot 9. Both
    // activate the study.
    assert!(f.is_trial_active("Study1"));
});

typed_test!(study_referencing_multiple_layer_member, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 10);
    let mut member1 = new_member(82);
    member1.slots.push(slot(0, 4));
    layer.members.push(member1);
    let mut member2 = new_member(83);
    member2.slots.push(slot(5, 9));
    layer.members.push(member2);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82, 83]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The members 82 and 83 cover the whole population, so the study is active
    // all the time.
    assert!(f.is_trial_active("Study1"));
});

typed_test!(
    multiple_layer_member_no_change_to_existing_clients_remainder_entropy,
    |f| {
        let mut seed = VariationsSeed::default();
        // A low entropy layer.
        let mut layer = new_layer(42, 10);
        layer.entropy_mode = entropy_mode(LayerEntropyMode::LOW);
        let mut member1 = new_member(82);
        member1.slots.push(slot(0, 4));
        let mut member2 = new_member(83);
        member2.slots.push(slot(5, 9));
        layer.members.push(member1);
        layer.members.push(member2);
        seed.layers.push(layer);

        // A permanently consistent, starts-active study, constrained to member 83.
        let mut study = new_study("MyStudy");
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        study.consistency = Some(Study_Consistency::PERMANENT);
        study.layer = Some(layer_reference(42, &[83]));
        // Two experiments with a google_web_experiment_id force the study to be
        // randomized with the remainder entropy of the slot randomization.
        add_experiment(&mut study, "A", 1, Some(1001));
        add_experiment(&mut study, "B", 1, Some(1002));
        seed.study.push(study);

        f.create(&seed);
        // The study is active, with group A selected.
        assert!(f.is_trial_active("MyStudy"));
        assert_eq!(
            "A",
            f.field_trials
                .find("MyStudy")
                .expect("the trial exists")
                .group_name()
        );

        // Clear the variation IDs and the params, but keep the field trials, as
        // the C++ test does: the trial of the first call is still registered.
        f.clear_variation_state();

        // Constrain the study to a new layer member, and randomize it again.
        seed.study[0]
            .layer
            .as_mut()
            .expect("the layer")
            .layer_member_ids
            .push(82);
        f.create(&seed);
        // The randomization of the same client is not affected, so the study still
        // selects group A. Existing clients using the remainder entropy are not
        // reshuffled when the study is constrained to another layer member.
        assert!(f.is_trial_active("MyStudy"));
        assert_eq!(
            "A",
            f.field_trials
                .find("MyStudy")
                .expect("the trial exists")
                .group_name()
        );
    }
);

typed_test!(study_with_layer_not_selected, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 8000);
    // Setting this forces the provided entropy provider to be used.
    layer.entropy_mode = entropy_mode(LayerEntropyMode::LOW);
    // The member with the most slots, which is not chosen with this entropy.
    {
        let mut member = new_member(0xDEAD);
        member.slots.push(slot(0, 7900));
        layer.members.push(member);
    }
    // The member with few slots, which is chosen.
    {
        let mut member = new_member(0xBEEF);
        member.slots.push(slot(7901, 7999));
        layer.members.push(member);
    }
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[0xDEAD]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // Low entropy selects slot 7999, which is not in member 0xDEAD, so the study
    // is not activated.
    assert!(!f.is_trial_active("Study1"));
});
