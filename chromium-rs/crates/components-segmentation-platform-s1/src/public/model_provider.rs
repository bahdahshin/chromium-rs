// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/model_provider.h` and
//! `model_provider.cc`.
//!
//! Three differences from the C++, all for values that the C++ takes from its
//! environment:
//! - The name hashes of the features need `base::HashMetricName`, which no
//!   crate has. The caller passes it as a [`MetricNameHasher`].
//! - `ExecuteModelWithInput` posts its callback to the sequence that is
//!   current in C++ (`SequencedTaskRunner::GetCurrentDefault()`). The caller
//!   passes that sequence as a [`TaskQueue`].
//! - The C++ `ModelProvider` base class holds `segment_id_`. Here each
//!   implementation keeps it and returns it from [`ModelProvider::segment_id`].

use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use crate::internal::metadata::metadata_writer::MetricNameHasher;

/// `ModelProvider::Request`.
pub type Request = Vec<f32>;

/// `ModelProvider::Response`.
pub type Response = Vec<f32>;

/// `ModelProvider::ModelUpdatedCallback`: `(segment_id, metadata, model_version)`.
/// Can run many times, once for each new model.
pub type ModelUpdatedCallback = dyn Fn(SegmentId, Option<SegmentationModelMetadata>, i64);

/// `ModelProvider::ExecutionCallback`: receives the result, or `None`. Runs once.
pub type ExecutionCallback = Box<dyn FnOnce(&Option<Response>)>;

/// `ModelProvider`: the model and metadata for one optimization target.
pub trait ModelProvider {
    /// The segment this provider is for (the C++ `segment_id_`).
    fn segment_id(&self) -> SegmentId;

    /// Returns the metadata that is used to execute the model, and starts a
    /// fetch for the model. `model_updated_callback` can run many times, once for
    /// each new model.
    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    );

    /// Executes the latest model with `inputs` and returns the result via
    /// `callback`, which runs on `task_runner`. Gives `None` if no model
    /// executed. The result is a score: the probability of a positive result.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    );

    /// True if a model is available.
    fn model_available(&self) -> bool;
}

/// `DefaultModelProvider::ModelConfig`: the metadata and version of a model
/// that is written in C++.
#[derive(Debug)]
pub struct ModelConfig {
    /// Contains inputs, outputs and other configuration fields.
    pub metadata: SegmentationModelMetadata,
    /// Should be incremented for any change to the model.
    pub model_version: i64,
}

impl ModelConfig {
    /// `DefaultModelProvider::ModelConfig::ModelConfig`.
    pub fn new(metadata: SegmentationModelMetadata, model_version: i64) -> Self {
        ModelConfig {
            metadata,
            model_version,
        }
    }
}

/// `DefaultModelProvider`: a `ModelProvider` whose model is written in C++.
///
/// The C++ `InitAndFetchModel` is final and fills in the callback from
/// [`DefaultModelProvider::get_model_config`]. Implementations forward to
/// [`default_init_and_fetch_model`]. `ModelAvailable` returns true unless the
/// implementation says otherwise, as [`default_model_available`] does.
pub trait DefaultModelProvider: ModelProvider {
    /// The config of the model.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig>;
}

/// `DefaultModelProvider::InitAndFetchModel`: gives the config of the model to
/// the callback.
pub fn default_init_and_fetch_model(
    provider: &dyn DefaultModelProvider,
    hasher: &dyn MetricNameHasher,
    model_updated_callback: &ModelUpdatedCallback,
) {
    let config = provider.get_model_config(hasher);
    let ModelConfig {
        metadata,
        model_version,
    } = *config;
    model_updated_callback(provider.segment_id(), Some(metadata), model_version);
}

/// `DefaultModelProvider::ModelAvailable`: true, the C++ default.
pub fn default_model_available() -> bool {
    true
}

/// `ModelProviderFactory`: creates the providers of the segments.
pub trait ModelProviderFactory {
    /// Creates a model provider for `segment_id`.
    fn create_provider(&self, segment_id: SegmentId) -> Box<dyn ModelProvider>;

    /// Creates the default model provider for `segment_id`, to use when the
    /// server did not provide a model. `None` if there is no default provider.
    fn create_default_provider(
        &self,
        segment_id: SegmentId,
    ) -> Option<Box<dyn DefaultModelProvider>>;
}
