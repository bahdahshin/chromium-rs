// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/backend_model.h` and `.cc`.

use std::rc::Weak;

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    LoadAdaptationParams, LoadModelResult, LoadPostProcessorParams, SessionParams,
};

use crate::backend_session::BackendSession;

/// `BackendModel::ScopedAdaptation`: a handle for an adaptation ID that erases
/// the adaptation from the model when it is dropped, if the model still exists.
pub struct ScopedAdaptation {
    model: Weak<dyn BackendModel>,
    adaptation_id: u32,
}

impl ScopedAdaptation {
    pub fn new(model: Weak<dyn BackendModel>, adaptation_id: u32) -> Self {
        Self {
            model,
            adaptation_id,
        }
    }

    pub fn adaptation_id(&self) -> u32 {
        self.adaptation_id
    }
}

impl Drop for ScopedAdaptation {
    fn drop(&mut self) {
        // `model_` is a WeakPtr: nothing is unloaded once the model is gone.
        if let Some(model) = self.model.upgrade() {
            model.unload_adaptation(self.adaptation_id);
        }
    }
}

/// `BackendModel`: a loaded model. It is shared through `Rc`, so the
/// methods take `&self`.
pub trait BackendModel {
    /// Creates a session for this model based on `params`.
    fn create_session(
        &self,
        adaptation: Option<&ScopedAdaptation>,
        has_post_processor: bool,
        params: SessionParams,
    ) -> Box<dyn BackendSession>;

    /// Loads and returns an adaptation based on `params`. `None` when no
    /// adaptation was loaded.
    fn load_adaptation(&self, params: LoadAdaptationParams) -> Option<ScopedAdaptation>;

    /// Unloads an adaptation previously loaded by `load_adaptation`.
    fn unload_adaptation(&self, adaptation_id: u32);

    /// Loads a post-processor (currently the ASR polisher model) based on
    /// `params`.
    fn load_post_processor(&self, params: LoadPostProcessorParams) -> LoadModelResult;
}
