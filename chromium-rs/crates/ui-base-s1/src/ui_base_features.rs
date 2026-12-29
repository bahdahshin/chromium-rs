// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ui_base_features.{h,cc}`: the feature flags of the UI base
//! layer, their field trial parameters, and the functions that read them.
//!
//! C++ reads the global `base::FeatureList`. Here each function takes the
//! `FeatureList` to read, as the feature helpers of `chromium-base` do. A
//! `FeatureList::default()` gives the default state of every feature.
//!
//! The defaults are those of Linux, which is also the default for every
//! platform this port does not name. Where ChromeOS has a different default, the
//! feature's doc comment says so. `kTouchTextEditingRedesign` and
//! `kEnablePixelCanvasRecording` are true on ChromeOS and false on Linux.
//! `kEnableGestureBeginEndTypes` is the other way round: false on ChromeOS and
//! true on Linux.
//!
//! The static caches of the C++ (`static const bool ... = IsEnabled(...)`) are
//! not kept. Each function reads the list it is given.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::TimeDelta;

/// `base::FeatureParam<T>`: a parameter of a feature, with its default.
#[derive(Clone, Copy, Debug)]
pub struct FeatureParam<T> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
}

/// Parses the text of a parameter. `None` means the value is empty or invalid,
/// and the default is used.
pub trait ParamValue: Sized {
    fn parse_param(text: &str) -> Option<Self>;
}

impl ParamValue for bool {
    fn parse_param(text: &str) -> Option<Self> {
        match text {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
}

impl ParamValue for i32 {
    fn parse_param(text: &str) -> Option<Self> {
        chromium_base::strings::string_to_int(text)
    }
}

impl ParamValue for f64 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse::<f64>().ok()
    }
}

impl<T: ParamValue + Copy> FeatureParam<T> {
    /// `base::FeatureParam<T>::Get()`. The default is returned when the feature
    /// is off, the parameter is not set, or its value does not parse.
    pub fn get(&self, features: &FeatureList) -> T {
        features
            .param(self.feature, self.name)
            .and_then(T::parse_param)
            .unwrap_or(self.default)
    }
}

impl FeatureParam<&'static str> {
    /// `base::FeatureParam<std::string>::Get()`. A parameter that is set is
    /// returned as it is, even when it is empty.
    pub fn get_string(&self, features: &FeatureList) -> String {
        features
            .param(self.feature, self.name)
            .unwrap_or(self.default)
            .to_owned()
    }
}

/// `ui::ShortcutMappingPrefDelegate` (ChromeOS). It is not ported. The caller
/// implements it, and passes `None` when the delegate is not initialized.
pub trait ShortcutMappingPrefDelegate {
    /// `IsDeviceEnterpriseManaged`.
    fn is_device_enterprise_managed(&self) -> bool;
    /// `IsI18nShortcutPrefEnabled`.
    fn is_i18n_shortcut_pref_enabled(&self) -> bool;
}

// Feature flags, in the order of the C++ files. The names are the C++ names
// without the leading `k`, as `BASE_FEATURE` gives them.

/// If enabled, an empty GestureScrollUpdate is made for a TouchMove that had no
/// gestures, and both events are sent together.
pub const SEND_EMPTY_GESTURE_SCROLL_UPDATE: Feature = Feature {
    name: "SendEmptyGestureScrollUpdate",
    enabled_by_default: true,
};
/// `kSendEmptyGestureScrollUpdateFilterOutEmptyUpdates`.
pub const SEND_EMPTY_GESTURE_SCROLL_UPDATE_FILTER_OUT_EMPTY_UPDATES: FeatureParam<bool> =
    FeatureParam {
        feature: &SEND_EMPTY_GESTURE_SCROLL_UPDATE,
        name: "filter_out_empty_updates",
        default: false,
    };

/// `kExperimentalFlingAnimation`: a fling curve based on native Windows apps.
pub const EXPERIMENTAL_FLING_ANIMATION: Feature = Feature {
    name: "ExperimentalFlingAnimation",
    enabled_by_default: true,
};
/// `kDesktopFlingCurveOnAndroid` (Android).
pub const DESKTOP_FLING_CURVE_ON_ANDROID: Feature = Feature {
    name: "DesktopFlingCurveOnAndroid",
    enabled_by_default: false,
};
/// `kSuppressOverscrollGlow` (Android).
pub const SUPPRESS_OVERSCROLL_GLOW: Feature = Feature {
    name: "SuppressOverscrollGlow",
    enabled_by_default: false,
};

