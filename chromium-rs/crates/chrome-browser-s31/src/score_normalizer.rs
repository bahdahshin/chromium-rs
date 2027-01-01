// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/util/score_normalizer.{h,cc}`.
//!
//! The bins are kept in a `PersistentProto`, which the caller makes. The message
//! `ScoreNormalizerProto` is written by hand from `score_normalizer.proto`, with
//! the same wire format as the generated C++ class.
//!
//! The bins are sorted with a stable sort. C++ uses `std::sort`, which is not
//! stable. For the few bins that a normalizer keeps, the insertion sort of the
//! standard library gives the same order, so the results match.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use ash_public_s4::persistent_proto::{PersistentMessage, PersistentProto};
use chromium_proto::wire::{self, Message};

/// `kModelVersion` of the normalizer.
const K_MODEL_VERSION: i32 = 1;
/// `kDefaultScore`: returned when there is no reasonable normalized score.
const K_DEFAULT_SCORE: f64 = 0.5;

/// `ScoreNormalizerProto::Bin`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bin {
    /// The lower bound of this bin. All scores in the bin are at least this.
    pub lower_divider: Option<f64>,
    /// How many scores were seen in this bin. It may not be whole, because of
    /// bin splits.
    pub count: Option<f64>,
    pub unknown_fields: Vec<u8>,
}

impl Bin {
    /// `lower_divider()`: 0 if not set.
    pub fn lower_divider(&self) -> f64 {
        self.lower_divider.unwrap_or(0.0)
    }

    /// `count()`: 0 if not set.
    pub fn count(&self) -> f64 {
        self.count.unwrap_or(0.0)
    }

    /// `set_lower_divider()`.
    pub fn set_lower_divider(&mut self, value: f64) {
        self.lower_divider = Some(value);
    }

    /// `set_count()`.
    pub fn set_count(&mut self, value: f64) {
        self.count = Some(value);
    }
}

impl Message for Bin {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Double>(
                &mut self.lower_divider,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => {
                wire::get_opt::<wire::Double>(&mut self.count, 2, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Double>(w, 1, &self.lower_divider);
        wire::put_opt::<wire::Double>(w, 2, &self.count);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<Bin> = LazyLock::new(<Bin as Default>::default);
        &DEFAULT
    }
}

/// `ScoreNormalizerProto::Normalizer`: the bins of one distribution.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Normalizer {
    pub bins: Vec<Bin>,
    pub total: Option<f64>,
    pub unknown_fields: Vec<u8>,
}

impl Normalizer {
    /// `total()`: 0 if not set.
    pub fn total(&self) -> f64 {
        self.total.unwrap_or(0.0)
    }

    /// `set_total()`.
    pub fn set_total(&mut self, total: f64) {
        self.total = Some(total);
    }
}

impl Message for Normalizer {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_rep::<wire::Msg<Bin>>(
                &mut self.bins,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => {
                wire::get_opt::<wire::Double>(&mut self.total, 2, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_rep::<wire::Msg<Bin>>(w, 1, &self.bins);
        wire::put_opt::<wire::Double>(w, 2, &self.total);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<Normalizer> = LazyLock::new(<Normalizer as Default>::default);
        &DEFAULT
    }
}

/// `ScoreNormalizerProto`, from `score_normalizer.proto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreNormalizerProto {
    /// Versioning information for the normalizer itself.
    pub model_version: Option<i32>,
    /// Versioning information for the parameters of each normalizer instance.
    pub parameter_version: Option<i32>,
    /// A normalizer for each name that was passed to `update`.
    pub normalizers: BTreeMap<String, Normalizer>,
    pub unknown_fields: Vec<u8>,
}

impl ScoreNormalizerProto {
    /// `has_model_version()`.
    pub fn has_model_version(&self) -> bool {
        self.model_version.is_some()
    }

    /// `model_version()`: 0 if not set.
    pub fn model_version(&self) -> i32 {
        self.model_version.unwrap_or(0)
    }

    /// `has_parameter_version()`.
    pub fn has_parameter_version(&self) -> bool {
        self.parameter_version.is_some()
    }

