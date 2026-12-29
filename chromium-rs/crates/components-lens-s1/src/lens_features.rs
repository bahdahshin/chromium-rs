// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_features.{h,cc}`: the Lens feature flags, their
//! field trial parameters and the accessors that read them.
//!
//! C++ reads feature state from the global `base::FeatureList`. Here every
//! accessor takes the `FeatureList` to read as its first argument. Each
//! `base::FeatureParam<T>` is a [`FeatureParam`] constant, and `Get()` is
//! [`FeatureParam::get`] (or [`FeatureParam::get_string`] for strings).

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::TimeDelta;

/// `base::FeatureParam<T>`: a parameter of a feature, with its default value.
#[derive(Clone, Copy, Debug)]
pub struct FeatureParam<T> {
    pub feature: &'static Feature,
    pub name: &'static str,
    pub default: T,
}

/// Parses the text of a feature parameter. `None` means the value is empty
/// or invalid, and the default is used, as in `base::FeatureParam`.
pub trait ParamValue: Sized {
    fn parse_param(text: &str) -> Option<Self>;
}

impl<T: ParamValue + Copy> FeatureParam<T> {
    /// `base::FeatureParam<T>::Get()`. Returns the default when the feature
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
    /// returned as it is, even when empty.
    pub fn get_string(&self, features: &FeatureList) -> String {
        features
            .param(self.feature, self.name)
            .unwrap_or(self.default)
            .to_owned()
    }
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
        text.parse().ok()
    }
}

