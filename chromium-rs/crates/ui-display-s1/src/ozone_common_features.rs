// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/ozone/common/features.{h,cc}`.
//!
//! The C++ functions read the process-wide `base::FeatureList`. Here each
//! function takes the list to read, as a `chromium_base::feature::FeatureList`.
//! The features are `static`s, and the parameter of `kWaylandUnscaledTouchpadScrolling`
//! is a `FeatureParam` that refers to the feature.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `kWaylandOverlayDelegation`. Subsurfaces for delegation, not delegated
/// compositing.
pub static WAYLAND_OVERLAY_DELEGATION: Feature = Feature {
    name: "WaylandOverlayDelegation",
    enabled_by_default: false,
};

/// `kWaylandFractionalScaleV1`: support for the fractional_scale_v1 protocol.
pub static WAYLAND_FRACTIONAL_SCALE_V1: Feature = Feature {
    name: "WaylandFractionalScaleV1",
    enabled_by_default: true,
};

/// `kWaylandWindowOcclusion`.
pub static WAYLAND_WINDOW_OCCLUSION: Feature = Feature {
    name: "WaylandWindowOcclusion",
    enabled_by_default: true,
};

/// `kWaylandXdgToplevelDrag`. Defined in the `.cc` file only.
static WAYLAND_XDG_TOPLEVEL_DRAG: Feature = Feature {
    name: "WaylandXdgToplevelDrag",
    enabled_by_default: true,
};

/// `kPrettyPrintDrmModesetConfigLogs`.
pub static PRETTY_PRINT_DRM_MODESET_CONFIG_LOGS: Feature = Feature {
    name: "PrettyPrintDrmModesetConfigLogs",
    enabled_by_default: false,
};

/// `kUseDynamicCursorSize`: the smallest cursor plane size that fits the bitmap.
pub static USE_DYNAMIC_CURSOR_SIZE: Feature = Feature {
    name: "UseDynamicCursorSize",
    enabled_by_default: true,
};

/// `kDispatchPointerEventsOnFrameEvent`.
pub static DISPATCH_POINTER_EVENTS_ON_FRAME_EVENT: Feature = Feature {
    name: "DispatchPointerEventsOnFrameEvent",
    enabled_by_default: false,
};

/// `kDispatchTouchEventsOnFrameEvent`.
pub static DISPATCH_TOUCH_EVENTS_ON_FRAME_EVENT: Feature = Feature {
    name: "DispatchTouchEventsOnFrameEvent",
    enabled_by_default: false,
};

/// `kWaylandUnscaledTouchpadScrolling`: touchpad scroll events in the new scaled
/// surface coordinates.
pub static WAYLAND_UNSCALED_TOUCHPAD_SCROLLING: Feature = Feature {
    name: "WaylandUnscaledTouchpadScrolling",
    enabled_by_default: false,
};

/// `kWaylandUnscaledTouchpadScrollingNewFactor`: the parameter
/// `scroll_scaling_factor`, 2.5 by default.
pub static WAYLAND_UNSCALED_TOUCHPAD_SCROLLING_NEW_FACTOR: FeatureParam<f64> = FeatureParam {
    feature: &WAYLAND_UNSCALED_TOUCHPAD_SCROLLING,
    name: "scroll_scaling_factor",
    default: 2.5,
};

/// `kWaylandCedillaCompose`: kill switch for the cedilla compose.
pub static WAYLAND_CEDILLA_COMPOSE: Feature = Feature {
    name: "WaylandCedillaCompose",
    enabled_by_default: true,
};

/// `kWaylandXkbCompose`: compose through libxkbcommon.
pub static WAYLAND_XKB_COMPOSE: Feature = Feature {
    name: "WaylandXkbCompose",
    enabled_by_default: true,
};

/// `kWaylandXxPip`: kill switch for the xx_pip_shell_v1 global.
pub static WAYLAND_XX_PIP: Feature = Feature {
    name: "WaylandXxPip",
    enabled_by_default: true,
};

/// `IsWaylandOverlayDelegationEnabled`.
pub fn is_wayland_overlay_delegation_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_OVERLAY_DELEGATION)
}

/// `IsWaylandFractionalScaleV1Enabled`.
pub fn is_wayland_fractional_scale_v1_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_FRACTIONAL_SCALE_V1)
}

