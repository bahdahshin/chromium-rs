// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/switches.cc`: the names of the command line
//! switches of Blink.
//!
//! The constant `kSuppressDebugUrlStackTraces` is defined only on Windows, so
//! it is not here. `kEnableOverlaysAndLowLatencyUsageForWebGL` is defined only
//! on ChromeOS in the C++; it is here, as the other constants are, because
//! this crate is the same on every system.
//!
//! The names keep the C++ names without the leading `k`, in upper case, so
//! `kIntensiveWakeUpThrottlingPolicy_ForceDisable` is
//! `INTENSIVE_WAKE_UP_THROTTLING_POLICY_FORCE_DISABLE`.

pub const ALLOW_PRE_COMMIT_INPUT: &str = "allow-pre-commit-input";
pub const BLINK_SETTINGS: &str = "blink-settings";
pub const DARK_MODE_SETTINGS: &str = "dark-mode-settings";
pub const DATA_URL_IN_SVG_USE_ENABLED: &str = "data-url-in-svg-use-enabled";
pub const DISABLE_BLOB_URL_PARTITIONING: &str = "disable-blob-url-partitioning";
pub const DEFAULT_TILE_WIDTH: &str = "default-tile-width";
pub const DEFAULT_TILE_HEIGHT: &str = "default-tile-height";
pub const DISABLE_IMAGE_ANIMATION_RESYNC: &str = "disable-image-animation-resync";
pub const DISABLE_PARTIAL_RASTER: &str = "disable-partial-raster";
pub const DISABLE_PREFER_COMPOSITING_TO_LCD_TEXT: &str = "disable-prefer-compositing-to-lcd-text";
pub const DISABLE_RGBA4444_TEXTURES: &str = "disable-rgba-4444-textures";
pub const DISABLE_ZERO_COPY: &str = "disable-zero-copy";
pub const DUMP_RUNTIME_CALL_STATS: &str = "dump-blink-runtime-call-stats";
pub const ENABLE_DESKTOP_ANDROID_SCROLLBARS: &str = "enable-desktop-android-scrollbars";
pub const ENABLE_LEAK_DETECTION_HEAP_SNAPSHOT: &str = "enable-leak-detection-heap-snapshot";
pub const ENABLE_PREFER_COMPOSITING_TO_LCD_TEXT: &str = "enable-prefer-compositing-to-lcd-text";
pub const ENABLE_RGBA4444_TEXTURES: &str = "enable-rgba-4444-textures";
pub const ENABLE_RASTER_SIDE_DARK_MODE_FOR_IMAGES: &str = "enable-raster-side-dark-mode-for-images";
pub const ENABLE_OVERLAYS_AND_LOW_LATENCY_USAGE_FOR_WEB_GL: &str = "enable-webgl-image-chromium";
pub const ENABLE_ZERO_COPY: &str = "enable-zero-copy";
pub const FORCE_GPU_MEM_AVAILABLE_MB: &str = "force-gpu-mem-available-mb";
pub const GPU_MEMORY_BUFFER_READBACK_FROM_TEXTURE_FORCE_DISABLED_FOR_DEBUGGING: &str =
    "gmb-readback-from-texture-disabled-for-debugging";
pub const GPU_RASTERIZATION_MSAA_SAMPLE_COUNT: &str = "gpu-rasterization-msaa-sample-count";
pub const INTENSIVE_WAKE_UP_THROTTLING_POLICY: &str = "intensive-wake-up-throttling-policy";
pub const INTENSIVE_WAKE_UP_THROTTLING_POLICY_FORCE_DISABLE: &str = "0";
pub const INTENSIVE_WAKE_UP_THROTTLING_POLICY_FORCE_ENABLE: &str = "1";
pub const LEGACY_TECH_REPORT_POLICY_ENABLED: &str = "legacy-tech-report-policy-enabled";
pub const MAX_UNTILED_LAYER_HEIGHT: &str = "max-untiled-layer-height";
pub const MAX_UNTILED_LAYER_WIDTH: &str = "max-untiled-layer-width";
pub const MIN_HEIGHT_FOR_GPU_RASTER_TILE: &str = "min-height-for-gpu-raster-tile";
pub const CSS_CUSTOM_STATE_DEPRECATED_SYNTAX_ENABLED: &str =
    "css-custom-state-deprecated-syntax-enabled";
pub const NETWORK_QUIET_TIMEOUT: &str = "network-quiet-timeout";
pub const SHOW_CONTENTFUL_PAINT_RECTS: &str = "show-contentful-paint-rects";
pub const SHOW_LAYOUT_SHIFT_REGIONS: &str = "show-layout-shift-regions";
pub const SHOW_PAINT_RECTS: &str = "show-paint-rects";
pub const TOUCH_TEXT_SELECTION_STRATEGY: &str = "touch-selection-strategy";
pub const TOUCH_TEXT_SELECTION_STRATEGY_CHARACTER: &str = "character";
pub const TOUCH_TEXT_SELECTION_STRATEGY_DIRECTION: &str = "direction";
pub const JAVA_SCRIPT_FLAGS: &str = "js-flags";
pub const DISABLE_BACK_FORWARD_CACHE_FOR_WEB_SOCKETS: &str =
    "disable-back-forward-cache-for-web-sockets";
pub const XSLT_ENABLED_POLICY: &str = "xslt-enabled-policy";
pub const RESTRICT_BACKGROUND_FETCH_FROM_SERVICE_WORKER: &str =
    "restrict-background-fetch-from-service-worker";
pub const TOP_CHROME_WEB_UI: &str = "top-chrome-webui";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_the_switch_names() {
        assert_eq!(ALLOW_PRE_COMMIT_INPUT, "allow-pre-commit-input");
        assert_eq!(JAVA_SCRIPT_FLAGS, "js-flags");
        assert_eq!(TOP_CHROME_WEB_UI, "top-chrome-webui");
    }

    #[test]
    fn suffixed_values_keep_their_strings() {
        assert_eq!(INTENSIVE_WAKE_UP_THROTTLING_POLICY_FORCE_DISABLE, "0");
        assert_eq!(INTENSIVE_WAKE_UP_THROTTLING_POLICY_FORCE_ENABLE, "1");
        assert_eq!(TOUCH_TEXT_SELECTION_STRATEGY_CHARACTER, "character");
        assert_eq!(TOUCH_TEXT_SELECTION_STRATEGY_DIRECTION, "direction");
    }
}
