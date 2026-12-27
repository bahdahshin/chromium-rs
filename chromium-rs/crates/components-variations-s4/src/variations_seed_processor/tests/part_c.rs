// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `variations_seed_processor_unittest.cc`, part three: the
//! simulations of a study, which must have no side effects.

use super::*;
use chromium_proto::components::variations::proto::study::{
    Study_ActivationType, Study_Consistency, Study_Experiment_Param,
};
use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::pref_names::VARIATIONS_STICKY_STUDIES;
use components_variations_s3::variations_associated_data::EMPTY_ID;

typed_test!(simulate_create_trial_from_study_basic, |f| {
    const STUDY_NAME: &str = "SimulationStudy";
    // A study with 100 enabled groups (Enabled0, Enabled1, ..., Enabled99).
    let mut seed = VariationsSeed::default();
    let mut study = new_study(STUDY_NAME);
    study.consistency = Some(Study_Consistency::PERMANENT);
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study, "Default", 0);
    for i in 0..100u64 {
        let index = add_experiment(&mut study, &format!("Enabled{i}"), 1, Some(i));
        exp(&mut study, index).param.push(Study_Experiment_Param {
            name: Some("param".to_owned()),
            value: Some(i.to_string()),
            ..Study_Experiment_Param::default()
        });
        feature_association(exp(&mut study, index))
            .enable_feature
            .push(K_DISABLED.name.to_owned());
    }
    seed.study.push(study);

    let providers = Fixture::real_providers();
    let processed = processed_study(&seed.study[0], &f.histograms);
    let mut features = FakeFeatures::default();
    let simulated = f
        .create_trial_from_study_with(&seed, &processed, &providers, &mut features, true)
        .expect("the simulated trial");
    assert_eq!(simulated.trial_name(), STUDY_NAME);
    let mut simulated = simulated;
    let simulated_group_name = simulated.get_group_name_without_activation();
    assert_eq!(simulated_group_name, "Enabled11");

    // Verify NO side effects:
    // 1. Not registered in field trial list.
    assert!(f.field_trials.find(STUDY_NAME).is_none());
    // 2. No variation IDs registered.
    assert_eq!(
        EMPTY_ID,
        f.variation_id(
            vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
            STUDY_NAME,
            &simulated_group_name
        )
    );
    // 3. No params registered.
    assert_eq!("", f.param_value(STUDY_NAME, "param"));
    // 4. Feature overrides are not registered/active.
    assert!(!features.is_enabled(&mut f.field_trials, K_DISABLED));

    // Now, do the trial assignment for real -- we should end up in the same
    // group we simulated.
    let mut features = FakeFeatures::default();
    f.create_trial_from_study_with(&seed, &processed, &providers, &mut features, false);
    // 1. Registered in field trial list.
    assert_eq!(f.find_full_name(STUDY_NAME), simulated_group_name);
    // 2. Variation IDs registered.
    assert_eq!(
        11,
        f.variation_id(
            vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
            STUDY_NAME,
            &simulated_group_name
        )
    );
    // 3. Params registered.
    assert_eq!("11", f.param_value(STUDY_NAME, "param"));
    // 4. Feature overrides are registered/active.
    assert!(features.is_enabled(&mut f.field_trials, K_DISABLED));
    // For good measure, also try a simulation with a finalized FeatureList. As
    // simulations have no side-effects, the FeatureList should not be modified.
    let mut simulated = f
        .create_trial_from_study_with(&seed, &processed, &providers, &mut features, true)
        .expect("the simulated trial");
    assert_eq!(
        simulated.get_group_name_without_activation(),
        simulated_group_name
    );
});

