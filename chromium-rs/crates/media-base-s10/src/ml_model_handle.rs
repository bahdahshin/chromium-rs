// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/ml_model_handle.h`: a reference to a loaded model.
//! The model type is the TFLite `FlatBufferModel`, which no crate provides, so
//! it is an associated type.

/// `MlModelHandle`. The C++ is ref counted, which `Arc` or `Rc` gives. Dropping
/// the handle is the C++ protected virtual destructor.
pub trait MlModelHandle {
    /// `tflite::FlatBufferModel`.
    type Model: ?Sized;

    /// `MlModelHandle::Get`: the loaded model.
    fn get(&self) -> &Self::Model;
}
