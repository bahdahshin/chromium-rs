// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the seed processor, ported from
//! `variations_seed_processor_unittest.cc`.
//!
//! Each C++ `TYPED_TEST` ran once with `ChromeEnvironment` and once with
//! `WebViewEnvironment`. The [`typed_test!`] macro makes a module with a
//! `chrome` and a `webview` test for each of them.
//!
//! The C++ fixture uses the process globals of `base`. Here each test has a
//! [`Fixture`] with its own field trial list, command line, parameters and
//! histograms. The feature list is a [`FakeFeatures`] that has the behaviour of
//! `base::FeatureList` that the tests use. The variation IDs are the
//! thread-local map of `components-variations-s3`, which the tests clear.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_proto::components::variations::proto::layer::{
    Layer, LayerMemberReference, Layer_EntropyMode, Layer_LayerMember, Layer_LayerMember_SlotRange,
};
use chromium_proto::components::variations::proto::study::{
    Study, Study_Experiment, Study_Experiment_FeatureAssociation, Study_Filter,
    Study_GoogleWebVisibility,
};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_update_client_s1::version::Version;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::entropy_provider::{EntropyProvider, SessionEntropyProvider};
use components_variations_s1::sticky_activation_manager::StickyActivationManager;
use components_variations_s3::variations_associated_data as vad;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use components_prefs_s2::pref_service::PrefService;
use components_variations_s1::entropy_provider::{EntropyProviders, ValueInRange};
use components_variations_s3::processed_study::ProcessedStudy;

use crate::field_trial::{FieldTrial, FieldTrialList, OverrideType};
use crate::variations_layers::{EntropyProviderSet, VariationsLayers};
use crate::variations_seed_processor::{
    internal, FeatureListOverrides, FieldTrialParams, OverrideState, SeedEnvironment,
    VariationsSeedProcessor,
};
use local_state::make_local_state;

/// `kAlwaysUseFirstGroup`.
pub const ALWAYS_USE_FIRST_GROUP: f64 = 0.0;

/// `kAlwaysUseLastGroup`.
pub const ALWAYS_USE_LAST_GROUP: f64 = 1.0 - 1e-8;

/// `kExperimentId`.
pub const EXPERIMENT_ID: u64 = 123;

pub const FLAG_STUDY_NAME: &str = "flag_test_trial";
pub const FLAG_GROUP1_NAME: &str = "flag_group1";
pub const FLAG_GROUP2_NAME: &str = "flag_group2";
pub const NON_FLAG_GROUP_NAME: &str = "non_flag_group";
pub const OTHER_GROUP_NAME: &str = "other_group";
pub const FORCING_FLAG1: &str = "flag_test1";
pub const FORCING_FLAG2: &str = "flag_test2";

/// `kExampleGoogleGroup`.
pub const EXAMPLE_GOOGLE_GROUP: i64 = 123456;

/// `kExampleEnterpriseGroup`.
pub const EXAMPLE_ENTERPRISE_GROUP: &str = "included_customers";

/// The fixed reference time of the tests, in seconds since the Unix epoch.
const REFERENCE_TIME_SECS: i64 = 1_800_000_000;

/// `BASE_FEATURE(kName, default_state)`: a feature with its default state. The
/// two-argument form names the feature after the object, without its leading
/// `k`, so `kRepeated` is "Repeated".
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub name: &'static str,
    pub default_enabled: bool,
}

pub const K_DISABLED: Feature = Feature {
    name: "Disabled",
    default_enabled: false,
};
pub const K_ENABLED: Feature = Feature {
    name: "Enabled",
    default_enabled: true,
};
pub const K_REPEATED: Feature = Feature {
    name: "Repeated",
    default_enabled: false,
};

/// Which C++ environment a test runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Env {
    Chrome,
    WebView,
}

/// The real SHA-1, for the hashes of the trial and group names.
pub struct ReferencePrimitives;

static PRIMITIVES: ReferencePrimitives = ReferencePrimitives;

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
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by the seed processor tests")
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by the seed processor tests")
    }
}

/// `base::MockEntropyProvider`: the same entropy for every trial.
pub struct FixedEntropy(pub f64);