impl ParamValue for f64 {
    fn parse_param(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

/// `size_t` parameters: a negative value is invalid and gives the default.
impl ParamValue for usize {
    fn parse_param(text: &str) -> Option<Self> {
        usize::try_from(text.parse::<i32>().ok()?).ok()
    }
}

impl ParamValue for TimeDelta {
    fn parse_param(text: &str) -> Option<Self> {
        time_delta_from_string(text)
    }
}

/// `base::TimeDeltaFromString()`, which is not in `chromium-base`. It takes
/// a sequence of `<number><unit>` pairs such as `1h30m`, where a number may
/// have a fraction. The units are `ns`, `us`, `ms`, `s`, `m`, `h` and `d`.
/// Nanoseconds count as zero, because `TimeDelta` has microsecond precision.
pub fn time_delta_from_string(text: &str) -> Option<TimeDelta> {
    let (sign, mut rest) = match text.strip_prefix('-') {
        Some(rest) => (-1_i64, rest),
        None => (1_i64, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.is_empty() {
        return None;
    }
    if rest == "0" {
        return Some(TimeDelta::ZERO);
    }
    if rest == "inf" {
        return Some(if sign == 1 {
            TimeDelta::MAX
        } else {
            TimeDelta::MIN
        });
    }
    let mut micros: i64 = 0;
    while !rest.is_empty() {
        let (int_part, frac_part, frac_scale, after_number) = consume_duration_number(rest)?;
        let (unit, after_unit) = consume_duration_unit(after_number)?;
        if int_part != 0 {
            micros = micros.saturating_add(sign.saturating_mul(int_part).saturating_mul(unit));
        }
        if frac_part != 0 {
            let fraction = sign as f64 * frac_part as f64 / frac_scale as f64;
            micros = micros.saturating_add((unit as f64 * fraction) as i64);
        }
        rest = after_unit;
    }
    Some(TimeDelta::from_micros(micros))
}

/// Parses a leading decimal number. Returns the integer part, the fraction
/// as `frac_part / frac_scale`, and the rest of the input.
fn consume_duration_number(text: &str) -> Option<(i64, i64, i64, &str)> {
    let digits_len = text.bytes().take_while(u8::is_ascii_digit).count();
    let int_text = text.get(..digits_len)?;
    let mut rest = text.get(digits_len..)?;
    let int_empty = int_text.is_empty();
    let int_part: i64 = if int_empty { 0 } else { int_text.parse().ok()? };
    let Some(after_dot) = rest.strip_prefix('.') else {
        return if int_empty {
            None
        } else {
            Some((int_part, 0, 1, rest))
        };
    };
    rest = after_dot;
    let mut frac_part: i64 = 0;
    let mut frac_scale: i64 = 1;
    let frac_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    for byte in rest.bytes().take(frac_len) {
        let digit = i64::from(byte - b'0');
        if frac_scale <= i64::MAX / 10 {
            frac_part = frac_part * 10 + digit;
            frac_scale *= 10;
        }
    }
    rest = rest.get(frac_len..)?;
    if int_empty && frac_scale == 1 {
        return None;
    }
    Some((int_part, frac_part, frac_scale, rest))
}

/// Parses a leading unit. Returns the unit in microseconds and the rest.
fn consume_duration_unit(text: &str) -> Option<(i64, &str)> {
    // "ms" must come before "m" so that milliseconds are not minutes.
    const UNITS: [(&str, i64); 7] = [
        ("ns", 0),
        ("us", 1),
        ("ms", 1_000),
        ("s", 1_000_000),
        ("m", 60_000_000),
        ("h", 3_600_000_000),
        ("d", 86_400_000_000),
    ];
    UNITS
        .iter()
        .find_map(|(name, micros)| text.strip_prefix(name).map(|rest| (*micros, rest)))
}

/// `LensAimSuggestionsType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensAimSuggestionsType {
    None,
    Contextual,
    Multimodal,
}

pub const LENS_AIM_SUGGESTIONS_TYPE_NONE: &str = "None";
pub const LENS_AIM_SUGGESTIONS_TYPE_CONTEXTUAL: &str = "Contextual";
pub const LENS_AIM_SUGGESTIONS_TYPE_MULTIMODAL: &str = "Multimodal";

/// `kLensAimSuggestionsTypeOptions`.
const LENS_AIM_SUGGESTIONS_TYPE_OPTIONS: [(&str, LensAimSuggestionsType); 3] = [
    (LENS_AIM_SUGGESTIONS_TYPE_NONE, LensAimSuggestionsType::None),
    (
        LENS_AIM_SUGGESTIONS_TYPE_CONTEXTUAL,
        LensAimSuggestionsType::Contextual,
    ),
    (
        LENS_AIM_SUGGESTIONS_TYPE_MULTIMODAL,
        LensAimSuggestionsType::Multimodal,
    ),
];

impl ParamValue for LensAimSuggestionsType {
    fn parse_param(text: &str) -> Option<Self> {
        LENS_AIM_SUGGESTIONS_TYPE_OPTIONS
            .iter()
            .find(|(name, _)| *name == text)
            .map(|(_, value)| *value)
    }
}

pub const LENS_OVERLAY_ANDROID_IMPL_INTENT: &str = "intent";
pub const LENS_OVERLAY_ANDROID_IMPL_WEB_UI: &str = "webui";

// Features. The defaults are for Linux and ChromeOS, as in the C++ build.
pub const LENS_OVERLAY: Feature = Feature {
    name: "LensOverlay",
    enabled_by_default: true,
};
pub const LENS_SEND_URLS_IN_COMPOSEBOXES: Feature = Feature {
    name: "LensSendUrlsInComposeboxes",
    enabled_by_default: true,
};
pub const LENS_COMPOSEBOX_IDENTITY_DELEGATION: Feature = Feature {
    name: "LensComposeboxIdentityDelegation",
    enabled_by_default: true,
};

pub const SHOW_CONTEXTUAL_TASKS_MENU_ICON: Feature = Feature {
    name: "ShowContextualTasksMenuIcon",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_ANDROID: Feature = Feature {
    name: "LensOverlayAndroid",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_TRANSLATE_LANGUAGES: Feature = Feature {
    name: "LensOverlayTranslateLanguages",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_CONTEXTUAL_SEARCHBOX: Feature = Feature {
    name: "LensOverlayContextualSearchbox",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_HIDE_CONTEXTUAL_SEARCHBOX: Feature = Feature {
    name: "LensOverlayHideContextualSearchbox",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_SUGGESTIONS_MIGRATION: Feature = Feature {
    name: "LensOverlaySuggestionsMigration",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_LATENCY_OPTIMIZATIONS: Feature = Feature {
    name: "LensOverlayLatencyOptimizations",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_ROUTING_INFO: Feature = Feature {
    name: "LensOverlayRoutingInfo",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_SURVEY: Feature = Feature {
    name: "LensOverlaySurvey",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_SIDE_PANEL_OPEN_IN_NEW_TAB: Feature = Feature {
    name: "LensOverlaySidePanelOpenInNewTab",
    enabled_by_default: false,
};
pub const LENS_SEARCH_SIDE_PANEL_NEW_FEEDBACK: Feature = Feature {
    name: "LensSearchSidePanelNewFeedback",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_OMNIBOX_ENTRY_POINT: Feature = Feature {
    name: "LensOverlayOmniboxEntryPoint",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_UPLOAD_CHUNKING: Feature = Feature {
    name: "LensOverlayUploadChunking",
    enabled_by_default: true,
};
pub const LENS_BYPASS_COMPRESSION_FOR_C2PA: Feature = Feature {
    name: "LensBypassCompressionForC2pa",
    enabled_by_default: true,
};
pub const LENS_DESKTOP_IMAGE_UPLOAD_PARAMS: Feature = Feature {
    name: "LensDesktopImageUploadParams",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_RECONTEXTUALIZE_ON_QUERY: Feature = Feature {
    name: "LensOverlayRecontextualizeOnQuery",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_CORNER_SLIDERS: Feature = Feature {
    name: "LensOverlayCornerSliders",
    enabled_by_default: true,
};
pub const LENS_SEARCH_PROTECTED_PAGE: Feature = Feature {
    name: "LensSearchProtectedPage",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_EDU_ACTION_CHIP: Feature = Feature {
    name: "LensOverlayEduActionChip",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_KEYBOARD_SELECTION: Feature = Feature {
    name: "LensOverlayKeyboardSelection",
    enabled_by_default: true,
};
pub const LENS_SEARCH_NOT_FOUND_ON_PAGE_TOAST: Feature = Feature {
    name: "kLensSearchNotFoundOnPageToast",
    enabled_by_default: false,
};
pub const LENS_SEARCH_REINVOCATION_AFFORDANCE: Feature = Feature {
    name: "LensSearchReinvocationAffordance",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_TEXT_SELECTION_CONTEXT_MENU_ENTRYPOINT: Feature = Feature {
    name: "LensOverlayTextSelectionContextMenuEntrypoint",
    enabled_by_default: false,
};
pub const LENS_OVERLAY_FORCE_EMPTY_CSB_QUERY: Feature = Feature {
    name: "LensOverlayForceEmptyCsbQuery",
    enabled_by_default: false,
};
pub const LENS_AIM_SUGGESTIONS: Feature = Feature {
    name: "LensAimSuggestions",
    enabled_by_default: false,
};
pub const LENS_VIDEO_CITATIONS: Feature = Feature {
    name: "LensVideoCitations",
    enabled_by_default: true,
};
pub const LENS_UPDATED_FEEDBACK_ENTRYPOINT: Feature = Feature {
    name: "LensUpdatedFeedbackEntrypoint",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE: Feature = Feature {
    name: "LensOverlayNonBlockingPrivacyNotice",
    enabled_by_default: true,
};
pub const LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE_FOR_IMAGE_SEARCH: Feature = Feature {
    name: "LensOverlayNonBlockingPrivacyNoticeForImageSearch",
    enabled_by_default: false,
};
pub const LENS_ENABLE_WEBP_FOR_IMAGE_UPLOAD: Feature = Feature {
    name: "LensEnableWebpForImageUpload",
    enabled_by_default: true,
};
pub const LENS_USE_SEPARATE_REQUEST_ID_FOR_VIEWPORT_IMAGES: Feature = Feature {
    name: "LensUseSeparateRequestIdForViewportImages",
    enabled_by_default: false,
};
pub const LENS_SEND_VIT_FOR_SINGLE_CONTEXT_NEXT_QUERIES: Feature = Feature {
    name: "LensSendVitForSingleContextNextQueries",
    enabled_by_default: true,
};
pub const LENS_SEND_RAW_FILE_MEDIA_TYPES: Feature = Feature {
    name: "LensSendRawFileMediaTypes",
    enabled_by_default: true,
};
pub const LENS_SEND_QUERY_SUBMISSION_TIME: Feature = Feature {
    name: "LensSendQuerySubmissionTime",
    enabled_by_default: false,
};
pub const LENS_SEND_DRIVE_TAB_URLS_IN_COMPOSEBOXES: Feature = Feature {
    name: "LensSendDriveTabUrlsInComposeboxes",
    enabled_by_default: false,
};
pub const LENS_ONLY_SEND_AAI_FOR_MODALITY_CHIPS: Feature = Feature {
    name: "LensOnlySendAaiForModalityChips",
    enabled_by_default: true,
};
pub const LENS_RESTRICT_ANNOTATED_PAGE_CONTENT_TO_SAME_SITE_FRAMES_FOR_NEXT_QUERIES: Feature =
    Feature {
        name: "LensRestrictAnnotatedPageContentToSameSiteFramesForNextQueries",
        enabled_by_default: false,
    };
pub const LENS_WAKE_HIDDEN_TAB_FOR_PAGE_CONTENT_EXTRACTION: Feature = Feature {
    name: "LensWakeHiddenTabForPageContentExtraction",
    enabled_by_default: true,
};
pub const LENS_DELETE_CONTEXT_ON_PAGE_NAVIGATION: Feature = Feature {
    name: "LensDeleteContextOnPageNavigation",
    enabled_by_default: true,
};

// Parameters.
pub const LENS_ONLY_SEND_AAI_EXCLUDE_RAW_AND_DRIVE_FILES: FeatureParam<bool> = FeatureParam {
    feature: &LENS_ONLY_SEND_AAI_FOR_MODALITY_CHIPS,
    name: "exclude_raw_and_drive_files",
    default: false,
};
pub const LENS_OVERLAY_ANDROID_IMPL_TYPE: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY_ANDROID,
    name: "implementation_type",
    default: LENS_OVERLAY_ANDROID_IMPL_INTENT,
};
pub const LENS_UPDATED_FEEDBACK_TOAST_TIMEOUT_MS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_UPDATED_FEEDBACK_ENTRYPOINT,
    name: "feedback-toast-timeout-ms",
    default: 8000,
};
pub const LENS_OVERLAY_MIN_RAM_MB: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "min_ram_mb",
    default: -1,
};
pub const ACTIVITY_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "activity-url",
    default: "https://myactivity.google.com/myactivity?pli=1",
};
pub const HELP_CENTER_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "help-center-url",
    default: "https://support.google.com/chrome?p=search_from_page",
};
pub const RESULTS_SEARCH_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "results-search-url",
    default: "https://www.google.com/search",
};
pub const LENS_OVERLAY_SCREENSHOT_RENDER_QUALITY: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "overlay-screenshot-render-quality",
    default: 90,
};
pub const LENS_DESKTOP_IMAGE_UPLOAD_JPEG_QUALITY: FeatureParam<i32> = FeatureParam {
    feature: &LENS_DESKTOP_IMAGE_UPLOAD_PARAMS,
    name: "jpeg-quality",
    default: 70,
};
pub const LENS_DESKTOP_NTP_IMAGE_UPLOAD_MAX_AREA: FeatureParam<i32> = FeatureParam {
    feature: &LENS_DESKTOP_IMAGE_UPLOAD_PARAMS,
    name: "ntp-upload-max-area",
    default: 1000000,
};
pub const LENS_DESKTOP_IMAGE_UPLOAD_MAX_AREA: FeatureParam<i32> = FeatureParam {
    feature: &LENS_DESKTOP_IMAGE_UPLOAD_PARAMS,
    name: "max-area",
    default: 1500000,
};
pub const LENS_DESKTOP_IMAGE_UPLOAD_MAX_HEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_DESKTOP_IMAGE_UPLOAD_PARAMS,
    name: "max-height",
    default: 1600,
};
pub const LENS_DESKTOP_IMAGE_UPLOAD_MAX_WIDTH: FeatureParam<i32> = FeatureParam {
    feature: &LENS_DESKTOP_IMAGE_UPLOAD_PARAMS,
    name: "max-width",
    default: 1600,
};
pub const LENS_OVERLAY_USE_TIERED_DOWNSCALING: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-tiered-downscaling",
    default: false,
};
pub const LENS_OVERLAY_SEND_LATENCY_GEN204: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-gen204-latency",
    default: true,
};
pub const LENS_OVERLAY_SEND_TASK_COMPLETION_GEN204: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-gen204-task-completion",
    default: true,
};
pub const LENS_OVERLAY_SEND_SEMANTIC_EVENT_GEN204: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-gen204-semantic-event",
    default: true,
};
pub const LENS_OVERLAY_IMAGE_MAX_AREA_TIER1: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-area-tier-1",
    default: 1000000,
};
pub const LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER1: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-height-tier-1",
    default: 1600,
};
pub const LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER1: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-width-tier-1",
    default: 1600,
};
pub const LENS_OVERLAY_IMAGE_MAX_AREA_TIER2: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-area-tier-2",
    default: 2000000,
};
pub const LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER2: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-height-tier-2",
    default: 1890,
};
pub const LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER2: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-width-tier-2",
    default: 1890,
};
pub const LENS_OVERLAY_IMAGE_MAX_AREA_TIER3: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-area-tier-3",
    default: 3000000,
};
pub const LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER3: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-height-tier-3",
    default: 2300,
};
pub const LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER3: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-dimensions-max-width-tier-3",
    default: 2300,
};
pub const LENS_OVERLAY_IMAGE_DOWNSCALE_UI_SCALING_FACTOR: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "image-downscale-ui-scaling-factor",
    default: 2,
};
pub const LENS_OVERLAY_DEBUGGING_MODE: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "debugging-mode",
    default: false,
};
pub const LENS_OVERLAY_VERTICAL_TEXT_MARGIN: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "text-vertical-margin",
    default: 12,
};
pub const LENS_OVERLAY_HORIZONTAL_TEXT_MARGIN: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "text-horizontal-margin",
    default: 4,
};
pub const LENS_OVERLAY_ENABLE_SHIMMER: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-shimmer",
    default: true,
};
pub const LENS_OVERLAY_ENABLE_SHIMMER_SPARKLES: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-shimmer-sparkles",
    default: true,
};
pub const RESULTS_SEARCH_LOADING_URL: FeatureParam<&'static str> = FeatureParam { feature: &LENS_OVERLAY, name: "results-search-loading-url", default: "https://www.gstatic.com/lens/chrome/lens_overlay_sidepanel_results_ghostloader_light-71af0ff0f00a1a03d3fe8abad71a2665.svg" };
pub const RESULTS_SEARCH_LOADING_DARK_MODE_URL: FeatureParam<&'static str> = FeatureParam { feature: &LENS_OVERLAY, name: "results-search-loading-dark-mode-url", default: "https://www.gstatic.com/lens/chrome/lens_overlay_sidepanel_results_ghostloader_dark-b7b5c4f8c8891c881b7a20344f5298b0.svg" };
pub const LENS_OVERLAY_GOOGLE_DSE_REQUIRED: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "google-dse-required",
    default: true,
};
pub const USE_LENS_OVERLAY_FOR_IMAGE_SEARCH: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "use-for-image-search",
    default: true,
};
pub const USE_LENS_OVERLAY_FOR_VIDEO_FRAME_SEARCH: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "use-for-video-frame-search",
    default: true,
};
pub const IS_OMNIBOX_ENTRY_POINT_ENABLED: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "omnibox-entry-point",
    default: true,
};
pub const IS_OMNIBOX_ENTRYPOINT_ALWAYS_VISIBLE: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "omnibox-entry-point-always-visible",
    default: false,
};
pub const USE_BROWSER_DARK_MODE_SETTING_FOR_LENS_OVERLAY: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "use-browser-dark-mode-setting",
    default: true,
};
pub const SEND_VISUAL_SEARCH_INTERACTION_PARAM_FOR_LENS_TEXT_QUERIES: FeatureParam<bool> =
    FeatureParam {
        feature: &LENS_OVERLAY,
        name: "send-vsint-for-text-selections",
        default: true,
    };