    /// `parameter_version()`: 0 if not set.
    pub fn parameter_version(&self) -> i32 {
        self.parameter_version.unwrap_or(0)
    }
}

impl Message for ScoreNormalizerProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Int32>(
                &mut self.model_version,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Int32>(
                &mut self.parameter_version,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_map::<wire::Str, wire::Msg<Normalizer>>(
                &mut self.normalizers,
                3,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Int32>(w, 1, &self.model_version);
        wire::put_opt::<wire::Int32>(w, 2, &self.parameter_version);
        wire::put_map::<wire::Str, wire::Msg<Normalizer>>(w, 3, &self.normalizers);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ScoreNormalizerProto> =
            LazyLock::new(<ScoreNormalizerProto as Default>::default);
        &DEFAULT
    }
}

impl PersistentMessage for ScoreNormalizerProto {
    fn parse_from_bytes(&mut self, bytes: &[u8]) -> bool {
        match <Self as Message>::decode(bytes) {
            Ok(message) => {
                *self = message;
                true
            }
            Err(_) => false,
        }
    }

    fn serialize_to_bytes(&self) -> Option<Vec<u8>> {
        Some(Message::encode(self))
    }
}

/// `ScoreNormalizer::Params`: the user-settable parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// A version for this set of parameters. It is saved with the on-disk state,
    /// and the state is cleared on reading if the versions differ.
    pub version: i32,
    /// The most bins to divide each distribution into.
    pub max_bins: i32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            version: 1,
            max_bins: 5,
        }
    }
}

/// `ScoreNormalizer::Proto`: `ash::PersistentProto<ScoreNormalizerProto>`.
pub type Proto = PersistentProto<ScoreNormalizerProto>;

/// `BinIndexFor`: the index of the bin that `score` is in.
fn bin_index_for(bins: &[Bin], score: f64) -> usize {
    assert!(
        bins.first().map(Bin::lower_divider) == Some(f64::NEG_INFINITY),
        "the first bin must start at minus infinity"
    );
    for (i, bin) in bins.iter().enumerate() {
        if bin.lower_divider() > score {
            return i.saturating_sub(1);
        }
    }
    bins.len().saturating_sub(1)
}

/// `xlogx`: `x * log(x)`, with 0 for 0.
///
/// # Panics
///
/// Panics if `x` is not in `[0, 1]` (`CHECK`).
fn xlogx(x: f64) -> f64 {
    assert!((0.0..=1.0).contains(&x), "xlogx needs a value in [0, 1]");
    if x == 0.0 {
        0.0
    } else {
        x * x.ln()
    }
}