impl EntropyProvider for FixedEntropy {
    fn get_entropy_for_trial(&self, _trial_name: &str, _randomization_seed: u32) -> f64 {
        self.0
    }
}

/// `MockEntropyProviders`: the providers with fixed entropy values.
pub struct MockEntropyProviders {
    low: FixedEntropy,
    high: Option<FixedEntropy>,
    limited: Option<FixedEntropy>,
    low_domain: usize,
}

impl MockEntropyProviders {
    /// `MockEntropyProviders(results)` with the default low entropy domain of
    /// 8000.
    pub fn new(low: f64, high: Option<f64>, limited: Option<f64>) -> Self {
        MockEntropyProviders {
            low: FixedEntropy(low),
            high: high.map(FixedEntropy),
            limited: limited.map(FixedEntropy),
            low_domain: 8000,
        }
    }
}

static SESSION_ENTROPY: SessionEntropyProvider = SessionEntropyProvider;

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
        &SESSION_ENTROPY
    }
    fn has_limited_entropy(&self) -> bool {
        self.limited.is_some()
    }
    fn default_entropy_is_high_entropy(&self) -> bool {
        self.high.is_some()
    }
    fn low_entropy_domain(&self) -> usize {
        self.low_domain
    }
    fn benchmarking_enabled(&self) -> bool {
        false
    }
}

/// `base::FeatureList` as far as the tests use it.
#[derive(Clone, Debug, Default)]
pub struct FakeFeatures {
    overrides: BTreeMap<String, Override>,
}

#[derive(Clone, Debug)]
struct Override {
    state: OverrideState,
    /// The name of the trial that is associated with the feature.
    field_trial: Option<String>,
    /// `overridden_by_field_trial`: whether the override came from a trial.
    overridden_by_field_trial: bool,
}

impl FakeFeatures {
    /// `InitFromCommandLine(enable, disable)`: the comma-separated features that
    /// are overridden from the command line.
    pub fn init_from_command_line(&mut self, enable: &str, disable: &str) {
        for name in enable.split(',').filter(|name| !name.is_empty()) {
            self.register_override(name, OverrideState::EnableFeature, None);
        }
        for name in disable.split(',').filter(|name| !name.is_empty()) {
            self.register_override(name, OverrideState::DisableFeature, None);
        }
    }

    /// `RegisterOverride`: the first override of a feature is kept.
    fn register_override(&mut self, feature_name: &str, state: OverrideState, trial: Option<&str>) {
        self.overrides
            .entry(feature_name.to_owned())
            .or_insert_with(|| Override {
                state,
                field_trial: trial.map(str::to_owned),
                overridden_by_field_trial: trial.is_some(),
            });
    }

    /// `FeatureList::IsEnabled(feature)`. The associated trial is activated, as
    /// the C++ does when a feature is queried.
    pub fn is_enabled(&self, field_trials: &mut FieldTrialList, feature: Feature) -> bool {
        let Some(entry) = self.overrides.get(feature.name) else {
            return feature.default_enabled;
        };
        if let Some(trial_name) = &entry.field_trial {
            if let Some(trial) = field_trials.find_mut(trial_name) {
                trial.activate();
            }
        }
        match entry.state {
            OverrideState::EnableFeature => true,
            OverrideState::DisableFeature => false,
            OverrideState::UseDefault => feature.default_enabled,
        }
    }

    /// `FeatureList::GetFieldTrial(feature)`: the name of the trial associated
    /// with the feature.
    pub fn associated_trial_name(&self, feature: Feature) -> Option<&str> {
        self.overrides
            .get(feature.name)
            .and_then(|entry| entry.field_trial.as_deref())
    }
}

impl FeatureListOverrides for FakeFeatures {
    fn register_field_trial_override(
        &mut self,
        feature_name: &str,
        state: OverrideState,
        trial: &FieldTrial,
    ) {
        debug_assert!(
            !self.has_associated_field_trial_by_feature_name(feature_name),
            "feature {feature_name} is overridden multiple times"
        );
        self.register_override(feature_name, state, Some(trial.trial_name()));
    }

