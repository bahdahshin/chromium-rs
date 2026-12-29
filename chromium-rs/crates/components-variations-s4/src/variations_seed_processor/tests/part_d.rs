// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `variations_seed_processor_unittest.cc`, part four: the simulation
//! of every study in a seed, and the sampling of that simulation.

use super::*;
use chromium_proto::components::variations::proto::study::Study_ActivationType;

typed_test!(create_trials_from_seed_simulates_and_validates, |f| {
    // `ScopedAlwaysSampleForTesting`.
    f.always_sample = true;
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study, "Default", 100);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![1],
        f.histograms
            .samples("Variations.CreateTrial.SimulationMatches")
    );
});

typed_test!(create_trials_from_seed_simulation_not_sampled, |f| {
    // `ScopedNeverSampleForTesting`, which is the default of the fixture.
    f.always_sample = false;
    let mut seed = VariationsSeed::default();
    let mut study = new_study("Study1");
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study, "Default", 100);
    seed.study.push(study);

    f.reset_histograms();
    f.create(&seed);
    assert!(f
        .histograms
        .samples("Variations.CreateTrial.SimulationMatches")
        .is_empty());
});
