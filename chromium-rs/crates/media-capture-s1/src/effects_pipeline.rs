// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `media/capture/video/chromeos/mojom/effects_pipeline.mojom`
//! that the camera HAL dispatcher uses. That mojom file is not generated into
//! `chromium-mojom`, so the enums and the `EffectsConfig` struct are written
//! here with the mojom values and defaults.
//!
//! A mojom enum field without an explicit default takes the value marked
//! `[Default]`, and a struct field of a nullable type is an `Option`.

use chromium_mojom::mojo::public::mojom::base::file_path::RelativeFilePath;

/// `cros::mojom::CameraEffect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraEffect {
    #[default]
    None = 0,
    BackgroundBlur = 1,
    BackgroundReplace = 2,
    PortraitRelight = 3,
}

/// `cros::mojom::GpuApi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum GpuApi {
    OpenCl = 0,
    #[default]
    OpenGl = 1,
}

/// `cros::mojom::SetEffectResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SetEffectResult {
    #[default]
    Ok = 0,
    Error = 1,
}

/// `cros::mojom::BlurLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum BlurLevel {
    Lowest = 0,
    Light = 1,
    #[default]
    Medium = 2,
    Heavy = 3,
    Maximum = 4,
}

/// `cros::mojom::SegmentationModel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum SegmentationModel {
    Auto = 0,
    #[default]
    HighResolution = 1,
    LowerResolution = 2,
}

/// `cros::mojom::InferenceBackend`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum InferenceBackend {
    Gpu = 0,
    Npu = 1,
    #[default]
    Auto = 2,
}

/// `cros::mojom::EffectsConfig`: the camera effects to apply. The C++ type is
/// `EffectsConfigPtr`, which can be null: the null value is `None` where the
/// C++ code uses a null pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectsConfig {
    pub effect: CameraEffect,
    pub blur_level: BlurLevel,
    pub segmentation_gpu_api: GpuApi,
    pub graph_max_frames_in_flight: u16,
    pub blur_enabled: bool,
    pub replace_enabled: bool,
    pub relight_enabled: bool,
    pub segmentation_model: SegmentationModel,
    pub background_filepath: Option<RelativeFilePath>,
    pub light_intensity: Option<f32>,
    pub segmentation_inference_backend: InferenceBackend,
    pub relighting_inference_backend: InferenceBackend,
    pub retouch_enabled: bool,
    pub studio_look_enabled: bool,
    pub retouch_inference_backend: InferenceBackend,
}

impl EffectsConfig {
    /// `EffectsConfig::New()`: the config with every mojom default value.
    pub fn new() -> Self {
        Self {
            effect: CameraEffect::None,
            blur_level: BlurLevel::Medium,
            segmentation_gpu_api: GpuApi::OpenGl,
            graph_max_frames_in_flight: 2,
            blur_enabled: false,
            replace_enabled: false,
            relight_enabled: false,
            segmentation_model: SegmentationModel::HighResolution,
            background_filepath: None,
            light_intensity: None,
            segmentation_inference_backend: InferenceBackend::Auto,
            relighting_inference_backend: InferenceBackend::Auto,
            retouch_enabled: false,
            studio_look_enabled: true,
            retouch_inference_backend: InferenceBackend::Auto,
        }
    }
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_the_mojom() {
        assert_eq!(CameraEffect::None as i32, 0);
        assert_eq!(CameraEffect::BackgroundBlur as i32, 1);
        assert_eq!(CameraEffect::BackgroundReplace as i32, 2);
        assert_eq!(CameraEffect::PortraitRelight as i32, 3);
        assert_eq!(GpuApi::OpenCl as i32, 0);
        assert_eq!(GpuApi::OpenGl as i32, 1);
        assert_eq!(SetEffectResult::Ok as i32, 0);
        assert_eq!(SetEffectResult::Error as i32, 1);
        assert_eq!(BlurLevel::Lowest as i32, 0);
        assert_eq!(BlurLevel::Maximum as i32, 4);
        assert_eq!(SegmentationModel::Auto as i32, 0);
        assert_eq!(SegmentationModel::LowerResolution as i32, 2);
        assert_eq!(InferenceBackend::Gpu as i32, 0);
        assert_eq!(InferenceBackend::Auto as i32, 2);
    }

    #[test]
    fn new_config_has_the_mojom_defaults() {
        let config = EffectsConfig::new();
        assert_eq!(config.effect, CameraEffect::None);
        assert_eq!(config.blur_level, BlurLevel::Medium);
        assert_eq!(config.segmentation_gpu_api, GpuApi::OpenGl);
        assert_eq!(config.graph_max_frames_in_flight, 2);
        assert!(!config.blur_enabled);
        assert!(!config.replace_enabled);
        assert!(!config.relight_enabled);
        assert_eq!(config.segmentation_model, SegmentationModel::HighResolution);
        assert_eq!(config.background_filepath, None);
        assert_eq!(config.light_intensity, None);
        assert_eq!(
            config.segmentation_inference_backend,
            InferenceBackend::Auto
        );
        assert_eq!(config.relighting_inference_backend, InferenceBackend::Auto);
        assert!(!config.retouch_enabled);
        assert!(config.studio_look_enabled);
        assert_eq!(config.retouch_inference_backend, InferenceBackend::Auto);
    }

    #[test]
    fn default_is_the_same_as_new() {
        assert_eq!(EffectsConfig::default(), EffectsConfig::new());
    }
}
