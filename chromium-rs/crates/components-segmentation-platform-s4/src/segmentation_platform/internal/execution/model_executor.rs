// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/model_executor.h`.

use super::execution_request::ExecutionRequest;

/// `ModelExecutor`: processes features and executes the model.
pub trait ModelExecutor {
    /// Computes the input features of `request` and executes its model with
    /// `request.model_provider`, and returns the result through
    /// `request.callback`. This assumes that data has been collected for long
    /// enough for each of the individual ML features.
    fn execute_model(&mut self, request: Box<ExecutionRequest<'_>>);
}
