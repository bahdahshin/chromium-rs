// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/util/mrfu_cache.{h,cc}`.
//!
//! The scores are kept in a `PersistentProto`, which the caller makes. The
//! message `MrfuCacheProto` is written by hand from `mrfu_cache.proto`, with the
//! same wire format as the generated C++ class.
//!
//! The C++ `QueueWrite` calls made by `Decay` are made by the caller here, after
//! the change. `QueueWrite` does nothing while a write is queued, so the file is
//! the same.
//!
//! In C++, `Delete()` and `GetNormalized()` read a total and call `Get()` in one
//! expression, and the order of those reads is unspecified. The port calls
//! `Get()` first.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use ash_public_s4::persistent_proto::{PersistentMessage, PersistentProto};
use chromium_proto::wire::{self, Message};

/// `kVersion` of the cache.
const K_VERSION: i32 = 2;

/// `MrfuCacheProto::Score`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    pub score: Option<f32>,
    pub last_update_count: Option<i64>,
    pub unknown_fields: Vec<u8>,
}

impl Score {
    /// `score()`: 0 if not set.
    pub fn score(&self) -> f32 {
        self.score.unwrap_or(0.0)
    }

    /// `set_score()`.
    pub fn set_score(&mut self, score: f32) {
        self.score = Some(score);
    }

    /// `last_update_count()`: 0 if not set.
    pub fn last_update_count(&self) -> i64 {
        self.last_update_count.unwrap_or(0)
    }

    /// `set_last_update_count()`.
    pub fn set_last_update_count(&mut self, count: i64) {
        self.last_update_count = Some(count);
    }
}

impl Message for Score {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Float>(&mut self.score, 1, wire, r, &mut self.unknown_fields)
            }
            2 => wire::get_opt::<wire::Int64>(
                &mut self.last_update_count,
                2,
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
        wire::put_opt::<wire::Float>(w, 1, &self.score);
        wire::put_opt::<wire::Int64>(w, 2, &self.last_update_count);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<Score> = LazyLock::new(<Score as Default>::default);
        &DEFAULT
    }
}

/// `MrfuCacheProto`, from `mrfu_cache.proto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MrfuCacheProto {
    /// Versioning information that can be used to discard or migrate on-disk
    /// state if an incompatible change is made to the algorithm.
    pub version: Option<i32>,
    pub items: BTreeMap<String, Score>,
    /// The total number of updates by the cache.
    pub update_count: Option<i64>,
    /// The sum of all scores in `items`.
    pub total_score: Option<f32>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl MrfuCacheProto {
    /// `has_version()`.
    pub fn has_version(&self) -> bool {
        self.version.is_some()
    }

    /// `version()`: 0 if not set.
    pub fn version(&self) -> i32 {
        self.version.unwrap_or(0)
    }

    /// `update_count()`: 0 if not set.
    pub fn update_count(&self) -> i64 {
        self.update_count.unwrap_or(0)
    }

    /// `total_score()`: 0 if not set.
    pub fn total_score(&self) -> f32 {
        self.total_score.unwrap_or(0.0)
    }
}

impl Message for MrfuCacheProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Int32>(
                &mut self.version,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_map::<wire::Str, wire::Msg<Score>>(
                &mut self.items,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Int64>(
                &mut self.update_count,
                3,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            4 => wire::get_opt::<wire::Float>(
                &mut self.total_score,
                4,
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
        wire::put_opt::<wire::Int32>(w, 1, &self.version);
        wire::put_map::<wire::Str, wire::Msg<Score>>(w, 2, &self.items);
        wire::put_opt::<wire::Int64>(w, 3, &self.update_count);
        wire::put_opt::<wire::Float>(w, 4, &self.total_score);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<MrfuCacheProto> =
            LazyLock::new(<MrfuCacheProto as Default>::default);
        &DEFAULT
    }
}

impl PersistentMessage for MrfuCacheProto {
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

/// `MrfuCache::Params`: the user-settable parameters. The defaults are
/// reasonable, but should be customized per use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// How many uses of other items before a score decays by half.
    pub half_life: f32,
    /// How many consecutive uses of an item it takes to reach a score of 0.8.
    pub boost_factor: f32,
    /// A soft limit on the number of items stored.
    pub max_items: usize,
    /// Items below `min_score` may be deleted.
    pub min_score: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            half_life: 10.0,
            boost_factor: 5.0,
            max_items: 50,
            min_score: 0.01,
        }
    }
}