pub const LENS_OVERLAY_ENDPOINT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "endpoint-url",
    default: "https://lensfrontend-pa.googleapis.com/v1/crupload",
};
pub const USE_OAUTH_FOR_LENS_OVERLAY_REQUESTS: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "use-oauth-for-requests",
    default: true,
};
pub const LENS_OVERLAY_CLUSTER_INFO_LIFETIME_SECONDS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "cluster-info-lifetime-seconds",
    default: 1800,
};
pub const LENS_OVERLAY_TAP_REGION_HEIGHT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "tap-region-height",
    default: 300,
};
pub const LENS_OVERLAY_TAP_REGION_WIDTH: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "tap-region-width",
    default: 300,
};
pub const LENS_OVERLAY_SELECT_TEXT_OVER_REGION_TRIGGER_THRESHOLD: FeatureParam<f64> =
    FeatureParam {
        feature: &LENS_OVERLAY,
        name: "select-text-over-region-trigger-threshold",
        default: 0.1,
    };
pub const LENS_OVERLAY_SIGNIFICANT_REGION_MIN_AREA: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "significant-regions-min-area",
    default: 500,
};
pub const LENS_OVERLAY_MAX_SIGNIFICANT_REGIONS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "max-significant-regions",
    default: 100,
};
pub const LENS_OVERLAY_USE_BLUR: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "use-blur",
    default: true,
};
pub const LENS_OVERLAY_CUSTOM_BLUR_BLUR_RADIUS_PIXELS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "custom-blur-blur-radius-pixels",
    default: 60,
};
pub const LENS_OVERLAY_CUSTOM_BLUR_QUALITY: FeatureParam<f64> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "custom-blur-quality",
    default: 0.1,
};
pub const LENS_OVERLAY_CUSTOM_BLUR_REFRESH_RATE_HERTZ: FeatureParam<f64> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "custom-blur-refresh-rate-hertz",
    default: 30.0,
};
pub const LENS_OVERLAY_POST_SELECTION_COMPARISON_THRESHOLD: FeatureParam<f64> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "post-selection-comparison-threshold",
    default: 0.005,
};
pub const LENS_OVERLAY_SERVER_REQUEST_TIMEOUT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "server-request-timeout",
    default: 10000,
};
pub const LENS_OVERLAY_ENABLE_ERROR_PAGE: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-error-page-webui",
    default: true,
};
pub const LENS_OVERLAY_GSC_QUERY_PARAM_VALUE: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "gsc-query-param-value",
    default: "2",
};
pub const LENS_OVERLAY_ENABLE_IN_FULLSCREEN: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "enable-in-fullscreen",
    default: true,
};
pub const LENS_OVERLAY_SEGMENTATION_MASK_CORNER_RADIUS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY,
    name: "segmentation-mask-corner-radius",
    default: 12,
};
pub const ENABLE_CLUSTER_INFO_OPTIMIZATION: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_LATENCY_OPTIMIZATIONS,
    name: "enable-cluster-info-optimization",
    default: true,
};
pub const ENABLE_EARLY_INTERACTION_OPTIMIZATION: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_LATENCY_OPTIMIZATIONS,
    name: "enable-early-interaction-optimization",
    default: true,
};
pub const USE_INNER_TEXT_AS_CONTEXT: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "use-inner-text-as-context",
    default: false,
};
pub const USE_APC_AS_CONTEXT: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "use-apc-as-context",
    default: true,
};
pub const LENS_OVERLAY_PAGE_CONTENT_REQUEST_TIMEOUT_MS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "page-content-request-timeout-ms",
    default: 60000,
};
pub const LENS_OVERLAY_CLUSTER_INFO_ENDPOINT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "cluster-info-endpoint-url",
    default: "https://lensfrontend-pa.googleapis.com/v1/gsessionid",
};
pub const LENS_OVERLAY_SEND_LENS_INPUTS_FOR_LENS_SUGGEST: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_SUGGESTIONS_MIGRATION,
    name: "send-lens-inputs-for-lens-suggest",
    default: false,
};
pub const ENABLE_CONTEXTUAL_SEARCHBOX_GHOST_LOADER: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "enable-contextual-searchbox-ghost-loader",
    default: true,
};
pub const SHOW_CONTEXTUAL_SEARCHBOX_GHOST_LOADER_LOADING_STATE: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "show-contextual-searchbox-ghost-loader-loading-state",
    default: true,
};
pub const LENS_SEARCHBOX_AUTOCOMPLETE_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "lens-searchbox-autocomplete-timeout",
    default: TimeDelta::from_millis(10000),
};
pub const SHOW_CONTEXTUAL_SEARCHBOX_SEARCH_SUGGEST: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "show-contextual-searchbox-search-suggest",
    default: false,
};
pub const SHOW_CONTEXTUAL_SEARCHBOX_ZERO_PREFIX_SUGGEST: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "enable-zps-suggestions",
    default: true,
};
pub const LENS_OVERLAY_SEND_LENS_VISUAL_INTERACTION_DATA_FOR_LENS_SUGGEST: FeatureParam<bool> =
    FeatureParam {
        feature: &LENS_OVERLAY_SUGGESTIONS_MIGRATION,
        name: "send-lens-visual-interaction-data-for-lens-suggest",
        default: false,
    };
