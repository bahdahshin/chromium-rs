// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/mojom/chrome_config_mojom_traits.{h,cc}`:
//! the mojo traits of `perfetto::ChromeConfig`.
//!
//! The getters are the functions below. `Read` is [`read`]. The Perfetto
//! class is the stand-in of `services-tracing-s4`, where an empty trace config
//! means "not set".

use chromium_mojom::services::tracing::public::mojom::perfetto_service as wire;
use services_tracing_s4::perfetto::ChromeConfig;

/// `StructTraits<ChromeConfigDataView, ChromeConfig>::trace_config()`.
pub fn trace_config(src: &ChromeConfig) -> &str {
    &src.trace_config
}

/// `StructTraits<...>::privacy_filtering_enabled()`.
pub fn privacy_filtering_enabled(src: &ChromeConfig) -> bool {
    src.privacy_filtering_enabled
}

/// `StructTraits<...>::convert_to_legacy_json()`.
pub fn convert_to_legacy_json(src: &ChromeConfig) -> bool {
    src.convert_to_legacy_json
}

/// `StructTraits<...>::event_package_name_filter_enabled()`.
pub fn event_package_name_filter_enabled(src: &ChromeConfig) -> bool {
    src.event_package_name_filter_enabled
}

/// `StructTraits<ChromeConfigDataView, ChromeConfig>::Read()`, which fills
/// `out` in place. An empty trace config in the message does not overwrite
/// the one already in `out`, as in C++. The C++ `Read` returns false when the
/// trace config is not valid UTF-8. A `String` is always valid here, so this
/// function cannot fail.
pub fn read(data: wire::ChromeConfig, out: &mut ChromeConfig) {
    if !data.trace_config.is_empty() {
        out.trace_config = data.trace_config;
    }
    out.privacy_filtering_enabled = data.privacy_filtering_enabled;
    out.convert_to_legacy_json = data.convert_to_legacy_json;
    out.event_package_name_filter_enabled = data.event_package_name_filter_enabled;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire_config(trace_config: &str) -> wire::ChromeConfig {
        wire::ChromeConfig {
            trace_config: trace_config.to_owned(),
            privacy_filtering_enabled: true,
            convert_to_legacy_json: false,
            event_package_name_filter_enabled: true,
        }
    }

    #[test]
    fn getters_return_the_fields() {
        let config = ChromeConfig {
            trace_config: "{}".to_owned(),
            privacy_filtering_enabled: true,
            convert_to_legacy_json: true,
            event_package_name_filter_enabled: false,
        };
        assert_eq!(trace_config(&config), "{}");
        assert!(privacy_filtering_enabled(&config));
        assert!(convert_to_legacy_json(&config));
        assert!(!event_package_name_filter_enabled(&config));
    }

    #[test]
    fn read_copies_every_field() {
        let mut out = ChromeConfig::default();
        read(wire_config("{\"a\":1}"), &mut out);
        assert_eq!(out.trace_config, "{\"a\":1}");
        assert!(out.privacy_filtering_enabled);
        assert!(!out.convert_to_legacy_json);
        assert!(out.event_package_name_filter_enabled);
    }

    #[test]
    fn read_keeps_the_trace_config_when_the_message_has_none() {
        let mut out = ChromeConfig {
            trace_config: "kept".to_owned(),
            ..ChromeConfig::default()
        };
        read(wire_config(""), &mut out);
        assert_eq!(out.trace_config, "kept");
        // The booleans are always copied, also when the config is empty.
        assert!(out.privacy_filtering_enabled);
        assert!(out.event_package_name_filter_enabled);
    }

    #[test]
    fn read_overwrites_the_booleans_with_false() {
        let mut out = ChromeConfig {
            privacy_filtering_enabled: true,
            convert_to_legacy_json: true,
            event_package_name_filter_enabled: true,
            ..ChromeConfig::default()
        };
        read(
            wire::ChromeConfig {
                trace_config: String::new(),
                privacy_filtering_enabled: false,
                convert_to_legacy_json: false,
                event_package_name_filter_enabled: false,
            },
            &mut out,
        );
        assert!(!out.privacy_filtering_enabled);
        assert!(!out.convert_to_legacy_json);
        assert!(!out.event_package_name_filter_enabled);
    }
}
