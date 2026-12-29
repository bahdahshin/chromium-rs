// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/variations_layers.{h,cc}`.
//!
//! The C++ `UmaHistogramEnumeration` calls are recorded into the `Histograms`
//! that the caller passes to [`VariationsLayers::new`] and to the functions that
//! log. The C++ constructor has no such parameter.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::metrics::Histograms;
use chromium_proto::components::variations::proto::layer::{
    Layer, LayerMemberReference, Layer_EntropyMode, Layer_LayerMember,
};
use chromium_proto::components::variations::proto::study::{Study, Study_Consistency};
use chromium_proto::components::variations::proto::variations_seed::VariationsSeed;
use components_variations_s1::entropy_provider::{
    EntropyProvider, EntropyProviders, NormalizedMurmurHashEntropyProvider, ValueInRange,
};
use components_variations_s1::experiment_group_ids::has_google_web_experiment_id;
use components_variations_s3::processed_study::ProcessedStudy;

/// The name of the histogram that records `InvalidLayerReason`.
/// The entropy providers that the layers and the seed processor read. In C++
/// `EntropyProviders` is a class with virtual methods, and the test mocks
/// override them. Here the trait has the reads, and the concrete
/// `EntropyProviders` of `components-variations-s1` implements it.
pub trait EntropyProviderSet {
    /// `low_entropy()`.
    fn low_entropy(&self) -> &dyn EntropyProvider;
    /// `default_entropy()`: the high entropy provider when there is one.
    fn default_entropy(&self) -> &dyn EntropyProvider;
    /// `limited_entropy()`. Call `has_limited_entropy` first.
    fn limited_entropy(&self) -> &dyn EntropyProvider;
    /// `session_entropy()`.
    fn session_entropy(&self) -> &dyn EntropyProvider;
    /// `has_limited_entropy()`.
    fn has_limited_entropy(&self) -> bool;
    /// `default_entropy_is_high_entropy()`.
    fn default_entropy_is_high_entropy(&self) -> bool;
    /// `low_entropy_domain()`.
    fn low_entropy_domain(&self) -> usize;
    /// `benchmarking_enabled()`.
    fn benchmarking_enabled(&self) -> bool;
}

impl EntropyProviderSet for EntropyProviders<'_> {
    fn low_entropy(&self) -> &dyn EntropyProvider {
        EntropyProviders::low_entropy(self)
    }
    fn default_entropy(&self) -> &dyn EntropyProvider {
        EntropyProviders::default_entropy(self)
    }
    fn limited_entropy(&self) -> &dyn EntropyProvider {
        EntropyProviders::limited_entropy(self)
    }
    fn session_entropy(&self) -> &dyn EntropyProvider {
        EntropyProviders::session_entropy(self)
    }
    fn has_limited_entropy(&self) -> bool {
        EntropyProviders::has_limited_entropy(self)
    }
    fn default_entropy_is_high_entropy(&self) -> bool {
        EntropyProviders::default_entropy_is_high_entropy(self)
    }
    fn low_entropy_domain(&self) -> usize {
        EntropyProviders::low_entropy_domain(self)
    }
    fn benchmarking_enabled(&self) -> bool {
        EntropyProviders::benchmarking_enabled(self)
    }
}

pub const INVALID_LAYER_REASON_HISTOGRAM: &str = "Variations.InvalidLayerReason";

/// `InvalidLayerReason`. These values are persisted to logs. Entries should not
/// be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidLayerReason {
    InvalidId = 0,
    NoSlots = 1,
    NoMembers = 2,
    InvalidEntropyMode = 3,
    SlotsDoNotDivideLowEntropyDomain = 4,
    InvalidSlotBounds = 5,
    UnknownFields = 6,
    LayerIdNotUnique = 7,
    LimitedLayerDropped = 8,
    DuplicatedLayerMemberId = 9,
}

/// `InvalidLayerReason::kMaxValue`.
pub const INVALID_LAYER_REASON_MAX_VALUE: InvalidLayerReason =
    InvalidLayerReason::DuplicatedLayerMemberId;

/// `base::FieldTrial::EntropyProvider::GetPseudorandomValue`: a pseudorandom
/// integer in `[0, output_range)`. `salt` is the data parameter of the function.
pub fn get_pseudorandom_value(provider: &dyn EntropyProvider, salt: u32, output_range: u32) -> u32 {
    // Passing a different salt is sufficient to get a "different" result from
    // GetEntropyForTrial (ignoring collisions).
    let entropy_value = provider.get_entropy_for_trial("", salt);
    group_boundary_value(output_range, entropy_value) as u32
}

/// `GetGroupBoundaryValue` of `base/metrics/field_trial.cc`: converts an
/// entropy value in `[0, 1)` to an integer in `[0, divisor)`.
fn group_boundary_value(divisor: u32, entropy_value: f64) -> i32 {
    // Add a tiny epsilon value to get consistent results when converting
    // floating points to int.
    const EPSILON: f64 = 1e-8;
    let divisor = divisor as i32;
    let result = (f64::from(divisor) * entropy_value + EPSILON) as i32;
    // Ensure that adding the epsilon still results in a value < `divisor`.
    result.min(divisor - 1)
}

/// Logs `reason` to the UMA histogram.
fn log_invalid_layer_reason(histograms: &Histograms, reason: InvalidLayerReason) {
    histograms.record(INVALID_LAYER_REASON_HISTOGRAM, reason as i64);
}

