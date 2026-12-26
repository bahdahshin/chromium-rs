// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webnn_features.h` and `.cc`.

use chromium_base::feature::{Feature, FeatureList};

/// `webnn::IsWebNNUnsafe()`. The C++ reads the state of
/// `mojom::features::kWebNNLiteRTGpuInRenderer` and `kWebNNCompilerProcess`.
/// Their definitions are not in the tree, so the caller passes both in.
///
/// The compiler-process check only applies on Windows and Apple platforms, as in
/// the C++.
pub fn is_webnn_unsafe(
    features: &FeatureList,
    webnn_lite_rt_gpu_in_renderer: &Feature,
    webnn_compiler_process: &Feature,
) -> bool {
    if !features.is_enabled(webnn_lite_rt_gpu_in_renderer) {
        return true;
    }
    if cfg!(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios"
    )) && !features.is_enabled(webnn_compiler_process)
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    static LITE_RT: Feature = Feature {
        name: "WebNNLiteRTGpuInRenderer",
        enabled_by_default: false,
    };
    static COMPILER: Feature = Feature {
        name: "WebNNCompilerProcess",
        enabled_by_default: false,
    };

    #[test]
    fn unsafe_unless_lite_rt_gpu_is_enabled() {
        let mut features = FeatureList::default();
        assert!(is_webnn_unsafe(&features, &LITE_RT, &COMPILER));
        features.set_enabled(&LITE_RT, true);
        features.set_enabled(&COMPILER, true);
        assert!(!is_webnn_unsafe(&features, &LITE_RT, &COMPILER));
    }
}
