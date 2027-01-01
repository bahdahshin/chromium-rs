// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/gpu_extra_info.h` and `.cc`: information about the GPU that the GPU
//! process reports.

/// `gfx::ANGLEFeature`: one ANGLE feature and its status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AngleFeature {
    /// Name of the feature in camel_case.
    pub name: String,
    /// Name of the category that the feature belongs to.
    pub category: String,
    /// Status, can be "enabled" or "disabled".
    pub status: String,
}

/// `gfx::ANGLEFeatures`.
pub type AngleFeatures = Vec<AngleFeature>;

/// `gfx::GpuExtraInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuExtraInfo {
    /// The currently available ANGLE features. May be empty if not applicable.
    pub angle_features: AngleFeatures,
    /// Whether NV12 GpuMemoryBuffers are supported. Only on Linux.
    pub is_gmb_nv12_supported: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let info = GpuExtraInfo::default();
        assert!(info.angle_features.is_empty());
        assert!(!info.is_gmb_nv12_supported);
        assert_eq!(AngleFeature::default().name, "");
    }

    #[test]
    fn clones_are_equal() {
        let info = GpuExtraInfo {
            angle_features: vec![AngleFeature {
                name: "enableFoo".to_string(),
                category: "Bar".to_string(),
                status: "enabled".to_string(),
            }],
            is_gmb_nv12_supported: true,
        };
        assert_eq!(info, info.clone());
    }
}