    fn has_associated_field_trial_by_feature_name(&self, feature_name: &str) -> bool {
        self.overrides
            .get(feature_name)
            .is_some_and(|entry| entry.field_trial.is_some())
    }

    fn associate_reporting_field_trial(
        &mut self,
        feature_name: &str,
        state: OverrideState,
        trial: &FieldTrial,
    ) {
        debug_assert!(self.is_feature_overridden_from_command_line(feature_name, state));
        if let Some(entry) = self.overrides.get_mut(feature_name) {
            entry.field_trial = Some(trial.trial_name().to_owned());
        }
    }

    fn is_feature_overridden_from_command_line(
        &self,
        feature_name: &str,
        state: OverrideState,
    ) -> bool {
        self.overrides
            .get(feature_name)
            .is_some_and(|entry| !entry.overridden_by_field_trial && entry.state == state)
    }
}

/// The parameters of the field trial groups. The first association of a group
/// is kept, as in C++.
#[derive(Clone, Debug, Default)]
pub struct FakeParams {
    params: BTreeMap<(String, String), BTreeMap<String, String>>,
}

impl FieldTrialParams for FakeParams {
    fn associate_field_trial_params(
        &mut self,
        trial_name: &str,
        group_name: &str,
        params: BTreeMap<String, String>,
    ) {
        self.params
            .entry((trial_name.to_owned(), group_name.to_owned()))
            .or_insert(params);
    }
}

/// The state of one test, with the process state of the C++ fixture.
pub struct Fixture {
    pub env: Env,
    pub field_trials: FieldTrialList,
    pub params: FakeParams,
    pub command_line: CommandLine,
    pub histograms: Histograms,
    /// The local state, which the sticky activation manager persists to.
    pub local_state: Rc<PrefService>,
    /// Whether the metrics subsampler samples every call (`ScopedAlwaysSample`)
    /// or none (`ScopedNeverSample`).
    pub always_sample: bool,
    /// Whether `StickyActivationManager::StartMonitoring()` has been called.
    monitoring: bool,
}

impl Fixture {
    /// The fixture of one environment.
    pub fn new(env: Env) -> Self {
        let histograms = Histograms::default();
        Fixture {
            env,
            field_trials: FieldTrialList::default(),
            params: FakeParams::default(),
            command_line: CommandLine::from_argv(["test"]),
            local_state: make_local_state(),
            always_sample: false,
            monitoring: false,
            histograms,
        }
    }

    /// `ClearAllVariationIDs` and `ClearAllVariationParams` of the C++ fixture.
    pub fn clear_variation_state(&mut self) {
        vad::test::clear_all_variation_ids();
        self.params = FakeParams::default();
    }

    /// Starts a fresh `HistogramTester`: the samples of earlier calls are
    /// dropped.
    pub fn reset_histograms(&mut self) {
        self.histograms = Histograms::default();
    }

    /// `AppendSwitch(name)` on the command line of the process.
    pub fn append_switch(&mut self, name: &str) {
        self.command_line.append_switch(name, "");
    }

    fn providers(&self) -> MockEntropyProviders {
        match self.env {
            Env::Chrome => MockEntropyProviders::new(
                ALWAYS_USE_LAST_GROUP,
                Some(ALWAYS_USE_FIRST_GROUP),
                Some(ALWAYS_USE_FIRST_GROUP),
            ),
            Env::WebView => MockEntropyProviders::new(ALWAYS_USE_LAST_GROUP, None, None),
        }
    }

    /// `HasHighEntropy()` of the environment.
    pub fn has_high_entropy(&self) -> bool {
        self.env == Env::Chrome
    }

    /// `HasLimitedEntropy()` of the environment.
    pub fn has_limited_entropy(&self) -> bool {
        self.env == Env::Chrome
    }