/// `MrfuCache::Items`: items and their scores, in no particular order.
pub type Items = Vec<(String, f32)>;

/// `MrfuCache::Proto`: `ash::PersistentProto<MrfuCacheProto>`.
pub type Proto = PersistentProto<MrfuCacheProto>;

/// `ApproximateBoostCoefficient`: the boost that gives a score of 0.8 after
/// `boost_factor` uses, found by bisection.
fn approximate_boost_coefficient(decay_coefficient: f32, boost_factor: f32) -> f32 {
    let d = decay_coefficient;
    let n = boost_factor;
    let target = 0.8f32;
    let mut k_min = 0.0f32;
    let mut k_max = 1.0f32;
    for _ in 0..10 {
        let k = (k_min + k_max) / 2.0;
        let value = k * (1.0 - d.powf(n) * (1.0 - k).powf(n)) / (1.0 + d * k - d);
        if value < target {
            k_min = k;
        } else {
            k_max = k;
        }
    }
    (k_min + k_max) / 2.0
}

/// `Decay`: brings `score` up to `update_count`. Returns whether it changed.
/// The change to the total is made in `total_score`.
fn decay(
    score: &mut Score,
    update_count: i64,
    total_score: &mut f32,
    decay_coefficient: f32,
) -> bool {
    let count_delta = update_count - score.last_update_count();
    if count_delta <= 0 {
        return false;
    }
    // `std::pow(float, int64_t)` computes in double, and converts to float.
    let decay = (f64::from(decay_coefficient).powf(count_delta as f64)) as f32;
    *total_score += (decay - 1.0) * score.score();
    score.set_score(score.score() * decay);
    score.set_last_update_count(update_count);
    true
}

/// `MrfuCache`: a cache of items that keeps a score for each one. The score
/// goes up when an item is used, and decays as other items are used.
pub struct MrfuCache {
    proto: Arc<Proto>,
    decay_coeff: f32,
    boost_coeff: f32,
    max_items: usize,
    min_score: f32,
}

impl MrfuCache {
    /// `MrfuCache(Proto proto, const Params& params)`.
    pub fn new(proto: Proto, params: Params) -> Self {
        let proto = Arc::new(proto);
        // The callback must not keep the proto alive, as the proto keeps the
        // callback until it runs.
        let weak = Arc::downgrade(&proto);
        proto.register_on_init(move || {
            if let Some(proto) = weak.upgrade() {
                on_proto_init(&proto);
            }
        });
        proto.init();

        // See the header for the explanation.
        let decay_coeff = (0.5f32.ln() / params.half_life).exp();
        let boost_coeff = approximate_boost_coefficient(decay_coeff, params.boost_factor);
        Self {
            proto,
            decay_coeff,
            boost_coeff,
            max_items: params.max_items,
            min_score: params.min_score,
        }
    }

    /// `Sort()`: sorts `items` from high to low by score.
    pub fn sort(items: &mut Items) {
        items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    }

    /// `Use()`: records the use of `item`. Its score goes up, and the other
    /// scores decay. Does nothing before the cache is read.
    pub fn use_item(&mut self, item: &str) {
        if !self.proto.initialized() {
            return;
        }
        let decay_coeff = self.decay_coeff;
        let boost_coeff = self.boost_coeff;
        let max_items = self.max_items;
        let min_score = self.min_score;
        self.proto.with_mut(|proto| {
            // The order of these three steps is important: first move the count
            // forward one step, then decay the score, then add the boost for the
            // current use.
            let update_count = proto.update_count() + 1;
            proto.update_count = Some(update_count);

            let MrfuCacheProto {
                items, total_score, ..
            } = &mut *proto;
            let total = total_score.get_or_insert(0.0);
            let score = items.entry(item.to_string()).or_default();
            decay(score, update_count, total, decay_coeff);
            let boost = boost_coeff * (1.0 - score.score());
            score.set_score(score.score() + boost);
            *total += boost;

            maybe_cleanup(proto, max_items, min_score, decay_coeff);
        });
        self.proto.queue_write();
    }

