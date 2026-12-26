// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/webnn_switches.cc` and `.h`.
//!
//! The switch names are C++ `inline constexpr` strings. The platform lists are
//! decided by `BUILDFLAG`s. The Rust port assumes the Linux build, in which
//! `WEBNN_USE_TFLITE` and `WEBNN_USE_LITERT` are not set. That assumption is
//! written in [`WEBNN_USE_TFLITE_OR_LITERT`] and must be checked against the
//! real build flags.

/// Whether the build sets `WEBNN_USE_TFLITE` or `WEBNN_USE_LITERT`. Assumed
/// off for the Linux port, see the module documentation.
pub const WEBNN_USE_TFLITE_OR_LITERT: bool = false;

/// Dumps the TFLite model. Only listed when `WEBNN_USE_TFLITE_OR_LITERT`.
pub const WEBNN_TFLITE_DUMP_MODEL: &str = "webnn-tflite-dump-model";

// Switch names declared in `webnn_switches.h`. The Windows, macOS and
// TFLite/LiteRT lists below use some of them; the rest are only used by the
// browser and GPU process code, which is outside this slice.
pub const WEBNN_COREML_DUMP_MODEL: &str = "webnn-coreml-dump-model";
pub const WEBNN_ORT_LOGGING_LEVEL: &str = "webnn-ort-logging-level";
pub const WEBNN_ORT_DUMP_MODEL: &str = "webnn-ort-dump-model";
pub const WEBNN_ORT_LIBRARY_PATH_FOR_TESTING: &str = "webnn-ort-library-path-for-testing";
pub const WEBNN_ORT_EP_LIBRARY_PATH_FOR_TESTING: &str = "webnn-ort-ep-library-path-for-testing";
pub const WEBNN_ORT_EP_DEVICE: &str = "webnn-ort-ep-device";
pub const WEBNN_ORT_SESSION_CONFIG_ENTRIES_FOR_TESTING: &str =
    "webnn-ort-session-config-entries-for-testing";
pub const WEBNN_ORT_IGNORE_EP_BLOCKLIST: &str = "webnn-ort-ignore-ep-blocklist";
pub const WEBNN_ORT_IGNORE_IHV_EPS: &str = "webnn-ort-ignore-ihv-eps";
pub const WEBNN_ORT_DISABLE_VIRTUAL_DEVICES: &str = "webnn-ort-disable-virtual-devices";
pub const WEBNN_ORT_ALLOW_ALL_COMPILER_DEVICES: &str = "webnn-ort-allow-all-compiler-devices";
pub const WEBNN_ORT_GRAPH_OPTIMIZATION_LEVEL: &str = "webnn-ort-graph-optimization-level";
pub const WEBNN_ORT_ENABLE_PROFILING: &str = "webnn-ort-enable-profiling";
pub const WEBNN_ORT_DISABLE_CPU_FALLBACK: &str = "webnn-ort-disable-cpu-fallback";
pub const WEBNN_COMPILER_EP_LIBRARY: &str = "webnn-compiler-ep-library";
pub const WEBNN_COMPILER_EP_DEVICE_INFO: &str = "webnn-compiler-ep-device-info";

/// Returns the switches that the GPU process host copies to the GPU process.
/// On Linux, with the assumed build flags, the list is empty.
pub fn get_webnn_switches_copied_from_gpu_process_host() -> &'static [&'static str] {
    &[]
}

/// Returns the switches that are passed to the renderer process.
pub fn get_webnn_switches_for_renderer_process() -> &'static [&'static str] {
    if WEBNN_USE_TFLITE_OR_LITERT {
        &[WEBNN_TFLITE_DUMP_MODEL]
    } else {
        &[]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_switch_lists() {
        assert!(get_webnn_switches_copied_from_gpu_process_host().is_empty());
        assert!(get_webnn_switches_for_renderer_process().is_empty());
    }

    /// The switch names of `services/webnn/webnn_switches.h`, compared with the
    /// C++ `inline constexpr char` values.
    #[test]
    fn switch_names_match_the_cpp() {
        let expected: [(&str, &str); 17] = [
            (WEBNN_COREML_DUMP_MODEL, "webnn-coreml-dump-model"),
            (WEBNN_TFLITE_DUMP_MODEL, "webnn-tflite-dump-model"),
            (WEBNN_ORT_LOGGING_LEVEL, "webnn-ort-logging-level"),
            (WEBNN_ORT_DUMP_MODEL, "webnn-ort-dump-model"),
            (
                WEBNN_ORT_LIBRARY_PATH_FOR_TESTING,
                "webnn-ort-library-path-for-testing",
            ),
            (
                WEBNN_ORT_EP_LIBRARY_PATH_FOR_TESTING,
                "webnn-ort-ep-library-path-for-testing",
            ),
            (WEBNN_ORT_EP_DEVICE, "webnn-ort-ep-device"),
            (
                WEBNN_ORT_SESSION_CONFIG_ENTRIES_FOR_TESTING,
                "webnn-ort-session-config-entries-for-testing",
            ),
            (
                WEBNN_ORT_IGNORE_EP_BLOCKLIST,
                "webnn-ort-ignore-ep-blocklist",
            ),
            (WEBNN_ORT_IGNORE_IHV_EPS, "webnn-ort-ignore-ihv-eps"),
            (
                WEBNN_ORT_DISABLE_VIRTUAL_DEVICES,
                "webnn-ort-disable-virtual-devices",
            ),
            (
                WEBNN_ORT_ALLOW_ALL_COMPILER_DEVICES,
                "webnn-ort-allow-all-compiler-devices",
            ),
            (
                WEBNN_ORT_GRAPH_OPTIMIZATION_LEVEL,
                "webnn-ort-graph-optimization-level",
            ),
            (WEBNN_ORT_ENABLE_PROFILING, "webnn-ort-enable-profiling"),
            (
                WEBNN_ORT_DISABLE_CPU_FALLBACK,
                "webnn-ort-disable-cpu-fallback",
            ),
            (WEBNN_COMPILER_EP_LIBRARY, "webnn-compiler-ep-library"),
            (
                WEBNN_COMPILER_EP_DEVICE_INFO,
                "webnn-compiler-ep-device-info",
            ),
        ];
        for (actual, want) in expected {
            assert_eq!(actual, want);
        }
    }
}
