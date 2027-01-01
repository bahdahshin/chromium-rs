// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/smart_dim/smart_dim_worker.{h,cc}`.
//!
//! The base of the workers that run the smart dim model. A worker holds the
//! connections to the ML service and the threshold of the model.
//!
//! Differences from the C++:
//! - The C++ class is abstract with protected members. Here the members are
//!   [`SmartDimWorkerBase`], and the two virtual getters are the trait
//!   [`SmartDimWorker`].
//! - The preprocessor config is the type parameter `P`: its proto
//!   `assist_ranker::ExamplePreprocessorConfig` is in no crate.
//! - `GetExecutor()` returns `None` when the executor has been reset, where C++
//!   returns an unbound `mojo::Remote`.
//! - `DVLOG` is not ported. The `FlatBufferModelSpec` alias of the C++ .cc file
//!   is not used.

use chromium_mojom::bindings::Remote;
use chromium_mojom::chromeos::services::machine_learning::public::mojom::graph_executor::GraphExecutor;
use chromium_mojom::chromeos::services::machine_learning::public::mojom::model::Model;

/// The members of `SmartDimWorker`.
pub struct SmartDimWorkerBase<P> {
    /// The model score threshold above which the screen dim is recommended.
    dim_threshold: f64,
    /// The expected feature size.
    expected_feature_size: usize,
    /// The preprocessor config, which converts a feature proto to a vector.
    pub preprocessor_config: Option<P>,
    /// Remotes used to execute functions in the ML service side.
    pub model: Option<Remote<dyn Model>>,
    pub executor: Option<Remote<dyn GraphExecutor>>,
}

impl<P> Default for SmartDimWorkerBase<P> {
    /// `SmartDimWorker::SmartDimWorker()`: the threshold and the feature size
    /// are zero, and the connections are not made.
    fn default() -> Self {
        Self {
            dim_threshold: 0.0,
            expected_feature_size: 0,
            preprocessor_config: None,
            model: None,
            executor: None,
        }
    }
}

impl<P> SmartDimWorkerBase<P> {
    /// `dim_threshold()`.
    pub fn dim_threshold(&self) -> f64 {
        self.dim_threshold
    }

    /// `expected_feature_size()`.
    pub fn expected_feature_size(&self) -> usize {
        self.expected_feature_size
    }

    /// Sets the threshold and the expected feature size, as the subclasses do.
    pub fn set_model_parameters(&mut self, dim_threshold: f64, expected_feature_size: usize) {
        self.dim_threshold = dim_threshold;
        self.expected_feature_size = expected_feature_size;
    }

    /// `Reset()`: releases the preprocessor config and the connections.
    pub fn reset(&mut self) {
        self.preprocessor_config = None;
        self.executor = None;
        self.model = None;
    }

    /// `OnConnectionError()`: releases the connections to the ML service.
    pub fn on_connection_error(&mut self) {
        self.executor = None;
        self.model = None;
    }
}

/// The two virtual getters of `SmartDimWorker`, which the subclasses provide.
pub trait SmartDimWorker {
    /// The preprocessor config type, `assist_ranker::ExamplePreprocessorConfig`.
    type PreprocessorConfig;

    /// `GetPreprocessorConfig()`: the config that converts a feature proto to a
    /// vector, or `None` if there is none.
    fn get_preprocessor_config(&self) -> Option<&Self::PreprocessorConfig>;

    /// `GetExecutor()`: the remote of the GraphExecutor of the ML service, or
    /// `None` when it has been reset.
    fn get_executor(&self) -> Option<&Remote<dyn GraphExecutor>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_zero_threshold_and_feature_size() {
        let base = SmartDimWorkerBase::<u32>::default();
        assert_eq!(base.dim_threshold(), 0.0);
        assert_eq!(base.expected_feature_size(), 0);
        assert!(base.preprocessor_config.is_none());
        assert!(base.model.is_none());
        assert!(base.executor.is_none());
    }

    #[test]
    fn reset_clears_the_config_and_the_connections() {
        let mut base = SmartDimWorkerBase::<u32>::default();
        base.set_model_parameters(0.5, 12);
        base.preprocessor_config = Some(7);

        base.reset();

        assert_eq!(base.dim_threshold(), 0.5);
        assert_eq!(base.expected_feature_size(), 12);
        assert!(base.preprocessor_config.is_none());
    }
}
