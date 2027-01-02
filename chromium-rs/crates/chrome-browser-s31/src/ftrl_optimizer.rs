// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/util/ftrl_optimizer.{h,cc}`.
//!
//! The weights are kept in a `PersistentProto`, which the caller makes. The
//! message `FtrlOptimizerProto` is written by hand from `ftrl_optimizer.proto`,
//! with the same wire format as the generated C++ class.
//!
//! The C++ `PersistentProto` callback `OnProtoInit` has the optimizer as
//! `base::Unretained`. Here the callback holds a `Weak` to the proto, which the
//! optimizer owns through an `Arc`.
//!
//! `CHECK` in the constructor and in the functions that read the proto is an
//! `assert!`. Its failure is a panic, and the `# Panics` notes say which.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use ash_public_s4::persistent_proto::{PersistentMessage, PersistentProto};
use chromium_proto::wire::{self, Message};

/// `kVersion` of the optimizer.
const K_VERSION: i32 = 1;

/// `FtrlOptimizerProto`, from `ftrl_optimizer.proto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FtrlOptimizerProto {
    /// Versioning information that can be used to discard or migrate on-disk
    /// state if an incompatible change is made to the algorithm.
    pub version: Option<i32>,
    /// The weight for each expert in the optimizer.
    pub weights: Vec<f64>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl FtrlOptimizerProto {
    /// `has_version()`.
    pub fn has_version(&self) -> bool {
        self.version.is_some()
    }

    /// `version()`: 0 if not set.
    pub fn version(&self) -> i32 {
        self.version.unwrap_or(0)
    }
}

impl Message for FtrlOptimizerProto {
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
            2 => wire::get_rep::<wire::Double>(
                &mut self.weights,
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
        wire::put_opt::<wire::Int32>(w, 1, &self.version);
        wire::put_rep::<wire::Double>(w, 2, &self.weights);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<FtrlOptimizerProto> =
            LazyLock::new(<FtrlOptimizerProto as Default>::default);
        &DEFAULT
    }
}

impl PersistentMessage for FtrlOptimizerProto {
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

/// `FtrlOptimizer::Params`: the user-settable parameters. The defaults should be
/// customized as needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub alpha: f64,
    pub gamma: f64,
    pub num_experts: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            alpha: 0.1,
            gamma: 0.1,
            num_experts: 0,
        }
    }
}

/// `FtrlOptimizer::Proto`: `ash::PersistentProto<FtrlOptimizerProto>`.
pub type Proto = PersistentProto<FtrlOptimizerProto>;

/// `Total`: the sum of `values`, in order.
fn total(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |sum, value| sum + value)
}

/// `Normalize`: divides each value by the total, unless the total is zero.
fn normalize(values: &mut [f64]) {
    let sum = total(values);
    if sum == 0.0 {
        return;
    }
    for value in values.iter_mut() {
        *value /= sum;
    }
}

/// `FtrlOptimizer`: follow-the-regularized-leader weights for a set of experts
/// that score the same items.
pub struct FtrlOptimizer {
    params: Params,
    /// For each item, the score of each expert, in the order of the experts.
    last_expert_scores: BTreeMap<String, Vec<f64>>,
    proto: Arc<Proto>,
}

impl FtrlOptimizer {
    /// `FtrlOptimizer(Proto proto, const Params& params)`.
    ///
    /// # Panics
    ///
    /// Panics if `alpha` is not positive, `gamma` is not in `[0, 1]`, or there
    /// are no experts (`CHECK`).
    pub fn new(proto: Proto, params: Params) -> Self {
        assert!(params.alpha > 0.0, "alpha must be positive");
        assert!(params.gamma >= 0.0, "gamma must not be negative");
        assert!(params.gamma <= 1.0, "gamma must not be more than 1");
        assert!(params.num_experts > 0, "there must be experts");

        let proto = Arc::new(proto);
        // The callback must not keep the proto alive, as the proto keeps the
        // callback until it runs.
        let weak = Arc::downgrade(&proto);
        let num_experts = params.num_experts;
        proto.register_on_init(move || {
            if let Some(proto) = weak.upgrade() {
                on_proto_init(&proto, num_experts);
            }
        });
        proto.init();

        Self {
            params,
            last_expert_scores: BTreeMap::new(),
            proto,
        }
    }

