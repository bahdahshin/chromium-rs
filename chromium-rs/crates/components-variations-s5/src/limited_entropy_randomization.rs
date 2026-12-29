// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/service/limited_entropy_randomization.{h,cc}`.
//!
//! The C++ records each rejection in the histogram
//! `Variations.LimitedEntropy.SeedRejectionReason`, and samples 0.1% of them
//! into crash reporting: the crash keys of the rejection are set and
//! `base::debug::DumpWithoutCrashing()` is called. The Rust port takes the
//! histograms, the random numbers for the sampling and the crash reporting as
//! a [`SeedRejectionLog`]. The crash reporting is the trait
//! [`DumpWithoutCrashing`], which the caller implements.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ptr;

use chromium_base::metrics::Histograms;
use chromium_base::token::Random;
use chromium_proto::components::variations::proto::layer::{Layer, Layer_EntropyMode};
use chromium_proto::components::variations::proto::study::{Study, Study_Platform};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_variations_s1::client_filterable_state::ClientFilterableState;
use components_variations_s1::experiment_group_ids::consumes_entropy;
use components_variations_s3::study_filtering::internal;
use components_variations_s4::variations_layers::VariationsLayers;

use crate::limited_layer_entropy_cost_tracker::{
    InvalidationReport, LimitedLayerEntropyCostTracker,
};

/// The histogram that records the seed rejection reason.
pub const SEED_REJECTION_REASON_HISTOGRAM: &str = "Variations.LimitedEntropy.SeedRejectionReason";

/// Why a seed was rejected. The values are recorded in histograms, so existing
/// values must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedRejectionReason {
    HighEntropyUsage = 0,
    MoreThenOneLimitedLayer = 1,
    LayerHasInvalidSlotBounds = 2,
    LayerDoesNotContainSlots = 3,
    InvalidLayerId = 4,
    DuplicatedLayerId = 5,
    InvalidLayerReference = 6,
    DanglingLayerReference = 7,
    DanglingLayerMemberReference = 8,
    EmptyLayerReference = 9,
    InvalidLayerConfiguration = 10,
    ActiveLowAndLimitedEntropy = 11,
}

impl SeedRejectionReason {
    /// The maximum value of the enum, which is `kActiveLowAndLimitedEntropy`.
    pub const MAX_VALUE: Self = Self::ActiveLowAndLimitedEntropy;

    /// The value that is recorded in the histogram.
    pub fn value(self) -> i64 {
        i64::from(self as i32)
    }
}

/// Returned from [`seed_has_misconfigured_entropy`].
///
/// The optional fields are `None` if `is_misconfigured` is true, because the
/// conditions they describe may not have been fully evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MisconfiguredEntropyResult {
    pub is_misconfigured: bool,
    pub seed_has_active_limited_layer: Option<bool>,
    pub seed_has_active_low_layer: Option<bool>,
}

/// The probability with which a rejection is sent to crash reporting.
const CRASH_REPORT_SAMPLE_RATE: f64 = 0.001;

/// The name of the crash key category of the rejection keys, as
/// `SR_CRASH_KEY` in the C++. A key is `category-name`.
const SR_CRASH_KEY: &str = "SeedRejection";

/// The longest value of the `seed_version` crash key (`CrashKeySize::Size32`).
const SEED_VERSION_CRASH_KEY_MAX_LEN: usize = 32;

/// The longest value of the `study_name` crash key (`CrashKeySize::Size256`).
const STUDY_NAME_CRASH_KEY_MAX_LEN: usize = 256;

/// `base::debug::DumpWithoutCrashing()`, with the crash keys that are set at
/// the time. Each key is its full name, `SeedRejection-<name>`, and its value.
pub trait DumpWithoutCrashing {
    /// Reports a crash with the given crash keys.
    fn dump_without_crashing(&self, crash_keys: &[(String, String)]);
}

/// Where the seed checks send their output: the histograms, the random numbers
/// that sample the crash reports, and the crash reporting itself.
///
/// The crash keys that the C++ sets with `SCOPED_CRASH_KEY_*` are kept in
/// `crash_keys` while they are in scope, and are sent with the dump.
pub struct SeedRejectionLog<'a> {
    histograms: &'a Histograms,
    random: &'a dyn Random,
    dumper: &'a dyn DumpWithoutCrashing,
    crash_keys: RefCell<Vec<(String, String)>>,
}

/// A crash key that is in scope. It is removed when it is dropped.
struct ScopedCrashKey<'s, 'a> {
    log: &'s SeedRejectionLog<'a>,
}

impl Drop for ScopedCrashKey<'_, '_> {
    fn drop(&mut self) {
        self.log.crash_keys.borrow_mut().pop();
    }
}

impl InvalidationReport for SeedRejectionLog<'_> {
    /// `DumpWithoutCrashing()` with the crash keys that are in scope.
    fn report_invalidation(&self) {
        let keys = self.crash_keys.borrow().clone();
        self.dumper.dump_without_crashing(&keys);
    }
}

impl<'a> SeedRejectionLog<'a> {
    /// Creates a log that records into `histograms`, samples with `random` and
    /// reports the sampled rejections to `dumper`.
    pub fn new(
        histograms: &'a Histograms,
        random: &'a dyn Random,
        dumper: &'a dyn DumpWithoutCrashing,
    ) -> Self {
        Self {
            histograms,
            random,
            dumper,
            crash_keys: RefCell::new(Vec::new()),
        }
    }

