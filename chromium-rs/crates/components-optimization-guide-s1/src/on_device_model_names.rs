// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_model_names.h`
//! and `on_device_model_names.cc`.
//!
//! The file names are `&str`, where C++ has `base::FilePath::CharType` arrays.

/// `OnDeviceBaseModel`. The numbers are kept, since they are recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OnDeviceBaseModel {
    Unknown = 0,
    // Base models served by a legacy model manager, no longer emitted.
    // Xxs = 1, Xs = 2, V2Nano = 3, V3Nano = 4.
    V3NanoCpu = 5,
    V3NanoGpu = 6,
    Gemma4 = 7,
    Classifier = 8,
    LanguageDetection = 9,
    ProofreaderSmallExpert = 10,
    SpeechRecognitionSmallExpert = 11,
    SummarizerSmallExpert = 12,
    LayaEnWint8 = 13,
    LayaMlWint8 = 14,
    #[allow(non_camel_case_types)]
    Gemma4_4B = 15,
    #[allow(non_camel_case_types)]
    Gemma4_12B = 16,
    SpeechRecognitionPolisher = 17,
}

impl OnDeviceBaseModel {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SpeechRecognitionPolisher;
}

/// `ConvertBaseModelToUmaModelName`.
pub fn convert_base_model_to_uma_model_name(base_model: OnDeviceBaseModel) -> &'static str {
    match base_model {
        OnDeviceBaseModel::V3NanoCpu => "V3NanoCpu",
        OnDeviceBaseModel::V3NanoGpu => "V3NanoGpu",
        OnDeviceBaseModel::Gemma4 => "Gemma4",
        OnDeviceBaseModel::Gemma4_4B => "Gemma4_4B",
        OnDeviceBaseModel::Gemma4_12B => "Gemma4_12B",
        OnDeviceBaseModel::Classifier => "Classifier",
        OnDeviceBaseModel::LanguageDetection => "LanguageDetection",
        OnDeviceBaseModel::ProofreaderSmallExpert => "ProofreaderSmallExpert",
        OnDeviceBaseModel::SpeechRecognitionSmallExpert => "SpeechRecognitionSmallExpert",
        OnDeviceBaseModel::SpeechRecognitionPolisher => "SpeechRecognitionPolisher",
        OnDeviceBaseModel::SummarizerSmallExpert => "SummarizerSmallExpert",
        OnDeviceBaseModel::LayaEnWint8 => "LayaEnWint8",
        OnDeviceBaseModel::LayaMlWint8 => "LayaMlWint8",
        OnDeviceBaseModel::Unknown => "Unknown",
    }
}

/// `ConvertIntToBaseModel`. `None` for a number that is not a listed model.
pub fn convert_int_to_base_model(value: i32) -> Option<OnDeviceBaseModel> {
    Some(match value {
        0 => OnDeviceBaseModel::Unknown,
        5 => OnDeviceBaseModel::V3NanoCpu,
        6 => OnDeviceBaseModel::V3NanoGpu,
        7 => OnDeviceBaseModel::Gemma4,
        15 => OnDeviceBaseModel::Gemma4_4B,
        16 => OnDeviceBaseModel::Gemma4_12B,
        8 => OnDeviceBaseModel::Classifier,
        9 => OnDeviceBaseModel::LanguageDetection,
        10 => OnDeviceBaseModel::ProofreaderSmallExpert,
        11 => OnDeviceBaseModel::SpeechRecognitionSmallExpert,
        17 => OnDeviceBaseModel::SpeechRecognitionPolisher,
        12 => OnDeviceBaseModel::SummarizerSmallExpert,
        13 => OnDeviceBaseModel::LayaEnWint8,
        14 => OnDeviceBaseModel::LayaMlWint8,
        _ => return None,
    })
}

/// `ConvertComponentKeyToEnum`. The key is bytes, as in C++. An unknown key is
/// `Unknown`.
pub fn convert_component_key_to_enum(key: &[u8]) -> OnDeviceBaseModel {
    match key {
        b"nano_v3_gpu_component" => OnDeviceBaseModel::V3NanoGpu,
        b"nano_v3_cpu_component" => OnDeviceBaseModel::V3NanoCpu,
        b"gemma4_component" => OnDeviceBaseModel::Gemma4,
        b"classifier_component" => OnDeviceBaseModel::Classifier,
        b"language_detection_model_component" => OnDeviceBaseModel::LanguageDetection,
        b"proofreader_small_expert_model_component" => OnDeviceBaseModel::ProofreaderSmallExpert,
        b"speech_recognition_small_expert_model_component" => {
            OnDeviceBaseModel::SpeechRecognitionSmallExpert
        }
        b"summarizer_small_expert_model_component" => OnDeviceBaseModel::SummarizerSmallExpert,
        b"laya_en_wint8_component" => OnDeviceBaseModel::LayaEnWint8,
        b"laya_ml_wint8_component" => OnDeviceBaseModel::LayaMlWint8,
        _ => OnDeviceBaseModel::Unknown,
    }
}

/// `OnDeviceModelCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OnDeviceModelCategory {
    GeneralPurpose = 0,
    Proofreading = 1,
    Summarizing = 2,
    LiveTranscription = 3,
}

impl OnDeviceModelCategory {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::LiveTranscription;
}

pub const WEIGHTS_FILE: &str = "weights.bin";
pub const WEIGHT_CACHE_FILE: &str = "cache.bin";
pub const ENCODER_CACHE_FILE: &str = "encoder_cache.bin";
pub const ADAPTER_CACHE_FILE: &str = "adapter_cache.bin";
pub const PROGRAM_CACHE_FILE: &str = "program_cache.bin";
pub const MTP_DRAFTER_CACHE_FILE: &str = "mtp_drafter_cache.bin";
pub const MTP_DRAFTER_PROGRAM_CACHE_FILE: &str = "mtp_drafter_program_cache.bin";
pub const ON_DEVICE_MODEL_EXECUTION_CONFIG_FILE: &str = "on_device_model_execution_config.pb";
pub const ON_DEVICE_MODEL_ADAPTATION_WEIGHTS_FILE: &str = "adaptation_weights.bin";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_round_trips_through_every_listed_model() {
        for value in 0..=20 {
            if let Some(model) = convert_int_to_base_model(value) {
                assert_eq!(model as i32, value);
                assert!(!convert_base_model_to_uma_model_name(model).is_empty());
            }
        }
        assert_eq!(convert_int_to_base_model(1), None);
        assert_eq!(convert_int_to_base_model(18), None);
        assert_eq!(OnDeviceBaseModel::MAX_VALUE as i32, 17);
    }

    #[test]
    fn component_keys_map_to_models() {
        assert_eq!(
            convert_component_key_to_enum(b"nano_v3_gpu_component"),
            OnDeviceBaseModel::V3NanoGpu
        );
        assert_eq!(
            convert_component_key_to_enum(b"unknown"),
            OnDeviceBaseModel::Unknown
        );
        assert_eq!(
            convert_component_key_to_enum(b"\xff"),
            OnDeviceBaseModel::Unknown
        );
    }
}
