// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/ort/context_provider_ort.h` and `.cc`.

use chromium_base::feature::{Feature, FeatureList};

/// `webnn::ort::ShouldTryCreateOrtContext()`. The C++ reads the state of
/// `mojom::features::kWebNNOnnxRuntime`, whose definition is not in the tree, so
/// the caller passes that feature in.
///
/// The C++ does not load onnxruntime here. Loading must happen on a background
/// thread, so this function never loads it either.
pub fn should_try_create_ort_context(features: &FeatureList, webnn_onnx_runtime: &Feature) -> bool {
    features.is_enabled(webnn_onnx_runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    static FAKE_FEATURE: Feature = Feature {
        name: "WebNNOnnxRuntime",
        enabled_by_default: false,
    };

    #[test]
    fn follows_the_feature_state() {
        let mut features = FeatureList::default();
        assert!(!should_try_create_ort_context(&features, &FAKE_FEATURE));
        features.set_enabled(&FAKE_FEATURE, true);
        assert!(should_try_create_ort_context(&features, &FAKE_FEATURE));
    }
}