pub const LENS_OVERLAY_SEND_VIT_AS_IMAGE_FOR_LENS_SUGGEST: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_SUGGESTIONS_MIGRATION,
    name: "send-lens-send-vit-as-image-for-lens-suggest",
    default: false,
};
pub const LENS_OVERLAY_SEND_IMAGE_SIGNALS_FOR_LENS_SUGGEST: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_SUGGESTIONS_MIGRATION,
    name: "send-image-signals-for-lens-suggest",
    default: true,
};
pub const LENS_OVERLAY_FILE_UPLOAD_LIMIT_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "file-upload-limit-bytes",
    default: 200000000,
};
pub const LENS_OVERLAY_PDF_TEXT_CHARACTER_LIMIT: FeatureParam<usize> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "pdf-text-character-limit",
    default: 5000,
};
pub const LENS_OVERLAY_SURVEY_RESULTS_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LENS_OVERLAY_SURVEY,
    name: "results-time",
    default: TimeDelta::from_secs(1),
};
pub const SCANNED_PDF_CHARACTER_PER_PAGE_HEURISTIC: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "characters-per-page-heuristic",
    default: 200,
};
pub const HANDLE_SIDE_PANEL_TEXT_DIRECTIVES: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "handle-side-panel-text-directives",
    default: true,
};
pub const ZSTD_COMPRESSION_LEVEL: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "zstd-compression-level",
    default: 3,
};
pub const UPLOAD_PROGRESS_BAR_SHOW_HEURISTIC: FeatureParam<f64> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "upload-progress-bar-show-heuristic",
    default: 0.1,
};
pub const AUTO_FOCUS_SEARCHBOX: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "auto-focus-searchbox",
    default: true,
};
pub const UPDATE_VIEWPORT_EACH_QUERY: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "update-viewport-each-query",
    default: true,
};
pub const USE_ALT_LOADING_HINT_WEB: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "use-alt-loading-hint-web",
    default: false,
};
pub const USE_ALT_LOADING_HINT_PDF: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
    name: "use-alt-loading-hint-pdf",
    default: false,
};
pub const LENS_OVERLAY_ENABLE_SUMMARIZE_HINT_FOR_CONTEXTUAL_SUGGEST: FeatureParam<bool> =
    FeatureParam {
        feature: &LENS_OVERLAY_CONTEXTUAL_SEARCHBOX,
        name: "enable-summarize-hint-for-contextual-suggest",
        default: false,
    };
pub const TRANSLATE_ENDPOINT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY_TRANSLATE_LANGUAGES,
    name: "translate-endpoint-url",
    default: "https://translate-pa.googleapis.com/v1/supportedLanguages",
};
pub const SUPPORTED_SOURCE_TRANSLATE_LANGUAGES: FeatureParam<&'static str> = FeatureParam { feature: &LENS_OVERLAY_TRANSLATE_LANGUAGES, name: "supported-source-languages", default: "aa,ab,ace,ach,af,ak,alz,am,ar,as,av,awa,ay,az,ba,ban,bbc,bci,be,bem,ber-Latn,bew,bg,bho,bik,bm,bn,bo,br,bs,bts,btx,bua,ca,ce,ceb,cgg,ch,chk,chm,ckb,cnh,co,crh,crs,cs,cv,cy,da,de,doi,dov,dyu,dz,ee,el,en,eo,es,et,eu,fa,fa-AF,ff,fi,fj,fo,fon,fr,fur,fy,ga,gaa,gd,gl,gn,gom,gu,gv,ha,haw,hi,hil,hmn,hr,hrx,ht,hu,hy,iba,id,ig,ilo,is,it,iw,ja,jam,jw,ka,kac,kek,kg,kha,kk,kl,km,kn,ko,kr,kri,ktu,ku,kv,ky,la,lb,lg,li,lij,lmo,ln,lo,lt,ltg,luo,lus,lv,mad,mai,mak,mam,mfe,mg,mh,mi,min,mk,ml,mn,mr,ms,ms-Arab,mt,mwr,my,ndc-ZW,ne,new,nhe,nl,no,nr,nso,nus,ny,oc,om,or,os,pa,pa-Arab,pag,pam,pap,pl,ps,pt,pt-PT,qu,rn,ro,rom,ru,rw,sa,sah,sat-Latn,scn,sd,se,sg,si,sk,sl,sm,sn,so,sq,sr,ss,st,su,sus,sv,sw,szl,ta,tcy,te,tet,tg,th,ti,tiv,tk,tl,tn,to,tpi,tr,trp,ts,tt,tum,ty,tyv,udm,ug,uk,ur,uz,ve,vec,vi,war,wo,xh,yi,yo,yua,yue,zap,zh-CN,zh-TW,zu" };
pub const SUPPORTED_TARGET_TRANSLATE_LANGUAGES: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY_TRANSLATE_LANGUAGES,
    name: "supported-target-languages",
    default: "bal,ber,bm-Nkoo,din,dv,mni-Mtei,shn",
};
pub const SUPPORTED_LANGUAGES_CACHE_TIMEOUT_MS: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LENS_OVERLAY_TRANSLATE_LANGUAGES,
    name: "supported-languages-cache-timeout-ms",
    default: TimeDelta::from_days(30),
};
pub const RECENT_LANGUAGES_AMOUNT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_TRANSLATE_LANGUAGES,
    name: "recent-languages-amount",
    default: 5,
};
pub const LENS_OVERLAY_CHUNK_SIZE_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &LENS_OVERLAY_UPLOAD_CHUNKING,
    name: "chunk-size-bytes",
    default: 2 * 1024 * 1024,
};
pub const LENS_OVERLAY_UPLOAD_CHUNK_ENDPOINT_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &LENS_OVERLAY_UPLOAD_CHUNKING,
    name: "upload-chunk-endpoint-url",
    default: "https://lensfrontend-pa.googleapis.com/v1/uploadChunk",
};
pub const LENS_OVERLAY_UPLOAD_CHUNK_REQUEST_TIMEOUT_MS: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_UPLOAD_CHUNKING,
    name: "upload-chunk-request-timeout-ms",
    default: 60000,
};
pub const LENS_OVERLAY_UPLOAD_CHUNK_RETRIES: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_UPLOAD_CHUNKING,
    name: "upload-chunk-retries",
    default: 1,
};
pub const LENS_OVERLAY_SLIDER_CHANGED_TIMEOUT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_CORNER_SLIDERS,
    name: "slider-changed-timeout",
    default: 1000,
};
pub const LENS_OVERLAY_EDU_ACTION_CHIP_DISABLED_BY_GLIC: FeatureParam<bool> = FeatureParam {
    feature: &LENS_OVERLAY_EDU_ACTION_CHIP,
    name: "disabled-by-glic",
    default: true,
};
pub const LENS_OVERLAY_EDU_ACTION_CHIP_MAX_SHOWN_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_OVERLAY_EDU_ACTION_CHIP,
    name: "max-shown-count",
    default: 3,
};
pub const LENS_OVERLAY_EDU_ACTION_CHIP_SHOW_INTERVAL: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LENS_OVERLAY_EDU_ACTION_CHIP,
    name: "lens-action-chip-show-interval",
    default: TimeDelta::from_hours(0),
};
pub const LENS_OVERLAY_EDU_ACTION_CHIP_SHOW_DEBOUNCE_INTERVAL: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &LENS_OVERLAY_EDU_ACTION_CHIP,
        name: "lens-action-chip-show-debounce-interval",
        default: TimeDelta::from_secs(1),
    };