/// `kFocusFollowsCursor`: focus follows the cursor.
pub const FOCUS_FOLLOWS_CURSOR: Feature = Feature {
    name: "FocusFollowsCursor",
    enabled_by_default: false,
};
/// `kDragDropOnlySynthesizeHttpOrHttpsUrlsFromText`.
pub const DRAG_DROP_ONLY_SYNTHESIZE_HTTP_OR_HTTPS_URLS_FROM_TEXT: Feature = Feature {
    name: "DragDropOnlySynthesizeHttpOrHttpsUrlsFromText",
    enabled_by_default: true,
};
/// `kDarkModeTranslucentDisabledControls`: a kill switch.
pub const DARK_MODE_TRANSLUCENT_DISABLED_CONTROLS: Feature = Feature {
    name: "DarkModeTranslucentDisabledControls",
    enabled_by_default: true,
};
/// `kSystemKeyboardLock`: system keyboard capture through the keyboard lock API.
pub const SYSTEM_KEYBOARD_LOCK: Feature = Feature {
    name: "SystemKeyboardLock",
    enabled_by_default: true,
};
/// `kUiCompositorScrollWithLayers`. On Apple it is true, and elsewhere false.
pub const UI_COMPOSITOR_SCROLL_WITH_LAYERS: Feature = Feature {
    name: "UiCompositorScrollWithLayers",
    enabled_by_default: false,
};
/// `kUiCompositorUsesLayerLists`.
pub const UI_COMPOSITOR_USES_LAYER_LISTS: Feature = Feature {
    name: "UiCompositorUsesLayerLists",
    enabled_by_default: false,
};
/// `kUiGpuRasterization`: GPU rasterization for UI drawing.
pub const UI_GPU_RASTERIZATION: Feature = Feature {
    name: "UiGpuRasterization",
    enabled_by_default: true,
};
/// `kElasticOverscroll`. It is on by default on Android only.
pub const ELASTIC_OVERSCROLL: Feature = Feature {
    name: "ElasticOverscroll",
    enabled_by_default: false,
};
/// `kLimitScrollDeltaToScrollerSize`.
pub const LIMIT_SCROLL_DELTA_TO_SCROLLER_SIZE: Feature = Feature {
    name: "LimitScrollDeltaToScrollerSize",
    enabled_by_default: true,
};

/// `kCalculateNativeWinOcclusion` (Windows).
pub const CALCULATE_NATIVE_WIN_OCCLUSION: Feature = Feature {
    name: "CalculateNativeWinOcclusion",
    enabled_by_default: true,
};
/// `kApplyNativeOcclusionToCompositor` (Windows).
pub const APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR: Feature = Feature {
    name: "ApplyNativeOcclusionToCompositor",
    enabled_by_default: false,
};
/// `kAlwaysTrackNativeWindowOcclusionForTest` (Windows).
pub const ALWAYS_TRACK_NATIVE_WINDOW_OCCLUSION_FOR_TEST: Feature = Feature {
    name: "AlwaysTrackNativeWindowOcclusionForTest",
    enabled_by_default: false,
};
/// `kRecalculateNativeWinOcclusionOnWindowDestroy` (Windows).
pub const RECALCULATE_NATIVE_WIN_OCCLUSION_ON_WINDOW_DESTROY: Feature = Feature {
    name: "RecalculateNativeWinOcclusionOnWindowDestroy",
    enabled_by_default: true,
};
/// `kFilterNativeWinOcclusionLocationChanges` (Windows).
pub const FILTER_NATIVE_WIN_OCCLUSION_LOCATION_CHANGES: Feature = Feature {
    name: "FilterNativeWinOcclusionLocationChanges",
    enabled_by_default: true,
};
/// `kApplyNativeOcclusionToCompositorType`: the parameter of
/// [`APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR`] (Windows).
pub const APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR_TYPE: FeatureParam<&'static str> = FeatureParam {
    feature: &APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR,
    name: "type",
    default: "",
};
/// The value of that parameter for the `release` behaviour.
pub const APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR_TYPE_RELEASE: &str = "release";
/// The value of that parameter for the `throttle` behaviour.
pub const APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR_TYPE_THROTTLE: &str = "throttle";
/// The value of that parameter for the `throttle_and_release` behaviour.
pub const APPLY_NATIVE_OCCLUSION_TO_COMPOSITOR_TYPE_THROTTLE_AND_RELEASE: &str =
    "throttle_and_release";