/// Iterates through the members of the given layer proto definition, and
/// returns the member which contains that slot (if any).
fn find_active_member_by_slot(chosen_slot: u32, layer_proto: &Layer) -> Option<&Layer_LayerMember> {
    for member in &layer_proto.members {
        if member.id() == 0 {
            continue;
        }
        for slot in &member.slots {
            if slot.start() <= chosen_slot && chosen_slot <= slot.end() {
                return Some(member);
            }
        }
    }
    None
}

/// The result of [`select_slot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SlotSelection {
    /// The slot selected.
    slot: ValueInRange,
    /// The remainder after dividing pseudorandom range to slots.
    pseudorandom_remainder: ValueInRange,
}

/// `SelectSlot`. Returns `None` where the C++ DCHECKs fail: a zero range, or a
/// slot count that does not divide the range.
fn select_slot(pseudorandom: ValueInRange, num_slots: u32) -> Option<SlotSelection> {
    if pseudorandom.range == 0 || num_slots == 0 || !pseudorandom.range.is_multiple_of(num_slots) {
        return None;
    }
    // Since range and num_slots are both non-zero, and num_slots is a divisor
    // of range, slot_size is also non-zero.
    let slot_size = pseudorandom.range.checked_div(num_slots)?;
    Some(SlotSelection {
        slot: ValueInRange {
            value: pseudorandom.value / slot_size,
            range: num_slots,
        },
        pseudorandom_remainder: ValueInRange {
            value: pseudorandom.value % slot_size,
            range: slot_size,
        },
    })
}

/// `CombineRanges`. Unsigned arithmetic wraps, as in the C++.
fn combine_ranges(major: ValueInRange, minor: ValueInRange) -> ValueInRange {
    ValueInRange {
        value: major
            .value
            .wrapping_mul(minor.range)
            .wrapping_add(minor.value),
        range: major.range.wrapping_mul(minor.range),
    }
}

/// `SlotOfMember`: the number of slots of `chosen_member` that are below
/// `chosen_slot`, and the number of slots of the member.
fn slot_of_member(chosen_member: &Layer_LayerMember, chosen_slot: u32) -> ValueInRange {
    let mut slots_in_member: u32 = 0;
    let mut slots_in_member_less_than_chosen_slot: u32 = 0;
    for range in &chosen_member.slots {
        let range_size = range.end().wrapping_sub(range.start()).wrapping_add(1);
        slots_in_member = slots_in_member.wrapping_add(range_size);
        if chosen_slot > range.end() {
            slots_in_member_less_than_chosen_slot =
                slots_in_member_less_than_chosen_slot.wrapping_add(range_size);
        } else if chosen_slot > range.start() {
            slots_in_member_less_than_chosen_slot =
                slots_in_member_less_than_chosen_slot.wrapping_add(chosen_slot - range.start());
        }
    }
    ValueInRange {
        value: slots_in_member_less_than_chosen_slot,
        range: slots_in_member,
    }
}

/// `ComputeRemainderEntropy`: the entropy left over after the layer selected
/// the member. See the C++ comment in `variations_layers.cc` for the meaning.
fn compute_remainder_entropy(
    chosen_member: &Layer_LayerMember,
    selection: SlotSelection,
) -> NormalizedMurmurHashEntropyProvider {
    let slot_of_member = slot_of_member(chosen_member, selection.slot.value);
    let remainder = combine_ranges(slot_of_member, selection.pseudorandom_remainder);
    NormalizedMurmurHashEntropyProvider::new(remainder)
}

/// `SelectEntropyProviderForSlot`. The caller must check
/// `has_limited_entropy()` first for a limited layer.
fn select_entropy_provider_for_slot(
    entropy_providers: &dyn EntropyProviderSet,
    entropy_mode: Layer_EntropyMode,
) -> &dyn EntropyProvider {
    if entropy_mode == Layer_EntropyMode::LIMITED {
        entropy_providers.limited_entropy()
    } else if entropy_mode == Layer_EntropyMode::LOW {
        entropy_providers.low_entropy()
    } else {
        entropy_providers.default_entropy()
    }
}

/// `AreLayerMemberIDsUnique`.
fn are_layer_member_ids_unique(layer_proto: &Layer) -> bool {
    let mut member_ids = BTreeSet::new();
    for member in &layer_proto.members {
        if !member_ids.insert(member.id()) {
            return false;
        }
    }
    true
}

/// The information about the active member of a layer.
#[derive(Clone, Debug)]
struct LayerInfo {
    /// Which layer member is active in the layer.
    active_member_id: u32,
    /// The type of entropy the layer was configured to use.
    entropy_mode: Layer_EntropyMode,
    /// If this layer has an active member, this is the remaining entropy from
    /// that selection, which can be used for uniform randomization of studies
    /// conditioned on that layer member.
    remainder_entropy: NormalizedMurmurHashEntropyProvider,
}

/// A view over the layers defined within a variations seed.
///
/// A layer defines a collection of mutually exclusive members. For each client,
/// at most one member will be assigned as its active member. Studies may be
/// conditioned on a particular member being active, in order to avoid overlap
/// with studies that require a different member to be active.
#[derive(Debug)]
pub struct VariationsLayers {
    nil_entropy: NormalizedMurmurHashEntropyProvider,
    active_member_for_layer: BTreeMap<u32, LayerInfo>,
}

