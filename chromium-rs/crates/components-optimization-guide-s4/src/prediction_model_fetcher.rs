// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prediction_model_fetcher.h`.

use chromium_proto::components::optimization_guide::proto::common_types::RequestContext;
use chromium_proto::components::optimization_guide::proto::models::{GetModelsResponse, ModelInfo};
use components_prefs_s1::pref_registry_simple::LanguageTag;

/// `optimization_guide::PredictionModelFetchError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PredictionModelFetchError {
    Retryable = 0,
    NotRetryable = 1,
}

/// `optimization_guide::ModelsFetchedCallback`. The `OnceCallback` is a boxed
/// `FnOnce`.
pub type ModelsFetchedCallback =
    Box<dyn FnOnce(Result<GetModelsResponse, PredictionModelFetchError>)>;

/// `optimization_guide::PredictionModelFetcher`.
pub trait PredictionModelFetcher {
    /// `FetchOptimizationGuideServiceModels`. Returns whether the request was
    /// started.
    fn fetch_optimization_guide_service_models(
        &mut self,
        models_request_info: &[ModelInfo],
        request_context: RequestContext,
        locale: &dyn LanguageTag,
        models_fetched_callback: ModelsFetchedCallback,
    ) -> bool;
}