/// `kHideCursorWhileTyping` (Windows).
pub const HIDE_CURSOR_WHILE_TYPING: Feature = Feature {
    name: "HideCursorWhileTyping",
    enabled_by_default: true,
};

/// `kOnlyUseWindowResizeHelperOnResize` (Apple).
pub const ONLY_USE_WINDOW_RESIZE_HELPER_ON_RESIZE: Feature = Feature {
    name: "OnlyUseWindowResizeHelperOnResize",
    enabled_by_default: true,
};
/// `kCAContextFenceOnResize` (Apple).
pub const CA_CONTEXT_FENCE_ON_RESIZE: Feature = Feature {
    name: "CAContextFenceOnResize",
    enabled_by_default: true,
};
/// `kAsyncLiveResize` (Apple).
pub const ASYNC_LIVE_RESIZE: Feature = Feature {
    name: "AsyncLiveResize",
    enabled_by_default: true,
};
/// `kAlphaInsteadOfCATransaction` (Apple).
pub const ALPHA_INSTEAD_OF_CA_TRANSACTION: Feature = Feature {
    name: "AlphaInsteadOfCATransaction",
    enabled_by_default: true,
};
/// `kDetectSpaceChangeViaOcclusion` (Apple).
pub const DETECT_SPACE_CHANGE_VIA_OCCLUSION: Feature = Feature {
    name: "DetectSpaceChangeViaOcclusion",
    enabled_by_default: false,
};
/// `kMacDirectTouchEvents` (Apple). Its accessor is not ported, because it
/// depends on the macOS version.
pub const MAC_DIRECT_TOUCH_EVENTS: Feature = Feature {
    name: "MacDirectTouchEvents",
    enabled_by_default: false,
};

/// `kDeprecateAltClick` (ChromeOS).
pub const DEPRECATE_ALT_CLICK: Feature = Feature {
    name: "DeprecateAltClick",
    enabled_by_default: false,
};
/// `kNotificationsIgnoreRequireInteraction` (ChromeOS).
pub const NOTIFICATIONS_IGNORE_REQUIRE_INTERACTION: Feature = Feature {
    name: "NotificationsIgnoreRequireInteraction",
    enabled_by_default: true,
};

/// `kOzoneBubblesUsePlatformWidgets` (Ozone).
pub const OZONE_BUBBLES_USE_PLATFORM_WIDGETS: Feature = Feature {
    name: "OzoneBubblesUsePlatformWidgets",
    enabled_by_default: true,
};
/// `kWaylandTextInputV3` (Ozone).
pub const WAYLAND_TEXT_INPUT_V3: Feature = Feature {
    name: "WaylandTextInputV3",
    enabled_by_default: true,
};
/// `kWaylandSessionManagement` (Ozone).
pub const WAYLAND_SESSION_MANAGEMENT: Feature = Feature {
    name: "WaylandSessionManagement",
    enabled_by_default: true,
};
/// `kWaylandExternalBeginFrameSource` (Ozone).
pub const WAYLAND_EXTERNAL_BEGIN_FRAME_SOURCE: Feature = Feature {
    name: "WaylandExternalBeginFrameSource",
    enabled_by_default: false,
};
/// `kWaylandTextScaleTextOnly` (Ozone): the text scale only scales text.
pub const WAYLAND_TEXT_SCALE_TEXT_ONLY: Feature = Feature {
    name: "WaylandTextScaleTextOnly",
    enabled_by_default: false,
};

/// `kGlobalShortcutsPortalPreferredTrigger` (Linux).
pub const GLOBAL_SHORTCUTS_PORTAL_PREFERRED_TRIGGER: Feature = Feature {
    name: "GlobalShortcutsPortalPreferredTrigger",
    enabled_by_default: true,
};

/// `kSystemCursorSizeSupported`. It is on by default on Windows only.
pub const SYSTEM_CURSOR_SIZE_SUPPORTED: Feature = Feature {
    name: "SystemCursorSizeSupported",
    enabled_by_default: false,
};
/// `kUseCursorEventHook`: a WinEvent hook for the cursor visibility (Windows).
pub const USE_CURSOR_EVENT_HOOK: Feature = Feature {
    name: "UseCursorEventHook",
    enabled_by_default: false,
};

/// `kKeyboardAccessibleTooltip`: keyboard-accessible tooltips in page content.
pub const KEYBOARD_ACCESSIBLE_TOOLTIP: Feature = Feature {
    name: "KeyboardAccessibleTooltip",
    enabled_by_default: false,
};
/// `kApplyScrollRailingInRenderer`.
pub const APPLY_SCROLL_RAILING_IN_RENDERER: Feature = Feature {
    name: "ApplyScrollRailingInRenderer",
    enabled_by_default: true,
};