    fn client_state(&self) -> ClientFilterableState {
        let mut state = ClientFilterableState::new(
            Box::new(|| false),
            Box::new(|| BTreeSet::from([EXAMPLE_GOOGLE_GROUP as u64])),
            Box::new(|| BTreeSet::from([EXAMPLE_ENTERPRISE_GROUP.to_owned()])),
        );
        state.locale = "en-CA".to_owned();
        state.reference_date = Time::from_time_t(REFERENCE_TIME_SECS);
        state.version = Version::parse("20.0.0.0");
        state.channel = chromium_proto::components::variations::proto::study::Study_Channel::STABLE;
        state.form_factor =
            chromium_proto::components::variations::proto::study::Study_FormFactor::PHONE;
        state.platform = match self.env {
            Env::Chrome => {
                chromium_proto::components::variations::proto::study::Study_Platform::PLATFORM_ANDROID
            }
            Env::WebView => {
                chromium_proto::components::variations::proto::study::Study_Platform::PLATFORM_ANDROID_WEBVIEW
            }
        };
        state
    }

    /// `CreateTrialsFromSeed(seed, feature_list)` of the environment.
    pub fn create_trials_from_seed(&mut self, seed: &VariationsSeed, features: &mut FakeFeatures) {
        let client_state = self.client_state();
        let providers = self.providers();
        let layers = VariationsLayers::new(seed, &providers, &self.histograms);
        let always = self.always_sample;
        let mut subsampler = move |_rate: f64| always;
        let local_state = self.local_state.clone();
        let mut sticky = self.sticky_manager(&local_state);
        let mut env = SeedEnvironment {
            field_trials: &mut self.field_trials,
            feature_list: features,
            field_trial_params: &mut self.params,
            command_line: &self.command_line,
            histograms: &self.histograms,
            should_record_subsampled: &mut subsampler,
            primitives: &PRIMITIVES,
        };
        VariationsSeedProcessor::new(&mut sticky).create_trials_from_seed(
            seed,
            &client_state,
            &providers,
            &layers,
            &mut env,
        );
    }

    /// `StickyActivationManager::StartMonitoring()`, as at the end of startup.
    pub fn start_sticky_monitoring(&mut self) {
        self.monitoring = true;
    }

    /// The sticky activation manager of the fixture, over its local state. The
    /// manager reads the sticky studies from the local state when it is made, so
    /// a new one per call sees what the last call persisted.
    fn sticky_manager<'a>(&self, local_state: &'a PrefService) -> StickyActivationManager<'a> {
        let mut sticky =
            StickyActivationManager::new(&PRIMITIVES, self.histograms.clone(), Some(local_state));
        if self.monitoring {
            sticky.start_monitoring();
        }
        sticky
    }

    /// `CreateTrialsFromSeed(seed)`: the feature list is discarded.
    pub fn create(&mut self, seed: &VariationsSeed) {
        self.create_trials_from_seed(seed, &mut FakeFeatures::default());
    }

    /// The `EntropyProviders` of the C++ simulation tests: a high entropy source
    /// of "client_id", and a low entropy source of 123 out of 8000.
    pub fn real_providers() -> EntropyProviders<'static> {
        EntropyProviders::new(
            &PRIMITIVES,
            "client_id",
            ValueInRange {
                value: 123,
                range: 8000,
            },
            "limited",
            false,
        )
    }

    /// `CreateTrialFromStudy(seed, processed_study, entropy_providers, layers,
    /// feature_list, simulated)` of the processor.
    pub fn create_trial_from_study_with(
        &mut self,
        seed: &VariationsSeed,
        processed_study: &ProcessedStudy<'_>,
        providers: &dyn EntropyProviderSet,
        features: &mut FakeFeatures,
        simulated: bool,
    ) -> Option<FieldTrial> {
        let layers = VariationsLayers::new(seed, providers, &self.histograms);
        let mut never_subsampled = |_rate: f64| false;
        let local_state = self.local_state.clone();
        let mut sticky = self.sticky_manager(&local_state);
        let mut env = SeedEnvironment {
            field_trials: &mut self.field_trials,
            feature_list: features,
            field_trial_params: &mut self.params,
            command_line: &self.command_line,
            histograms: &self.histograms,
            should_record_subsampled: &mut never_subsampled,
            primitives: &PRIMITIVES,
        };
        VariationsSeedProcessor::new(&mut sticky).create_trial_from_study(
            processed_study,
            providers,
            &layers,
            &mut env,
            simulated,
        )
    }

    /// `FieldTrialList::FindFullName(name)`: the group of the trial, or "". The
    /// C++ reads the group with `FieldTrial::group_name()`, which activates the
    /// trial, so this does too.
    pub fn find_full_name(&mut self, trial_name: &str) -> String {
        match self.field_trials.find_mut(trial_name) {
            Some(trial) => {
                trial.activate();
                trial.group_name().to_owned()
            }
            None => String::new(),
        }
    }

    /// `FieldTrialList::IsTrialActive(name)`.
    pub fn is_trial_active(&self, trial_name: &str) -> bool {
        self.field_trials
            .find(trial_name)
            .is_some_and(|trial| trial.is_activated())
    }

    /// `base::GetFieldTrialParamValue(trial, param)`.
    pub fn param_value(&mut self, trial_name: &str, param: &str) -> String {
        let group = self.find_full_name(trial_name);
        self.params
            .params
            .get(&(trial_name.to_owned(), group))
            .and_then(|params| params.get(param))
            .cloned()
            .unwrap_or_default()
    }

    /// `AssociatedStudyGroup(feature)` of the tests: the group of the trial that
    /// the feature is associated with, or "".
    pub fn associated_study_group(&mut self, features: &FakeFeatures, feature: Feature) -> String {
        match features.associated_trial_name(feature) {
            Some(trial_name) => {
                let trial_name = trial_name.to_owned();
                self.find_full_name(&trial_name)
            }
            None => String::new(),
        }
    }

    /// `GetGoogleVariationID(key, trial, group)` with no time.
    pub fn variation_id(
        &self,
        key: vad::IdCollectionKey,
        trial_name: &str,
        group_name: &str,
    ) -> vad::VariationID {
        vad::get_google_variation_id_for_names(&PRIMITIVES, key, trial_name, group_name, None)
    }

    /// `GetGoogleVariationID(key, trial, group, time)`.
    pub fn variation_id_at(
        &self,
        key: vad::IdCollectionKey,
        trial_name: &str,
        group_name: &str,
        time: Time,
    ) -> vad::VariationID {
        vad::get_google_variation_id_for_names(&PRIMITIVES, key, trial_name, group_name, Some(time))
    }
}