/// `IsWaylandWindowOcclusionEnabled`.
pub fn is_wayland_window_occlusion_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_WINDOW_OCCLUSION)
}

/// `IsWaylandXdgToplevelDragEnabled`.
pub fn is_wayland_xdg_toplevel_drag_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_XDG_TOPLEVEL_DRAG)
}

/// `IsPrettyPrintDrmModesetConfigLogsEnabled`.
pub fn is_pretty_print_drm_modeset_config_logs_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&PRETTY_PRINT_DRM_MODESET_CONFIG_LOGS)
}

/// `IsUseDynamicCursorSizeEnabled`.
pub fn is_use_dynamic_cursor_size_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&USE_DYNAMIC_CURSOR_SIZE)
}

/// `IsDispatchPointerEventsOnFrameEventEnabled`.
pub fn is_dispatch_pointer_events_on_frame_event_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DISPATCH_POINTER_EVENTS_ON_FRAME_EVENT)
}

/// `IsDispatchTouchEventsOnFrameEventEnabled`.
pub fn is_dispatch_touch_events_on_frame_event_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DISPATCH_TOUCH_EVENTS_ON_FRAME_EVENT)
}

/// `IsWaylandUnscaledTouchpadScrollingEnabled`.
pub fn is_wayland_unscaled_touchpad_scrolling_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_UNSCALED_TOUCHPAD_SCROLLING)
}

/// `GetWaylandUnscaledTouchpadScrollingNewFactor`: the parameter's value, or the
/// default when the feature is off or the value does not parse.
pub fn get_wayland_unscaled_touchpad_scrolling_new_factor(features: &FeatureList) -> f64 {
    WAYLAND_UNSCALED_TOUCHPAD_SCROLLING_NEW_FACTOR.get(features)
}

/// `IsWaylandXkbComposeEnabled`.
pub fn is_wayland_xkb_compose_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WAYLAND_XKB_COMPOSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_feature_declarations() {
        let features = FeatureList::default();
        assert!(!is_wayland_overlay_delegation_enabled(&features));
        assert!(is_wayland_fractional_scale_v1_enabled(&features));
        assert!(is_wayland_window_occlusion_enabled(&features));
        assert!(is_wayland_xdg_toplevel_drag_enabled(&features));
        assert!(!is_pretty_print_drm_modeset_config_logs_enabled(&features));
        assert!(is_use_dynamic_cursor_size_enabled(&features));
        assert!(!is_dispatch_pointer_events_on_frame_event_enabled(
            &features
        ));
        assert!(!is_dispatch_touch_events_on_frame_event_enabled(&features));
        assert!(!is_wayland_unscaled_touchpad_scrolling_enabled(&features));
        assert!(is_wayland_xkb_compose_enabled(&features));
    }

    #[test]
    fn the_scroll_factor_is_2_5_unless_the_parameter_parses() {
        let mut features = FeatureList::default();
        assert_eq!(
            get_wayland_unscaled_touchpad_scrolling_new_factor(&features),
            2.5
        );
        features.set_param(
            &WAYLAND_UNSCALED_TOUCHPAD_SCROLLING,
            "scroll_scaling_factor",
            "4",
        );
        // The feature is off, so the parameter is not read.
        assert_eq!(
            get_wayland_unscaled_touchpad_scrolling_new_factor(&features),
            2.5
        );
        features.set_enabled(&WAYLAND_UNSCALED_TOUCHPAD_SCROLLING, true);
        assert_eq!(
            get_wayland_unscaled_touchpad_scrolling_new_factor(&features),
            4.0
        );
        features.set_param(
            &WAYLAND_UNSCALED_TOUCHPAD_SCROLLING,
            "scroll_scaling_factor",
            "x",
        );
        assert_eq!(
            get_wayland_unscaled_touchpad_scrolling_new_factor(&features),
            2.5
        );
    }

    #[test]
    fn overrides_switch_a_feature_on_and_off() {
        let mut features = FeatureList::default();
        features.set_enabled(&WAYLAND_OVERLAY_DELEGATION, true);
        features.set_enabled(&WAYLAND_XKB_COMPOSE, false);
        assert!(is_wayland_overlay_delegation_enabled(&features));
        assert!(!is_wayland_xkb_compose_enabled(&features));
    }
}