/// `kSynchronousPageFlipTesting`: the synchronous page flip test API.
pub const SYNCHRONOUS_PAGE_FLIP_TESTING: Feature = Feature {
    name: "SynchronousPageFlipTesting",
    enabled_by_default: true,
};

/// `kResamplingScrollEventsExperimentalPrediction`: a latency of +3.3ms.
pub const RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION: Feature = Feature {
    name: "ResamplingScrollEventsExperimentalPrediction",
    enabled_by_default: false,
};
/// `kResampleScrollEventsLatency`: experimental resample latency.
pub const RESAMPLE_SCROLL_EVENTS_LATENCY: Feature = Feature {
    name: "ResampleScrollEventsLatency",
    enabled_by_default: false,
};
/// The `mode` parameter: `fixed_ms` or `fractional`.
pub const RESAMPLE_LATENCY_MODE_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &RESAMPLE_SCROLL_EVENTS_LATENCY,
    name: "mode",
    default: RESAMPLE_LATENCY_MODE_FIXED_MS,
};
/// The `value` parameter: the latency for the chosen mode.
pub const RESAMPLE_LATENCY_VALUE_PARAM: FeatureParam<f64> = FeatureParam {
    feature: &RESAMPLE_SCROLL_EVENTS_LATENCY,
    name: "value",
    default: -5.0,
};
/// A value of the `mode` parameter: a fixed latency in milliseconds.
pub const RESAMPLE_LATENCY_MODE_FIXED_MS: &str = "fixed_ms";
/// A value of the `mode` parameter: a fractional latency.
pub const RESAMPLE_LATENCY_MODE_FRACTIONAL: &str = "fractional";

/// The predictor names, for the `predictor` parameter of the resampling feature.
pub const PREDICTOR_NAME_LSQ: &str = "lsq";
/// See [`PREDICTOR_NAME_LSQ`].
pub const PREDICTOR_NAME_KALMAN: &str = "kalman";
/// See [`PREDICTOR_NAME_LSQ`].
pub const PREDICTOR_NAME_LINEAR_FIRST: &str = "linear_first";
/// See [`PREDICTOR_NAME_LSQ`].
pub const PREDICTOR_NAME_LINEAR_SECOND: &str = "linear_second";
/// See [`PREDICTOR_NAME_LSQ`].
pub const PREDICTOR_NAME_LINEAR_RESAMPLING: &str = "linear_resampling";
/// See [`PREDICTOR_NAME_LSQ`].
pub const PREDICTOR_NAME_EMPTY: &str = "empty";

/// The prediction type that uses the frames.
pub const PREDICTION_TYPE_FRAMES_BASED: &str = "frames";
/// A default prediction type, with a variation of 0.25.
pub const PREDICTION_TYPE_DEFAULT_FRAMES_VARIATION1: &str = "0.25";
/// A default prediction type, with a variation of 0.375.
pub const PREDICTION_TYPE_DEFAULT_FRAMES_VARIATION2: &str = "0.375";
/// A default prediction type, with a variation of 0.5.
pub const PREDICTION_TYPE_DEFAULT_FRAMES_VARIATION3: &str = "0.5";

/// The filter names, for the `filter` parameter of the scroll prediction feature.
pub const FILTER_NAME_EMPTY: &str = "empty_filter";
/// See [`FILTER_NAME_EMPTY`].
pub const FILTER_NAME_ONE_EURO: &str = "one_euro_filter";

