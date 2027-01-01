// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command-line switch names of `cc/base/switches.h` and `switches.cc`.
//!
//! The switch named `kStrictLayerPropertyChangeChecking` is declared in the
//! header but defined in no file of the source tree, so it is not ported (see
//! `lib.rs`).

pub const DISABLE_THREADED_ANIMATION: &str = "disable-threaded-animation";
pub const DISABLE_COMPOSITED_ANTIALIASING: &str = "disable-composited-antialiasing";
pub const DISABLE_MAIN_FRAME_BEFORE_ACTIVATION: &str = "disable-main-frame-before-activation";
pub const ENABLE_MAIN_FRAME_BEFORE_ACTIVATION: &str = "enable-main-frame-before-activation";
pub const DISABLE_CHECKER_IMAGING: &str = "disable-checker-imaging";
pub const BROWSER_CONTROLS_HIDE_THRESHOLD: &str = "top-controls-hide-threshold";
pub const BROWSER_CONTROLS_SHOW_THRESHOLD: &str = "top-controls-show-threshold";
pub const SLOW_DOWN_RASTER_SCALE_FACTOR: &str = "slow-down-raster-scale-factor";
pub const CHECK_DAMAGE_EARLY: &str = "check-damage-early";
pub const ENABLE_GPU_BENCHMARKING: &str = "enable-gpu-benchmarking";
pub const DISABLE_LAYER_TREE_HOST_MEMORY_PRESSURE: &str = "disable-layer-tree-host-memory-pressure";
pub const NUM_RASTER_THREADS: &str = "num-raster-threads";
pub const SHOW_COMPOSITED_LAYER_BORDERS: &str = "show-composited-layer-borders";
pub const UI_SHOW_COMPOSITED_LAYER_BORDERS: &str = "ui-show-composited-layer-borders";
pub const COMPOSITED_RENDER_PASS_BORDERS: &str = "renderpass";
pub const COMPOSITED_SURFACE_BORDERS: &str = "surface";
pub const COMPOSITED_LAYER_BORDERS: &str = "layer";
#[cfg(debug_assertions)]
pub const LOG_ON_UI_DOUBLE_BACKGROUND_BLUR: &str = "log-on-ui-double-background-blur";
pub const DUMP_COMPOSITOR_FRAME: &str = "dump-compositor-frame";
pub const SHOW_FPS_COUNTER: &str = "show-fps-counter";
pub const UI_SHOW_FPS_COUNTER: &str = "ui-show-fps-counter";
pub const SHOW_LAYER_ANIMATION_BOUNDS: &str = "show-layer-animation-bounds";
pub const UI_SHOW_LAYER_ANIMATION_BOUNDS: &str = "ui-show-layer-animation-bounds";
pub const SHOW_PROPERTY_CHANGED_RECTS: &str = "show-property-changed-rects";
pub const UI_SHOW_PROPERTY_CHANGED_RECTS: &str = "ui-show-property-changed-rects";
pub const SHOW_SURFACE_DAMAGE_RECTS: &str = "show-surface-damage-rects";
pub const UI_SHOW_SURFACE_DAMAGE_RECTS: &str = "ui-show-surface-damage-rects";
pub const SHOW_SCREEN_SPACE_RECTS: &str = "show-screenspace-rects";
pub const UI_SHOW_SCREEN_SPACE_RECTS: &str = "ui-show-screenspace-rects";
pub const ENABLE_CLIPPED_IMAGE_SCALING: &str = "enable-scaling-clipped-images";
pub const CC_LAYER_TREE_TEST_NO_TIMEOUT: &str = "cc-layer-tree-test-no-timeout";
pub const CC_LAYER_TREE_TEST_LONG_TIMEOUT: &str = "cc-layer-tree-test-long-timeout";
pub const CC_SCROLL_ANIMATION_DURATION_FOR_TESTING: &str =
    "cc-scroll-animation-duration-in-seconds";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cc_file() {
        assert_eq!("disable-threaded-animation", DISABLE_THREADED_ANIMATION);
        assert_eq!(
            "top-controls-hide-threshold",
            BROWSER_CONTROLS_HIDE_THRESHOLD
        );
        assert_eq!("renderpass", COMPOSITED_RENDER_PASS_BORDERS);
        assert_eq!("surface", COMPOSITED_SURFACE_BORDERS);
        assert_eq!("layer", COMPOSITED_LAYER_BORDERS);
        assert_eq!("show-screenspace-rects", SHOW_SCREEN_SPACE_RECTS);
        assert_eq!("ui-show-screenspace-rects", UI_SHOW_SCREEN_SPACE_RECTS);
        assert_eq!(
            "enable-scaling-clipped-images",
            ENABLE_CLIPPED_IMAGE_SCALING
        );
        assert_eq!(
            "cc-scroll-animation-duration-in-seconds",
            CC_SCROLL_ANIMATION_DURATION_FOR_TESTING
        );
    }

    #[test]
    fn debug_only_switch_is_defined_with_dcheck_build() {
        #[cfg(debug_assertions)]
        assert_eq!(
            "log-on-ui-double-background-blur",
            LOG_ON_UI_DOUBLE_BACKGROUND_BLUR
        );
    }

    #[test]
    fn names_are_unique() {
        let mut names = vec![
            DISABLE_THREADED_ANIMATION,
            DISABLE_COMPOSITED_ANTIALIASING,
            DISABLE_MAIN_FRAME_BEFORE_ACTIVATION,
            ENABLE_MAIN_FRAME_BEFORE_ACTIVATION,
            DISABLE_CHECKER_IMAGING,
            BROWSER_CONTROLS_HIDE_THRESHOLD,
            BROWSER_CONTROLS_SHOW_THRESHOLD,
            SLOW_DOWN_RASTER_SCALE_FACTOR,
            CHECK_DAMAGE_EARLY,
            ENABLE_GPU_BENCHMARKING,
            DISABLE_LAYER_TREE_HOST_MEMORY_PRESSURE,
            NUM_RASTER_THREADS,
            SHOW_COMPOSITED_LAYER_BORDERS,
            UI_SHOW_COMPOSITED_LAYER_BORDERS,
            COMPOSITED_RENDER_PASS_BORDERS,
            COMPOSITED_SURFACE_BORDERS,
            COMPOSITED_LAYER_BORDERS,
            DUMP_COMPOSITOR_FRAME,
            SHOW_FPS_COUNTER,
            UI_SHOW_FPS_COUNTER,
            SHOW_LAYER_ANIMATION_BOUNDS,
            UI_SHOW_LAYER_ANIMATION_BOUNDS,
            SHOW_PROPERTY_CHANGED_RECTS,
            UI_SHOW_PROPERTY_CHANGED_RECTS,
            SHOW_SURFACE_DAMAGE_RECTS,
            UI_SHOW_SURFACE_DAMAGE_RECTS,
            SHOW_SCREEN_SPACE_RECTS,
            UI_SHOW_SCREEN_SPACE_RECTS,
            ENABLE_CLIPPED_IMAGE_SCALING,
            CC_LAYER_TREE_TEST_NO_TIMEOUT,
            CC_LAYER_TREE_TEST_LONG_TIMEOUT,
            CC_SCROLL_ANIMATION_DURATION_FOR_TESTING,
        ];
        #[cfg(debug_assertions)]
        names.push(LOG_ON_UI_DOUBLE_BACKGROUND_BLUR);
        assert_eq!(32 + usize::from(cfg!(debug_assertions)), names.len());
        names.sort_unstable();
        names.dedup();
        assert_eq!(32 + usize::from(cfg!(debug_assertions)), names.len());
    }
}
