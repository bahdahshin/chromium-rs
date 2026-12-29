// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/audio/ml_model_manager.h. The header is ported as
//! interfaces only. The `MlModelManagerImpl` methods are in its .cc, which is
//! not part of this slice, so [`MlModelManagerImpl`] is a trait that the
//! implementation supplies.
//!
//! `media::MlModelHandle` is not ported, so [`MlModelHandle`] is the part of it
//! that this header needs. The `scoped_refptr` is an `Arc`, since the C++ says
//! that the handle is thread-safe and can outlive the manager.

use std::sync::Arc;

use chromium_mojom::services::audio::public::mojom::ml_model_manager::{
    MlModelManager as MojomMlModelManager, MlModelType,
};

/// `media::MlModelHandle`: a TFLite model. Ref-counted and thread-safe.
pub trait MlModelHandle: Send + Sync {}

/// `audio::MlModelManager`: the interface that the audio service uses to get
/// models.
pub trait MlModelManager {
    /// `GetModel(model_type)`: returns a handle for a TFLite model of the
    /// given type. Returns None if no model is currently available.
    fn GetModel(&self, model_type: MlModelType) -> Option<Arc<dyn MlModelHandle>>;

    /// `InvalidateModel(model_type, failing_model)`: reports that
    /// `failing_model` failed runtime component or interpreter initialization.
    /// If it is still the model served for `model_type`, later `GetModel`
    /// calls return None until a new model is set. Otherwise, for a stale
    /// handle, an unknown type or None, this does nothing. The implementation
    /// compares handles with `Arc::ptr_eq`. Must be called on the same thread
    /// as `GetModel`.
    fn InvalidateModel(
        &self,
        model_type: MlModelType,
        failing_model: Option<Arc<dyn MlModelHandle>>,
    );
}

/// `audio::MlModelManagerImpl`: the manager that also receives the mojom calls.
/// Its methods are implemented outside this crate.
///
/// The mojom methods `SetModel` and `StopServingModel` of the C++ class are the
/// `set_model` and `stop_serving_model` methods of the supertrait, which the
/// mojom bindings declare.
pub trait MlModelManagerImpl: MlModelManager + MojomMlModelManager {
    /// `BindReceiver(receiver)`. The receiver is the mojom `MlModelManager`
    /// interface, bound by the implementation.
    fn BindReceiver(
        &self,
        receiver: chromium_mojom::bindings::PendingReceiver<
            dyn chromium_mojom::services::audio::public::mojom::ml_model_manager::MlModelManager,
        >,
    );

    /// `HasPendingTasksForTesting()`.
    fn HasPendingTasksForTesting(&self) -> bool;
}
