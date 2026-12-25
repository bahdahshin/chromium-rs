// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_feature_info.h` and `.cc`.

use ui_gl_s1::gl_context::GlContext;

use crate::gpu_feature_type::{GpuFeatureType, NUMBER_OF_GPU_FEATURE_TYPES};

/// `gpu::GpuFeatureStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum GpuFeatureStatus {
    Enabled = 0,
    Blocklisted = 1,
    Disabled = 2,
    Software = 3,
    Undefined = 4,
}

/// `kGpuFeatureStatusMax`: one past the last status.
pub const GPU_FEATURE_STATUS_MAX: u32 = 5;

/// `gpu::GpuFeatureInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuFeatureInfo {
    /// One status per `GpuFeatureType`. By default all are `Undefined`.
    pub status_values: [GpuFeatureStatus; NUMBER_OF_GPU_FEATURE_TYPES],
    /// Active GPU driver bug workaround IDs. See `gpu_driver_bug_workaround_type.h`
    /// for the ID mapping.
    pub enabled_gpu_driver_bug_workarounds: Vec<i32>,
    /// Disabled extensions, separated by whitespace.
    pub disabled_extensions: String,
    /// Disabled WebGL extensions, separated by whitespace.
    pub disabled_webgl_extensions: String,
    /// Applied GPU blocklist entry indices.
    pub applied_gpu_blocklist_entries: Vec<u32>,
    /// Applied GPU driver bug list entry indices.
    pub applied_gpu_driver_bug_list_entries: Vec<u32>,
    /// `BUILDFLAG(IS_OZONE)`: SharedImageFormats of native pixmaps that can be
    /// imported in a GL context.
    pub supports_nv12_gl_native_pixmap: bool,
    pub supports_p010_gl_native_pixmap: bool,
}

impl Default for GpuFeatureInfo {
    /// `GpuFeatureInfo::GpuFeatureInfo()`.
    fn default() -> Self {
        GpuFeatureInfo {
            status_values: [GpuFeatureStatus::Undefined; NUMBER_OF_GPU_FEATURE_TYPES],
            enabled_gpu_driver_bug_workarounds: Vec::new(),
            disabled_extensions: String::new(),
            disabled_webgl_extensions: String::new(),
            applied_gpu_blocklist_entries: Vec::new(),
            applied_gpu_driver_bug_list_entries: Vec::new(),
            supports_nv12_gl_native_pixmap: false,
            supports_p010_gl_native_pixmap: false,
        }
    }
}

impl GpuFeatureInfo {
    /// Sets the disabled GL extensions on the context.
    pub fn apply_to_gl_context(&self, gl_context: &GlContext) {
        gl_context.set_disabled_gl_extensions(&self.disabled_extensions);
    }

    pub fn is_workaround_enabled(&self, workaround: i32) -> bool {
        self.enabled_gpu_driver_bug_workarounds
            .contains(&workaround)
    }

    /// Returns true if `GpuFeatureInfo` is computed. It is computed when the
    /// status of `ACCELERATED_GL` is set.
    pub fn is_initialized(&self) -> bool {
        self.status_values[GpuFeatureType::AcceleratedGl as usize] != GpuFeatureStatus::Undefined
    }

    pub fn is_feature_enabled(&self, feature: GpuFeatureType) -> bool {
        self.status_values[feature as usize] == GpuFeatureStatus::Enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_status_is_undefined_and_not_initialized() {
        let info = GpuFeatureInfo::default();
        assert!(info
            .status_values
            .iter()
            .all(|s| *s == GpuFeatureStatus::Undefined));
        assert!(!info.is_initialized());
        assert!(!info.is_feature_enabled(GpuFeatureType::AcceleratedGl));
        assert!(info.disabled_extensions.is_empty());
        assert!(!info.supports_nv12_gl_native_pixmap);
        assert!(!info.supports_p010_gl_native_pixmap);
    }

    #[test]
    fn initialized_once_accelerated_gl_has_a_status() {
        let mut info = GpuFeatureInfo::default();
        info.status_values[GpuFeatureType::AcceleratedGl as usize] = GpuFeatureStatus::Blocklisted;
        assert!(info.is_initialized());
        assert!(!info.is_feature_enabled(GpuFeatureType::AcceleratedGl));
        info.status_values[GpuFeatureType::Vulkan as usize] = GpuFeatureStatus::Enabled;
        assert!(info.is_feature_enabled(GpuFeatureType::Vulkan));
        info.status_values[GpuFeatureType::Vulkan as usize] = GpuFeatureStatus::Software;
        assert!(!info.is_feature_enabled(GpuFeatureType::Vulkan));
    }

    #[test]
    fn workaround_lookup_matches_exact_ids() {
        let info = GpuFeatureInfo {
            enabled_gpu_driver_bug_workarounds: vec![3, 7],
            ..GpuFeatureInfo::default()
        };
        assert!(info.is_workaround_enabled(3));
        assert!(info.is_workaround_enabled(7));
        assert!(!info.is_workaround_enabled(0));
        assert!(!info.is_workaround_enabled(-3));
    }

    #[test]
    fn status_max_is_one_past_undefined() {
        assert_eq!(
            GPU_FEATURE_STATUS_MAX,
            GpuFeatureStatus::Undefined as u32 + 1
        );
        assert_eq!(NUMBER_OF_GPU_FEATURE_TYPES, 13);
    }
}
