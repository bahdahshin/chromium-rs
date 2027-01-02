// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_model_loader.h`.

use crate::ranker_model::RankerModel;

/// `RankerModelLoader::ValidateModelCallback`: validates a model on behalf of
/// the client. It runs on the sequence of the loader.
pub type ValidateModelCallback = Box<dyn Fn(&RankerModel) -> RankerModelStatus>;

/// `RankerModelLoader::OnModelAvailableCallback`: takes ownership of a loaded
/// model. It runs on the sequence of the loader.
pub type OnModelAvailableCallback = Box<dyn Fn(Box<RankerModel>)>;

/// `translate::RankerModelStatus`. The discriminants are the values that are
/// recorded in the histogram, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankerModelStatus {
    Ok = 0,
    DownloadThrottled = 1,
    DownloadFailed = 2,
    ParseFailed = 3,
    ValidationFailed = 4,
    Incompatible = 5,
    LoadFromCacheFailed = 6,
    ModelLoadingAbandoned = 7,
}

impl RankerModelStatus {
    /// `kMaxValue`: the largest status.
    pub const MAX_VALUE: RankerModelStatus = RankerModelStatus::ModelLoadingAbandoned;
}

/// `translate::RankerModelLoader`.
pub trait RankerModelLoader {
    /// Tells the loader that the ranker is in use, so that the model is loaded
    /// if it is not loaded yet.
    fn notify_of_ranker_activity(&self);
}
