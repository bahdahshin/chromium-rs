// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/model_enums.h`.

/// The various reasons a prediction model in the model store is being removed.
///
/// Keep in sync with `OptimizationGuidePredictionModelStoreModelRemovalReason`
/// in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PredictionModelStoreModelRemovalReason {
    /// `kUnknown`.
    Unknown = 0,
    /// Model was expired.
    ModelExpired = 1,
    /// Model was found to be expired when the model is loaded.
    ModelExpiredOnLoadModel = 2,
    /// Model dirs were invalid.
    InvalidModelDir = 3,
    /// Failed when loading the model files from the store.
    ModelLoadFailed = 4,
    /// Model file path verification failed on a model update.
    ModelUpdateFilePathVerifyFailed = 5,
    /// Model version is invalid.
    ModelVersionInvalid = 6,
    /// Remote optimization guide service returned no model in the
    /// GetModelsResponse.
    NoModelInGetModelsResponse = 7,
    /// Model was in killswitch list of versions to be removed.
    ModelInKillSwitchList = 8,
    /// Old model was removed due to new model update.
    NewModelUpdate = 9,
    /// Model dir was inconsistent with local_state and removed at startup.
    InconsistentModelDir = 10,
}

impl PredictionModelStoreModelRemovalReason {
    /// `kMaxValue`: the last value of the enum.
    pub const MAX_VALUE: Self = Self::InconsistentModelDir;

    /// The value that the histogram records for this reason.
    pub fn as_sample(self) -> i64 {
        i64::from(self as i32)
    }
}