    /// `SCOPED_CRASH_KEY_*(SR_CRASH_KEY, name, value)`: the key is in scope
    /// until the returned value is dropped.
    fn scoped_crash_key(&self, name: &str, value: String) -> ScopedCrashKey<'_, 'a> {
        self.crash_keys
            .borrow_mut()
            .push((format!("{SR_CRASH_KEY}-{name}"), value));
        ScopedCrashKey { log: self }
    }

    /// `LogSeedRejectionReason`: records `reason` in the histogram, and in
    /// about 0.1% of the calls also reports it with the crash keys.
    fn reject(
        &self,
        reason: SeedRejectionReason,
        study: Option<&Study>,
        active_limited_layer: Option<&Layer>,
        active_low_layer: Option<&Layer>,
        current_layer: Option<&Layer>,
    ) {
        self.histograms
            .record(SEED_REJECTION_REASON_HISTOGRAM, reason.value());
        if self.random.double() < CRASH_REPORT_SAMPLE_RATE {
            let mut keys = self.crash_keys.borrow().clone();
            keys.push((format!("{SR_CRASH_KEY}-reason"), reason.value().to_string()));
            keys.push((
                format!("{SR_CRASH_KEY}-study_name"),
                truncate_to_len(study.map_or("", Study::name), STUDY_NAME_CRASH_KEY_MAX_LEN),
            ));
            keys.push((
                format!("{SR_CRASH_KEY}-active_limited_layer"),
                layer_id_or_zero(active_limited_layer).to_string(),
            ));
            keys.push((
                format!("{SR_CRASH_KEY}-active_low_layer"),
                layer_id_or_zero(active_low_layer).to_string(),
            ));
            keys.push((
                format!("{SR_CRASH_KEY}-current_layer"),
                layer_id_or_zero(current_layer).to_string(),
            ));
            self.dumper.dump_without_crashing(&keys);
        }
    }

    /// `LogSeedRejectionReasonForLayer`.
    fn log_reason_for_layer(&self, reason: SeedRejectionReason, current_layer: &Layer) {
        self.reject(reason, None, None, None, Some(current_layer));
    }
}

/// The ID of the layer, or 0 for no layer, as the C++ crash keys do.
fn layer_id_or_zero(layer: Option<&Layer>) -> u32 {
    layer.map_or(0, Layer::id)
}

/// Returns at most `max_len` bytes of `value`, cut at a character boundary.
fn truncate_to_len(value: &str, max_len: usize) -> String {
    let mut end = value.len().min(max_len);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

/// Builds a map of layers by ID from the seed, recording the rejection reason
/// if the seed is invalid. Returns `None` for an invalid seed.
fn build_layer_by_id_map<'a>(
    log: &SeedRejectionLog<'_>,
    seed: &'a VariationsSeed,
) -> Option<BTreeMap<u32, &'a Layer>> {
    let mut layer_by_id_map = BTreeMap::new();
    for layer in &seed.layers {
        if layer.id() == 0 {
            log.log_reason_for_layer(SeedRejectionReason::InvalidLayerId, layer);
            return None;
        }
        if layer.num_slots() == 0 {
            log.log_reason_for_layer(SeedRejectionReason::LayerDoesNotContainSlots, layer);
            return None;
        }
        if !VariationsLayers::are_slot_bounds_valid(layer) {
            log.log_reason_for_layer(SeedRejectionReason::LayerHasInvalidSlotBounds, layer);
            return None;
        }
        if layer_by_id_map.insert(layer.id(), layer).is_some() {
            log.log_reason_for_layer(SeedRejectionReason::DuplicatedLayerId, layer);
            return None;
        }
    }
    Some(layer_by_id_map)
}

/// Returns the layer that the study references, or `None` if the layer member
/// reference is invalid, recording the rejection reason.
///
/// A reference is invalid if the layer ID is zero, no layer has that ID, the
/// reference has no members, or a referenced member is not in the layer.
fn find_layer_for_study<'a>(
    log: &SeedRejectionLog<'_>,
    layer_by_id_map: &BTreeMap<u32, &'a Layer>,
    study: &Study,
) -> Option<&'a Layer> {
    let reference = study.layer();
    let ref_layer_id = reference.layer_id();
    let _ref_layer_id_key = log.scoped_crash_key("ref_layer_id", ref_layer_id.to_string());
    if ref_layer_id == 0 {
        log.reject(
            SeedRejectionReason::InvalidLayerReference,
            Some(study),
            None,
            None,
            None,
        );
        return None;
    }
    let layer_member_ids = &reference.layer_member_ids;
    if layer_member_ids.is_empty() {
        log.reject(
            SeedRejectionReason::EmptyLayerReference,
            Some(study),
            None,
            None,
            None,
        );
        return None;
    }
    let Some(layer) = layer_by_id_map.get(&ref_layer_id).copied() else {
        log.reject(
            SeedRejectionReason::DanglingLayerReference,
            Some(study),
            None,
            None,
            None,
        );
        return None;
    };
    for &member_id in layer_member_ids {
        if !layer.members.iter().any(|member| member.id() == member_id) {
            let _ref_member_id_key = log.scoped_crash_key("ref_member_id", member_id.to_string());
            log.reject(
                SeedRejectionReason::DanglingLayerMemberReference,
                Some(study),
                None,
                None,
                None,
            );
            return None;
        }
    }
    Some(layer)
}