    /// `Clear()`: forgets the scores of the last `Score` call.
    pub fn clear(&mut self) {
        self.last_expert_scores.clear();
    }

    /// `Score()`: scores `items` with the weighted sum of the expert scores.
    /// `expert_scores` has one vector for each expert, as long as `items`.
    ///
    /// Returns zeros before the proto is read.
    ///
    /// # Panics
    ///
    /// Panics if there is not one vector per expert, if a vector is shorter
    /// than `items`, or if the weights do not have one entry per expert
    /// (`CHECK`).
    pub fn score(&mut self, items: Vec<String>, expert_scores: Vec<Vec<f64>>) -> Vec<f64> {
        let num_items = items.len();
        let num_experts = self.params.num_experts;
        let mut result = vec![0.0; num_items];
        if !self.proto.initialized() {
            return result;
        }
        let Some(weights) = self
            .proto
            .with_value(|proto| proto.map(|p| p.weights.clone()))
        else {
            return result;
        };
        assert_eq!(expert_scores.len(), num_experts, "one vector per expert");
        assert_eq!(weights.len(), num_experts, "one weight per expert");

        for (i, item) in items.into_iter().enumerate() {
            let mut scores = Vec::with_capacity(num_experts);
            for (j, weight) in weights.iter().enumerate() {
                let expert_score = expert_scores
                    .get(j)
                    .and_then(|scores| scores.get(i))
                    .copied()
                    .unwrap_or_else(|| panic!("expert {j} has no score for item {i}"));
                if let Some(result_i) = result.get_mut(i) {
                    *result_i += weight * expert_score;
                }
                scores.push(expert_score);
            }
            self.last_expert_scores.insert(item, scores);
        }
        result
    }

    /// `Train()`: updates the weights from the result that was picked. Does
    /// nothing if there was no `Score` call, or the proto is not read yet.
    ///
    /// # Panics
    ///
    /// Panics if the weights are not normalized after the update (`CHECK`).
    pub fn train(&mut self, item: &str) {
        // If `last_expert_scores` is empty, the experts had no chance to predict,
        // and we leave early. This happens when the proto is read after `Score`
        // but before `Train`.
        if !self.proto.initialized() || self.last_expert_scores.is_empty() {
            return;
        }
        let params = self.params;
        self.proto.with_mut(|proto| {
            // Compute the loss of each expert and update the weights.
            let weights = &mut proto.weights;
            let count = weights.len();
            for i in 0..count {
                let loss = self.loss(i, item);
                let fixed_share = params.gamma / count as f64;
                let weight_factor = (1.0 - params.gamma) * (-params.alpha * loss).exp();
                if let Some(weight) = weights.get_mut(i) {
                    *weight = fixed_share + weight_factor * *weight;
                }
            }
            // Renormalize the weights.
            normalize(weights);
            assert!(
                (total(weights) - 1.0).abs() <= 1.0e-5,
                "the weights are not normalized"
            );
        });
        self.proto.start_write();
    }

    /// `Loss()`: the rank of `item` among the items of `expert`, divided by the
    /// number of items. An item that was not scored has the score 0.
    fn loss(&self, expert: usize, item: &str) -> f64 {
        let num_experts = self.params.num_experts;
        let num_items = self.last_expert_scores.len();
        assert!(num_items > 0, "no scores to compare");
        assert!(expert < num_experts, "no such expert");

        // Find the score of the item that was launched.
        let mut score = 0.0;
        if let Some(scores) = self.last_expert_scores.get(item) {
            assert_eq!(scores.len(), num_experts, "one score per expert");
            score = scores.get(expert).copied().unwrap_or(0.0);
        }

        // Find the rank of the item: the number of items with a higher score.
        let mut rank = 0usize;
        for scores in self.last_expert_scores.values() {
            if scores.get(expert).copied().unwrap_or(0.0) > score {
                rank += 1;
            }
        }

        // The loss is linear in the rank. A loss of 1.0 means that the item was
        // not included at all.
        rank as f64 / num_items as f64
    }
}