impl components_variations_s3::study_filtering::VariationsLayers for VariationsLayers {
    /// `IsLayerMemberActive`, for the study filters.
    fn is_layer_member_active(&self, layer_member_reference: &LayerMemberReference) -> bool {
        VariationsLayers::is_layer_member_active(self, layer_member_reference)
    }

    /// `ActiveLayerMemberDependsOnHighEntropy`, for the study filters.
    fn active_layer_member_depends_on_high_entropy(&self, layer_id: u32) -> bool {
        VariationsLayers::active_layer_member_depends_on_high_entropy(self, layer_id)
    }
}

impl Default for VariationsLayers {
    fn default() -> Self {
        Self::empty()
    }
}

impl VariationsLayers {
    /// `VariationsLayers()`: no layers are active.
    pub fn empty() -> Self {
        VariationsLayers {
            nil_entropy: NormalizedMurmurHashEntropyProvider::new(ValueInRange {
                value: 0,
                range: 1,
            }),
            active_member_for_layer: BTreeMap::new(),
        }
    }

    /// `VariationsLayers(seed, entropy_providers)`. Invalid layers are dropped
    /// and recorded in `histograms`.
    pub fn new(
        seed: &VariationsSeed,
        entropy_providers: &dyn EntropyProviderSet,
        histograms: &Histograms,
    ) -> Self {
        let mut layers = Self::empty();
        // Don't activate any layer-constrained studies in benchmarking mode to
        // maintain deterministic behavior.
        if entropy_providers.benchmarking_enabled() {
            return layers;
        }

        let mut counts_by_id: BTreeMap<u32, u32> = BTreeMap::new();
        for layer_proto in &seed.layers {
            let count = counts_by_id.entry(layer_proto.id()).or_insert(0);
            *count = count.saturating_add(1);
            // Avoid multiple logs if one ID is used multiple times.
            if *count == 2 {
                log_invalid_layer_reason(histograms, InvalidLayerReason::LayerIdNotUnique);
            }
        }

        for layer_proto in &seed.layers {
            // Only constructs a layer if its ID is unique. We want to discard all
            // layers with the same ID because changing layer ID re-randomizes the
            // field trials that reference it (if the layer doesn't have a salt.
            // See construct_layer()).
            let is_layer_id_unique = counts_by_id.get(&layer_proto.id()) == Some(&1);
            if is_layer_id_unique {
                layers.construct_layer(entropy_providers, layer_proto, histograms);
            }
        }
        layers
    }

    /// `AreSlotBoundsValid`: true iff the layer members each have valid start
    /// and end values, and are non-overlapping.
    pub fn are_slot_bounds_valid(layer_proto: &Layer) -> bool {
        let mut all_slot_ranges: Vec<(u32, u32)> = Vec::new();
        for member in &layer_proto.members {
            let mut next_slot_after_processed_ranges: u32 = 0;
            for range in &member.slots {
                // Ranges should be non-overlapping. We also require them to be in
                // increasing order so that we can easily validate that they are
                // not overlapping.
                if range.start() < next_slot_after_processed_ranges {
                    return false;
                }
                if range.end() >= layer_proto.num_slots() {
                    return false;
                }
                if range.start() > range.end() {
                    return false;
                }
                all_slot_ranges.push((range.start(), range.end()));
                // `range.end() < num_slots() <= u32::MAX`, so this cannot
                // overflow. The checked form only documents that.
                let Some(next) = range.end().checked_add(1) else {
                    return false;
                };
                next_slot_after_processed_ranges = next;
            }
        }

        // Check that *all* of the slot ranges in the *layer* are non-overlapping.
        all_slot_ranges.sort();
        for pair in all_slot_ranges.windows(2) {
            if pair[0].1 >= pair[1].0 {
                return false;
            }
        }
        true
    }

    /// `AllowsHighEntropy`: true iff a high entropy provider can be used to
    /// randomize the study.
    pub fn allows_high_entropy(study: &Study) -> bool {
        // This should be kept in sync with the server-side layer validation
        // code: go/chrome-variations-layer-validation
        !has_google_web_experiment_id(study)
    }

    /// `IsLayerActive`: whether the layer with `layer_id` has an active member.
    pub fn is_layer_active(&self, layer_id: u32) -> bool {
        self.find_active_layer(layer_id).is_some()
    }

    /// `IsLayerMemberActive`: whether any of the layer members referenced are
    /// active.
    pub fn is_layer_member_active(&self, layer_member_reference: &LayerMemberReference) -> bool {
        let Some(layer_info) = self.find_active_layer(layer_member_reference.layer_id()) else {
            return false;
        };
        layer_info.active_member_id != 0
            && layer_member_reference
                .layer_member_ids
                .contains(&layer_info.active_member_id)
    }

    /// `ActiveLayerMemberDependsOnHighEntropy`: true if the layer has an active
    /// member and is configured to use DEFAULT entropy.
    pub fn active_layer_member_depends_on_high_entropy(&self, layer_id: u32) -> bool {
        self.find_active_layer(layer_id)
            .is_some_and(|layer_info| layer_info.entropy_mode == Layer_EntropyMode::DEFAULT)
    }

