// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_seed_simulator_unittest.cc`.
//!
//! The C++ fixture creates trials in the process field trial list and params
//! in the process param store. Here each test has its own [`FieldTrialList`]
//! and param map. The entropy providers are the fixed-value mock of
//! `variations_test_utils`, except for the test that uses the real providers.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_proto::components::variations::proto::layer::{
    Layer, LayerMemberReference, Layer_EntropyMode, Layer_LayerMember, Layer_LayerMember_SlotRange,
};
use chromium_proto::components::variations::proto::study::{
    Study, Study_ActivationType, Study_Channel, Study_Consistency, Study_Experiment,
    Study_Experiment_Param, Study_Experiment_Type, Study_FormFactor, Study_Platform,
};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_update_client_s1::version::Version;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::entropy_provider::{
    EntropyProvider, EntropyProviders, SessionEntropyProvider, ValueInRange,
};
use components_variations_s4::field_trial::{FieldTrialList, OverrideType};
use components_variations_s4::variations_layers::EntropyProviderSet;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use super::{simulate_seed_studies, FieldTrialParamsRead, SeedSimulationResult};

const LIMITED_LAYER_ID: u32 = 101;
const LIMITED_LAYER_MEMBER_ID: u32 = 1001;

/// `kAlwaysUseFirstGroup` of `variations_test_utils`.
const ALWAYS_USE_FIRST_GROUP: f64 = 0.0;
/// `kAlwaysUseLastGroup` of `variations_test_utils`.
const ALWAYS_USE_LAST_GROUP: f64 = 1.0 - 1e-8;

/// An entropy provider that always returns the same value.
struct FixedEntropy(f64);

impl EntropyProvider for FixedEntropy {
    fn get_entropy_for_trial(&self, _trial_name: &str, _randomization_seed: u32) -> f64 {
        self.0
    }
}

/// `MockEntropyProviders`: the providers with fixed entropy values. The
/// default provider is the high entropy one when there is one.
struct MockEntropyProviders {
    low: FixedEntropy,
    high: Option<FixedEntropy>,
    limited: Option<FixedEntropy>,
}

impl EntropyProviderSet for MockEntropyProviders {
    fn low_entropy(&self) -> &dyn EntropyProvider {
        &self.low
    }
    fn default_entropy(&self) -> &dyn EntropyProvider {
        match &self.high {
            Some(high) => high,
            None => &self.low,
        }
    }
    fn limited_entropy(&self) -> &dyn EntropyProvider {
        match &self.limited {
            Some(limited) => limited,
            None => panic!("limited_entropy() needs a limited entropy source"),
        }
    }
    fn session_entropy(&self) -> &dyn EntropyProvider {
        &SessionEntropyProvider
    }
    fn has_limited_entropy(&self) -> bool {
        self.limited.is_some()
    }
    fn default_entropy_is_high_entropy(&self) -> bool {
        self.high.is_some()
    }
    fn low_entropy_domain(&self) -> usize {
        8000
    }
    fn benchmarking_enabled(&self) -> bool {
        false
    }
}

/// The SHA-1 of the entropy providers, from the reference implementation of
/// the crypto crate.
#[derive(Clone)]
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }
    fn digest_size(&self) -> usize {
        20
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

struct TestPrimitives;

impl ObsoletePrimitives for TestPrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by the seed simulator tests");
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by the seed simulator tests");
    }
}

static TEST_PRIMITIVES: TestPrimitives = TestPrimitives;

/// The params of each trial, as the process has them.
#[derive(Default)]
struct Params(BTreeMap<String, BTreeMap<String, String>>);

impl FieldTrialParamsRead for Params {
    fn get_field_trial_params(&self, trial_name: &str) -> BTreeMap<String, String> {
        self.0.get(trial_name).cloned().unwrap_or_default()
    }
}

/// `CreateDummyClientFilterableState()`.
fn create_dummy_client_filterable_state() -> ClientFilterableState {
    let mut client_state = ClientFilterableState::with_defaults();
    client_state.locale = "en-CA".to_string();
    // The simulation does not read the reference date for these studies.
    client_state.reference_date = Time::UNIX_EPOCH;
    client_state.version = Version::parse("20.0.0.0");
    client_state.channel = Study_Channel::STABLE;
    client_state.form_factor = Study_FormFactor::PHONE;
    client_state.platform = Study_Platform::PLATFORM_ANDROID;
    client_state
}

fn create_study(study_name: &str, consistency: Study_Consistency) -> Study {
    Study {
        name: Some(study_name.to_string()),
        consistency: Some(consistency),
        ..Default::default()
    }
}