pub const LENS_OVERLAY_TEXT_SELECTION_CONTEXT_MENU_ENTRYPOINT_CONTEXTUALIZE: FeatureParam<bool> =
    FeatureParam {
        feature: &LENS_OVERLAY_TEXT_SELECTION_CONTEXT_MENU_ENTRYPOINT,
        name: "contextualize",
        default: false,
    };
pub const LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE_IMPRESSION_CAP: FeatureParam<i32> =
    FeatureParam {
        feature: &LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE,
        name: "impression-cap",
        default: 0,
    };
pub const AIM_SUGGESTIONS_COUNT: FeatureParam<i32> = FeatureParam {
    feature: &LENS_AIM_SUGGESTIONS,
    name: "number-of-aim-suggestions",
    default: 8,
};
pub const ENABLE_AIM_TYPEAHEAD_SUGGESTIONS: FeatureParam<bool> = FeatureParam {
    feature: &LENS_AIM_SUGGESTIONS,
    name: "enable-typeahead-suggestions",
    default: false,
};
pub const CLEAR_VSINT_WHEN_NO_REGION_SELECTION: FeatureParam<bool> = FeatureParam {
    feature: &LENS_AIM_SUGGESTIONS,
    name: "clear-vsint-when-no-region-selection",
    default: true,
};
pub const LENS_AIM_SUGGESTION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LENS_AIM_SUGGESTIONS,
    name: "lens-aim-suggestion-timeout",
    default: TimeDelta::from_millis(10000),
};
pub const LENS_COMPOSEBOX_IDENTITY_DELEGATION_CLUSTER_INFO_ENDPOINT_URL: FeatureParam<
    &'static str,
> = FeatureParam {
    feature: &LENS_COMPOSEBOX_IDENTITY_DELEGATION,
    name: "lens-composebox-cluster-info-endpoint-url",
    default: "https://lensfrontend-pa.clients6.google.com/v1/gsessionid",
};
pub const LENS_COMPOSEBOX_IDENTITY_DELEGATION_ENDPOINT_URL: FeatureParam<&'static str> =
    FeatureParam {
        feature: &LENS_COMPOSEBOX_IDENTITY_DELEGATION,
        name: "lens-composebox-endpoint-url",
        default: "https://lensfrontend-pa.clients6.google.com/v1/crupload",
    };
pub const LENS_COMPOSEBOX_IDENTITY_DELEGATION_UPLOAD_CHUNK_ENDPOINT_URL: FeatureParam<
    &'static str,
> = FeatureParam {
    feature: &LENS_COMPOSEBOX_IDENTITY_DELEGATION,
    name: "lens-composebox-upload-chunk-endpoint-url",
    default: "https://lensfrontend-pa.clients6.google.com/v1/uploadChunk",
};

pub const LENS_AIM_SUGGESTIONS_TYPE: FeatureParam<LensAimSuggestionsType> = FeatureParam {
    feature: &LENS_AIM_SUGGESTIONS,
    name: "lens-aim-suggestions-type",
    default: LensAimSuggestionsType::None,
};

// Accessors. Each one reads the features and parameters in `features`.

/// `LensAimSuggestionModeToString()`.
pub fn lens_aim_suggestion_mode_to_string(kind: LensAimSuggestionsType) -> &'static str {
    match kind {
        LensAimSuggestionsType::None => LENS_AIM_SUGGESTIONS_TYPE_NONE,
        LensAimSuggestionsType::Contextual => LENS_AIM_SUGGESTIONS_TYPE_CONTEXTUAL,
        LensAimSuggestionsType::Multimodal => LENS_AIM_SUGGESTIONS_TYPE_MULTIMODAL,
    }
}

pub fn get_lens_aim_suggestions_count(features: &FeatureList) -> i32 {
    if !get_aim_suggestions_enabled(features) {
        return 0;
    }
    AIM_SUGGESTIONS_COUNT.get(features)
}

pub fn is_lens_overlay_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY)
}

pub fn get_lens_overlay_activity_url(features: &FeatureList) -> String {
    ACTIVITY_URL.get_string(features)
}

pub fn get_lens_overlay_help_center_url(features: &FeatureList) -> String {
    HELP_CENTER_URL.get_string(features)
}

pub fn get_lens_overlay_min_ram_mb(features: &FeatureList) -> i32 {
    LENS_OVERLAY_MIN_RAM_MB.get(features)
}

pub fn get_lens_overlay_results_search_url(features: &FeatureList) -> String {
    RESULTS_SEARCH_URL.get_string(features)
}

pub fn is_lens_desktop_image_upload_params_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_DESKTOP_IMAGE_UPLOAD_PARAMS)
}

pub fn get_lens_desktop_image_upload_jpeg_quality(features: &FeatureList) -> i32 {
    // The JPEG quality used for Desktop image uploads before
    // `LENS_DESKTOP_IMAGE_UPLOAD_PARAMS` was introduced.
    const LEGACY_JPEG_QUALITY: i32 = 40;
    if is_lens_desktop_image_upload_params_enabled(features) {
        LENS_DESKTOP_IMAGE_UPLOAD_JPEG_QUALITY.get(features)
    } else {
        LEGACY_JPEG_QUALITY
    }
}

pub fn get_lens_desktop_ntp_image_upload_max_area(features: &FeatureList) -> i32 {
    LENS_DESKTOP_NTP_IMAGE_UPLOAD_MAX_AREA.get(features)
}