/// `InsertBin`: adds a bin, and sorts the bins by their lower divider.
fn insert_bin(bins: &mut Vec<Bin>, lower_divider: f64, count: f64) {
    let mut bin = Bin::default();
    bin.set_lower_divider(lower_divider);
    bin.set_count(count);
    bins.push(bin);
    bins.sort_by(|a, b| {
        a.lower_divider()
            .partial_cmp(&b.lower_divider())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// `ScoreNormalizer`: learns the distribution of scores for each name, and maps
/// a score to its place in that distribution, between 0 and 1.
pub struct ScoreNormalizer {
    proto: Arc<Proto>,
    params: Params,
}

impl ScoreNormalizer {
    /// `ScoreNormalizer(Proto proto, const Params& params)`.
    pub fn new(proto: Proto, params: Params) -> Self {
        let proto = Arc::new(proto);
        // The callback must not keep the proto alive, as the proto keeps the
        // callback until it runs.
        let weak = Arc::downgrade(&proto);
        let version = params.version;
        proto.register_on_init(move || {
            if let Some(proto) = weak.upgrade() {
                on_proto_init(&proto, version);
            }
        });
        proto.init();
        Self { proto, params }
    }

    /// `Normalize()`: the normalized score of `score` in the distribution of
    /// `name`. Returns 0.5 if there is no reasonable answer: the normalizer is not
    /// read yet, it has no data for `name`, or its data is too little or all the
    /// same.
    pub fn normalize(&self, name: &str, score: f64) -> f64 {
        self.proto.with_value(|proto| match proto {
            Some(proto) => normalize_in(proto, name, score),
            None => K_DEFAULT_SCORE,
        })
    }

    /// `Update()`: trains the distribution of `name` on `score`.
    pub fn update(&mut self, name: &str, score: f64) {
        if !self.proto.has_value() {
            return;
        }
        let max_bins = self.params.max_bins;
        self.proto.with_mut(|proto| {
            update_in(proto, name, score, max_bins);
        });
        self.proto.queue_write();
    }
}

/// `Normalize()` on the message, once the normalizer is known to be read.
fn normalize_in(proto: &ScoreNormalizerProto, name: &str, score: f64) -> f64 {
    // If we have no data for `name`, return the default score.
    let Some(normalizer) = proto.normalizers.get(name) else {
        return K_DEFAULT_SCORE;
    };
    let bins = &normalizer.bins;
    let size = bins.len();
    // With zero or one bins there is no reasonable normalized score.
    if size < 2 {
        return K_DEFAULT_SCORE;
    }
    // If all bins after the first have the same lower divider, the normalized
    // score is meaningless.
    if let (Some(second), Some(last)) = (bins.get(1), bins.last()) {
        if size > 2 && second.lower_divider() == last.lower_divider() {
            return K_DEFAULT_SCORE;
        }
    }

    let index = bin_index_for(bins, score);
    let lower = |i: usize| bins.get(i).map_or(0.0, Bin::lower_divider);
    let offset = if index == 0 {
        // The leftmost bin has a finite right boundary, and a left boundary of
        // minus infinity. Offset with a hyperbolic decay bounded to (0, 1].
        1.0 / (lower(1) - score + 1.0)
    } else if index == size - 1 {
        // The rightmost bin has a finite left boundary, and an infinite right
        // boundary. Offset with a hyperbolic decay bounded to [0, 1).
        1.0 - 1.0 / (score - lower(index) + 1.0)
    } else {
        // An internal bin has finite left and right boundaries, and the offset is
        // linear between them.
        let left = lower(index);
        let right = lower(index + 1);
        if left == right {
            0.0
        } else {
            (score - left) / (right - left)
        }
    };
    (index as f64 + offset) / size as f64
}

/// `Update()` on the message, once the normalizer is known to be read.
fn update_in(proto: &mut ScoreNormalizerProto, name: &str, score: f64, max_bins: i32) {
    let normalizer = proto.normalizers.entry(name.to_string()).or_default();
    let total = normalizer.total() + 1.0;
    normalizer.set_total(total);
    let bins = &mut normalizer.bins;

    // A normalizer with no bins starts with an empty first bin that covers
    // minus infinity to infinity.
    if bins.is_empty() {
        insert_bin(bins, f64::NEG_INFINITY, 0.0);
    }

    // With fewer bins than the target, add a bin at `score` and stop.
    if bins.len() < max_bins as usize {
        insert_bin(bins, score, 1.0);
        return;
    }

    // Update the count of the bin that `score` falls in.
    let split_index = bin_index_for(bins, score);
    let split_count = bins.get(split_index).map_or(0.0, Bin::count) + 1.0;
    if let Some(split_bin) = bins.get_mut(split_index) {
        split_bin.set_count(split_count);
    }
    // The two halves of the bin after a split. They are equal for now.
    let split_l_count = split_count / 2.0;
    let split_r_count = split_count / 2.0;

    // Choose the contiguous pair of bins with the smallest count to merge. The
    // merge must not overlap the split.
    let mut merge_index = usize::MAX;
    let mut merge_l_count = f64::INFINITY;
    let mut merge_r_count = f64::INFINITY;
    for i in 0..bins.len().saturating_sub(1) {
        // `split_index - 1` wraps, as in C++, so only `split_index` is skipped at 0.
        if i == split_index.wrapping_sub(1) || i == split_index {
            continue;
        }
        let l_count = bins.get(i).map_or(0.0, Bin::count);
        let r_count = bins.get(i + 1).map_or(0.0, Bin::count);
        if l_count + r_count < merge_l_count + merge_r_count {
            merge_index = i;
            merge_l_count = l_count;
            merge_r_count = r_count;
        }
    }

    // Without two bins to merge, stop.
    if merge_index == usize::MAX {
        return;
    }

    // The change in entropy if the split bin is split and the merge bins are
    // merged. Most terms cancel out. These are the differences in negentropy.
    let p_split_l = split_l_count / total;
    let p_split_r = split_r_count / total;
    let p_merge_l = merge_l_count / total;
    let p_merge_r = merge_r_count / total;
    let new_h = xlogx(p_merge_l + p_merge_r) + xlogx(p_split_l) + xlogx(p_split_r);
    let old_h = xlogx(p_merge_l) + xlogx(p_merge_r) + xlogx(p_split_l + p_split_r);

    // Only do the split and merge if it increases the entropy.
    if old_h <= new_h {
        return;
    }

    // Terminology: the split-combo bin at `split_index` is split into split-left
    // and split-right. The merge-left and merge-right bins are merged.
    if split_index < merge_index {
        // Merge merge-left into merge-right, and leave merge-left removable.
        let merge_lower = bin_lower(bins, merge_index);
        set_bin(
            bins,
            merge_index + 1,
            Some(merge_lower),
            Some(merge_l_count + merge_r_count),
        );
        // Shift the bins in (split-combo, merge-left] right by one. This wraps
        // around, so merge-left ends at `split_index + 1`, where split-right goes.
        if let Some(range) = bins.get_mut(split_index + 1..merge_index + 1) {
            range.rotate_right(1);
        }
        // Make split-right from merge-left, and make split-combo split-left.
        set_bin(bins, split_index + 1, Some(score), Some(split_r_count));
        set_bin(bins, split_index, None, Some(split_l_count));
    } else {
        // The merge and the split do not overlap.
        assert!(
            merge_index + 1 < split_index,
            "the merge overlaps the split"
        );
        // Merge merge-right into merge-left, and leave merge-right removable.
        set_bin(bins, merge_index, None, Some(merge_l_count + merge_r_count));
        // Shift the bins in [merge-right, split-combo) left by one. This wraps
        // around, so merge-right ends at `split_index - 1`, where split-left goes.
        if let Some(range) = bins.get_mut(merge_index + 1..split_index) {
            range.rotate_left(1);
        }
        // Make split-left from merge-right, and make split-combo split-right.
        let split_lower = bin_lower(bins, split_index);
        set_bin(
            bins,
            split_index - 1,
            Some(split_lower),
            Some(split_l_count),
        );
        set_bin(bins, split_index, Some(score), Some(split_r_count));
    }
}

/// The lower divider of the bin at `index`, or 0 if there is no such bin.
fn bin_lower(bins: &[Bin], index: usize) -> f64 {
    bins.get(index).map_or(0.0, Bin::lower_divider)
}

/// Sets the lower divider (if `lower` is given) and the count of the bin at
/// `index`. Does nothing if there is no such bin.
fn set_bin(bins: &mut [Bin], index: usize, lower: Option<f64>, count: Option<f64>) {
    if let Some(bin) = bins.get_mut(index) {
        if let Some(lower) = lower {
            bin.set_lower_divider(lower);
        }
        if let Some(count) = count {
            bin.set_count(count);
        }
    }
}

/// `OnProtoInit`: clears the state if the model or parameter version differs.
fn on_proto_init(proto: &Proto, parameter_version: i32) {
    let needs_purge = proto.with_value(|value| {
        let Some(value) = value else {
            return false;
        };
        (value.has_model_version() && value.model_version() != K_MODEL_VERSION)
            || (value.has_parameter_version() && value.parameter_version() != parameter_version)
    });
    if needs_purge {
        proto.purge();
    }
    proto.with_mut(|value| {
        value.model_version = Some(K_MODEL_VERSION);
        value.parameter_version = Some(parameter_version);
    });
    proto.queue_write();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{wait_for, ScopedTempDir};
    use ash_public_s4::persistent_proto::HistogramRecorder;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use std::path::PathBuf;
    use std::{fs, sync::Arc};

    fn recorder() -> HistogramRecorder {
        Arc::new(|_: &str, _: i64| {})
    }

    /// `EXPECT_FLOAT_EQ`: equal as floats, within 4 units in the last place.
    fn assert_float_eq(actual: f64, expected: f64) {
        let (a, e) = (actual as f32, expected as f32);
        let ulp = 4.0 * f32::EPSILON * e.abs().max(f32::MIN_POSITIVE);
        assert!(
            (a - e).abs() <= ulp,
            "{actual} is not float-equal to {expected}"
        );
    }

    /// `ExpectBinsEqual`: the bins of "testing" have these dividers and counts.
    fn expect_bins_equal(proto: &ScoreNormalizerProto, dividers: &[f64], counts: &[f64]) {
        let normalizer = proto
            .normalizers
            .get("testing")
            .expect("the testing normalizer is there");
        assert_eq!(dividers.len() + 1, counts.len());
        assert_eq!(normalizer.bins.len(), counts.len());
        let mut total = 0.0;
        for (i, count) in counts.iter().enumerate() {
            let bin = &normalizer.bins[i];
            assert_eq!(bin.count(), *count, "count of bin {i}");
            // The bottom bin has an automatically created lower divider of minus
            // infinity.
            let expected = if i == 0 {
                f64::NEG_INFINITY
            } else {
                dividers[i - 1]
            };
            assert_eq!(bin.lower_divider(), expected, "divider of bin {i}");
            total += count;
        }
        assert_eq!(normalizer.total(), total);
    }

    struct Fixture {
        dir: ScopedTempDir,
        queue: TaskQueue,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                dir: ScopedTempDir::new(),
                queue: TaskQueue::default(),
            }
        }

        fn path(&self) -> PathBuf {
            self.dir.path().join("proto")
        }

        fn get_proto(&self) -> Proto {
            PersistentProto::new(&self.queue, self.path(), TimeDelta::ZERO, recorder())
        }

        fn testing_params(bins: i32) -> Params {
            Params {
                version: 3,
                max_bins: bins,
            }
        }

        fn read_from_disk(&self) -> ScoreNormalizerProto {
            let bytes = fs::read(self.path()).expect("the proto is on disk");
            ScoreNormalizerProto::decode(&bytes).expect("the proto parses")
        }

        fn write_to_disk(&self, proto: &ScoreNormalizerProto) {
            fs::write(self.path(), proto.encode()).expect("the proto is written");
        }

        /// Writes a normalizer with `dividers` and `counts` to disk.
        fn write_bins_to_disk(&self, dividers: &[f64], counts: &[f64]) {
            assert_eq!(dividers.len() + 1, counts.len());
            let mut proto = ScoreNormalizerProto {
                model_version: Some(1),
                parameter_version: Some(Fixture::testing_params(4).version),
                ..ScoreNormalizerProto::default()
            };
            let mut normalizer = Normalizer::default();
            let mut total = 0.0;
            for (i, count) in counts.iter().enumerate() {
                let mut bin = Bin::default();
                // The bottom bin has an automatically created lower divider of
                // minus infinity.
                bin.set_lower_divider(if i == 0 {
                    f64::NEG_INFINITY
                } else {
                    dividers[i - 1]
                });
                bin.set_count(*count);
                normalizer.bins.push(bin);
                total += count;
            }
            normalizer.set_total(total);
            proto.normalizers.insert("testing".to_string(), normalizer);
            self.write_to_disk(&proto);
        }

        fn wait(&self, normalizer: &ScoreNormalizer) {
            wait_for(&self.queue, &normalizer.proto);
        }
    }

    /// `get_proto()` of the C++ test: a copy of the message.
    fn snapshot(normalizer: &ScoreNormalizer) -> ScoreNormalizerProto {
        normalizer
            .proto
            .with_value(|proto| proto.cloned().unwrap_or_default())
    }

    #[test]
    fn initialize() {
        let fixture = Fixture::new();
        let normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
    }

    #[test]
    fn state_cleared_on_version_change() {
        let fixture = Fixture::new();
        let proto = ScoreNormalizerProto {
            parameter_version: Some(1),
            ..ScoreNormalizerProto::default()
        };
        fixture.write_to_disk(&proto);
        let normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        assert_eq!(snapshot(&normalizer).parameter_version(), 3);
        // The C++ test has a note that the reset state is not checked in the proto.
        // The parameter version is the check that is made here.
    }

    #[test]
    fn populate_bins() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        normalizer.update("testing", 1.0);
        normalizer.update("testing", 2.0);
        normalizer.update("testing", 3.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[0.0, 1.0, 1.0, 1.0],
        );
    }

    #[test]
    fn bin_updates_written_to_disk() {
        let fixture = Fixture::new();
        {
            let mut normalizer =
                ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
            fixture.wait(&normalizer);
            normalizer.update("testing", 1.0);
            normalizer.update("testing", 2.0);
            normalizer.update("testing", 3.0);
            fixture.wait(&normalizer);
        }
        let proto = fixture.read_from_disk();
        expect_bins_equal(&proto, &[1.0, 2.0, 3.0], &[0.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn add_scores_without_splitting() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        normalizer.update("testing", 1.0);
        normalizer.update("testing", 2.0);
        normalizer.update("testing", 3.0);
        // Maximum entropy.
        normalizer.update("testing", 0.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[1.0, 1.0, 1.0, 1.0],
        );
        // These three are balanced. A split and merge could reach equal entropy,
        // but not improve it, so nothing changes.
        normalizer.update("testing", -100.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 1.0, 1.0, 1.0],
        );
        normalizer.update("testing", 1.2);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 2.0, 1.0, 1.0],
        );
        normalizer.update("testing", 2.3);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 2.0, 2.0, 1.0],
        );
        // Back to maximum entropy.
        normalizer.update("testing", 400.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 2.0, 2.0, 2.0],
        );
        // Any split is lower entropy.
        normalizer.update("testing", 2.5);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 2.0, 3.0, 2.0],
        );
        // Back to balance.
        normalizer.update("testing", 2.1);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[2.0, 2.0, 4.0, 2.0],
        );
    }

    #[test]
    fn small_lefthanded_split_merge() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        // Set up some bins.
        for score in [1.0, 2.0, 3.0, 0.0, 1.0] {
            normalizer.update("testing", score);
        }
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[1.0, 2.0, 1.0, 1.0],
        );
        // This splits and merges into:
        //     1     1     2
        // 1.0 | 1.5 | 1.5 | 2.0
        normalizer.update("testing", 1.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 1.0, 2.0],
            &[1.0, 1.5, 1.5, 2.0],
        );
    }

    #[test]
    fn large_lefthanded_split_merge() {
        let fixture = Fixture::new();
        let params = Fixture::testing_params(5);
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), params);
        fixture.wait(&normalizer);
        // Set up some bins.
        for score in [1.0, 2.0, 3.0, 4.0, 0.0, 0.0, 1.0, 2.0, 3.0] {
            normalizer.update("testing", score);
        }
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0, 4.0],
            &[2.0, 2.0, 2.0, 2.0, 1.0],
        );
        // This splits and merges into:
        //     0     1     2     3
        // 1.5 | 1.5 | 2.0 | 2.0 | 3.0
        normalizer.update("testing", 0.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[0.0, 1.0, 2.0, 3.0],
            &[1.5, 1.5, 2.0, 2.0, 3.0],
        );
    }

    #[test]
    fn small_righthanded_split_merge() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        // Set up some bins.
        for score in [1.0, 2.0, 3.0, 0.0, 2.0] {
            normalizer.update("testing", score);
        }
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[1.0, 1.0, 2.0, 1.0],
        );
        // This splits and merges into:
        //     2     3     3
        // 1.0 | 1.5 | 1.5 | 2.0
        normalizer.update("testing", 2.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[2.0, 2.0, 3.0],
            &[2.0, 1.5, 1.5, 1.0],
        );
    }

    #[test]
    fn large_righthanded_split_merge() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
        fixture.wait(&normalizer);
        // Set up some bins.
        for score in [1.0, 2.0, 3.0, 4.0, 0.0, 1.0, 2.0, 3.0, 4.0] {
            normalizer.update("testing", score);
        }
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0, 4.0],
            &[1.0, 2.0, 2.0, 2.0, 2.0],
        );
        // This splits and merges into:
        //     2     3     4     5
        // 3.0 | 2.0 | 2.0 | 1.5 | 1.5
        normalizer.update("testing", 5.0);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[2.0, 3.0, 4.0, 5.0],
            &[3.0, 2.0, 2.0, 1.5, 1.5],
        );
    }

    #[test]
    fn normalize_special_cases() {
        {
            // A normalizer that is not read yet.
            let fixture = Fixture::new();
            let normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
            assert_float_eq(normalizer.normalize("testing", 1.0), K_DEFAULT_SCORE);
        }
        {
            // An empty normalizer.
            let fixture = Fixture::new();
            let normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
            fixture.wait(&normalizer);
            assert_float_eq(normalizer.normalize("testing", 1.0), K_DEFAULT_SCORE);
        }
        {
            // A normalizer with two bins.
            let fixture = Fixture::new();
            let mut normalizer =
                ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
            fixture.wait(&normalizer);
            normalizer.update("testing", 1.0);
            assert_float_eq(normalizer.normalize("testing", 1.0), K_DEFAULT_SCORE);
        }
    }

    #[test]
    fn normalize_edge_bins() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
        fixture.wait(&normalizer);
        // The bin dividers are: minus infinity, 2, 3, 4, 5.
        for score in [1.0, 2.0, 3.0, 4.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0] {
            normalizer.update("testing", score);
        }
        // Very close to the right boundary of the leftmost bin.
        assert!((normalizer.normalize("testing", 2.0) - (0.2 - 1.0e-5)).abs() <= 1.0e-3);
        // Partway into the leftmost bin, the offset is 2/3.
        assert_float_eq(normalizer.normalize("testing", 1.5), 2.0 / 15.0);
        // Far into the leftmost bin, the score tends to 0.
        assert!(normalizer.normalize("testing", -10000.0).abs() <= 1.0e-3);
        // Exactly on the left boundary of the rightmost bin.
        assert_float_eq(normalizer.normalize("testing", 5.0), 0.8);
        // Partway into the rightmost bin, the offset is 2/3.
        assert_float_eq(normalizer.normalize("testing", 5.5), 13.0 / 15.0);
        // Far into the rightmost bin, the score tends to 1.
        assert!((normalizer.normalize("testing", 10000.0) - 1.0).abs() <= 1.0e-3);
    }

    #[test]
    fn normalize_middle_bins() {
        let fixture = Fixture::new();
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(5));
        fixture.wait(&normalizer);
        // The bin dividers are: minus infinity, 2, 3, 4, 5.
        for score in [1.0, 2.0, 3.0, 4.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0] {
            normalizer.update("testing", score);
        }
        // Halfway through the second bin: the bin index is 1 and the offset is 0.5,
        // so the score is (1 + 0.5) / 5.
        assert_float_eq(normalizer.normalize("testing", 2.5), 0.3);
        // Partway through the fourth bin: the bin index is 3 and the offset is 1/3,
        // so the score is (3 + 1/3) / 5.
        assert_float_eq(normalizer.normalize("testing", 4.0 + 1.0 / 3.0), 2.0 / 3.0);
    }

    #[test]
    fn written_bins_are_read_back_as_a_normalizer() {
        // The fixture writes a normalizer to disk. It is read back by the
        // normalizer, which keeps its bins.
        let fixture = Fixture::new();
        fixture.write_bins_to_disk(&[1.0, 2.0, 3.0], &[0.0, 1.0, 1.0, 1.0]);
        let mut normalizer = ScoreNormalizer::new(fixture.get_proto(), Fixture::testing_params(4));
        fixture.wait(&normalizer);
        expect_bins_equal(
            &snapshot(&normalizer),
            &[1.0, 2.0, 3.0],
            &[0.0, 1.0, 1.0, 1.0],
        );
        normalizer.update("testing", 2.5);
        fixture.wait(&normalizer);
    }
}