    /// `Get()`: the score of `item`, after decay. 0 if the item is not there.
    pub fn get(&mut self, item: &str) -> f32 {
        if !self.proto.initialized() {
            return 0.0;
        }
        let decay_coeff = self.decay_coeff;
        let (score, changed) = self.proto.with_mut(|proto| {
            let update_count = proto.update_count();
            let MrfuCacheProto {
                items, total_score, ..
            } = &mut *proto;
            let total = total_score.get_or_insert(0.0);
            match items.get_mut(item) {
                // The score may not be current, so decay it if needed.
                Some(score) => {
                    let changed = decay(score, update_count, total, decay_coeff);
                    (score.score(), changed)
                }
                None => (0.0, false),
            }
        });
        if changed {
            self.proto.queue_write();
        }
        score
    }

    /// `GetNormalized()`: the score of `item` divided by the sum of all scores.
    pub fn get_normalized(&mut self, item: &str) -> f32 {
        if !self.proto.initialized() || self.total_score() == 0.0 {
            return 0.0;
        }
        let score = self.get(item);
        score / self.total_score()
    }

    /// `GetAll()`: every item in the cache and its score, after decay.
    pub fn get_all(&mut self) -> Items {
        if !self.proto.initialized() {
            return Vec::new();
        }
        let decay_coeff = self.decay_coeff;
        let (results, changed) = self.proto.with_mut(|proto| {
            let update_count = proto.update_count();
            let MrfuCacheProto {
                items, total_score, ..
            } = &mut *proto;
            let total = total_score.get_or_insert(0.0);
            let mut changed = false;
            let mut results = Vec::with_capacity(items.len());
            for (key, score) in items.iter_mut() {
                changed |= decay(score, update_count, total, decay_coeff);
                results.push((key.clone(), score.score()));
            }
            (results, changed)
        });
        if changed {
            self.proto.queue_write();
        }
        results
    }

    /// `GetAllNormalized()`: every item and its score, divided by the sum of all
    /// scores.
    pub fn get_all_normalized(&mut self) -> Items {
        if !self.proto.initialized() || self.total_score() == 0.0 {
            return Vec::new();
        }
        let mut results = self.get_all();
        let total = self.total_score();
        for (_, score) in results.iter_mut() {
            *score /= total;
        }
        results
    }

    /// `Delete()`: removes `item`. This is best-effort: if the proto is not read
    /// yet, nothing is deleted.
    pub fn delete(&mut self, item: &str) {
        if !self.proto.initialized() {
            return;
        }
        let score = self.get(item);
        self.proto.with_mut(|proto| {
            let total = proto.total_score();
            proto.total_score = Some(total - score);
            proto.items.remove(item);
        });
        self.proto.queue_write();
    }

    /// `ResetWithItems()`: clears the cache and fills it with `items`.
    ///
    /// # Panics
    ///
    /// Panics if the cache is not read yet (`CHECK`).
    pub fn reset_with_items(&mut self, items: &Items) {
        assert!(self.proto.initialized(), "the cache is not read yet");
        self.proto.with_mut(|proto| {
            // `Clear()` also clears the version, as in C++.
            *proto = MrfuCacheProto::default();
            proto.update_count = Some(0);
            let mut total_score = 0.0f32;
            for (key, value) in items {
                let mut score = Score::default();
                score.set_score(*value);
                score.set_last_update_count(0);
                // As `insert` of the C++ map, the first score of a key is kept.
                proto.items.entry(key.clone()).or_insert(score);
                total_score += value;
            }
            proto.total_score = Some(total_score);
        });
        self.proto.queue_write();
    }

    /// `initialized()`: whether the cache has finished reading from disk.
    pub fn initialized(&self) -> bool {
        self.proto.initialized()
    }