/// `kSwipeToMoveCursor` (Android).
pub const SWIPE_TO_MOVE_CURSOR: Feature = Feature {
    name: "SwipeToMoveCursor",
    enabled_by_default: false,
};
/// `kUIDebugTools`: UI debugging tools, such as shortcuts.
pub const UI_DEBUG_TOOLS: Feature = Feature {
    name: "ui-debug-tools",
    enabled_by_default: false,
};
/// `kEnableVariableRefreshRateAlwaysOn`.
pub const ENABLE_VARIABLE_REFRESH_RATE_ALWAYS_ON: Feature = Feature {
    name: "EnableVariableRefreshRateAlwaysOn",
    enabled_by_default: false,
};
/// `kBubbleMetricsApi`.
pub const BUBBLE_METRICS_API: Feature = Feature {
    name: "BubbleMetricsApi",
    enabled_by_default: false,
};
/// `kUseGammaContrastRegistrySettings` (Windows).
pub const USE_GAMMA_CONTRAST_REGISTRY_SETTINGS: Feature = Feature {
    name: "UseGammaContrastRegistrySettings",
    enabled_by_default: true,
};
/// `kBubbleFrameViewTitleIsHeading`.
pub const BUBBLE_FRAME_VIEW_TITLE_IS_HEADING: Feature = Feature {
    name: "BubbleFrameViewTitleIsHeading",
    enabled_by_default: true,
};
/// `kEnableGestureBeginEndTypes`. It is on by default on Linux, and off on
/// ChromeOS.
pub const ENABLE_GESTURE_BEGIN_END_TYPES: Feature = Feature {
    name: "EnableGestureBeginEndTypes",
    enabled_by_default: true,
};
/// `kUseUtf8EncodingForSvgImage`.
pub const USE_UTF8_ENCODING_FOR_SVG_IMAGE: Feature = Feature {
    name: "UseUtf8EncodingForSvgImage",
    enabled_by_default: true,
};
/// `kWriteBookmarkWithoutTitle`.
pub const WRITE_BOOKMARK_WITHOUT_TITLE: Feature = Feature {
    name: "WriteBookmarkWithoutTitle",
    enabled_by_default: true,
};
/// `kAsyncFullscreenWindowState`.
pub const ASYNC_FULLSCREEN_WINDOW_STATE: Feature = Feature {
    name: "AsyncFullscreenWindowState",
    enabled_by_default: false,
};
/// `kNonBlockingOsClipboardReads`.
pub const NON_BLOCKING_OS_CLIPBOARD_READS: Feature = Feature {
    name: "NonBlockingOsClipboardReads",
    enabled_by_default: true,
};
/// `kEnablePixelCanvasRecording`. It is on by default on ChromeOS, and off on
/// Linux.
pub const ENABLE_PIXEL_CANVAS_RECORDING: Feature = Feature {
    name: "enable-pixel-canvas-recording",
    enabled_by_default: false,
};
/// `kHandleIMESpanChangesOnUpdateComposition`.
pub const HANDLE_IME_SPAN_CHANGES_ON_UPDATE_COMPOSITION: Feature = Feature {
    name: "HandleIMESpanChangesOnUpdateComposition",
    enabled_by_default: true,
};
/// `kTSFHonorAutocorrectOff` (Windows): a kill switch for the autocorrect
/// attribute.
pub const TSF_HONOR_AUTOCORRECT_OFF: Feature = Feature {
    name: "TSFHonorAutocorrectOff",
    enabled_by_default: true,
};
/// `kStringWidthCache`.
pub const STRING_WIDTH_CACHE: Feature = Feature {
    name: "StringWidthCache",
    enabled_by_default: true,
};
/// `kUseClipboardStrictVirtualFileCheck` (Windows).
pub const USE_CLIPBOARD_STRICT_VIRTUAL_FILE_CHECK: Feature = Feature {
    name: "UseClipboardStrictVirtualFileCheck",
    enabled_by_default: true,
};
/// `kAsyncVirtualFileExtraction` (Windows).
pub const ASYNC_VIRTUAL_FILE_EXTRACTION: Feature = Feature {
    name: "AsyncVirtualFileExtraction",
    enabled_by_default: true,
};
/// `kVirtualFileChunkedRead` (Windows).
pub const VIRTUAL_FILE_CHUNKED_READ: Feature = Feature {
    name: "VirtualFileChunkedRead",
    enabled_by_default: true,
};
/// `kCompensateGestureScrollUpdateLatency`. It is on by default on Android only.
pub const COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY: Feature = Feature {
    name: "CompensateGestureScrollUpdateLatency",
    enabled_by_default: false,
};
/// `kCompensationExpectedLatencyMs`.
pub const COMPENSATION_EXPECTED_LATENCY_MS: FeatureParam<i32> = FeatureParam {
    feature: &COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY,
    name: "expected_latency_ms",
    default: 25,
};
/// `kCompensationAcceptableLatencyMs`.
pub const COMPENSATION_ACCEPTABLE_LATENCY_MS: FeatureParam<i32> = FeatureParam {
    feature: &COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY,
    name: "acceptable_latency_ms",
    default: 50,
};