pub fn get_lens_desktop_image_upload_max_area(features: &FeatureList) -> i32 {
    LENS_DESKTOP_IMAGE_UPLOAD_MAX_AREA.get(features)
}

pub fn get_lens_desktop_image_upload_max_height(features: &FeatureList) -> i32 {
    LENS_DESKTOP_IMAGE_UPLOAD_MAX_HEIGHT.get(features)
}

pub fn get_lens_desktop_image_upload_max_width(features: &FeatureList) -> i32 {
    LENS_DESKTOP_IMAGE_UPLOAD_MAX_WIDTH.get(features)
}

pub fn get_lens_overlay_screenshot_render_quality(features: &FeatureList) -> i32 {
    LENS_OVERLAY_SCREENSHOT_RENDER_QUALITY.get(features)
}

pub fn get_lens_overlay_image_max_area_tier1(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_AREA_TIER1.get(features)
}

pub fn get_lens_overlay_image_max_height_tier1(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER1.get(features)
}

pub fn lens_overlay_use_tiered_downscaling(features: &FeatureList) -> bool {
    LENS_OVERLAY_USE_TIERED_DOWNSCALING.get(features)
}

pub fn get_lens_overlay_send_latency_gen204(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_LATENCY_GEN204.get(features)
}

pub fn get_lens_overlay_send_task_completion_gen204(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_TASK_COMPLETION_GEN204.get(features)
}

pub fn get_lens_overlay_send_semantic_event_gen204(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_SEMANTIC_EVENT_GEN204.get(features)
}

pub fn get_lens_overlay_image_max_width_tier1(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER1.get(features)
}

pub fn get_lens_overlay_image_max_area_tier2(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_AREA_TIER2.get(features)
}

pub fn get_lens_overlay_image_max_height_tier2(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER2.get(features)
}

pub fn get_lens_overlay_image_max_width_tier2(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER2.get(features)
}

pub fn get_lens_overlay_image_max_area_tier3(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_AREA_TIER3.get(features)
}

pub fn get_lens_overlay_image_max_height_tier3(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_HEIGHT_TIER3.get(features)
}

pub fn get_lens_overlay_image_max_width_tier3(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_MAX_WIDTH_TIER3.get(features)
}

pub fn get_lens_overlay_image_downscale_ui_scaling_factor_threshold(features: &FeatureList) -> i32 {
    LENS_OVERLAY_IMAGE_DOWNSCALE_UI_SCALING_FACTOR.get(features)
}

pub fn get_lens_overlay_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_ENDPOINT_URL.get_string(features)
    }
}

pub fn is_lens_overlay_debugging_enabled(features: &FeatureList) -> bool {
    LENS_OVERLAY_DEBUGGING_MODE.get(features)
}

pub fn use_oauth_for_lens_overlay_requests(features: &FeatureList) -> bool {
    USE_OAUTH_FOR_LENS_OVERLAY_REQUESTS.get(features)
}

pub fn get_lens_overlay_cluster_info_lifetime_seconds(features: &FeatureList) -> i32 {
    LENS_OVERLAY_CLUSTER_INFO_LIFETIME_SECONDS.get(features)
}

pub fn get_lens_overlay_cluster_info_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_CLUSTER_INFO_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_CLUSTER_INFO_ENDPOINT_URL.get_string(features)
    }
}

pub fn get_lens_overlay_send_lens_inputs_for_lens_suggest(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_LENS_INPUTS_FOR_LENS_SUGGEST.get(features)
}

pub fn get_lens_overlay_send_lens_visual_interaction_data_for_lens_suggest(
    features: &FeatureList,
) -> bool {
    LENS_OVERLAY_SEND_LENS_VISUAL_INTERACTION_DATA_FOR_LENS_SUGGEST.get(features)
}

pub fn get_lens_overlay_send_image_signals_for_lens_suggest(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_IMAGE_SIGNALS_FOR_LENS_SUGGEST.get(features)
}

pub fn get_lens_overlay_send_vit_as_image_for_lens_suggest(features: &FeatureList) -> bool {
    LENS_OVERLAY_SEND_VIT_AS_IMAGE_FOR_LENS_SUGGEST.get(features)
}

/// `GetLensOverlayFileUploadLimitBytes()`. A value that does not fit in 32
/// bits gives 0.
pub fn get_lens_overlay_file_upload_limit_bytes(features: &FeatureList) -> u32 {
    u32::try_from(LENS_OVERLAY_FILE_UPLOAD_LIMIT_BYTES.get(features)).unwrap_or(0)
}

/// `GetLensOverlayPdfSuggestCharacterTarget()`. A value that does not fit in
/// 32 bits gives 0.
pub fn get_lens_overlay_pdf_suggest_character_target(features: &FeatureList) -> u32 {
    u32::try_from(LENS_OVERLAY_PDF_TEXT_CHARACTER_LIMIT.get(features)).unwrap_or(0)
}

pub fn get_scanned_pdf_character_per_page_heuristic(features: &FeatureList) -> i32 {
    SCANNED_PDF_CHARACTER_PER_PAGE_HEURISTIC.get(features)
}

pub fn use_inner_text_as_context(features: &FeatureList) -> bool {
    USE_INNER_TEXT_AS_CONTEXT.get(features)
}

pub fn get_lens_overlay_page_content_request_timeout_ms(features: &FeatureList) -> i32 {
    LENS_OVERLAY_PAGE_CONTENT_REQUEST_TIMEOUT_MS.get(features)
}

pub fn use_apc_as_context(features: &FeatureList) -> bool {
    USE_APC_AS_CONTEXT.get(features)
}

pub fn get_lens_overlay_vertical_text_margin(features: &FeatureList) -> i32 {
    LENS_OVERLAY_VERTICAL_TEXT_MARGIN.get(features)
}

pub fn get_lens_overlay_horizontal_text_margin(features: &FeatureList) -> i32 {
    LENS_OVERLAY_HORIZONTAL_TEXT_MARGIN.get(features)
}

pub fn is_lens_overlay_shimmer_enabled(features: &FeatureList) -> bool {
    LENS_OVERLAY_ENABLE_SHIMMER.get(features)
}

pub fn is_lens_overlay_shimmer_sparkles_enabled(features: &FeatureList) -> bool {
    LENS_OVERLAY_ENABLE_SHIMMER_SPARKLES.get(features)
}

pub fn is_lens_overlay_google_dse_required(features: &FeatureList) -> bool {
    LENS_OVERLAY_GOOGLE_DSE_REQUIRED.get(features)
}

pub fn get_lens_overlay_results_search_loading_url(
    features: &FeatureList,
    dark_mode: bool,
) -> String {
    if dark_mode {
        RESULTS_SEARCH_LOADING_DARK_MODE_URL.get_string(features)
    } else {
        RESULTS_SEARCH_LOADING_URL.get_string(features)
    }
}

pub fn get_lens_overlay_tap_region_height(features: &FeatureList) -> i32 {
    LENS_OVERLAY_TAP_REGION_HEIGHT.get(features)
}

pub fn get_lens_overlay_tap_region_width(features: &FeatureList) -> i32 {
    LENS_OVERLAY_TAP_REGION_WIDTH.get(features)
}

pub fn use_lens_overlay_for_image_search(features: &FeatureList) -> bool {
    USE_LENS_OVERLAY_FOR_IMAGE_SEARCH.get(features)
}

pub fn use_lens_overlay_for_video_frame_search(features: &FeatureList) -> bool {
    USE_LENS_OVERLAY_FOR_VIDEO_FRAME_SEARCH.get(features)
}

pub fn is_omnibox_entry_point_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_OMNIBOX_ENTRY_POINT)
        && IS_OMNIBOX_ENTRY_POINT_ENABLED.get(features)
}