/// Runs a typed test in both environments. The body is `fn(&mut Fixture)`.
#[macro_export]
macro_rules! typed_test {
    ($name:ident, |$f:ident| $body:block) => {
        mod $name {
            use super::*;

            fn run($f: &mut $crate::variations_seed_processor::tests::Fixture) $body

            #[test]
            fn chrome() {
                run(&mut $crate::variations_seed_processor::tests::Fixture::new(
                    $crate::variations_seed_processor::tests::Env::Chrome,
                ));
            }

            #[test]
            fn webview() {
                run(&mut $crate::variations_seed_processor::tests::Fixture::new(
                    $crate::variations_seed_processor::tests::Env::WebView,
                ));
            }
        }
    };
}

/// `Study`: a study with a name.
pub fn new_study(name: &str) -> Study {
    Study {
        name: Some(name.to_owned()),
        ..Study::default()
    }
}

/// `AddExperiment(name, probability, google_web_experiment_id, study)`: returns
/// the index of the new experiment.
pub fn add_experiment(
    study: &mut Study,
    name: &str,
    probability: u32,
    google_web_experiment_id: Option<u64>,
) -> usize {
    let mut experiment = Study_Experiment {
        name: Some(name.to_owned()),
        probability_weight: Some(probability),
        ..Study_Experiment::default()
    };
    if let Some(id) = google_web_experiment_id {
        experiment.google_web_visibility = Some(Study_GoogleWebVisibility::ANY);
        experiment.google_web_experiment_id = Some(id);
    }
    study.experiment.push(experiment);
    study.experiment.len() - 1
}

/// `AddExperiment(name, probability, study)`.
pub fn add_plain_experiment(study: &mut Study, name: &str, probability: u32) -> usize {
    add_experiment(study, name, probability, None)
}

/// `study->mutable_experiment(i)`.
pub fn exp(study: &mut Study, index: usize) -> &mut Study_Experiment {
    &mut study.experiment[index]
}