/// Returns true if the layer has `EntropyMode.LIMITED`.
fn is_limited_layer(layer: &Layer) -> bool {
    layer.entropy_mode() == Layer_EntropyMode::LIMITED
}

/// Returns true if the layer has `EntropyMode.LOW`.
fn is_low_entropy_layer(layer: &Layer) -> bool {
    layer.entropy_mode() == Layer_EntropyMode::LOW
}

/// `HasLayerReference`: returns true if the study references a layer.
fn has_layer_reference(study: &Study) -> bool {
    study.has_layer()
}

/// `AppliesToClientPlatform`.
fn applies_to_client_platform(study: &Study, client_state: &ClientFilterableState) -> bool {
    internal::check_study_platform(study.filter(), client_state.platform)
}

/// `AppliesToClientChannel`.
fn applies_to_client_channel(study: &Study, client_state: &ClientFilterableState) -> bool {
    internal::check_study_channel(study.filter(), client_state.channel)
}

/// `AppliesToClientVersion`.
fn applies_to_client_version(study: &Study, client_state: &ClientFilterableState) -> bool {
    internal::check_study_version(study.filter(), &client_state.version)
}

/// `AppliesToClientFormFactor`.
fn applies_to_client_form_factor(study: &Study, client_state: &ClientFilterableState) -> bool {
    internal::check_study_form_factor(study.filter(), client_state.form_factor)
}

/// Returns the platform-specific maximum amount of total entropy, in bits, for
/// field trials with Google web experiment IDs or Google web trigger experiment
/// IDs that are randomized with the limited entropy source.
pub fn get_max_limited_entropy_in_bits(platform: Study_Platform) -> f64 {
    match platform {
        Study_Platform::PLATFORM_ANDROID => 21.0,
        Study_Platform::PLATFORM_WINDOWS | Study_Platform::PLATFORM_IOS => 18.0,
        Study_Platform::PLATFORM_MAC | Study_Platform::PLATFORM_CHROMEOS => 16.0,
        // Android WebView and the other platforms.
        _ => 1.0,
    }
}