typed_test!(simulate_create_trial_from_study_existing_trial, |f| {
    const STUDY_NAME: &str = "SimulationStudy";
    // A study with a single Enabled group.
    let mut seed = VariationsSeed::default();
    let mut study = new_study(STUDY_NAME);
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study, "Default", 0);
    let index = add_experiment(&mut study, "Enabled", 100, Some(EXPERIMENT_ID));
    exp(&mut study, index).param.push(Study_Experiment_Param {
        name: Some("x".to_owned()),
        value: Some("y".to_owned()),
        ..Study_Experiment_Param::default()
    });
    feature_association(exp(&mut study, index))
        .enable_feature
        .push(K_DISABLED.name.to_owned());
    seed.study.push(study);

    let providers = Fixture::real_providers();
    let processed = processed_study(&seed.study[0], &f.histograms);
    // Do a real trial assignment for the study.
    let mut features = FakeFeatures::default();
    f.create_trial_from_study_with(&seed, &processed, &providers, &mut features, false);
    // 1. Registered in field trial list.
    let group_name = f.find_full_name(STUDY_NAME);
    assert_eq!(group_name, "Enabled");
    // 2. Variation IDs registered.
    assert_eq!(
        EXPERIMENT_ID as i32,
        f.variation_id(
            vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
            STUDY_NAME,
            &group_name
        )
    );
    // 3. Params registered.
    assert_eq!("y", f.param_value(STUDY_NAME, "x"));
    // 4. Feature overrides are registered/active.
    assert!(features.is_enabled(&mut f.field_trials, K_DISABLED));

    // Create a new seed with the same study, but this time with only a Disabled
    // group. Simulate a trial assignment, and verify that the existing trial is
    // not modified and does not influence the simulation.
    let mut seed2 = VariationsSeed::default();
    let mut study2 = new_study(STUDY_NAME);
    study2.consistency = Some(Study_Consistency::PERMANENT);
    study2.default_experiment_name = Some("Default".to_owned());
    study2.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study2, "Default", 0);
    let index = add_experiment(&mut study2, "Disabled", 100, Some(EXPERIMENT_ID + 1));
    exp(&mut study2, index).param.push(Study_Experiment_Param {
        name: Some("x".to_owned()),
        value: Some("z".to_owned()),
        ..Study_Experiment_Param::default()
    });
    exp(&mut study2, index).param.push(Study_Experiment_Param {
        name: Some("y".to_owned()),
        value: Some("z".to_owned()),
        ..Study_Experiment_Param::default()
    });
    feature_association(exp(&mut study2, index))
        .disable_feature
        .push(K_DISABLED.name.to_owned());
    seed2.study.push(study2);
    let processed2 = processed_study(&seed2.study[0], &f.histograms);
    let mut simulated = f
        .create_trial_from_study_with(&seed2, &processed2, &providers, &mut features, true)
        .expect("the simulated trial");
    assert_eq!(simulated.trial_name(), STUDY_NAME);
    let simulated_group_name = simulated.get_group_name_without_activation();
    assert_eq!(simulated_group_name, "Disabled");

    // Verify that the simulation did NOT register new study params, variation
    // IDs, or feature overrides to the existing trial.
    assert_eq!(f.find_full_name(STUDY_NAME), group_name);
    assert_eq!(
        EXPERIMENT_ID as i32,
        f.variation_id(
            vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
            STUDY_NAME,
            &group_name
        )
    );
    assert_eq!(
        EMPTY_ID,
        f.variation_id(
            vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
            STUDY_NAME,
            &simulated_group_name
        )
    );
    assert_eq!("y", f.param_value(STUDY_NAME, "x"));
    assert_eq!("", f.param_value(STUDY_NAME, "y"));
    assert!(features.is_enabled(&mut f.field_trials, K_DISABLED));
});

typed_test!(
    simulate_create_trial_from_study_forcing_feature_or_flag,
    |f| {
        const STUDY_NAME: &str = "SimulationStudy";
        const FORCING_SWITCH: &str = "simulation-forcing-flag";
        // Force via switch.
        f.append_switch(FORCING_SWITCH);
        let mut seed = VariationsSeed::default();
        let mut study = new_study(STUDY_NAME);
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        // A default experiment group with 100% probability.
        add_plain_experiment(&mut study, "Default", 100);
        // A forcing group with 0% probability. Under normal circumstances, this
        // group would never be selected. However, as the forcing switch is on the
        // command line, this group should be forcibly selected.
        let index = add_plain_experiment(&mut study, "ForcedGroup", 0);
        exp(&mut study, index).forcing_flag = Some(FORCING_SWITCH.to_owned());
        exp(&mut study, index).google_web_experiment_id = Some(EXPERIMENT_ID);
        exp(&mut study, index).param.push(Study_Experiment_Param {
            name: Some("x".to_owned()),
            value: Some("y".to_owned()),
            ..Study_Experiment_Param::default()
        });
        seed.study.push(study);

        let providers = Fixture::real_providers();
        let processed = processed_study(&seed.study[0], &f.histograms);
        let mut features = FakeFeatures::default();
        let mut simulated = f
            .create_trial_from_study_with(&seed, &processed, &providers, &mut features, true)
            .expect("the simulated trial");
        assert_eq!(simulated.trial_name(), STUDY_NAME);
        let simulated_group_name = simulated.get_group_name_without_activation();
        assert_eq!(simulated_group_name, "ForcedGroup");

        // Verify NO side effects.
        assert!(f.field_trials.find(STUDY_NAME).is_none());
        assert_eq!(
            EMPTY_ID,
            f.variation_id(
                vad::IdCollectionKey::GoogleWebPropertiesAnyContext,
                STUDY_NAME,
                &simulated_group_name
            )
        );
        assert_eq!("", f.param_value(STUDY_NAME, "x"));
    }
);