    /// `SelectEntropyProviderForStudy`: the entropy provider that should be used
    /// to randomize the group assignments of the study. `None` means that the
    /// caller should drop the study.
    ///
    /// Returns `None` when `processed_study.study()` is absent, so the study is
    /// dropped.
    pub fn select_entropy_provider_for_study<'b>(
        &'b self,
        processed_study: &ProcessedStudy<'_>,
        entropy_providers: &'b dyn EntropyProviderSet,
    ) -> Option<&'b dyn EntropyProvider> {
        let study = processed_study.study()?;
        if !study.has_consistency()
            || study.consistency() != Study_Consistency::PERMANENT
            // If all assignments are to a single group, no need to enable one
            // time randomization (which is more expensive to compute), since the
            // result will be the same.
            || processed_study.all_assignments_to_one_group()
        {
            return Some(entropy_providers.session_entropy());
        }

        // Next check whether the study should use the limited entropy provider.
        // This needs to follow the session consistency criteria but supersedes
        // anything else.
        if study.has_layer() {
            // The caller should have already checked that the layer referenced
            // is active. Otherwise, this study should not be randomized, so the
            // study is dropped.
            let entropy_mode = self.get_entropy_mode(study.layer().layer_id())?;
            if entropy_mode == Layer_EntropyMode::LIMITED {
                // The study is constrained to an *active* limited layer, so a
                // limited entropy provider exists.
                return Some(entropy_providers.limited_entropy());
            }
        }

        if entropy_providers.default_entropy_is_high_entropy() && Self::allows_high_entropy(study) {
            // The high entropy source is uniform even if the study is
            // conditioned on layer membership.
            return Some(entropy_providers.default_entropy());
        }

        // At this point a low entropy provider must be used. If it's layer
        // constrained the study needs to be randomized with the remainder entropy
        // from the slot randomization.
        if study.has_layer() {
            return Some(self.get_remainder_entropy(study.layer().layer_id()));
        }
        Some(entropy_providers.low_entropy())
    }

    /// `ConstructLayer`: activates the layer if it is valid and if a member is
    /// active for the client's slot.
    fn construct_layer(
        &mut self,
        entropy_providers: &dyn EntropyProviderSet,
        layer_proto: &Layer,
        histograms: &Histograms,
    ) {
        if !layer_proto.unknown_fields.is_empty() {
            log_invalid_layer_reason(histograms, InvalidLayerReason::UnknownFields);
            return;
        }
        if layer_proto.id() == 0 {
            log_invalid_layer_reason(histograms, InvalidLayerReason::InvalidId);
            return;
        }
        if layer_proto.num_slots() == 0 {
            log_invalid_layer_reason(histograms, InvalidLayerReason::NoSlots);
            return;
        }
        if layer_proto.members.is_empty() {
            log_invalid_layer_reason(histograms, InvalidLayerReason::NoMembers);
            return;
        }
        let entropy_mode = layer_proto.entropy_mode();
        if entropy_mode != Layer_EntropyMode::LOW
            && entropy_mode != Layer_EntropyMode::DEFAULT
            && entropy_mode != Layer_EntropyMode::LIMITED
        {
            log_invalid_layer_reason(histograms, InvalidLayerReason::InvalidEntropyMode);
            return;
        }
        // There must be a limited entropy provider when processing a limited
        // layer. A limited entropy provider does not exist for an ineligible
        // platform (e.g. Android WebView).
        if entropy_mode == Layer_EntropyMode::LIMITED && !entropy_providers.has_limited_entropy() {
            log_invalid_layer_reason(histograms, InvalidLayerReason::LimitedLayerDropped);
            return;
        }

        // Using the size of the domain as the output range maximizes the number
        // of possible pseudorandom outputs when using the low entropy source.
        let range = entropy_providers.low_entropy_domain();
        if !range.is_multiple_of(layer_proto.num_slots() as usize) {
            // We can't support uniform selection on layers with a slot count
            // that doesn't divide the low entropy range, so don't support them
            // at all.
            log_invalid_layer_reason(
                histograms,
                InvalidLayerReason::SlotsDoNotDivideLowEntropyDomain,
            );
            return;
        }
        if !are_layer_member_ids_unique(layer_proto) {
            log_invalid_layer_reason(histograms, InvalidLayerReason::DuplicatedLayerMemberId);
            return;
        }
        if !Self::are_slot_bounds_valid(layer_proto) {
            log_invalid_layer_reason(histograms, InvalidLayerReason::InvalidSlotBounds);
            return;
        }

        let entropy_provider = select_entropy_provider_for_slot(entropy_providers, entropy_mode);
        let salt = if layer_proto.salt() != 0 {
            layer_proto.salt()
        } else {
            layer_proto.id()
        };
        let range = range as u32;
        let pseudorandom = ValueInRange {
            value: get_pseudorandom_value(entropy_provider, salt, range),
            range,
        };
        // A zero range or a slot count that does not divide it is a DCHECK in
        // the C++. Here the layer is not activated.
        let Some(selection) = select_slot(pseudorandom, layer_proto.num_slots()) else {
            return;
        };
        let Some(chosen_member) = find_active_member_by_slot(selection.slot.value, layer_proto)
        else {
            // No member is active for the chosen slot.
            return;
        };

        // Store the active member info, along with the remainder entropy.
        self.active_member_for_layer
            .entry(layer_proto.id())
            .or_insert_with(|| LayerInfo {
                active_member_id: chosen_member.id(),
                entropy_mode,
                remainder_entropy: compute_remainder_entropy(chosen_member, selection),
            });
    }

    /// `FindActiveLayer`: the layer with `layer_id`, if it is active.
    fn find_active_layer(&self, layer_id: u32) -> Option<&LayerInfo> {
        self.active_member_for_layer.get(&layer_id)
    }

    /// `GetRemainderEntropy`: the entropy provider for low entropy
    /// randomization of studies conditioned on the layer's active member. A
    /// provider that always gives the same value is returned for an inactive
    /// layer.
    fn get_remainder_entropy(&self, layer_id: u32) -> &dyn EntropyProvider {
        match self.find_active_layer(layer_id) {
            Some(layer_info) => &layer_info.remainder_entropy,
            None => &self.nil_entropy,
        }
    }

    /// `GetEntropyMode`: the entropy mode of the active layer with `layer_id`.
    fn get_entropy_mode(&self, layer_id: u32) -> Option<Layer_EntropyMode> {
        self.find_active_layer(layer_id)
            .map(|layer_info| layer_info.entropy_mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::variations::proto::layer::{
        LayerMemberReference as Reference, Layer_LayerMember_SlotRange,
    };
    use chromium_proto::components::variations::proto::study::{
        Study_ActivationType, Study_Experiment,
    };
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    const LAYER_ID: u32 = 101;
    const LAYER_MEMBER_ID: u32 = 201;

    // If CreateSeedWithLimitedLayer() is used to construct the layer and the
    // seed, the following values are picked so that a particular slot can be
    // selected. This is used to catch any error if the entropy provider is not
    // selected based on the entropy mode.
    const TEST_LOW_ENTROPY_SOURCE: u32 = 502; // Will select slot 49.
    const TEST_CLIENT_ID: &str = "client_id_809"; // Will select slot 99.
    const TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE: &str =
        "limited_entropy_randomization_source_964"; // Will select slot 0.

    /// A SHA-1 in progress, which collects its input. The digest is computed by
    /// the reference implementation of the crypto crate.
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

    /// The SHA-1 of the entropy providers. The providers use SHA-1 only.
    struct TestPrimitives;

    impl ObsoletePrimitives for TestPrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by the variations layers tests");
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by the variations layers tests");
        }
    }

    static TEST_PRIMITIVES: TestPrimitives = TestPrimitives;

    fn layer_member(id: u32, start: u32, end: u32) -> Layer_LayerMember {
        Layer_LayerMember {
            id: Some(id),
            slots: vec![Layer_LayerMember_SlotRange {
                start: Some(start),
                end: Some(end),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn create_layer(
        id: u32,
        num_slots: u32,
        entropy_mode: Layer_EntropyMode,
        members: Vec<Layer_LayerMember>,
    ) -> Layer {
        Layer {
            id: Some(id),
            num_slots: Some(num_slots),
            entropy_mode: Some(entropy_mode),
            members,
            ..Default::default()
        }
    }

    /// A layer with a single 100% layer member.
    fn create_simple_layer(entropy_mode: Layer_EntropyMode) -> Layer {
        create_layer(
            LAYER_ID,
            100,
            entropy_mode,
            vec![layer_member(LAYER_MEMBER_ID, 0, 99)],
        )
    }

    fn add_experiment(name: &str, probability: u32, study: &mut Study) {
        study.experiment.push(Study_Experiment {
            name: Some(name.to_owned()),
            probability_weight: Some(probability),
            ..Default::default()
        });
    }

    fn create_study(layer_id: u32, layer_member_id: u32) -> Study {
        let mut study = Study {
            name: Some("TestStudy".to_owned()),
            layer: Some(Reference {
                layer_id: Some(layer_id),
                layer_member_ids: vec![layer_member_id],
                ..Default::default()
            }),
            ..Default::default()
        };
        add_experiment("Experiment", 100, &mut study);
        study
    }

    fn create_layer_member_reference(layer_id: u32, layer_member_ids: &[u32]) -> Reference {
        Reference {
            layer_id: Some(layer_id),
            layer_member_ids: layer_member_ids.to_vec(),
            ..Default::default()
        }
    }

    /// A study with the given `consistency`, and two 50% groups.
    fn create_two_arm_study(consistency: Study_Consistency) -> Study {
        let mut study = Study {
            name: Some("TestStudy".to_owned()),
            consistency: Some(consistency),
            activation_type: Some(Study_ActivationType::ACTIVATE_ON_STARTUP),
            ..Default::default()
        };
        add_experiment("Group1", 50, &mut study);
        add_experiment("Group2", 50, &mut study);
        study
    }

    /// Adds a google_web_experiment_id to each experiment of `study`: 100001 for
    /// the first, 100002 for the second, and so on.
    fn add_google_experiment_ids(study: &mut Study) {
        for (i, experiment) in study.experiment.iter_mut().enumerate() {
            experiment.google_web_experiment_id = Some(100_001 + i as u64);
        }
    }

    fn constrain_to_layer(study: &mut Study, reference: &Reference) {
        study.layer = Some(reference.clone());
    }

    fn create_seed_with_layer_constrained_study(
        layer_entropy_mode: Layer_EntropyMode,
        study_to_be_constrained: &mut Study,
    ) -> VariationsSeed {
        let layer = create_simple_layer(layer_entropy_mode);
        constrain_to_layer(
            study_to_be_constrained,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        VariationsSeed {
            layers: vec![layer],
            study: vec![study_to_be_constrained.clone()],
            ..Default::default()
        }
    }

    fn create_seed_with_limited_layer() -> VariationsSeed {
        VariationsSeed {
            layers: vec![create_layer(
                LAYER_ID,
                100,
                Layer_EntropyMode::LIMITED,
                vec![layer_member(LAYER_MEMBER_ID, 0, 0)],
            )],
            study: vec![create_study(LAYER_ID, LAYER_MEMBER_ID)],
            ..Default::default()
        }
    }

    /// The providers of the fixture: client ID, low entropy source of 8000
    /// values, and the limited source.
    fn fixture_providers<'a>() -> EntropyProviders<'a> {
        EntropyProviders::new(
            &TEST_PRIMITIVES,
            TEST_CLIENT_ID,
            ValueInRange {
                value: TEST_LOW_ENTROPY_SOURCE,
                range: 8000,
            },
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
            false,
        )
    }

    /// `FakeEntropyProviders`: the providers with a high entropy value and the
    /// low entropy source `{0, 100}`. The C++ fake records which accessor was
    /// called. Here the tests check the provider that is selected, by address.
    /// When there is no high entropy value, the default and the low entropy
    /// provider are the same object.
    fn fake_providers<'a>(high_entropy_value: &str, limited_source: &str) -> EntropyProviders<'a> {
        EntropyProviders::new(
            &TEST_PRIMITIVES,
            high_entropy_value,
            ValueInRange {
                value: 0,
                range: 100,
            },
            limited_source,
            false,
        )
    }

    /// The provider that a test expects from [`VariationsLayers`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Expected {
        NotSelected,
        Session,
        Default,
        Low,
        Limited,
    }

    fn assert_selected(
        providers: &dyn EntropyProviderSet,
        selected: Option<&dyn EntropyProvider>,
        expected: Expected,
    ) {
        let Some(selected) = selected else {
            panic!("no provider selected, expected {expected:?}");
        };
        let is = |p: &dyn EntropyProvider| std::ptr::addr_eq(selected, p);
        match expected {
            Expected::NotSelected => assert!(
                !is(providers.session_entropy())
                    && !is(providers.default_entropy())
                    && !is(providers.low_entropy())
                    && !is(providers.limited_entropy()),
                "expected a remainder provider"
            ),
            Expected::Session => assert!(is(providers.session_entropy())),
            Expected::Default => assert!(is(providers.default_entropy())),
            Expected::Low => assert!(is(providers.low_entropy())),
            Expected::Limited => assert!(is(providers.limited_entropy())),
        }
    }

    fn assert_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
        assert_eq!(histograms.samples(name), vec![sample]);
    }

    fn is_member_active(layers: &VariationsLayers, reference: &Reference) -> bool {
        layers.is_layer_member_active(reference)
    }

    #[test]
    fn layers_have_duplicated_id() {
        let histograms = Histograms::default();
        let layer = create_layer(
            LAYER_ID,
            100,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(LAYER_MEMBER_ID, 0, 0)],
        );
        let study = create_study(LAYER_ID, LAYER_MEMBER_ID);
        // Creating a seed with 3 layers using the same ID.
        let seed = VariationsSeed {
            layers: vec![layer.clone(), layer.clone(), layer],
            study: vec![study],
            ..Default::default()
        };
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(!is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID])
        ));
        // InvalidLayerReason::LayerIdNotUnique (7). The metric should only be
        // reported once.
        assert_unique_sample(&histograms, INVALID_LAYER_REASON_HISTOGRAM, 7);
    }

    #[test]
    fn layers_all_have_unique_ids() {
        let histograms = Histograms::default();
        let layer_id_1 = LAYER_ID;
        let layer_id_2 = LAYER_ID + 1;
        let layer_1 = create_layer(
            layer_id_1,
            100,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(LAYER_MEMBER_ID, 0, 99)],
        );
        let layer_2 = create_layer(
            layer_id_2,
            100,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(LAYER_MEMBER_ID, 0, 99)],
        );
        let seed = VariationsSeed {
            layers: vec![layer_1, layer_2],
            study: vec![
                create_study(layer_id_1, LAYER_MEMBER_ID),
                create_study(layer_id_2, LAYER_MEMBER_ID),
            ],
            ..Default::default()
        };
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(is_member_active(
            &layers,
            &create_layer_member_reference(layer_id_1, &[LAYER_MEMBER_ID])
        ));
        assert!(is_member_active(
            &layers,
            &create_layer_member_reference(layer_id_2, &[LAYER_MEMBER_ID])
        ));
        assert_eq!(histograms.total(INVALID_LAYER_REASON_HISTOGRAM), 0);
    }

    #[test]
    fn valid_limited_layer() {
        let histograms = Histograms::default();
        let providers = fixture_providers();
        let layers =
            VariationsLayers::new(&create_seed_with_limited_layer(), &providers, &histograms);
        assert!(layers.is_layer_active(LAYER_ID));
        assert!(is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID])
        ));
        assert_eq!(histograms.total(INVALID_LAYER_REASON_HISTOGRAM), 0);
    }

    #[test]
    fn invalid_layer_limited_layer_dropped() {
        let histograms = Histograms::default();
        // An empty limited entropy randomization indicates that limited entropy
        // randomization is not supported on this platform, or that the client is
        // not in the enabled group of the limited entropy synthetic trial.
        let providers = EntropyProviders::new(
            &TEST_PRIMITIVES,
            TEST_CLIENT_ID,
            ValueInRange {
                value: TEST_LOW_ENTROPY_SOURCE,
                range: 8000,
            },
            "",
            false,
        );
        let layers =
            VariationsLayers::new(&create_seed_with_limited_layer(), &providers, &histograms);
        assert!(!layers.is_layer_active(LAYER_ID));
        assert!(!is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID])
        ));
        // InvalidLayerReason::kLimitedLayerDropped (8).
        assert_unique_sample(&histograms, INVALID_LAYER_REASON_HISTOGRAM, 8);
    }

    #[test]
    fn valid_slot_bounds() {
        let representable_max = u32::MAX;
        let layer = create_layer(
            1,
            representable_max,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(1, 0, representable_max - 1)],
        );
        assert!(VariationsLayers::are_slot_bounds_valid(&layer));
    }

    #[test]
    fn valid_slot_bounds_overlapping_layer_members() {
        let layer = create_layer(
            1,
            100,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(1, 0, 49), layer_member(2, 40, 99)],
        );
        assert!(!VariationsLayers::are_slot_bounds_valid(&layer));
    }

    #[test]
    fn invalid_slot_bounds_referring_to_out_of_bounds_slot() {
        let representable_max = u32::MAX;
        // The last slot has index `representable_max - 1` so `representable_max`
        // is out of bound.
        let layer = create_layer(
            1,
            representable_max,
            Layer_EntropyMode::DEFAULT,
            vec![
                layer_member(1, 0, representable_max - 1),
                layer_member(2, representable_max, representable_max),
            ],
        );
        assert!(!VariationsLayers::are_slot_bounds_valid(&layer));
    }

    #[test]
    fn unique_layer_member_ids() {
        let histograms = Histograms::default();
        let layer = create_layer(
            1,
            10,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(1, 0, 4), layer_member(2, 5, 9)],
        );
        let seed = VariationsSeed {
            layers: vec![layer],
            ..Default::default()
        };
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        // One of the two layer members must be active since together they are
        // covering all slots.
        assert!(
            is_member_active(&layers, &create_layer_member_reference(1, &[1]))
                || is_member_active(&layers, &create_layer_member_reference(1, &[2]))
        );
        assert_eq!(histograms.total(INVALID_LAYER_REASON_HISTOGRAM), 0);
    }

    #[test]
    fn duplicated_layer_member_ids() {
        let histograms = Histograms::default();
        // There are two layer members with ID=1 in this layer.
        let layer = create_layer(
            1,
            10,
            Layer_EntropyMode::DEFAULT,
            vec![layer_member(1, 0, 4), layer_member(1, 5, 9)],
        );
        let seed = VariationsSeed {
            layers: vec![layer],
            ..Default::default()
        };
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(!is_member_active(
            &layers,
            &create_layer_member_reference(1, &[1])
        ));
        // kDuplicatedLayerMemberID (9).
        assert_unique_sample(&histograms, INVALID_LAYER_REASON_HISTOGRAM, 9);
    }

    #[test]
    fn low_entropy_study() {
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        add_google_experiment_ids(&mut study);
        assert!(!VariationsLayers::allows_high_entropy(&study));
    }

    #[test]
    fn high_entropy_study() {
        let study = create_two_arm_study(Study_Consistency::PERMANENT);
        assert!(VariationsLayers::allows_high_entropy(&study));
    }

    #[test]
    fn study_constrained_to_low_entropy_layer() {
        let histograms = Histograms::default();
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        let seed = create_seed_with_layer_constrained_study(Layer_EntropyMode::LOW, &mut study);
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(!layers.active_layer_member_depends_on_high_entropy(study.layer().layer_id()));
    }

    #[test]
    fn study_constrained_to_limited_entropy_layer() {
        let histograms = Histograms::default();
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        let seed = create_seed_with_layer_constrained_study(Layer_EntropyMode::LIMITED, &mut study);
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(!layers.active_layer_member_depends_on_high_entropy(study.layer().layer_id()));
    }

    #[test]
    fn study_constrained_to_default_entropy_layer() {
        let histograms = Histograms::default();
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        let seed = create_seed_with_layer_constrained_study(Layer_EntropyMode::DEFAULT, &mut study);
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(layers.active_layer_member_depends_on_high_entropy(study.layer().layer_id()));
    }

    #[test]
    fn study_entropy_provider_selection_select_low_entropy() {
        let histograms = Histograms::default();
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        add_google_experiment_ids(&mut study);
        let seed = VariationsSeed {
            study: vec![study.clone()],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        // No layers.
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert!(!layers.is_layer_active(LAYER_ID));

        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // Permanently consistent, non layer constrained studies with Google
        // experiment IDs should use the low entropy provider.
        assert_selected(&study_providers, selected, Expected::Low);
    }

    #[test]
    fn study_entropy_provider_selection_select_session_entropy() {
        let histograms = Histograms::default();
        let mut study = create_two_arm_study(Study_Consistency::SESSION);
        add_google_experiment_ids(&mut study);
        let seed = VariationsSeed {
            study: vec![study.clone()],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert!(!layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // Session consistent, non layer constrained studies with Google
        // experiment IDs should use the session entropy provider.
        assert_selected(&study_providers, selected, Expected::Session);
    }

    #[test]
    fn study_entropy_provider_selection_select_default_entropy() {
        let histograms = Histograms::default();
        let study = create_two_arm_study(Study_Consistency::PERMANENT);
        let seed = VariationsSeed {
            study: vec![study.clone()],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert!(!layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // Permanently consistent, non layer constrained studies without Google
        // experiment IDs should use the default entropy provider.
        assert_selected(&study_providers, selected, Expected::Default);
    }

    #[test]
    fn study_entropy_provider_selection_no_high_entropy_value() {
        let histograms = Histograms::default();
        let study = create_two_arm_study(Study_Consistency::PERMANENT);
        let seed = VariationsSeed {
            study: vec![study.clone()],
            ..Default::default()
        };
        let slot_providers = fake_providers("", TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE);
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert!(!layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers("", TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE);
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // Without an high entropy value, low entropy provider should be used
        // although the study is eligible for high entropy.
        assert_selected(&study_providers, selected, Expected::Low);
    }

    #[test]
    fn study_entropy_provider_selection_no_high_entropy_constrained_to_high_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::DEFAULT);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers("", TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE);
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        // Default entropy is low entropy when there is no high entropy value.
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::DEFAULT,
            )),
            Expected::Default,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers("", TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE);
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // Without a high entropy value, the study that allows high entropy is
        // randomized with the remainder entropy of the layer, because the study
        // is constrained to the layer.
        assert_selected(&study_providers, selected, Expected::NotSelected);
    }

    #[test]
    fn study_entropy_provider_selection_high_entropy_study_in_high_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::DEFAULT);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::DEFAULT,
            )),
            Expected::Default,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // A study that is eligible to use high entropy and constrained to a layer
        // with `EntropyMode.DEFAULT` should use the default entropy provider.
        assert_selected(&study_providers, selected, Expected::Default);
    }

    #[test]
    fn study_entropy_provider_selection_low_entropy_study_in_low_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::LOW);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        add_google_experiment_ids(&mut study);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::LOW,
            )),
            Expected::Low,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // A study that is NOT eligible to use high entropy and constrained to a
        // layer with `EntropyMode.LOW` should use the remainder entropy from slot
        // randomization.
        assert_selected(&study_providers, selected, Expected::NotSelected);
    }

    #[test]
    fn study_entropy_provider_selection_high_entropy_study_in_low_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::LOW);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::LOW,
            )),
            Expected::Low,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // A study that is eligible to use high entropy AND constrained to a layer
        // with `EntropyMode.LOW` should use the default entropy provider.
        assert_selected(&study_providers, selected, Expected::Default);
    }

    #[test]
    fn study_entropy_provider_selection_limited_entropy_study_in_limited_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::LIMITED);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        add_google_experiment_ids(&mut study);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::LIMITED,
            )),
            Expected::Limited,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // A study with Google web experiment ID and constrained to a layer with
        // `EntropyMode.LIMITED` should use the limited entropy provider.
        assert_selected(&study_providers, selected, Expected::Limited);
    }

    #[test]
    fn study_entropy_provider_selection_non_limited_entropy_study_in_limited_entropy_layer() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::LIMITED);
        // Constructs a study without Google web experiment ID.
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        assert_selected(
            &slot_providers,
            Some(select_entropy_provider_for_slot(
                &slot_providers,
                Layer_EntropyMode::LIMITED,
            )),
            Expected::Limited,
        );
        assert!(layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers(
            "high_entropy_value",
            TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE,
        );
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        // A study constrained to a layer with `EntropyMode.LIMITED` should use the
        // limited entropy provider, regardless of Google web experiment IDs.
        assert_selected(&study_providers, selected, Expected::Limited);
    }

    #[test]
    fn study_entropy_provider_selection_no_limited_source() {
        let histograms = Histograms::default();
        let layer = create_simple_layer(Layer_EntropyMode::LIMITED);
        let mut study = create_two_arm_study(Study_Consistency::PERMANENT);
        add_google_experiment_ids(&mut study);
        constrain_to_layer(
            &mut study,
            &create_layer_member_reference(LAYER_ID, &[LAYER_MEMBER_ID]),
        );
        let seed = VariationsSeed {
            study: vec![study.clone()],
            layers: vec![layer],
            ..Default::default()
        };
        let slot_providers = fake_providers("high_entropy_value", "");
        let layers = VariationsLayers::new(&seed, &slot_providers, &histograms);
        // The layer is dropped, so no provider is selected for it.
        assert!(!layers.is_layer_active(LAYER_ID));

        let mut processed_study = ProcessedStudy::new();
        assert!(processed_study.init(&study, &histograms));
        let study_providers = fake_providers("high_entropy_value", "");
        let selected = layers.select_entropy_provider_for_study(&processed_study, &study_providers);
        assert!(selected.is_none());
    }

    #[test]
    fn is_layer_member_active() {
        let histograms = Histograms::default();
        // `TEST_LIMITED_ENTROPY_RANDOMIZATION_SOURCE` selects slot 0 for `LAYER_ID`
        // with 100 slots, so member 1 is active and members 2 and 3 are inactive.
        let layer = create_layer(
            LAYER_ID,
            100,
            Layer_EntropyMode::LIMITED,
            vec![
                layer_member(1, 0, 0),
                layer_member(2, 1, 49),
                layer_member(3, 50, 99),
            ],
        );
        let seed = VariationsSeed {
            layers: vec![layer],
            ..Default::default()
        };
        let providers = fixture_providers();
        let layers = VariationsLayers::new(&seed, &providers, &histograms);
        assert!(is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[1, 2])
        ));
        assert!(!is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[2, 3])
        ));
        assert!(!is_member_active(
            &layers,
            &create_layer_member_reference(LAYER_ID, &[])
        ));
    }
}