/// `kGlassFrame`: the glass frame of Glow Up.
pub const GLASS_FRAME: Feature = Feature {
    name: "GlassFrame",
    enabled_by_default: false,
};
/// `kGlassExpandOnHoverEnabled`.
pub const GLASS_EXPAND_ON_HOVER_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &GLASS_FRAME,
    name: "GlassExpandOnHoverEnabled",
    default: true,
};
/// `kGlassFrameEnabledByDefault`.
pub const GLASS_FRAME_ENABLED_BY_DEFAULT: FeatureParam<bool> = FeatureParam {
    feature: &GLASS_FRAME,
    name: "GlassFrameEnabledByDefault",
    default: true,
};
/// `kRoundedIcons`.
pub const ROUNDED_ICONS: Feature = Feature {
    name: "RoundedIcons",
    enabled_by_default: true,
};
/// `kWebUIRoundedIcons`.
pub const WEB_UI_ROUNDED_ICONS: Feature = Feature {
    name: "WebUIRoundedIcons",
    enabled_by_default: true,
};
/// `kChromeDarkNeutrals26`: the dark neutrals of the theme palette. It is on by
/// default off Android.
pub const CHROME_DARK_NEUTRALS26: Feature = Feature {
    name: "ChromeDarkNeutrals26",
    enabled_by_default: true,
};
/// `kDarkModeSurfaceTokens`.
pub const DARK_MODE_SURFACE_TOKENS: Feature = Feature {
    name: "DarkModeSurfaceTokens",
    enabled_by_default: false,
};
/// `kUsePortalAccentColor` (Linux and ChromeOS): the system accent colour from
/// the portal.
pub const USE_PORTAL_ACCENT_COLOR: Feature = Feature {
    name: "UsePortalAccentColor",
    enabled_by_default: true,
};

/// `kThemeChangeOptimization`.
pub const THEME_CHANGE_OPTIMIZATION: Feature = Feature {
    name: "ThemeChangeOptimization",
    enabled_by_default: false,
};
/// `kThemeChangeOptimizationV2`.
pub const THEME_CHANGE_OPTIMIZATION_V2: Feature = Feature {
    name: "ThemeChangeOptimizationV2",
    enabled_by_default: false,
};
/// `kRemoveEnsureRFHVisibilityConsistent`: a kill switch.
pub const REMOVE_ENSURE_RFH_VISIBILITY_CONSISTENT: Feature = Feature {
    name: "RemoveEnsureRFHVisibilityConsistent",
    enabled_by_default: true,
};
/// `kColorIdCssStyleSheetOptimization`.
pub const COLOR_ID_CSS_STYLE_SHEET_OPTIMIZATION: Feature = Feature {
    name: "ColorIdCssStyleSheetOptimization",
    enabled_by_default: false,
};
/// `kColorIdCssStyleSheetCache`.
pub const COLOR_ID_CSS_STYLE_SHEET_CACHE: Feature = Feature {
    name: "ColorIdCssStyleSheetCache",
    enabled_by_default: false,
};
/// `kWebUIVersionedColorsCss`.
pub const WEB_UI_VERSIONED_COLORS_CSS: Feature = Feature {
    name: "WebUIVersionedColorsCss",
    enabled_by_default: false,
};
/// `kOmitNativeFrameOnShadowlessMenus`.
pub const OMIT_NATIVE_FRAME_ON_SHADOWLESS_MENUS: Feature = Feature {
    name: "OmitNativeFrameOnShadowlessMenus",
    enabled_by_default: false,
};
/// `kChildWindowRealignedOnWidgetMove`.
pub const CHILD_WINDOW_REALIGNED_ON_WIDGET_MOVE: Feature = Feature {
    name: "ChildWindowRealignedOnWidgetMove",
    enabled_by_default: false,
};

// Functions. Each one reads the feature list it is given.

/// `features::IsDeprecateAltClickEnabled` (ChromeOS).
pub fn is_deprecate_alt_click_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&DEPRECATE_ALT_CLICK)
}

/// `features::IsNotificationsIgnoreRequireInteractionEnabled` (ChromeOS).
pub fn is_notifications_ignore_require_interaction_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&NOTIFICATIONS_IGNORE_REQUIRE_INTERACTION)
}

/// `features::IsSystemCursorSizeSupported`.
pub fn is_system_cursor_size_supported(features: &FeatureList) -> bool {
    features.is_enabled(&SYSTEM_CURSOR_SIZE_SUPPORTED)
}

/// `features::ShouldUseCursorEventHook`.
pub fn should_use_cursor_event_hook(features: &FeatureList) -> bool {
    features.is_enabled(&USE_CURSOR_EVENT_HOOK)
}

/// `features::IsUiGpuRasterizationEnabled`.
pub fn is_ui_gpu_rasterization_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&UI_GPU_RASTERIZATION)
}