/// `experiment->mutable_feature_association()`.
pub fn feature_association(
    experiment: &mut Study_Experiment,
) -> &mut Study_Experiment_FeatureAssociation {
    experiment
        .feature_association
        .get_or_insert_with(Default::default)
}

/// `study->mutable_filter()`.
pub fn filter(study: &mut Study) -> &mut Study_Filter {
    study.filter.get_or_insert_with(Default::default)
}

/// `Layer` with an id and a number of slots.
pub fn new_layer(id: u32, num_slots: u32) -> Layer {
    Layer {
        id: Some(id),
        num_slots: Some(num_slots),
        ..Layer::default()
    }
}

/// `Layer::LayerMember` with an id.
pub fn new_member(id: u32) -> Layer_LayerMember {
    Layer_LayerMember {
        id: Some(id),
        ..Layer_LayerMember::default()
    }
}

/// `SlotRange` with its bounds.
pub fn slot(start: u32, end: u32) -> Layer_LayerMember_SlotRange {
    Layer_LayerMember_SlotRange {
        start: Some(start),
        end: Some(end),
        ..Layer_LayerMember_SlotRange::default()
    }
}

/// `LayerMemberReference` to a layer, with its members.
pub fn layer_reference(layer_id: u32, member_ids: &[u32]) -> LayerMemberReference {
    LayerMemberReference {
        layer_id: Some(layer_id),
        layer_member_ids: member_ids.to_vec(),
        ..LayerMemberReference::default()
    }
}

/// `Layer_EntropyMode`.
pub fn entropy_mode(mode: Layer_EntropyMode) -> Option<Layer_EntropyMode> {
    Some(mode)
}

/// The `CreateStudyWithFlagGroups` of the tests: a default group and two groups
/// with forcing flags.
pub fn create_study_with_flag_groups(
    default_group_probability: u32,
    flag_group1_probability: u32,
    flag_group2_probability: u32,
    seed: &mut VariationsSeed,
) -> usize {
    let mut study = new_study(FLAG_STUDY_NAME);
    study.default_experiment_name = Some(NON_FLAG_GROUP_NAME.to_owned());
    add_plain_experiment(&mut study, NON_FLAG_GROUP_NAME, default_group_probability);
    let i1 = add_plain_experiment(&mut study, FLAG_GROUP1_NAME, flag_group1_probability);
    exp(&mut study, i1).forcing_flag = Some(FORCING_FLAG1.to_owned());
    let i2 = add_plain_experiment(&mut study, FLAG_GROUP2_NAME, flag_group2_probability);
    exp(&mut study, i2).forcing_flag = Some(FORCING_FLAG2.to_owned());
    seed.study.push(study);
    seed.study.len() - 1
}

/// The `AddGoogleGroupFilter` of the tests.
pub fn add_google_group_filter(study: &mut Study) {
    let filter = filter(study);
    filter.google_group.push(EXAMPLE_GOOGLE_GROUP);
    // The platform filter matches both environments of the typed tests.
    filter.platform.push(
        chromium_proto::components::variations::proto::study::Study_Platform::PLATFORM_ANDROID,
    );
    filter.platform.push(
        chromium_proto::components::variations::proto::study::Study_Platform::PLATFORM_ANDROID_WEBVIEW,
    );
}

/// The reference time of the tests.
pub fn reference_now() -> Time {
    Time::from_time_t(REFERENCE_TIME_SECS)
}

/// `FieldTrial` as the tests use it: the trial of a name, if registered.
pub fn trial_group(field_trials: &mut FieldTrialList, name: &str) -> String {
    match field_trials.find_mut(name) {
        Some(trial) => {
            trial.activate();
            trial.group_name().to_owned()
        }
        None => String::new(),
    }
}

/// `CreateFieldTrial(name, group)` of the tests.
pub fn create_field_trial(
    field_trials: &mut FieldTrialList,
    name: &str,
    group: &str,
    override_type: OverrideType,
) {
    field_trials.create_field_trial_with_low_anonymity(name, group, false, override_type);
}

mod local_state;
#[cfg(test)]
mod part_a;
#[cfg(test)]
mod part_b;
#[cfg(test)]
mod part_c;
#[cfg(test)]
mod part_d;
