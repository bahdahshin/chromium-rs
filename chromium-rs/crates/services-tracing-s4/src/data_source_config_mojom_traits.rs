// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/tracing/public/mojom/data_source_config_mojom_traits.{h,cc}.
//!
//! The C++ getters are the fields of [`DataSourceConfig`]. The C++ `Read` is
//! [`DataSourceConfig::from_mojom`]. The conversion to the mojom form is
//! [`DataSourceConfig::to_mojom`], which the C++ generated code does with the
//! getters.
//!
//! The `ChromeConfig` traits (chrome_config_mojom_traits) are in another file.
//! The two conversions that this file needs are here, as they are in the C++
//! `Read`.

use chromium_mojom::services::tracing::public::mojom::perfetto_service as wire;

use crate::interceptor_config_mojom_traits::{
    interceptor_config_from_mojom, interceptor_config_to_mojom,
};
use crate::perfetto::{ChromeConfig, DataSourceConfig};

/// The mojom form of a `ChromeConfig`.
fn chrome_config_to_mojom(src: &ChromeConfig) -> wire::ChromeConfig {
    wire::ChromeConfig {
        trace_config: src.trace_config.clone(),
        privacy_filtering_enabled: src.privacy_filtering_enabled,
        convert_to_legacy_json: src.convert_to_legacy_json,
        event_package_name_filter_enabled: src.event_package_name_filter_enabled,
    }
}

/// `ChromeConfig`'s `Read`. An empty trace config is left unset.
fn chrome_config_from_mojom(data: wire::ChromeConfig) -> ChromeConfig {
    ChromeConfig {
        trace_config: data.trace_config,
        privacy_filtering_enabled: data.privacy_filtering_enabled,
        convert_to_legacy_json: data.convert_to_legacy_json,
        event_package_name_filter_enabled: data.event_package_name_filter_enabled,
    }
}

impl DataSourceConfig {
    /// The mojom form, built from the fields that the C++ getters return.
    pub fn to_mojom(&self) -> wire::DataSourceConfig {
        wire::DataSourceConfig {
            name: self.name.clone(),
            target_buffer: self.target_buffer,
            trace_duration_ms: self.trace_duration_ms,
            tracing_session_id: self.tracing_session_id,
            chrome_config: chrome_config_to_mojom(&self.chrome_config),
            interceptor_config: self
                .interceptor_config
                .as_ref()
                .map(interceptor_config_to_mojom),
            legacy_config: self.legacy_config.clone(),
            track_event_config_raw: self.track_event_config_raw.clone(),
            etw_config_raw: self.etw_config_raw.clone(),
            system_metrics_config_raw: self.chromium_system_metrics_raw.clone(),
            histogram_samples_config_raw: self.chromium_histogram_samples_raw.clone(),
            chromium_sampling_heap_profiler_raw: self.chromium_sampling_heap_profiler_raw.clone(),
            chromium_stack_sampling_profiler_raw: self.chromium_stack_sampling_profiler_raw.clone(),
        }
    }

    /// `StructTraits::Read`. `None` if the interceptor config does not read.
    ///
    /// The C++ sets each raw field only when it is not empty, because Perfetto
    /// compares configs by their serialized form. An empty field is already the
    /// default here, so the result is the same.
    pub fn from_mojom(data: wire::DataSourceConfig) -> Option<DataSourceConfig> {
        let interceptor_config = match data.interceptor_config {
            Some(config) => Some(interceptor_config_from_mojom(config)?),
            None => None,
        };
        Some(DataSourceConfig {
            name: data.name,
            target_buffer: data.target_buffer,
            trace_duration_ms: data.trace_duration_ms,
            tracing_session_id: data.tracing_session_id,
            chrome_config: chrome_config_from_mojom(data.chrome_config),
            interceptor_config,
            legacy_config: data.legacy_config,
            track_event_config_raw: data.track_event_config_raw,
            etw_config_raw: data.etw_config_raw,
            chromium_system_metrics_raw: data.system_metrics_config_raw,
            chromium_histogram_samples_raw: data.histogram_samples_config_raw,
            chromium_sampling_heap_profiler_raw: data.chromium_sampling_heap_profiler_raw,
            chromium_stack_sampling_profiler_raw: data.chromium_stack_sampling_profiler_raw,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perfetto::gen::{ConsoleConfig, InterceptorConfig, Output};

    #[test]
    fn round_trip_keeps_fields() {
        let config = DataSourceConfig {
            name: "org.chromium.trace_event".to_owned(),
            target_buffer: 2,
            trace_duration_ms: 500,
            tracing_session_id: 99,
            chrome_config: ChromeConfig {
                trace_config: "{}".to_owned(),
                privacy_filtering_enabled: true,
                convert_to_legacy_json: false,
                event_package_name_filter_enabled: true,
            },
            interceptor_config: Some(InterceptorConfig {
                name: "console".to_owned(),
                console_config: Some(ConsoleConfig {
                    output: Output::OutputStderr,
                    enable_colors: true,
                }),
            }),
            legacy_config: "legacy".to_owned(),
            track_event_config_raw: vec![1, 2, 3],
            ..DataSourceConfig::default()
        };
        assert_eq!(
            Some(config.clone()),
            DataSourceConfig::from_mojom(config.to_mojom())
        );
    }

    #[test]
    fn empty_raw_fields_are_unset() {
        let data = wire::DataSourceConfig::default();
        let config = DataSourceConfig::from_mojom(data).expect("reads");
        assert_eq!(DataSourceConfig::default(), config);
    }

    #[test]
    fn invalid_interceptor_fails_the_read() {
        let data = wire::DataSourceConfig {
            interceptor_config: Some(wire::InterceptorConfig {
                name: String::new(),
                console_config: None,
            }),
            ..wire::DataSourceConfig::default()
        };
        assert_eq!(None, DataSourceConfig::from_mojom(data));
    }
}