/// `features::IsImprovedKeyboardShortcutsEnabled` (ChromeOS). On an enterprise
/// managed device, the device policy decides. Otherwise the shortcuts are
/// improved. `delegate` is `None` when the delegate is not initialized.
pub fn is_improved_keyboard_shortcuts_enabled(
    delegate: Option<&dyn ShortcutMappingPrefDelegate>,
) -> bool {
    if let Some(instance) = delegate {
        if instance.is_device_enterprise_managed() {
            return instance.is_i18n_shortcut_pref_enabled();
        }
    }
    true
}

/// `features::IsTouchTextEditingRedesignEnabled`.
pub fn is_touch_text_editing_redesign_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&TOUCH_TEXT_EDITING_REDESIGN)
}

/// `features::kTouchTextEditingRedesign`. It is on by default on ChromeOS, and
/// off on Linux.
pub const TOUCH_TEXT_EDITING_REDESIGN: Feature = Feature {
    name: "TouchTextEditingRedesign",
    enabled_by_default: false,
};

/// `features::kTouchDragAndDrop`. It is on by default on ChromeOS, Android,
/// Windows and Linux.
pub const TOUCH_DRAG_AND_DROP: Feature = Feature {
    name: "TouchDragAndDrop",
    enabled_by_default: true,
};

/// `features::IsTouchDragAndDropEnabled`.
pub fn is_touch_drag_and_drop_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&TOUCH_DRAG_AND_DROP)
}

/// `features::kForcedColors`: forced colours mode for web content.
pub const FORCED_COLORS: Feature = Feature {
    name: "ForcedColors",
    enabled_by_default: true,
};

/// `features::IsForcedColorsEnabled`.
pub fn is_forced_colors_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&FORCED_COLORS)
}

/// `features::kEyeDropper`: the eye-dropper in the colour picker. It is on by
/// default on Linux and ChromeOS.
pub const EYE_DROPPER: Feature = Feature {
    name: "EyeDropper",
    enabled_by_default: true,
};

/// `features::IsEyeDropperEnabled`. The Android check of the C++ is not ported,
/// because it is for Android only.
pub fn is_eye_dropper_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&EYE_DROPPER)
}

/// `features::IsKeyboardAccessibleTooltipEnabled`.
pub fn is_keyboard_accessible_tooltip_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&KEYBOARD_ACCESSIBLE_TOOLTIP)
}

/// `features::IsSynchronousPageFlipTestingEnabled`.
pub fn is_synchronous_page_flip_testing_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SYNCHRONOUS_PAGE_FLIP_TESTING)
}

/// `features::IsSwipeToMoveCursorEnabled`. The Android check of the C++ is not
/// ported, because it is for Android only.
pub fn is_swipe_to_move_cursor_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SWIPE_TO_MOVE_CURSOR) || is_touch_text_editing_redesign_enabled(features)
}

/// `features::IsVariableRefreshRateAlwaysOn`.
pub fn is_variable_refresh_rate_always_on(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_VARIABLE_REFRESH_RATE_ALWAYS_ON)
}

/// `features::IsPixelCanvasRecordingEnabled`.
pub fn is_pixel_canvas_recording_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_PIXEL_CANVAS_RECORDING)
}

/// `features::IsHandleIMESpanChangesOnUpdateCompositionEnabled`.
pub fn is_handle_ime_span_changes_on_update_composition_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&HANDLE_IME_SPAN_CHANGES_ON_UPDATE_COMPOSITION)
}

/// `features::IsTSFHonorAutocorrectOffEnabled`.
pub fn is_tsf_honor_autocorrect_off_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&TSF_HONOR_AUTOCORRECT_OFF)
}

/// `features::IsGlassFrameEnabled`. The C++ returns true only on macOS 26 or
/// later, and false elsewhere, so on Linux the answer is always false.
pub fn is_glass_frame_enabled(_features: &FeatureList) -> bool {
    false
}

/// `features::IsRoundedIconsEnabled`.
pub fn is_rounded_icons_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ROUNDED_ICONS)
}

/// `features::IsWebUIRoundedIconsEnabled`.
pub fn is_web_ui_rounded_icons_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WEB_UI_ROUNDED_ICONS)
}

/// `features::IsColorIdCssStyleSheetOptimizationEnabled`.
pub fn is_color_id_css_style_sheet_optimization_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&COLOR_ID_CSS_STYLE_SHEET_OPTIMIZATION)
}

