// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tracing/common/tracing_scenarios_config.{h,cc}`.
//!
//! The configs are protocol buffers of Perfetto, and they may be compressed
//! with snappy. The protocol buffers and snappy are not in this crate, so the
//! parsing is the trait [`ScenarioConfigDecoder`], which the caller supplies.
//! The logic around it is ported here.
//!
//! `IsBackgroundTracingEnabledFromCommandLine` takes the command line as an
//! argument, where the C++ reads `CommandLine::ForCurrentProcess()`.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::{base64_decode, base64_decode_forgiving};

use crate::preset_tracing_config::DEFAULT_PRESET_TRACING_CONFIG;

/// `switches::kEnableBackgroundTracing` in `components/tracing/common/
/// tracing_switches.cc`.
pub const ENABLE_BACKGROUND_TRACING: &str = "enable-background-tracing";

/// `kTracingTriggers`.
pub const TRACING_TRIGGERS: Feature = Feature {
    name: "TracingTriggers",
    enabled_by_default: false,
};

/// `kFieldTracing`.
pub const FIELD_TRACING: Feature = Feature {
    name: "FieldTracing",
    enabled_by_default: false,
};

/// `kPresetTracing`.
pub const PRESET_TRACING: Feature = Feature {
    name: "PresetTracing",
    enabled_by_default: false,
};

/// `kFieldTracingAnonymized`: parameter `anonymized` of `kFieldTracing`.
pub const FIELD_TRACING_ANONYMIZED: FeatureParam<bool> = FeatureParam {
    feature: &FIELD_TRACING,
    name: "anonymized",
    default: true,
};

/// `kFieldTracingForceUploads`: parameter `force_uploads` of `kFieldTracing`.
pub const FIELD_TRACING_FORCE_UPLOADS: FeatureParam<bool> = FeatureParam {
    feature: &FIELD_TRACING,
    name: "force_uploads",
    default: false,
};

/// `kStartupFieldTracing`: parameter `startup` of `kFieldTracing`.
pub const STARTUP_FIELD_TRACING: FeatureParam<bool> = FeatureParam {
    feature: &FIELD_TRACING,
    name: "startup",
    default: false,
};

/// `kFieldTracingUploadLimitKb`: parameter `upload_limit_kb` of `kFieldTracing`.
pub const FIELD_TRACING_UPLOAD_LIMIT_KB: FeatureParam<usize> = FeatureParam {
    feature: &FIELD_TRACING,
    name: "upload_limit_kb",
    default: 0,
};

/// `kTracingTriggerRulesConfig`: parameter `config` of `kTracingTriggers`.
const TRACING_TRIGGER_RULES_CONFIG: FeatureParam<&'static str> = FeatureParam {
    feature: &TRACING_TRIGGERS,
    name: "config",
    default: "",
};

/// `kFieldTracingConfig`: parameter `config` of `kFieldTracing`.
const FIELD_TRACING_CONFIG: FeatureParam<&'static str> = FeatureParam {
    feature: &FIELD_TRACING,
    name: "config",
    default: "",
};

/// `kPresetTracingConfig`: parameter `config` of `kPresetTracing`.
const PRESET_TRACING_CONFIG: FeatureParam<&'static str> = FeatureParam {
    feature: &PRESET_TRACING,
    name: "config",
    default: "",
};

/// The parsing of the Perfetto messages, and snappy decompression.
pub trait ScenarioConfigDecoder {
    /// `perfetto::protos::gen::ChromeFieldTracingConfig`.
    type FieldTracingConfig;
    /// `perfetto::protos::gen::TracingTriggerRulesConfig`.
    type TracingTriggerRulesConfig;

    /// `snappy::Uncompress`. Returns the decompressed bytes, or `None` when the
    /// input is not valid snappy data.
    fn snappy_uncompress(&self, input: &[u8]) -> Option<Vec<u8>>;

    /// `ChromeFieldTracingConfig::ParseFromArray`. `None` when it fails.
    fn parse_field_tracing_config(&self, bytes: &[u8]) -> Option<Self::FieldTracingConfig>;

    /// `TracingTriggerRulesConfig::ParseFromString`. `None` when it fails.
    fn parse_tracing_trigger_rules_config(
        &self,
        bytes: &[u8],
    ) -> Option<Self::TracingTriggerRulesConfig>;
}

/// `ParseSerializedTracingScenariosConfig`: an empty input is an error.
pub fn parse_serialized_tracing_scenarios_config<D: ScenarioConfigDecoder>(
    decoder: &D,
    config_bytes: &[u8],
) -> Option<D::FieldTracingConfig> {
    if config_bytes.is_empty() {
        return None;
    }
    decoder.parse_field_tracing_config(config_bytes)
}

/// `ParseEncodedTracingScenariosConfig`: base64 text, which may hold a snappy
/// compressed message.
pub fn parse_encoded_tracing_scenarios_config<D: ScenarioConfigDecoder>(
    decoder: &D,
    config_string: &str,
) -> Option<D::FieldTracingConfig> {
    let serialized_config = base64_decode_forgiving(config_string)?;

    // `serialized_config` may optionally be compressed.
    match decoder.snappy_uncompress(&serialized_config) {
        None => parse_serialized_tracing_scenarios_config(decoder, &serialized_config),
        Some(decompressed_config) => {
            parse_serialized_tracing_scenarios_config(decoder, &decompressed_config)
        }
    }
}