    /// `size()`: the number of items. 0 if the cache has not finished reading.
    pub fn size(&self) -> usize {
        if !self.initialized() {
            return 0;
        }
        self.proto
            .with_value(|proto| proto.map_or(0, |p| p.items.len()))
    }

    /// `empty()`: whether the cache has no items. True if it has not finished
    /// reading.
    pub fn empty(&self) -> bool {
        self.size() == 0
    }

    /// The total of all scores, as stored. 0 if the cache has not been read.
    fn total_score(&self) -> f32 {
        self.proto
            .with_value(|proto| proto.map_or(0.0, |p| p.total_score()))
    }
}

/// `MaybeCleanup`: when there are at least twice `max_items` items, keeps the
/// highest `max_items` items whose scores are above `min_score`.
fn maybe_cleanup(proto: &mut MrfuCacheProto, max_items: usize, min_score: f32, decay_coeff: f32) {
    if proto.items.len() < max_items.saturating_mul(2) {
        return;
    }
    let update_count = proto.update_count();
    let MrfuCacheProto {
        items, total_score, ..
    } = &mut *proto;
    let total = total_score.get_or_insert(0.0);

    // Bring every score up to date, and keep those over the threshold.
    let mut kept_items: Vec<(String, Score)> = Vec::new();
    for (key, score) in items.iter_mut() {
        decay(score, update_count, total, decay_coeff);
        if score.score() > min_score {
            kept_items.push((key.clone(), score.clone()));
        }
    }

    // Sort them from high to low by score.
    kept_items.sort_by(|a, b| {
        b.1.score()
            .partial_cmp(&a.1.score())
            .unwrap_or(Ordering::Equal)
    });

    // Clear the items and insert at most `max_items` of them again.
    let mut new_total = 0.0f32;
    items.clear();
    for (key, score) in kept_items.into_iter().take(max_items) {
        new_total += score.score();
        items.insert(key, score);
    }
    *total_score = Some(new_total);
}