/// A layer with one member, as `CreateLimitedLayer`. The C++ ignores the ids
/// that it is given and uses the constants, so this does too.
fn create_limited_layer(_layer_id: u32, _layer_member_id: u32) -> Layer {
    Layer {
        id: Some(LIMITED_LAYER_ID),
        num_slots: Some(100),
        entropy_mode: Some(Layer_EntropyMode::LIMITED),
        members: vec![Layer_LayerMember {
            id: Some(LIMITED_LAYER_MEMBER_ID),
            slots: vec![Layer_LayerMember_SlotRange {
                start: Some(0),
                end: Some(99),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Adds an experiment with the given probability, and makes it the study's
/// default experiment, as `AddExperiment` does. Returns its index.
fn add_experiment(experiment_name: &str, probability: u32, study: &mut Study) -> usize {
    study.experiment.push(Study_Experiment {
        name: Some(experiment_name.to_string()),
        probability_weight: Some(probability),
        ..Default::default()
    });
    study.default_experiment_name = Some(experiment_name.to_string());
    study.experiment.len() - 1
}

/// Adds a param to an experiment, as `AddExperimentParam` does.
fn add_experiment_param(param_name: &str, param_value: &str, experiment: &mut Study_Experiment) {
    experiment.param.push(Study_Experiment_Param {
        name: Some(param_name.to_string()),
        value: Some(param_value.to_string()),
        ..Default::default()
    });
}

/// Adds a layer member reference to a study, as `ConstrainToLayer` does.
fn constrain_to_layer(study: &mut Study, layer_id: u32, layer_member_id: u32) {
    study.layer = Some(LayerMemberReference {
        layer_id: Some(layer_id),
        layer_member_ids: vec![layer_member_id],
        ..Default::default()
    });
}

/// The fixture of the C++ test: the process field trials and params, and the
/// simulation.
#[derive(Default)]
struct Fixture {
    field_trials: FieldTrialList,
    params: Params,
}

impl Fixture {
    /// `CreateTrial(name, group, params)`: creates and activates a single-group
    /// trial, and associates the params with that group when given.
    fn create_trial(
        &mut self,
        trial_name: &str,
        group_name: &str,
        params: Option<&BTreeMap<String, String>>,
    ) {
        self.field_trials
            .create_field_trial(trial_name, group_name, OverrideType::default());
        if let Some(params) = params {
            self.params.0.insert(trial_name.to_string(), params.clone());
        }
        // `FindFullName` activates the trial.
        if let Some(trial) = self.field_trials.find_mut(trial_name) {
            trial.activate();
        }
    }

    /// `SimulateStudyDifferences(seed)`: the result as "1 2 3".
    fn simulate_study_differences(&self, seed: &VariationsSeed) -> String {
        let client_state = create_dummy_client_filterable_state();
        let entropy_providers = MockEntropyProviders {
            low: FixedEntropy(ALWAYS_USE_LAST_GROUP),
            high: Some(FixedEntropy(ALWAYS_USE_FIRST_GROUP)),
            limited: Some(FixedEntropy(ALWAYS_USE_LAST_GROUP)),
        };
        convert_simulation_result_to_string(&self.simulate(seed, &client_state, &entropy_providers))
    }

    fn simulate(
        &self,
        seed: &VariationsSeed,
        client_state: &ClientFilterableState,
        entropy_providers: &dyn EntropyProviderSet,
    ) -> SeedSimulationResult {
        simulate_seed_studies(
            seed,
            client_state,
            entropy_providers,
            &Histograms::default(),
            &self.field_trials,
            &self.params,
        )
    }
}

/// `ConvertSimulationResultToString`: "1 2 3" for the regular, best effort and
/// critical group changes.
fn convert_simulation_result_to_string(result: &SeedSimulationResult) -> String {
    format!(
        "{} {} {}",
        result.normal_group_change_count,
        result.kill_best_effort_group_change_count,
        result.kill_critical_group_change_count
    )
}

/// The first study of `seed`.
fn study_mut(seed: &mut VariationsSeed) -> &mut Study {
    &mut seed.study[0]
}

/// Experiment `index` of the first study of `seed`.
fn experiment_mut(seed: &mut VariationsSeed, index: usize) -> &mut Study_Experiment {
    &mut seed.study[0].experiment[index]
}

/// Sets the type of experiment `index` of the first study.
fn set_type(seed: &mut VariationsSeed, index: usize, experiment_type: Study_Experiment_Type) {
    experiment_mut(seed, index).r#type = Some(experiment_type);
}

#[test]
fn permanent_no_changes() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("B", 100, study_mut(&mut seed));
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
}

#[test]
fn permanent_group_change() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("C", 100, study_mut(&mut seed));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    // Changing the type of "C" does not change the type of the change, since
    // the type is evaluated for the old group.
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
}

/// The seed simulator detects group changes when a permanently consistent study
/// constrained to a limited layer is configured with a different experiment.
#[test]
fn permanent_group_change_study_constrained_to_limited_layer() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let study = study_mut(&mut seed);
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let experiment = add_experiment("C", 100, study);
    experiment_mut(&mut seed, experiment).google_web_experiment_id = Some(1234);
    constrain_to_layer(
        study_mut(&mut seed),
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    );
    seed.layers.push(create_limited_layer(
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    ));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
}

#[test]
fn permanent_group_change_due_to_experiment_id() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let study = study_mut(&mut seed);
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let experiment_b = add_experiment("B", 50, study);
    add_experiment("Default", 50, study);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    experiment_mut(&mut seed, experiment_b).google_web_experiment_id = Some(1234);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
}

#[test]
fn permanent_group_change_due_to_experiment_id_study_constrained_to_limited_layer() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let study = study_mut(&mut seed);
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let experiment_b = add_experiment("B", 50, study);
    add_experiment("Default", 50, study);
    constrain_to_layer(
        study_mut(&mut seed),
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    );
    seed.layers.push(create_limited_layer(
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    ));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    experiment_mut(&mut seed, experiment_b).google_web_experiment_id = Some(1234);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
}

/// With no limited entropy source, the layer-constrained study is dropped, so
/// nothing changes. This uses the real entropy providers.
#[test]
fn permanent_group_change_due_to_experiment_id_no_limited_source() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let study = study_mut(&mut seed);
    add_experiment("B", 50, study);
    add_experiment("Default", 50, study);
    constrain_to_layer(
        study_mut(&mut seed),
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    );
    seed.layers.push(create_limited_layer(
        LIMITED_LAYER_ID,
        LIMITED_LAYER_MEMBER_ID,
    ));
    let client_state = create_dummy_client_filterable_state();
    let entropy_providers = EntropyProviders::new(
        &TEST_PRIMITIVES,
        "high_entropy_value",
        ValueInRange { value: 0, range: 1 },
        "",
        false,
    );
    let result = fixture.simulate(&seed, &client_state, &entropy_providers);
    assert_eq!(convert_simulation_result_to_string(&result), "0 0 0");
}