/// `GetPresetTracingScenariosConfig`: the preset config, or the one of the
/// `kPresetTracing` parameter when that feature is on.
pub fn get_preset_tracing_scenarios_config<D: ScenarioConfigDecoder>(
    decoder: &D,
    features: &FeatureList,
) -> Option<D::FieldTracingConfig> {
    if !features.is_enabled(&PRESET_TRACING) {
        return parse_encoded_tracing_scenarios_config(decoder, DEFAULT_PRESET_TRACING_CONFIG);
    }
    let config = PRESET_TRACING_CONFIG.get_string(features);
    parse_encoded_tracing_scenarios_config(decoder, &config)
}

/// `GetFieldTracingScenariosConfig`: nothing when `kFieldTracing` is off.
pub fn get_field_tracing_scenarios_config<D: ScenarioConfigDecoder>(
    decoder: &D,
    features: &FeatureList,
) -> Option<D::FieldTracingConfig> {
    if !features.is_enabled(&FIELD_TRACING) {
        return None;
    }
    let config = FIELD_TRACING_CONFIG.get_string(features);
    parse_encoded_tracing_scenarios_config(decoder, &config)
}

/// `GetTracingTriggerRulesConfig`: base64 text of a trigger rules message,
/// which may be compressed with snappy.
pub fn get_tracing_trigger_rules_config<D: ScenarioConfigDecoder>(
    decoder: &D,
    features: &FeatureList,
) -> Option<D::TracingTriggerRulesConfig> {
    if !features.is_enabled(&TRACING_TRIGGERS) {
        return None;
    }
    let mut serialized_config = base64_decode(&TRACING_TRIGGER_RULES_CONFIG.get_string(features))?;

    // `serialized_config` may optionally be compressed.
    if let Some(decompressed_config) = decoder.snappy_uncompress(&serialized_config) {
        serialized_config = decompressed_config;
    }
    decoder.parse_tracing_trigger_rules_config(&serialized_config)
}

/// `IsBackgroundTracingEnabledFromCommandLine`, for the given command line.
pub fn is_background_tracing_enabled_from_command_line(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_BACKGROUND_TRACING)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder whose messages are the bytes themselves. A message is valid
    /// when it is not empty and does not start with `!`.
    struct FakeDecoder;

    impl ScenarioConfigDecoder for FakeDecoder {
        type FieldTracingConfig = Vec<u8>;
        type TracingTriggerRulesConfig = Vec<u8>;

        /// A fake compression: input that starts with `S` is "compressed" and
        /// the rest is the decompressed data.
        fn snappy_uncompress(&self, input: &[u8]) -> Option<Vec<u8>> {
            input.strip_prefix(b"S").map(<[u8]>::to_vec)
        }

        fn parse_field_tracing_config(&self, bytes: &[u8]) -> Option<Vec<u8>> {
            (bytes.first() != Some(&b'!')).then(|| bytes.to_vec())
        }

        fn parse_tracing_trigger_rules_config(&self, bytes: &[u8]) -> Option<Vec<u8>> {
            self.parse_field_tracing_config(bytes)
        }
    }

    #[test]
    fn serialized_empty_input_is_an_error() {
        assert_eq!(
            parse_serialized_tracing_scenarios_config(&FakeDecoder, b""),
            None
        );
        assert_eq!(
            parse_serialized_tracing_scenarios_config(&FakeDecoder, b"abc"),
            Some(b"abc".to_vec())
        );
    }

    #[test]
    fn encoded_config_is_decoded_and_decompressed() {
        // "aGk=" is "hi" in base64. "Shi" is "S" followed by "hi".
        let plain = parse_encoded_tracing_scenarios_config(&FakeDecoder, "aGk=");
        assert_eq!(plain, Some(b"hi".to_vec()));
        let compressed = parse_encoded_tracing_scenarios_config(&FakeDecoder, "U2hp");
        assert_eq!(compressed, Some(b"hi".to_vec()));
        assert_eq!(
            parse_encoded_tracing_scenarios_config(&FakeDecoder, "!!!!"),
            None
        );
    }

    #[test]
    fn field_tracing_is_off_by_default() {
        let features = FeatureList::default();
        assert_eq!(
            get_field_tracing_scenarios_config(&FakeDecoder, &features),
            None
        );
        let mut features = FeatureList::default();
        features.set_enabled(&FIELD_TRACING, true);
        features.set_param(&FIELD_TRACING, "config", "aGk=");
        assert_eq!(
            get_field_tracing_scenarios_config(&FakeDecoder, &features),
            Some(b"hi".to_vec())
        );
    }

    #[test]
    fn preset_config_is_used_when_the_feature_is_off() {
        let features = FeatureList::default();
        assert!(get_preset_tracing_scenarios_config(&FakeDecoder, &features).is_some());
    }

    #[test]
    fn trigger_rules_are_off_by_default() {
        let features = FeatureList::default();
        assert_eq!(
            get_tracing_trigger_rules_config(&FakeDecoder, &features),
            None
        );
    }

    #[test]
    fn feature_param_defaults() {
        let features = FeatureList::default();
        assert!(FIELD_TRACING_ANONYMIZED.get(&features));
        assert!(!FIELD_TRACING_FORCE_UPLOADS.get(&features));
        assert!(!STARTUP_FIELD_TRACING.get(&features));
        assert_eq!(FIELD_TRACING_UPLOAD_LIMIT_KB.get(&features), 0);
    }

    #[test]
    fn background_tracing_switch() {
        let with = CommandLine::from_argv(["chrome", "--enable-background-tracing"]);
        let without = CommandLine::from_argv(["chrome"]);
        assert!(is_background_tracing_enabled_from_command_line(&with));
        assert!(!is_background_tracing_enabled_from_command_line(&without));
    }
}