/// `OnProtoInit`: starts the cache again if the version is not the one of this
/// cache.
fn on_proto_init(proto: &Proto) {
    let needs_purge = proto.with_value(|value| match value {
        Some(value) => !value.has_version() || value.version() != K_VERSION,
        None => true,
    });
    if needs_purge {
        proto.purge();
    }
    proto.with_mut(|value| value.version = Some(K_VERSION));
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

    const EPS: f32 = 1e-3;

    fn recorder() -> HistogramRecorder {
        Arc::new(|_: &str, _: i64| {})
    }

    fn assert_float_near(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not near {expected}"
        );
    }

    /// `FloatEq` for these tests: exact equality of the two values.
    fn assert_float_eq(actual: f32, expected: f32) {
        assert_eq!(actual, expected);
    }

    fn pairs(items: &[(&str, f32)]) -> Items {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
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

        fn testing_params(half_life: f32, boost_factor: f32) -> Params {
            Params {
                half_life,
                boost_factor,
                max_items: 3,
                min_score: 0.01,
            }
        }

        fn read_from_disk(&self) -> MrfuCacheProto {
            let bytes = fs::read(self.path()).expect("the proto is on disk");
            MrfuCacheProto::decode(&bytes).expect("the proto parses")
        }

        fn write_to_disk(&self, proto: &MrfuCacheProto) {
            fs::write(self.path(), proto.encode()).expect("the proto is written");
        }

        fn wait(&self, cache: &MrfuCache) {
            wait_for(&self.queue, &cache.proto);
        }
    }

    #[test]
    fn unused_item_has_score_zero() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        assert_float_eq(cache.get("A"), 0.0);
    }

    #[test]
    fn check_initialize_empty_and_size() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        assert!(!cache.initialized());
        assert_eq!(cache.size(), 0);
        assert!(cache.empty());
        fixture.wait(&cache);
        assert!(cache.initialized());
        assert_eq!(cache.size(), 0);
        assert!(cache.empty());
        cache.use_item("A");
        assert_eq!(cache.size(), 1);
        assert!(!cache.empty());
    }

    #[test]
    fn use_and_get_one_item() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        // The boost factor is 5, so it takes 5 consecutive uses for "A" to reach a
        // score of approximately 0.8.
        for _ in 0..5 {
            cache.use_item("A");
        }
        assert_float_near(cache.get("A"), 0.8, EPS);
    }

    #[test]
    fn use_and_decay_item() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        // Use "A" once and record the score.
        cache.use_item("A");
        let score = cache.get("A");
        // Use "B" ten times. The half life is 10, so the score of "A" halves.
        for _ in 0..10 {
            cache.use_item("B");
        }
        assert_float_near(cache.get("A"), score / 2.0, EPS);
    }

    #[test]
    fn get_normalized() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        assert_float_eq(cache.get_normalized("A"), 0.0);
        for item in ["A", "B", "A", "A", "B", "C"] {
            cache.use_item(item);
        }
        let a = cache.get("A");
        let b = cache.get("B");
        let c = cache.get("C");
        let total = a + b + c;
        assert_float_near(cache.get_normalized("A"), a / total, EPS);
        assert_float_near(cache.get_normalized("B"), b / total, EPS);
        assert_float_near(cache.get_normalized("C"), c / total, EPS);
    }

    #[test]
    fn get_all() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(1.0, 1.0));
        assert!(cache.get_all().is_empty());
        fixture.wait(&cache);
        assert!(cache.get_all().is_empty());
        for item in ["A", "B", "C"] {
            cache.use_item(item);
        }
        // These are hand-calculated scores.
        let mut all = cache.get_all();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].0, "A");
        assert_float_near(all[0].1, 0.2, EPS);
        assert_eq!(all[1].0, "B");
        assert_float_near(all[1].1, 0.4, EPS);
        assert_eq!(all[2].0, "C");
        assert_float_near(all[2].1, 0.8, EPS);
    }

    #[test]
    fn get_all_normalized() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(1.0, 1.0));
        assert!(cache.get_all().is_empty());
        fixture.wait(&cache);
        assert!(cache.get_all().is_empty());
        for item in ["A", "B", "C"] {
            cache.use_item(item);
        }
        // These are hand-calculated scores.
        let total = 0.1666 + 0.333 + 0.666;
        let mut all = cache.get_all_normalized();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(all.len(), 3);
        assert_float_near(all[0].1, 0.166 / total, EPS);
        assert_float_near(all[1].1, 0.333 / total, EPS);
        assert_float_near(all[2].1, 0.666 / total, EPS);
    }

    #[test]
    fn correct_boost_coeff_approximation() {
        // A hand-optimized solution to the boost coefficient equation, accurate to
        // 3 decimal places. It uses a half life of 10 (a decay of about 0.933033)
        // and a boost rate of 5.
        let expected = 0.333f32;
        let fixture = Fixture::new();
        let cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        assert!((cache.boost_coeff - expected).abs() <= 0.001);
    }

    #[test]
    fn get_and_use_before_init_complete() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        // Get calls return the default values, because init is not complete.
        assert_float_eq(cache.get("A"), 0.0);
        assert_float_eq(cache.get_normalized("A"), 0.0);
        // The proto has not finished reading, so this use is ignored.
        cache.use_item("A");
        fixture.wait(&cache);
        // The default values are still returned, as the use was ignored.
        assert_float_eq(cache.get("A"), 0.0);
        assert_float_eq(cache.get_normalized("A"), 0.0);
    }

    #[test]
    fn cleanup_on_too_many_items() {
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        for item in ["A", "B", "C", "D", "E", "F"] {
            cache.use_item(item);
        }
        // Only D, E and F, the three highest scores, are kept.
        let a = cache.get("A");
        let b = cache.get("B");
        let c = cache.get("C");
        let d = cache.get("D");
        let e = cache.get("E");
        let f = cache.get("F");
        assert!(f > e);
        assert!(e > d);
        assert!(d > c);
        assert_float_eq(c, 0.0);
        assert_float_eq(b, 0.0);
        assert_float_eq(a, 0.0);
        // Only three items are on disk.
        fixture.wait(&cache);
        let proto = fixture.read_from_disk();
        assert_eq!(proto.items.len(), 3);
        // The total reflects the three items that are left.
        assert_float_near(proto.total_score(), d + e + f, EPS);
    }

    #[test]
    fn write_to_disk() {
        // Use some items and record the scores. Wait, so that they are written.
        let fixture = Fixture::new();
        let (a_score, b_score);
        {
            let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
            fixture.wait(&cache);
            cache.use_item("A");
            cache.use_item("B");
            a_score = cache.get("A");
            b_score = cache.get("B");
            fixture.wait(&cache);
        }
        // The details of writing are tested by PersistentProto, so only the items
        // and their scores are checked here.
        let proto = fixture.read_from_disk();
        assert_eq!(proto.items.len(), 2);
        assert_float_eq(proto.items["A"].score(), a_score);
        assert_float_eq(proto.items["B"].score(), b_score);
    }

    #[test]
    fn read_from_disk() {
        // Write a proto with two scores to disk.
        let fixture = Fixture::new();
        let mut proto = MrfuCacheProto {
            version: Some(2),
            update_count: Some(10),
            ..MrfuCacheProto::default()
        };
        let mut score = Score::default();
        score.set_score(0.5);
        score.set_last_update_count(10);
        proto.items.insert("A".to_string(), score.clone());
        score.set_score(0.6);
        score.set_last_update_count(10);
        proto.items.insert("B".to_string(), score);
        fixture.write_to_disk(&proto);

        // Then read it, and check the scores.
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        assert_float_eq(cache.get("A"), 0.5);
        assert_float_eq(cache.get("B"), 0.6);
    }

    #[test]
    fn sort() {
        let mut items = pairs(&[("A", 0.5), ("B", 0.3), ("C", 0.4)]);
        MrfuCache::sort(&mut items);
        assert_eq!(items, pairs(&[("A", 0.5), ("C", 0.4), ("B", 0.3)]));
    }

    #[test]
    fn reset_with_items() {
        let fixture = Fixture::new();
        {
            let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
            fixture.wait(&cache);
            cache.use_item("A");
            cache.reset_with_items(&pairs(&[("B", 0.5), ("C", 0.6)]));
            let mut all = cache.get_all();
            all.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(all, pairs(&[("B", 0.5), ("C", 0.6)]));
            fixture.wait(&cache);
        }
        // The cache wrote the reset to disk, with the update count and the total.
        let proto = fixture.read_from_disk();
        assert_eq!(proto.items.len(), 2);
        assert_eq!(proto.update_count(), 0);
        assert_float_near(proto.total_score(), 1.1, EPS);
    }

    #[test]
    fn reset_with_items_keeps_first_score_of_duplicate_key() {
        // The C++ map `insert` keeps the first value of a key. The total still
        // counts every item.
        let fixture = Fixture::new();
        let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
        fixture.wait(&cache);
        cache.reset_with_items(&pairs(&[("A", 0.1), ("A", 0.2)]));
        assert_float_eq(cache.get("A"), 0.1);
        assert_eq!(cache.size(), 1);
        fixture.wait(&cache);
        let proto = fixture.read_from_disk();
        assert_eq!(proto.items.len(), 1);
        assert_float_near(proto.total_score(), 0.3, EPS);
    }

    #[test]
    fn delete() {
        let fixture = Fixture::new();
        {
            let mut cache = MrfuCache::new(fixture.get_proto(), Fixture::testing_params(10.0, 5.0));
            fixture.wait(&cache);
            cache.reset_with_items(&pairs(&[("A", 0.1), ("B", 0.2)]));
            cache.delete("A");
            assert_eq!(cache.get_all(), pairs(&[("B", 0.2)]));
            fixture.wait(&cache);
        }
        // The cache wrote the delete to disk, with the total.
        let proto = fixture.read_from_disk();
        assert_eq!(proto.items.len(), 1);
        assert_float_near(proto.total_score(), 0.2, EPS);
    }
}