/// `OnProtoInit`: starts the weights again if the version or the number of
/// experts is not the one of this optimizer.
fn on_proto_init(proto: &Proto, num_experts: usize) {
    let needs_purge = proto.with_value(|value| match value {
        Some(value) => {
            !value.has_version()
                || value.version() != K_VERSION
                || num_experts != value.weights.len()
        }
        None => true,
    });
    if needs_purge {
        proto.purge();
        proto.with_mut(|value| {
            value.version = Some(K_VERSION);
            for _ in 0..num_experts {
                value.weights.push(1.0 / num_experts as f64);
            }
        });
    }
    proto.with_value(|value| {
        if let Some(value) = value {
            assert!(
                (total(&value.weights) - 1.0).abs() <= 1.0e-5,
                "the weights are not normalized"
            );
        }
    });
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

    /// `DoubleEq` and `DoubleNear` for these tests.
    fn assert_near(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not near {expected}"
        );
    }

    fn recorder() -> HistogramRecorder {
        Arc::new(|_: &str, _: i64| {})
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

        fn testing_params(num_experts: usize) -> Params {
            Params {
                alpha: 1.0,
                gamma: 0.1,
                num_experts,
            }
        }

        fn read_from_disk(&self) -> FtrlOptimizerProto {
            let bytes = fs::read(self.path()).expect("the proto is on disk");
            FtrlOptimizerProto::decode(&bytes).expect("the proto parses")
        }

        fn write_to_disk(&self, proto: &FtrlOptimizerProto) {
            fs::write(self.path(), proto.encode()).expect("the proto is written");
        }

        fn write_weights_to_disk(&self, weights: &[f64]) {
            let proto = FtrlOptimizerProto {
                version: Some(1),
                weights: weights.to_vec(),
                unknown_fields: Vec::new(),
            };
            self.write_to_disk(&proto);
        }

        fn wait(&self, ftrl: &FtrlOptimizer) {
            wait_for(&self.queue, &ftrl.proto);
        }
    }

    #[test]
    fn smoke_test() {
        let fixture = Fixture::new();
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        ftrl.score(vec!["abcd".to_string()], vec![vec![0.1], vec![0.2]]);
        ftrl.train("abcd");
        fixture.wait(&ftrl);
        ftrl.score(vec!["abcd".to_string()], vec![vec![0.1], vec![0.2]]);
        ftrl.train("abcd");
    }

    #[test]
    fn score() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.3, 0.7]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        // Expected scores are 0.1*0.3 + 0.3*0.7 == 0.24 and 0.2*0.3 + 0.4*0.7 == 0.34.
        let result = ftrl.score(
            vec!["a".to_string(), "b".to_string()],
            vec![vec![0.1, 0.2], vec![0.3, 0.4]],
        );
        assert_eq!(result.len(), 2);
        assert_near(result[0], 0.24, 1e-12);
        assert_near(result[1], 0.34, 1e-12);
    }

    #[test]
    fn train() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.5, 0.5]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        ftrl.score(
            vec!["a".to_string(), "b".to_string()],
            vec![vec![0.2, 0.1], vec![0.1, 0.2]],
        );
        ftrl.train("a");
        fixture.wait(&ftrl);
        // Expert one predicted {a, b} and expert two predicted {b, a}. The scores
        // before normalization are 0.5 and 0.322939.
        let one_score = 0.5;
        let two_score = 0.322939;
        let total = one_score + two_score;
        let proto = fixture.read_from_disk();
        let eps = 1.0e-5;
        assert_near(proto.weights[0], one_score / total, eps);
        assert_near(proto.weights[1], two_score / total, eps);
    }

    #[test]
    fn train_several_times() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.5, 0.5]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        let items =
            || -> Vec<String> { ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect() };
        let scores = || vec![vec![1.0, 2.0, 3.0, 4.0], vec![4.0, 3.0, 2.0, 1.0]];

        // Several rounds of training where the first expert is correct.
        for _ in 0..10 {
            ftrl.score(items(), scores());
            ftrl.train("d");
        }
        fixture.wait(&ftrl);
        // The first expert should outweigh the second.
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] > 0.9);
        assert!(proto.weights[1] < 0.1);

        // Several rounds of training where the second expert is correct.
        for _ in 0..10 {
            ftrl.score(items(), scores());
            ftrl.train("a");
        }
        fixture.wait(&ftrl);
        // The second expert should have recovered and outweigh the first.
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] < 0.1);
        assert!(proto.weights[1] > 0.9);
    }

    #[test]
    fn train_with_multiple_providers_different_score() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.5, 0.5]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        // Train when the selected result has a higher score from the first expert.
        let items = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        ftrl.score(
            items,
            vec![vec![1.0, 2.0, 3.0, 4.0], vec![4.0, 3.0, 2.0, 1.0]],
        );
        ftrl.score(
            vec!["e".to_string(), "f".to_string()],
            vec![vec![1.0, 2.0], vec![5.0, 1.0]],
        );
        ftrl.train("d");
        fixture.wait(&ftrl);
        // The first expert should outweigh the second.
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] > 0.52);
        assert!(proto.weights[1] < 0.48);

        // Train when the selected result has a higher score from the second expert.
        ftrl.train("e");
        fixture.wait(&ftrl);
        // The second expert should outweigh the first.
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] < 0.49);
        assert!(proto.weights[1] > 0.51);
    }

    #[test]
    fn train_with_multiple_providers_override_score() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.5, 0.5]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        // Score twice with the same items. The second call overrides the first.
        let items =
            || -> Vec<String> { ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect() };
        ftrl.score(
            items(),
            vec![vec![1.0, 2.0, 3.0, 4.0], vec![4.0, 3.0, 2.0, 1.0]],
        );
        ftrl.score(
            items(),
            vec![vec![4.0, 3.0, 2.0, 1.0], vec![1.0, 2.0, 3.0, 4.0]],
        );
        ftrl.train("d");
        fixture.wait(&ftrl);
        // The second expert should outweigh the first.
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] < 0.35);
        assert!(proto.weights[1] > 0.65);
    }

    #[test]
    fn clear() {
        let fixture = Fixture::new();
        fixture.write_weights_to_disk(&[0.5, 0.5]);
        let mut ftrl = FtrlOptimizer::new(fixture.get_proto(), Fixture::testing_params(2));
        fixture.wait(&ftrl);
        let items =
            || -> Vec<String> { ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect() };
        let scores = || vec![vec![1.0, 2.0, 3.0, 4.0], vec![4.0, 3.0, 2.0, 1.0]];

        // Clear after Score. Train then has no effect on the weights.
        ftrl.score(items(), scores());
        ftrl.clear();
        ftrl.train("d");
        fixture.wait(&ftrl);
        // The weights do not change, since the last scores were cleared.
        let proto = fixture.read_from_disk();
        assert_eq!(proto.weights[0], 0.5);
        assert_eq!(proto.weights[1], 0.5);

        // Clear after training. The weights were trained normally.
        ftrl.score(items(), scores());
        ftrl.train("d");
        ftrl.clear();
        fixture.wait(&ftrl);
        let proto = fixture.read_from_disk();
        assert!(proto.weights[0] > 0.65);
        assert!(proto.weights[1] < 0.35);
    }
}