/// `features::IsColorIdCssStyleSheetCacheEnabled`.
pub fn is_color_id_css_style_sheet_cache_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&COLOR_ID_CSS_STYLE_SHEET_CACHE)
}

/// `features::IsThemeChangeOptimizationV2Enabled`.
pub fn is_theme_change_optimization_v2_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&THEME_CHANGE_OPTIMIZATION_V2)
}

/// The latency that the compensation feature expects, in milliseconds. It is a
/// helper for the parameters, and it converts them to a [`TimeDelta`].
pub fn compensation_expected_latency(features: &FeatureList) -> TimeDelta {
    TimeDelta::from_millis(i64::from(COMPENSATION_EXPECTED_LATENCY_MS.get(features)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Delegate {
        managed: bool,
        i18n_enabled: bool,
    }

    impl ShortcutMappingPrefDelegate for Delegate {
        fn is_device_enterprise_managed(&self) -> bool {
            self.managed
        }
        fn is_i18n_shortcut_pref_enabled(&self) -> bool {
            self.i18n_enabled
        }
    }

    #[test]
    fn defaults_follow_the_flags() {
        let features = FeatureList::default();
        assert!(is_forced_colors_enabled(&features));
        assert!(is_ui_gpu_rasterization_enabled(&features));
        assert!(is_eye_dropper_enabled(&features));
        assert!(!is_touch_text_editing_redesign_enabled(&features));
        assert!(!is_swipe_to_move_cursor_enabled(&features));
        assert!(!is_glass_frame_enabled(&features));
        assert!(!is_pixel_canvas_recording_enabled(&features));
    }

    #[test]
    fn overrides_change_the_answer() {
        let mut features = FeatureList::default();
        features.set_enabled(&TOUCH_TEXT_EDITING_REDESIGN, true);
        assert!(is_touch_text_editing_redesign_enabled(&features));
        // Swipe to move the cursor follows the touch text editing redesign.
        assert!(is_swipe_to_move_cursor_enabled(&features));
        features.set_enabled(&FORCED_COLORS, false);
        assert!(!is_forced_colors_enabled(&features));
    }

    #[test]
    fn improved_shortcuts_follow_policy() {
        assert!(is_improved_keyboard_shortcuts_enabled(None));
        let unmanaged = Delegate {
            managed: false,
            i18n_enabled: false,
        };
        assert!(is_improved_keyboard_shortcuts_enabled(Some(&unmanaged)));
        let managed_off = Delegate {
            managed: true,
            i18n_enabled: false,
        };
        assert!(!is_improved_keyboard_shortcuts_enabled(Some(&managed_off)));
    }

    #[test]
    fn parameters_use_defaults_when_feature_is_off() {
        let mut features = FeatureList::default();
        assert_eq!(COMPENSATION_EXPECTED_LATENCY_MS.get(&features), 25);
        // The feature is off, so the parameter is not read at all.
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "value", "2.5");
        assert_eq!(RESAMPLE_LATENCY_VALUE_PARAM.get(&features), -5.0);
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, true);
        assert_eq!(RESAMPLE_LATENCY_VALUE_PARAM.get(&features), 2.5);
        features.set_enabled(&COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY, true);
        features.set_param(
            &COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY,
            "expected_latency_ms",
            "40",
        );
        assert_eq!(COMPENSATION_EXPECTED_LATENCY_MS.get(&features), 40);
        features.set_param(
            &COMPENSATE_GESTURE_SCROLL_UPDATE_LATENCY,
            "expected_latency_ms",
            "x",
        );
        assert_eq!(COMPENSATION_EXPECTED_LATENCY_MS.get(&features), 25);
        assert_eq!(
            compensation_expected_latency(&features),
            TimeDelta::from_millis(25)
        );
    }

    #[test]
    fn string_parameter_and_bool_parameter() {
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, true);
        assert_eq!(
            RESAMPLE_LATENCY_MODE_PARAM.get_string(&features),
            "fixed_ms"
        );
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "mode", "fractional");
        assert_eq!(
            RESAMPLE_LATENCY_MODE_PARAM.get_string(&features),
            "fractional"
        );
        // The glass frame is off, so its parameter is the default.
        assert!(GLASS_EXPAND_ON_HOVER_ENABLED.get(&features));
        features.set_enabled(&GLASS_FRAME, true);
        features.set_param(&GLASS_FRAME, "GlassExpandOnHoverEnabled", "false");
        assert!(!GLASS_EXPAND_ON_HOVER_ENABLED.get(&features));
    }
}