// Regression test: Simulating a study with STICKY_AFTER_QUERY activation after
// startup (i.e. after StickyActivationManager::StartMonitoring() has been
// called) must not crash, and must not mutate sticky activation state.
typed_test!(simulate_create_trial_from_study_sticky_after_query, |f| {
    const STUDY_NAME: &str = "StickySimulationStudy";
    let mut seed = VariationsSeed::default();
    let mut study = new_study(STUDY_NAME);
    // Sticky studies must have PERMANENT consistency and no experiment IDs.
    study.consistency = Some(Study_Consistency::PERMANENT);
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::STICKY_AFTER_QUERY);
    add_plain_experiment(&mut study, "Default", 0);
    add_plain_experiment(&mut study, "Enabled", 100);
    seed.study.push(study);

    let providers = Fixture::real_providers();
    let processed = processed_study(&seed.study[0], &f.histograms);
    // Mimic what happens at startup once all studies have been processed. From
    // this point on, the sticky activation manager may not be asked to decide.
    f.start_sticky_monitoring();
    assert_eq!(sticky_studies(&f.local_state), "");

    // Run the simulation. This mimics what happens when a new seed is fetched at
    // runtime, e.g. for runtime mutable studies.
    let mut features = FakeFeatures::default();
    let mut simulated = f
        .create_trial_from_study_with(&seed, &processed, &providers, &mut features, true)
        .expect("the simulated trial");
    assert_eq!(simulated.trial_name(), STUDY_NAME);
    assert_eq!(simulated.get_group_name_without_activation(), "Enabled");

    // Verify NO side effects: the trial is neither registered nor activated, and
    // the sticky activation state was not modified.
    assert!(f.field_trials.find(STUDY_NAME).is_none());
    assert!(!f.is_trial_active(STUDY_NAME));
    assert_eq!(sticky_studies(&f.local_state), "");

    // Activating a real trial with the same name must not persist it as a
    // sticky trial either, because the simulation did not register it.
    create_field_trial(
        &mut f.field_trials,
        STUDY_NAME,
        "Enabled",
        OverrideType::None,
    );
    f.field_trials
        .find_mut(STUDY_NAME)
        .expect("the trial was created")
        .activate();
    assert_eq!(sticky_studies(&f.local_state), "");
});

// Same as above, but for a study whose group is forced via a command line flag,
// which goes through a different activation code path.
typed_test!(
    simulate_create_trial_from_study_sticky_after_query_with_forcing_flag,
    |f| {
        const STUDY_NAME: &str = "StickySimulationStudyWithForcingFlag";
        const FORCING_SWITCH: &str = "sticky-simulation-forcing-flag";
        f.append_switch(FORCING_SWITCH);
        let mut seed = VariationsSeed::default();
        let mut study = new_study(STUDY_NAME);
        study.consistency = Some(Study_Consistency::PERMANENT);
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::STICKY_AFTER_QUERY);
        add_plain_experiment(&mut study, "Default", 100);
        let index = add_plain_experiment(&mut study, "ForcedGroup", 0);
        exp(&mut study, index).forcing_flag = Some(FORCING_SWITCH.to_owned());
        seed.study.push(study);

        let providers = Fixture::real_providers();
        let processed = processed_study(&seed.study[0], &f.histograms);
        f.start_sticky_monitoring();
        assert_eq!(sticky_studies(&f.local_state), "");

        // Run the simulation. This must not crash.
        let mut features = FakeFeatures::default();
        let mut simulated = f
            .create_trial_from_study_with(&seed, &processed, &providers, &mut features, true)
            .expect("the simulated trial");
        assert_eq!(simulated.trial_name(), STUDY_NAME);
        assert_eq!(simulated.get_group_name_without_activation(), "ForcedGroup");

        // Verify NO side effects.
        assert!(f.field_trials.find(STUDY_NAME).is_none());
        assert!(!f.is_trial_active(STUDY_NAME));
        assert_eq!(sticky_studies(&f.local_state), "");
        create_field_trial(
            &mut f.field_trials,
            STUDY_NAME,
            "ForcedGroup",
            OverrideType::None,
        );
        f.field_trials
            .find_mut(STUDY_NAME)
            .expect("the trial was created")
            .activate();
        assert_eq!(sticky_studies(&f.local_state), "");
    }
);

/// The processed study of a study in the seed, with its histograms.
fn processed_study<'a>(study: &'a Study, histograms: &Histograms) -> ProcessedStudy<'a> {
    let mut processed = ProcessedStudy::new();
    assert!(processed.init(study, histograms), "the study is valid");
    processed
}

/// `local_state.GetString(prefs::kVariationsStickyStudies)`.
fn sticky_studies(local_state: &PrefService) -> String {
    local_state.get_string(VARIATIONS_STICKY_STUDIES)
}
