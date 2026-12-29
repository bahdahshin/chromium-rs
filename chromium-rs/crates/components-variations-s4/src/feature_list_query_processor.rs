// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `components/segmentation_platform/internal/execution/processing/feature_list_query_processor.h`
//! that `feature_processor_state` uses: `Data::DataType` and
//! `FeatureListQueryProcessor::FeatureProcessorCallback`. The header has no
//! crate of its own yet. The rest of `FeatureListQueryProcessor` and `Data` is
//! not ported here.

use components_segmentation_platform_s1::public::model_provider::{Request, Response};

/// `Data::DataType`: the kind of a feature, which says where its values go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    /// `INPUT_UMA`.
    InputUma,
    /// `OUTPUT_UMA`.
    OutputUma,
    /// `INPUT_UKM`.
    InputUkm,
    /// `INPUT_CUSTOM`.
    InputCustom,
}

/// `FeatureListQueryProcessor::FeatureProcessorCallback`: `(error, inputs,
/// outputs)`. It runs once, as a `base::OnceCallback` does.
pub type FeatureProcessorCallback = Box<dyn FnOnce(bool, Request, Response)>;