pub fn is_omnibox_entrypoint_always_visible(features: &FeatureList) -> bool {
    IS_OMNIBOX_ENTRYPOINT_ALWAYS_VISIBLE.get(features)
}

pub fn use_browser_dark_mode_setting_for_lens_overlay(features: &FeatureList) -> bool {
    USE_BROWSER_DARK_MODE_SETTING_FOR_LENS_OVERLAY.get(features)
}

pub fn send_visual_search_interaction_param_for_lens_text_queries(features: &FeatureList) -> bool {
    SEND_VISUAL_SEARCH_INTERACTION_PARAM_FOR_LENS_TEXT_QUERIES.get(features)
}

pub fn get_lens_overlay_select_text_over_region_trigger_threshold(features: &FeatureList) -> f64 {
    LENS_OVERLAY_SELECT_TEXT_OVER_REGION_TRIGGER_THRESHOLD.get(features)
}

pub fn get_lens_overlay_significant_region_min_area(features: &FeatureList) -> i32 {
    LENS_OVERLAY_SIGNIFICANT_REGION_MIN_AREA.get(features)
}

pub fn get_lens_overlay_max_significant_regions(features: &FeatureList) -> i32 {
    LENS_OVERLAY_MAX_SIGNIFICANT_REGIONS.get(features)
}

pub fn get_lens_overlay_post_selection_comparison_threshold(features: &FeatureList) -> f64 {
    LENS_OVERLAY_POST_SELECTION_COMPARISON_THRESHOLD.get(features)
}

pub fn get_lens_overlay_use_blur(features: &FeatureList) -> bool {
    LENS_OVERLAY_USE_BLUR.get(features)
}

pub fn get_lens_overlay_custom_blur_blur_radius_pixels(features: &FeatureList) -> i32 {
    LENS_OVERLAY_CUSTOM_BLUR_BLUR_RADIUS_PIXELS.get(features)
}

pub fn get_lens_overlay_custom_blur_quality(features: &FeatureList) -> f64 {
    LENS_OVERLAY_CUSTOM_BLUR_QUALITY.get(features)
}

pub fn get_lens_overlay_custom_blur_refresh_rate_hertz(features: &FeatureList) -> f64 {
    LENS_OVERLAY_CUSTOM_BLUR_REFRESH_RATE_HERTZ.get(features)
}

pub fn get_lens_overlay_server_request_timeout(features: &FeatureList) -> i32 {
    LENS_OVERLAY_SERVER_REQUEST_TIMEOUT.get(features)
}

pub fn get_lens_overlay_enable_error_page(features: &FeatureList) -> bool {
    LENS_OVERLAY_ENABLE_ERROR_PAGE.get(features)
}

pub fn get_lens_overlay_gsc_query_param_value(features: &FeatureList) -> String {
    LENS_OVERLAY_GSC_QUERY_PARAM_VALUE.get_string(features)
}

pub fn get_lens_overlay_enable_in_fullscreen(features: &FeatureList) -> bool {
    LENS_OVERLAY_ENABLE_IN_FULLSCREEN.get(features)
}

pub fn get_lens_overlay_segmentation_mask_corner_radius(features: &FeatureList) -> i32 {
    LENS_OVERLAY_SEGMENTATION_MASK_CORNER_RADIUS.get(features)
}

pub fn is_lens_overlay_side_panel_open_in_new_tab_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_SIDE_PANEL_OPEN_IN_NEW_TAB)
}

pub fn is_lens_overlay_cluster_info_optimization_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_LATENCY_OPTIMIZATIONS)
        && ENABLE_CLUSTER_INFO_OPTIMIZATION.get(features)
}

pub fn is_lens_overlay_early_interaction_optimization_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_LATENCY_OPTIMIZATIONS)
        && ENABLE_EARLY_INTERACTION_OPTIMIZATION.get(features)
}

pub fn get_lens_overlay_survey_results_time(features: &FeatureList) -> TimeDelta {
    LENS_OVERLAY_SURVEY_RESULTS_TIME.get(features)
}

pub fn is_lens_overlay_translate_languages_fetch_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_TRANSLATE_LANGUAGES)
}

pub fn get_lens_overlay_translate_endpoint_url(features: &FeatureList) -> String {
    TRANSLATE_ENDPOINT_URL.get_string(features)
}

pub fn enable_contextual_searchbox_ghost_loader(features: &FeatureList) -> bool {
    ENABLE_CONTEXTUAL_SEARCHBOX_GHOST_LOADER.get(features)
}

pub fn show_contextual_searchbox_ghost_loader_loading_state(features: &FeatureList) -> bool {
    SHOW_CONTEXTUAL_SEARCHBOX_GHOST_LOADER_LOADING_STATE.get(features)
}

pub fn get_lens_searchbox_autocomplete_timeout(features: &FeatureList) -> TimeDelta {
    LENS_SEARCHBOX_AUTOCOMPLETE_TIMEOUT.get(features)
}

pub fn get_lens_overlay_translate_source_languages(features: &FeatureList) -> String {
    SUPPORTED_SOURCE_TRANSLATE_LANGUAGES.get_string(features)
}

pub fn get_lens_overlay_translate_target_languages(features: &FeatureList) -> String {
    SUPPORTED_TARGET_TRANSLATE_LANGUAGES.get_string(features)
}

pub fn get_lens_overlay_supported_languages_cache_timeout_ms(features: &FeatureList) -> TimeDelta {
    SUPPORTED_LANGUAGES_CACHE_TIMEOUT_MS.get(features)
}

pub fn show_contextual_searchbox_search_suggest(features: &FeatureList) -> bool {
    SHOW_CONTEXTUAL_SEARCHBOX_SEARCH_SUGGEST.get(features)
}

pub fn get_lens_overlay_translate_recent_languages_amount(features: &FeatureList) -> i32 {
    RECENT_LANGUAGES_AMOUNT.get(features)
}

pub fn is_lens_overlay_routing_info_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_ROUTING_INFO)
}

pub fn handle_side_panel_text_directives_enabled(features: &FeatureList) -> bool {
    HANDLE_SIDE_PANEL_TEXT_DIRECTIVES.get(features)
}

pub fn get_zstd_compression_level(features: &FeatureList) -> i32 {
    ZSTD_COMPRESSION_LEVEL.get(features)
}

pub fn get_upload_progress_bar_show_heuristic(features: &FeatureList) -> f64 {
    UPLOAD_PROGRESS_BAR_SHOW_HEURISTIC.get(features)
}

pub fn should_auto_focus_searchbox(features: &FeatureList) -> bool {
    AUTO_FOCUS_SEARCHBOX.get(features)
}

pub fn update_viewport_each_query_enabled(features: &FeatureList) -> bool {
    UPDATE_VIEWPORT_EACH_QUERY.get(features)
}

pub fn show_contextual_searchbox_zero_prefix_suggest(features: &FeatureList) -> bool {
    SHOW_CONTEXTUAL_SEARCHBOX_ZERO_PREFIX_SUGGEST.get(features)
}

pub fn get_aim_suggestions_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_AIM_SUGGESTIONS)
        && LENS_AIM_SUGGESTIONS_TYPE.get(features) != LensAimSuggestionsType::None
}

pub fn get_lens_aim_suggestions_type(features: &FeatureList) -> LensAimSuggestionsType {
    if !get_aim_suggestions_enabled(features) {
        return LensAimSuggestionsType::None;
    }
    LENS_AIM_SUGGESTIONS_TYPE.get(features)
}

pub fn get_lens_aim_suggestion_timeout(features: &FeatureList) -> TimeDelta {
    LENS_AIM_SUGGESTION_TIMEOUT.get(features)
}