/// Checks that the entropy of the seed is configured correctly. The result
/// tells the caller whether to reject the seed. Records the rejection reason
/// in `log` when it rejects the seed.
///
/// * `log`: the histograms, the sampling and the crash reporting.
/// * `client_state`: the client state that is used to filter studies.
/// * `seed`: the seed to check.
/// * `entropy_limit_in_bits`: the entropy limit. Use
///   [`get_max_limited_entropy_in_bits`] in production.
pub fn seed_has_misconfigured_entropy(
    log: &SeedRejectionLog<'_>,
    client_state: &ClientFilterableState,
    seed: &VariationsSeed,
    entropy_limit_in_bits: f64,
) -> MisconfiguredEntropyResult {
    let _seed_version_key = log.scoped_crash_key(
        "seed_version",
        truncate_to_len(seed.version(), SEED_VERSION_CRASH_KEY_MAX_LEN),
    );
    let _entropy_limit_key =
        log.scoped_crash_key("entropy_limit", entropy_limit_in_bits.to_string());
    let misconfigured = MisconfiguredEntropyResult {
        is_misconfigured: true,
        seed_has_active_limited_layer: None,
        seed_has_active_low_layer: None,
    };
    let Some(layer_by_id_map) = build_layer_by_id_map(log, seed) else {
        // The rejection reason is already recorded.
        return misconfigured;
    };

    // The active limited layer, with its entropy tracker, is set up at the
    // first relevant study. The active low entropy layer and the number of
    // legacy studies are tracked too.
    let mut active_limited_layer: Option<(&Layer, LimitedLayerEntropyCostTracker<'_>)> = None;
    let mut active_low_layer: Option<&Layer> = None;
    let mut num_legacy_studies: usize = 0;

    for study in &seed.study {
        if !applies_to_client_platform(study, client_state)
            || !applies_to_client_channel(study, client_state)
            || !applies_to_client_version(study, client_state)
            || !applies_to_client_form_factor(study, client_state)
        {
            continue;
        }
        if !has_layer_reference(study) {
            if consumes_entropy(study) {
                num_legacy_studies += 1;
            }
            continue;
        }
        let Some(current_layer) = find_layer_for_study(log, &layer_by_id_map, study) else {
            // The rejection reason is already recorded.
            return misconfigured;
        };

        // Could this be an active low entropy layer?
        if is_low_entropy_layer(current_layer) {
            if consumes_entropy(study) {
                active_low_layer = Some(current_layer);
            }
            continue;
        }
        // Skip the other layers, such as DEFAULT layers.
        if !is_limited_layer(current_layer) {
            continue;
        }

        // Set up the active limited layer and its tracker, or check that the
        // active limited layer is this layer.
        match active_limited_layer {
            None => {
                let tracker =
                    LimitedLayerEntropyCostTracker::new(current_layer, entropy_limit_in_bits, log);
                if !tracker.is_valid() {
                    // The layer configuration invalidated the tracker.
                    log.reject(
                        SeedRejectionReason::InvalidLayerConfiguration,
                        Some(study),
                        Some(current_layer),
                        active_low_layer,
                        Some(current_layer),
                    );
                    return misconfigured;
                }
                active_limited_layer = Some((current_layer, tracker));
            }
            Some((active, _)) if !ptr::eq(active, current_layer) => {
                log.reject(
                    SeedRejectionReason::MoreThenOneLimitedLayer,
                    Some(study),
                    Some(active),
                    active_low_layer,
                    Some(current_layer),
                );
                return misconfigured;
            }
            Some(_) => {}
        }
        let Some((_, tracker)) = active_limited_layer.as_mut() else {
            // Set just above, so this is not reached.
            return misconfigured;
        };
        if !tracker.add_entropy_used_by_study(study) {
            // The study configuration invalidated the tracker.
            log.reject(
                SeedRejectionReason::InvalidLayerConfiguration,
                Some(study),
                Some(current_layer),
                active_low_layer,
                Some(current_layer),
            );
            return misconfigured;
        }
    }

    // Entropy-consuming studies can be randomized with low entropy or limited
    // entropy on only Android WebView while experimentation is underway.
    let has_active_limited_layer = active_limited_layer.is_some();
    if client_state.platform != Study_Platform::PLATFORM_ANDROID_WEBVIEW
        && has_active_limited_layer
        && (active_low_layer.is_some() || num_legacy_studies > 0)
    {
        let _legacy_studies_key =
            log.scoped_crash_key("legacy_studies", num_legacy_studies.to_string());
        log.reject(
            SeedRejectionReason::ActiveLowAndLimitedEntropy,
            None,
            active_limited_layer.as_ref().map(|(layer, _)| *layer),
            active_low_layer,
            None,
        );
        return misconfigured;
    }
    if let Some((layer, tracker)) = &active_limited_layer {
        if tracker.is_entropy_limit_exceeded() {
            log.reject(
                SeedRejectionReason::HighEntropyUsage,
                None,
                Some(*layer),
                active_low_layer,
                None,
            );
            return misconfigured;
        }
    }

    // No entropy or layer issues found.
    MisconfiguredEntropyResult {
        is_misconfigured: false,
        seed_has_active_limited_layer: Some(has_active_limited_layer),
        seed_has_active_low_layer: Some(active_low_layer.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::variations::proto::layer::{
        LayerMemberReference, Layer_LayerMember, Layer_LayerMember_SlotRange,
    };
    use chromium_proto::components::variations::proto::study::{
        Study_Channel, Study_Consistency, Study_Experiment, Study_Filter, Study_FormFactor,
    };
    use components_update_client_s1::version::Version;

    use super::*;

    const TEST_LAYER_ID: u32 = 101;
    const TEST_LAYER_MEMBER_ID: u32 = 201;
    const LOW_ENTROPY_LAYER_ID: u32 = 301;
    const LIMITED_ENTROPY_LAYER_ID: u32 = 401;

    const ENTROPY_LIMIT_10_BITS: f64 = 10.0;
    const ENTROPY_LIMIT_2_BITS: f64 = 2.0;

    const HIGH_ENTROPY_USAGE_BUCKET: i64 = 0;
    const MORE_THEN_ONE_LIMITED_LAYER_BUCKET: i64 = 1;
    const LAYER_HAS_INVALID_SLOT_BOUNDS_BUCKET: i64 = 2;
    const LAYER_DOES_NOT_CONTAIN_SLOTS_BUCKET: i64 = 3;
    const INVALID_LAYER_ID_BUCKET: i64 = 4;
    const DUPLICATED_LAYER_ID_BUCKET: i64 = 5;
    const INVALID_LAYER_REFERENCE_BUCKET: i64 = 6;
    const DANGLING_LAYER_REFERENCE_BUCKET: i64 = 7;
    const DANGLING_LAYER_MEMBER_REFERENCE_BUCKET: i64 = 8;
    const EMPTY_LAYER_REFERENCE_BUCKET: i64 = 9;
    const INVALID_LAYER_CONFIGURATION_BUCKET: i64 = 10;
    const ACTIVE_LOW_AND_LIMITED_ENTROPY_BUCKET: i64 = 11;

    /// The Chrome version that the client reports in these tests. The C++
    /// test uses `version_info::GetVersion()`, which depends on the build.
    const TEST_CLIENT_VERSION: &str = "100.0.0.0";

    /// Every valid `Study.Platform` value. The C++ test adds each of them to
    /// the filter of every study.
    const ALL_PLATFORMS: [Study_Platform; 9] = [
        Study_Platform::PLATFORM_WINDOWS,
        Study_Platform::PLATFORM_MAC,
        Study_Platform::PLATFORM_LINUX,
        Study_Platform::PLATFORM_CHROMEOS,
        Study_Platform::PLATFORM_ANDROID,
        Study_Platform::PLATFORM_IOS,
        Study_Platform::PLATFORM_ANDROID_WEBVIEW,
        Study_Platform::PLATFORM_FUCHSIA,
        Study_Platform::PLATFORM_ANDROID_DESKTOP,
    ];

    fn experiment(weight: u32) -> Study_Experiment {
        Study_Experiment {
            probability_weight: Some(weight),
            ..Default::default()
        }
    }

    fn google_web_experiment(weight: u32, id: u64) -> Study_Experiment {
        Study_Experiment {
            google_web_experiment_id: Some(id),
            ..experiment(weight)
        }
    }

    /// Three experiments with a total weight of 100. Only the 25% group has an
    /// experiment ID, so the entropy used is -log2(1/4) = 2.
    fn experiments_with_two_bits_of_entropy() -> Vec<Study_Experiment> {
        vec![
            experiment(10),
            google_web_experiment(25, 100001),
            experiment(65),
        ]
    }

    fn layer_member_reference(layer_id: u32, layer_member_ids: &[u32]) -> LayerMemberReference {
        LayerMemberReference {
            layer_id: Some(layer_id),
            layer_member_ids: layer_member_ids.to_vec(),
            ..Default::default()
        }
    }

    /// A study with the given experiments, all platforms, and no layer.
    fn test_study_without_layer(experiments: Vec<Study_Experiment>) -> Study {
        let experiments = experiments
            .into_iter()
            .enumerate()
            .map(|(i, mut experiment)| {
                experiment.name = Some(format!("test_experiment_{i}"));
                experiment
            })
            .collect();
        Study {
            name: Some("test_study".to_string()),
            consistency: Some(Study_Consistency::PERMANENT),
            experiment: experiments,
            filter: Some(Study_Filter {
                platform: ALL_PLATFORMS.to_vec(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn test_study(experiments: Vec<Study_Experiment>, layer: LayerMemberReference) -> Study {
        Study {
            layer: Some(layer),
            ..test_study_without_layer(experiments)
        }
    }

    fn layer_member(id: u32, slot_ranges: &[(u32, u32)]) -> Layer_LayerMember {
        Layer_LayerMember {
            id: Some(id),
            slots: slot_ranges
                .iter()
                .map(|&(start, end)| Layer_LayerMember_SlotRange {
                    start: Some(start),
                    end: Some(end),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn layer(
        layer_id: u32,
        num_slots: u32,
        entropy_mode: Layer_EntropyMode,
        members: Vec<Layer_LayerMember>,
    ) -> Layer {
        Layer {
            id: Some(layer_id),
            num_slots: Some(num_slots),
            entropy_mode: Some(entropy_mode),
            members,
            ..Default::default()
        }
    }

    fn seed(layers: Vec<Layer>, studies: Vec<Study>) -> VariationsSeed {
        VariationsSeed {
            study: studies,
            layers,
            ..Default::default()
        }
    }

    /// The client state of the C++ fixture: the stable channel, and the
    /// current version and platform.
    fn client_state() -> ClientFilterableState {
        let mut state = ClientFilterableState::with_defaults();
        state.platform = Study_Platform::PLATFORM_LINUX;
        state.channel = Study_Channel::STABLE;
        state.version = Version::parse(TEST_CLIENT_VERSION);
        state
    }

    fn expect_unique_sample(histograms: &Histograms, bucket: i64) {
        assert_eq!(
            vec![bucket],
            histograms.samples(SEED_REJECTION_REASON_HISTOGRAM)
        );
    }

    fn expect_no_samples(histograms: &Histograms) {
        assert!(histograms
            .samples(SEED_REJECTION_REASON_HISTOGRAM)
            .is_empty());
    }

    /// A random source whose `double()` is 0.5, so that no rejection is sampled.
    struct NeverSample;

    impl Random for NeverSample {
        fn next_u64(&self) -> u64 {
            1 << 63
        }
    }

    /// A random source whose `double()` is 0, so that every rejection is sampled.
    struct AlwaysSample;

    impl Random for AlwaysSample {
        fn next_u64(&self) -> u64 {
            0
        }
    }

    /// The crash reporting of the tests that do not sample: nothing is sent.
    struct NoDump;

    impl DumpWithoutCrashing for NoDump {
        fn dump_without_crashing(&self, _crash_keys: &[(String, String)]) {}
    }

    /// Records the crash keys of each dump.
    #[derive(Default)]
    struct RecordingDump {
        dumps: RefCell<Vec<Vec<(String, String)>>>,
    }

    impl DumpWithoutCrashing for RecordingDump {
        fn dump_without_crashing(&self, crash_keys: &[(String, String)]) {
            self.dumps.borrow_mut().push(crash_keys.to_vec());
        }
    }

    fn check_seed(
        histograms: &Histograms,
        client_state: &ClientFilterableState,
        seed: &VariationsSeed,
        entropy_limit_in_bits: f64,
    ) -> MisconfiguredEntropyResult {
        let log = SeedRejectionLog::new(histograms, &NeverSample, &NoDump);
        seed_has_misconfigured_entropy(&log, client_state, seed, entropy_limit_in_bits)
    }

    fn key(name: &str, value: &str) -> (String, String) {
        (format!("SeedRejection-{name}"), value.to_string())
    }

    #[test]
    fn sampled_invalid_layer_id_dumps_crash_keys() {
        let histograms = Histograms::default();
        let dump = RecordingDump::default();
        let mut test_seed = seed(
            vec![layer(
                0,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            )],
            vec![],
        );
        test_seed.version = Some("1.2.3".to_string());
        let log = SeedRejectionLog::new(&histograms, &AlwaysSample, &dump);

        let result = seed_has_misconfigured_entropy(
            &log,
            &client_state(),
            &test_seed,
            ENTROPY_LIMIT_10_BITS,
        );

        assert!(result.is_misconfigured);
        expect_unique_sample(&histograms, INVALID_LAYER_ID_BUCKET);
        assert_eq!(
            vec![vec![
                key("seed_version", "1.2.3"),
                key("entropy_limit", "10"),
                key("reason", "4"),
                key("study_name", ""),
                key("active_limited_layer", "0"),
                key("active_low_layer", "0"),
                key("current_layer", "0"),
            ]],
            dump.dumps.take()
        );
    }

    #[test]
    fn sampled_dangling_layer_reference_dumps_study_and_reference() {
        let histograms = Histograms::default();
        let dump = RecordingDump::default();
        let test_seed = seed(
            vec![],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(5, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let log = SeedRejectionLog::new(&histograms, &AlwaysSample, &dump);

        seed_has_misconfigured_entropy(&log, &client_state(), &test_seed, ENTROPY_LIMIT_10_BITS);

        expect_unique_sample(&histograms, DANGLING_LAYER_REFERENCE_BUCKET);
        assert_eq!(
            vec![vec![
                key("seed_version", ""),
                key("entropy_limit", "10"),
                key("ref_layer_id", "5"),
                key("reason", "7"),
                key("study_name", "test_study"),
                key("active_limited_layer", "0"),
                key("active_low_layer", "0"),
                key("current_layer", "0"),
            ]],
            dump.dumps.take()
        );
    }

    #[test]
    fn unsampled_rejection_dumps_nothing() {
        let histograms = Histograms::default();
        let dump = RecordingDump::default();
        let test_seed = seed(
            vec![],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(5, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let log = SeedRejectionLog::new(&histograms, &NeverSample, &dump);

        seed_has_misconfigured_entropy(&log, &client_state(), &test_seed, ENTROPY_LIMIT_10_BITS);

        expect_unique_sample(&histograms, DANGLING_LAYER_REFERENCE_BUCKET);
        assert!(dump.dumps.take().is_empty());
    }

    fn two_bit_limited_layer_seed_with_one_study() -> VariationsSeed {
        seed(
            vec![layer(
                TEST_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            )],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        )
    }

    fn four_limited_layers(member_slots: &[(u32, u32)]) -> Vec<Layer> {
        (1..=4)
            .map(|i| {
                layer(
                    i,
                    100,
                    Layer_EntropyMode::LIMITED,
                    vec![layer_member(TEST_LAYER_MEMBER_ID, member_slots)],
                )
            })
            .collect()
    }

    #[test]
    fn valid_configuration_with_valid_entropy_use() {
        let test_layers = four_limited_layers(&[(0, 49)]);
        let test_seed = seed(
            test_layers,
            vec![
                test_study(
                    experiments_with_two_bits_of_entropy(),
                    layer_member_reference(2, &[TEST_LAYER_MEMBER_ID]),
                ),
                test_study(
                    experiments_with_two_bits_of_entropy(),
                    layer_member_reference(2, &[TEST_LAYER_MEMBER_ID]),
                ),
            ],
        );
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &test_seed,
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn valid_configuration_no_limited_layer_references() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &test_seed,
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(false), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn session_consistency() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let mut test_study = test_study(
            experiments_with_two_bits_of_entropy(),
            layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
        );
        test_study.consistency = Some(Study_Consistency::SESSION);
        let test_seed = seed(vec![test_layer], vec![test_study]);
        let histograms = Histograms::default();
        assert!(
            !check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_no_samples(&histograms);
    }

    #[test]
    fn seed_rejection_entropy_overuse() {
        let test_seed = two_bit_limited_layer_seed_with_one_study();
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, HIGH_ENTROPY_USAGE_BUCKET);
    }

    #[test]
    fn seed_rejection_invalid_layer_id() {
        // Zero is not a valid layer id.
        let test_layer = layer(
            0,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let test_seed = seed(vec![test_layer], Vec::new());
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, INVALID_LAYER_ID_BUCKET);
    }

    #[test]
    fn seed_rejection_duplicated_layer_id() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        // The same layer twice tests the duplicated id.
        let test_seed = seed(
            vec![test_layer.clone(), test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, DUPLICATED_LAYER_ID_BUCKET);
    }

    #[test]
    fn seed_rejection_invalid_layer_reference() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        // Zero is an invalid layer id in the reference.
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(0, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, INVALID_LAYER_REFERENCE_BUCKET);
    }

    #[test]
    fn seed_rejection_empty_layer_reference() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, EMPTY_LAYER_REFERENCE_BUCKET);
    }

    #[test]
    fn seed_rejection_dangling_layer_reference() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        // The layer id plus one is not defined above.
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID + 1, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, DANGLING_LAYER_REFERENCE_BUCKET);
    }

    #[test]
    fn seed_rejection_dangling_layer_member_reference() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        // The layer member id plus one is not defined.
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID + 1]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_2_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, DANGLING_LAYER_MEMBER_REFERENCE_BUCKET);
    }

    #[test]
    fn seed_rejection_multiple_active_referenced_limited_layer() {
        let test_seed = seed(
            four_limited_layers(&[(0, 49)]),
            vec![
                test_study(
                    experiments_with_two_bits_of_entropy(),
                    layer_member_reference(2, &[TEST_LAYER_MEMBER_ID]),
                ),
                test_study(
                    experiments_with_two_bits_of_entropy(),
                    layer_member_reference(3, &[TEST_LAYER_MEMBER_ID]),
                ),
            ],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, MORE_THEN_ONE_LIMITED_LAYER_BUCKET);
    }

    #[test]
    fn seed_rejection_multiple_disjoint_referenced_limited_layer() {
        let test_layers = four_limited_layers(&[(0, 49)]);
        let study1_max_version = TEST_CLIENT_VERSION.to_string();
        // The version with its last component increased by one.
        let study2_min_version = "100.0.0.1".to_string();
        let mut study1 = test_study(
            experiments_with_two_bits_of_entropy(),
            // Not the same as study2.
            layer_member_reference(2, &[TEST_LAYER_MEMBER_ID]),
        );
        study1
            .filter
            .get_or_insert_with(Study_Filter::default)
            .max_version = Some(study1_max_version);
        let mut study2 = test_study(
            experiments_with_two_bits_of_entropy(),
            // Not the same as study1.
            layer_member_reference(3, &[TEST_LAYER_MEMBER_ID]),
        );
        study2
            .filter
            .get_or_insert_with(Study_Filter::default)
            .min_version = Some(study2_min_version);
        let test_seed = seed(test_layers, vec![study1, study2]);
        let histograms = Histograms::default();
        assert!(
            !check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_no_samples(&histograms);
    }

    #[test]
    fn seed_rejection_invalid_slot_bounds() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49), (25, 49)])],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, LAYER_HAS_INVALID_SLOT_BOUNDS_BUCKET);
    }

    #[test]
    fn seed_accepted_unused_layer_member_with_empty_slots() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)]),
                layer_member(TEST_LAYER_MEMBER_ID + 1, &[]),
            ],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            !check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_no_samples(&histograms);
    }

    #[test]
    fn seed_rejection_study_referencing_layer_member_with_empty_slots() {
        let test_layer = layer(
            TEST_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[])],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, INVALID_LAYER_CONFIGURATION_BUCKET);
    }

    #[test]
    fn seed_rejection_no_slots() {
        let test_layer = layer(
            TEST_LAYER_ID,
            0,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[])],
        );
        let test_seed = seed(
            vec![test_layer],
            vec![test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(TEST_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            )],
        );
        let histograms = Histograms::default();
        assert!(
            check_seed(
                &histograms,
                &client_state(),
                &test_seed,
                ENTROPY_LIMIT_10_BITS
            )
            .is_misconfigured
        );
        expect_unique_sample(&histograms, LAYER_DOES_NOT_CONTAIN_SLOTS_BUCKET);
    }

    #[test]
    fn seed_rejection_simultaneous_low_and_limited_layers() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let test_studies = vec![
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(result.is_misconfigured);
        assert_eq!(None, result.seed_has_active_low_layer);
        assert_eq!(None, result.seed_has_active_limited_layer);
        expect_unique_sample(&histograms, ACTIVE_LOW_AND_LIMITED_ENTROPY_BUCKET);
    }

    #[test]
    fn seed_rejection_simultaneous_low_and_limited_studies() {
        let test_layers = vec![layer(
            LIMITED_ENTROPY_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        )];
        let test_studies = vec![
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            // A legacy study, which uses no layer.
            test_study_without_layer(experiments_with_two_bits_of_entropy()),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(result.is_misconfigured);
        assert_eq!(None, result.seed_has_active_low_layer);
        assert_eq!(None, result.seed_has_active_limited_layer);
        expect_unique_sample(&histograms, ACTIVE_LOW_AND_LIMITED_ENTROPY_BUCKET);
    }

    #[test]
    fn allow_simultaneous_low_entropy_and_one_bit_of_limited_entropy_on_android_webview() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let test_studies = vec![
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            test_study_without_layer(experiments_with_two_bits_of_entropy()),
            test_study(
                vec![google_web_experiment(100, 100001)],
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let mut state = client_state();
        state.platform = Study_Platform::PLATFORM_ANDROID_WEBVIEW;
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &state,
            &seed(test_layers, test_studies),
            get_max_limited_entropy_in_bits(state.platform),
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(true), result.seed_has_active_low_layer);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn seed_is_misconfigured_when_using_over_one_bit_of_limited_entropy_on_android_webview() {
        let test_layers = vec![layer(
            LIMITED_ENTROPY_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 19)])],
        )];
        let test_studies = vec![test_study(
            vec![google_web_experiment(100, 100001)],
            layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
        )];
        let mut state = client_state();
        state.platform = Study_Platform::PLATFORM_ANDROID_WEBVIEW;
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &state,
            &seed(test_layers, test_studies),
            get_max_limited_entropy_in_bits(state.platform),
        );
        assert!(result.is_misconfigured);
        expect_unique_sample(&histograms, HIGH_ENTROPY_USAGE_BUCKET);
    }

    #[test]
    fn seed_rejection_allow_non_active_simultaneous_low_and_limited_layers_low() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let test_studies = vec![
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(true), result.seed_has_active_low_layer);
        assert_eq!(Some(false), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn seed_rejection_allow_non_active_simultaneous_low_and_limited_layers_limited() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let test_studies = vec![
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(false), result.seed_has_active_low_layer);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn simultaneous_low_and_limited_layers_low_layer_experiment_is_not_web_visible() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let test_studies = vec![
            test_study(
                vec![experiment(50), experiment(50)],
                layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(false), result.seed_has_active_low_layer);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn simultaneous_low_and_limited_layers_low_layer_experiment_is_not_permanent() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let mut low_study = test_study(
            experiments_with_two_bits_of_entropy(),
            layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
        );
        low_study.consistency = Some(Study_Consistency::SESSION);
        let test_studies = vec![
            low_study,
            test_study(
                experiments_with_two_bits_of_entropy(),
                layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
            ),
        ];
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &seed(test_layers, test_studies),
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(false), result.seed_has_active_low_layer);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn simultaneous_low_and_limited_layers_different_form_factors() {
        let test_layers = vec![
            layer(
                LOW_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LOW,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
            layer(
                LIMITED_ENTROPY_LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
            ),
        ];
        let mut low_study = test_study(
            experiments_with_two_bits_of_entropy(),
            layer_member_reference(LOW_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
        );
        low_study
            .filter
            .get_or_insert_with(Study_Filter::default)
            .form_factor = vec![Study_FormFactor::DESKTOP];
        let mut limited_study = test_study(
            experiments_with_two_bits_of_entropy(),
            layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]),
        );
        limited_study
            .filter
            .get_or_insert_with(Study_Filter::default)
            .form_factor = vec![Study_FormFactor::PHONE];
        let test_seed = seed(test_layers, vec![low_study, limited_study]);

        for form_factor in [
            Study_FormFactor::DESKTOP,
            Study_FormFactor::PHONE,
            Study_FormFactor::TABLET,
        ] {
            let mut state = client_state();
            state.form_factor = form_factor;
            let histograms = Histograms::default();
            let result = check_seed(&histograms, &state, &test_seed, ENTROPY_LIMIT_10_BITS);
            assert!(!result.is_misconfigured);
            assert_eq!(
                Some(form_factor == Study_FormFactor::DESKTOP),
                result.seed_has_active_low_layer
            );
            assert_eq!(
                Some(form_factor == Study_FormFactor::PHONE),
                result.seed_has_active_limited_layer
            );
            expect_no_samples(&histograms);
        }
    }

    #[test]
    fn inverted_visibility_window_does_not_bypass_entropy_limit() {
        const INVERTED_END: i64 = 50;
        const REAL_START: i64 = 100;
        const REAL_END: i64 = 200;
        const INVERTED_START: i64 = 300;

        let test_layer = layer(
            LIMITED_ENTROPY_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let layer_ref =
            || layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]);
        let four_bit_experiments = vec![google_web_experiment(1, 200001), experiment(15)];

        let mut real_study = test_study(experiments_with_two_bits_of_entropy(), layer_ref());
        real_study.name = Some("real_study".to_string());
        real_study.google_web_visibility_start_date = Some(REAL_START);
        real_study.google_web_visibility_end_date = Some(REAL_END);

        let mut inverted_gws_study = test_study(four_bit_experiments.clone(), layer_ref());
        inverted_gws_study.name = Some("inverted_gws_study".to_string());
        inverted_gws_study.google_web_visibility_start_date = Some(INVERTED_START);
        inverted_gws_study.google_web_visibility_end_date = Some(INVERTED_END);

        let mut inverted_filter_study = test_study(four_bit_experiments, layer_ref());
        inverted_filter_study.name = Some("inverted_filter_study".to_string());
        let filter = inverted_filter_study
            .filter
            .get_or_insert_with(Study_Filter::default);
        filter.start_date = Some(INVERTED_START);
        filter.end_date = Some(INVERTED_END);

        let test_seed = seed(
            vec![test_layer],
            vec![real_study, inverted_gws_study, inverted_filter_study],
        );
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &test_seed,
            ENTROPY_LIMIT_2_BITS,
        );
        assert!(result.is_misconfigured);
        expect_unique_sample(&histograms, HIGH_ENTROPY_USAGE_BUCKET);
    }

    #[test]
    fn inverted_visibility_window_with_within_budget_study_does_not_reject_seed() {
        let test_layer = layer(
            LIMITED_ENTROPY_LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![layer_member(TEST_LAYER_MEMBER_ID, &[(0, 49)])],
        );
        let layer_ref =
            || layer_member_reference(LIMITED_ENTROPY_LAYER_ID, &[TEST_LAYER_MEMBER_ID]);

        let mut valid_study = test_study(experiments_with_two_bits_of_entropy(), layer_ref());
        valid_study.name = Some("valid_study".to_string());

        let mut inverted_study = test_study(experiments_with_two_bits_of_entropy(), layer_ref());
        inverted_study.name = Some("inverted_study".to_string());
        inverted_study.google_web_visibility_start_date = Some(300);
        inverted_study.google_web_visibility_end_date = Some(50);

        let test_seed = seed(vec![test_layer], vec![valid_study, inverted_study]);
        let histograms = Histograms::default();
        let result = check_seed(
            &histograms,
            &client_state(),
            &test_seed,
            ENTROPY_LIMIT_10_BITS,
        );
        assert!(!result.is_misconfigured);
        assert_eq!(Some(true), result.seed_has_active_limited_layer);
        expect_no_samples(&histograms);
    }

    #[test]
    fn get_max_limited_entropy_in_bits_is_platform_specific() {
        assert_eq!(
            21.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_ANDROID)
        );
        assert_eq!(
            18.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_WINDOWS)
        );
        assert_eq!(
            18.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_IOS)
        );
        assert_eq!(
            16.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_MAC)
        );
        assert_eq!(
            16.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_CHROMEOS)
        );
        assert_eq!(
            1.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_ANDROID_WEBVIEW)
        );
        assert_eq!(
            1.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_LINUX)
        );
        assert_eq!(
            1.0,
            get_max_limited_entropy_in_bits(Study_Platform::PLATFORM_ANDROID_DESKTOP)
        );
    }
}