#[test]
fn session_randomized() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::SESSION));
    let study = study_mut(&mut seed);
    let experiment = add_experiment("B", 1, study);
    add_experiment("C", 1, study);
    add_experiment("D", 1, study);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
}

#[test]
fn session_randomized_group_removed() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::SESSION));
    let study = study_mut(&mut seed);
    add_experiment("C", 1, study);
    add_experiment("D", 1, study);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
}

#[test]
fn session_randomized_group_probability_zero() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::SESSION));
    let study = study_mut(&mut seed);
    let experiment = add_experiment("B", 0, study);
    add_experiment("C", 1, study);
    add_experiment("D", 1, study);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 1 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 1");
}

/// The params of the trial as the process has them: p1, p2 and p3.
fn initial_params() -> BTreeMap<String, String> {
    [("p1", "x"), ("p2", "y"), ("p3", "z")]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

#[test]
fn params_unchanged() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", Some(&initial_params()));
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("B", 100, study_mut(&mut seed));
    add_experiment_param("p2", "y", experiment_mut(&mut seed, experiment));
    add_experiment_param("p1", "x", experiment_mut(&mut seed, experiment));
    add_experiment_param("p3", "z", experiment_mut(&mut seed, experiment));
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
}

#[test]
fn params_changed() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", Some(&initial_params()));
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("B", 100, study_mut(&mut seed));
    add_experiment_param("p2", "test", experiment_mut(&mut seed, experiment));
    add_experiment_param("p1", "x", experiment_mut(&mut seed, experiment));
    add_experiment_param("p3", "z", experiment_mut(&mut seed, experiment));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 1 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 1");
}

#[test]
fn params_removed() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", Some(&initial_params()));
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("B", 100, study_mut(&mut seed));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 1 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 1");
}

#[test]
fn params_added() {
    let mut fixture = Fixture::default();
    fixture.create_trial("A", "B", None);
    let mut seed = VariationsSeed::default();
    seed.study
        .push(create_study("A", Study_Consistency::PERMANENT));
    let experiment = add_experiment("B", 100, study_mut(&mut seed));
    add_experiment_param("p2", "y", experiment_mut(&mut seed, experiment));
    add_experiment_param("p1", "x", experiment_mut(&mut seed, experiment));
    add_experiment_param("p3", "z", experiment_mut(&mut seed, experiment));
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::NORMAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "1 0 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::IGNORE_CHANGE);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 0");
    set_type(
        &mut seed,
        experiment,
        Study_Experiment_Type::KILL_BEST_EFFORT,
    );
    assert_eq!(fixture.simulate_study_differences(&seed), "0 1 0");
    set_type(&mut seed, experiment, Study_Experiment_Type::KILL_CRITICAL);
    assert_eq!(fixture.simulate_study_differences(&seed), "0 0 1");
}