pub fn is_lens_aim_type_ahead_suggestions_enabled(features: &FeatureList) -> bool {
    get_aim_suggestions_enabled(features) && ENABLE_AIM_TYPEAHEAD_SUGGESTIONS.get(features)
}

pub fn clear_vsint_when_no_region_selection(features: &FeatureList) -> bool {
    get_aim_suggestions_enabled(features) && CLEAR_VSINT_WHEN_NO_REGION_SELECTION.get(features)
}

pub fn get_enable_lens_button_in_searchbox(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEARCH_REINVOCATION_AFFORDANCE)
}

pub fn should_use_alt_loading_hint_web(features: &FeatureList) -> bool {
    USE_ALT_LOADING_HINT_WEB.get(features)
}

pub fn should_use_alt_loading_hint_pdf(features: &FeatureList) -> bool {
    USE_ALT_LOADING_HINT_PDF.get(features)
}

pub fn should_enable_summarize_hint_for_contextual_suggest(features: &FeatureList) -> bool {
    LENS_OVERLAY_ENABLE_SUMMARIZE_HINT_FOR_CONTEXTUAL_SUGGEST.get(features)
}

pub fn is_lens_overlay_upload_chunking_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_UPLOAD_CHUNKING)
}

/// `GetLensOverlayChunkSizeBytes()`. A value that does not fit in 32 bits
/// gives the default, which does fit.
pub fn get_lens_overlay_chunk_size_bytes(features: &FeatureList) -> u32 {
    u32::try_from(LENS_OVERLAY_CHUNK_SIZE_BYTES.get(features))
        .unwrap_or(LENS_OVERLAY_CHUNK_SIZE_BYTES.default as u32)
}

pub fn get_lens_overlay_upload_chunk_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_UPLOAD_CHUNK_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_UPLOAD_CHUNK_ENDPOINT_URL.get_string(features)
    }
}

pub fn get_lens_overlay_upload_chunk_request_timeout_ms(features: &FeatureList) -> i32 {
    LENS_OVERLAY_UPLOAD_CHUNK_REQUEST_TIMEOUT_MS.get(features)
}

pub fn get_lens_overlay_upload_chunk_retries(features: &FeatureList) -> i32 {
    LENS_OVERLAY_UPLOAD_CHUNK_RETRIES.get(features)
}

pub fn is_lens_search_side_panel_new_feedback_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEARCH_SIDE_PANEL_NEW_FEEDBACK)
}

pub fn should_lens_overlay_recontextualize_on_query(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_RECONTEXTUALIZE_ON_QUERY)
}

pub fn are_lens_overlay_corner_sliders_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_CORNER_SLIDERS)
}

pub fn get_lens_overlay_slider_changed_timeout(features: &FeatureList) -> i32 {
    LENS_OVERLAY_SLIDER_CHANGED_TIMEOUT.get(features)
}

pub fn is_lens_search_protected_page_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEARCH_PROTECTED_PAGE)
}

pub fn is_lens_overlay_edu_action_chip_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_EDU_ACTION_CHIP)
}

pub fn is_lens_overlay_edu_action_chip_disabled_by_glic(features: &FeatureList) -> bool {
    LENS_OVERLAY_EDU_ACTION_CHIP_DISABLED_BY_GLIC.get(features)
}

pub fn get_lens_overlay_edu_action_chip_max_shown_count(features: &FeatureList) -> i32 {
    LENS_OVERLAY_EDU_ACTION_CHIP_MAX_SHOWN_COUNT.get(features)
}

pub fn get_lens_overlay_edu_action_chip_show_interval(features: &FeatureList) -> TimeDelta {
    LENS_OVERLAY_EDU_ACTION_CHIP_SHOW_INTERVAL.get(features)
}

pub fn get_lens_overlay_edu_action_chip_show_debounce_interval(
    features: &FeatureList,
) -> TimeDelta {
    LENS_OVERLAY_EDU_ACTION_CHIP_SHOW_DEBOUNCE_INTERVAL.get(features)
}

pub fn is_lens_overlay_keyboard_selection_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_KEYBOARD_SELECTION)
}

pub fn is_lens_search_not_found_on_page_toast_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEARCH_NOT_FOUND_ON_PAGE_TOAST)
}

pub fn is_lens_overlay_text_selection_context_menu_entrypoint_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&LENS_OVERLAY_TEXT_SELECTION_CONTEXT_MENU_ENTRYPOINT)
}

pub fn is_lens_overlay_text_selection_context_menu_entrypoint_contextualized(
    features: &FeatureList,
) -> bool {
    LENS_OVERLAY_TEXT_SELECTION_CONTEXT_MENU_ENTRYPOINT_CONTEXTUALIZE.get(features)
}

pub fn is_lens_overlay_force_empty_csb_query_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_FORCE_EMPTY_CSB_QUERY)
}

pub fn is_lens_overlay_hide_contextual_searchbox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_HIDE_CONTEXTUAL_SEARCHBOX)
}

pub fn is_lens_video_citations_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_VIDEO_CITATIONS)
}

pub fn is_lens_updated_feedback_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_UPDATED_FEEDBACK_ENTRYPOINT)
}

pub fn get_lens_updated_feedback_toast_timeout_ms(features: &FeatureList) -> i32 {
    if !is_lens_updated_feedback_enabled(features) {
        return 0;
    }
    LENS_UPDATED_FEEDBACK_TOAST_TIMEOUT_MS.get(features)
}

pub fn is_lens_overlay_non_blocking_privacy_notice_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE)
}

pub fn is_lens_overlay_non_blocking_privacy_notice_for_image_search_enabled(
    features: &FeatureList,
) -> bool {
    features.is_enabled(&LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE)
        && features.is_enabled(&LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE_FOR_IMAGE_SEARCH)
}

pub fn get_lens_overlay_non_blocking_privacy_notice_impression_cap(features: &FeatureList) -> i32 {
    LENS_OVERLAY_NON_BLOCKING_PRIVACY_NOTICE_IMPRESSION_CAP.get(features)
}

pub fn is_lens_send_raw_file_media_types_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEND_RAW_FILE_MEDIA_TYPES)
}

pub fn is_lens_send_urls_in_composeboxes_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEND_URLS_IN_COMPOSEBOXES)
}

pub fn is_lens_send_drive_tab_urls_in_composeboxes_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_SEND_DRIVE_TAB_URLS_IN_COMPOSEBOXES)
}

pub fn is_lens_only_send_aai_for_modality_chips_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_ONLY_SEND_AAI_FOR_MODALITY_CHIPS)
}

pub fn is_lens_only_send_aai_exclude_raw_and_drive_files_enabled(features: &FeatureList) -> bool {
    LENS_ONLY_SEND_AAI_EXCLUDE_RAW_AND_DRIVE_FILES.get(features)
}

pub fn use_identity_delegation_for_lens_composebox_requests(features: &FeatureList) -> bool {
    features.is_enabled(&LENS_COMPOSEBOX_IDENTITY_DELEGATION)
}

pub fn get_lens_composebox_cluster_info_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_CLUSTER_INFO_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_CLUSTER_INFO_ENDPOINT_URL.get_string(features)
    }
}

pub fn get_lens_composebox_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_ENDPOINT_URL.get_string(features)
    }
}

pub fn get_lens_composebox_upload_chunk_endpoint_url(features: &FeatureList) -> String {
    if use_identity_delegation_for_lens_composebox_requests(features) {
        LENS_COMPOSEBOX_IDENTITY_DELEGATION_UPLOAD_CHUNK_ENDPOINT_URL.get_string(features)
    } else {
        LENS_OVERLAY_UPLOAD_CHUNK_ENDPOINT_URL.get_string(features)
    }
}
