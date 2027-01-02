// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/web_preferences/web_preferences.h`,
//! with the constructor of `third_party/blink/common/web_preferences/web_preferences.cc`.
//!
//! The defaults are those of a Linux build. ChromeOS differs only in
//! [`WebPreferences::editing_behavior`], which [`WebPreferences::for_chromeos`] sets.
//! The Android, iOS, macOS, Windows and Fuchsia fields are not ported: the
//! Linux and ChromeOS build does not have them.
//!
//! Strings of the C++ type `std::string` are `Vec<u8>`, because the C++ keeps
//! bytes in them. `std::u16string` is `Vec<u16>`. The font family maps are
//! ordered, as `std::map` is.

use std::collections::BTreeMap;

use chromium_mojom::third_party::blink::public::mojom::css::preferred_color_scheme::PreferredColorScheme;
use chromium_mojom::third_party::blink::public::mojom::css::preferred_contrast::PreferredContrast;
use chromium_mojom::third_party::blink::public::mojom::v8_cache_options::V8CacheOptions;
use chromium_mojom::third_party::blink::public::mojom::webpreferences::web_preferences::{
    AutoplayPolicy, EditingBehavior, EffectiveConnectionType, HoverType, ImageAnimationPolicy,
    OutputDeviceUpdateAbilityType, PointerType, ViewportStyle,
};
use third_party_api::skia::Color;
use url_s2::gurl::GURL;

/// `web_pref::ScriptFontFamilyMap`: `std::map<std::string, std::u16string>`.
/// The key is an ISO 15924 script code, and the value is a font family name.
pub type ScriptFontFamilyMap = BTreeMap<Vec<u8>, Vec<u16>>;

/// `web_pref::kCommonScript`: the ISO 15924 script code "Zyyy" for undetermined
/// script aka Common. It is the default key of the font maps.
pub const COMMON_SCRIPT: &[u8] = b"Zyyy";

/// `web_pref::WebPreferences`: the settings of Blink.
///
/// The `Default` value is the C++ default constructor: the default member
/// initializers plus the font families of `web_preferences.cc`.
#[derive(Clone, Debug, PartialEq)]
pub struct WebPreferences {
    pub standard_font_family_map: ScriptFontFamilyMap,
    /// The value for Osaka font should be "Osaka", not "Osaka-Mono".
    pub fixed_font_family_map: ScriptFontFamilyMap,
    pub serif_font_family_map: ScriptFontFamilyMap,
    pub sans_serif_font_family_map: ScriptFontFamilyMap,
    pub cursive_font_family_map: ScriptFontFamilyMap,
    pub fantasy_font_family_map: ScriptFontFamilyMap,
    pub math_font_family_map: ScriptFontFamilyMap,
    pub default_font_size: i32,
    pub default_fixed_font_size: i32,
    pub minimum_font_size: i32,
    pub minimum_logical_font_size: i32,
    pub default_encoding: Vec<u8>,
    pub context_menu_on_mouse_up: bool,
    pub javascript_enabled: bool,
    pub web_security_enabled: bool,
    pub loads_images_automatically: bool,
    pub images_enabled: bool,
    pub plugins_enabled: bool,
    pub dom_paste_enabled: bool,
    pub shrinks_standalone_images_to_fit: bool,
    pub text_areas_are_resizable: bool,
    pub allow_scripts_to_close_windows: bool,
    pub allow_unrestricted_window_focus: bool,
    pub clipboard_focus_exempt: bool,
    pub remote_fonts_enabled: bool,
    pub javascript_can_access_clipboard: bool,
    /// The DNS prefetch is disabled at a lower layer, so this field is not used
    /// to disable it.
    pub dns_prefetching_enabled: bool,
    /// When enabled, requests will contain the header 'Save-Data: on'.
    pub data_saver_enabled: bool,
    pub battery_saver_enabled: bool,
    pub preloading_disabled: bool,
    pub local_storage_enabled: bool,
    pub tabs_to_links: bool,
    pub disable_ipc_flooding_protection: bool,
    pub hyperlink_auditing_enabled: bool,
    /// If false then the values of `allow_universal_access_from_file_urls` and
    /// `allow_file_access_from_file_urls` are disregarded.
    pub allow_file_access_from_workers: bool,
    pub allow_universal_access_from_file_urls: bool,
    pub allow_file_access_from_file_urls: bool,
    pub webgl1_enabled: bool,
    pub webgl2_enabled: bool,
    /// Whether WebGPU (navigator.gpu.requestAdapter()) may return adapters.
    pub webgpu_enabled: bool,
    pub privileged_webgl_extensions_enabled: bool,
    pub webgl_errors_to_console_enabled: bool,
    pub hide_scrollbars: bool,
    /// If true, ignore ::-webkit-scrollbar-* CSS pseudo-elements in stylesheets
    /// and use default values for `ScrollbarWidth` and `ScrollbarColor`
    /// CSS properties.
    pub prefers_default_scrollbar_styles: bool,
    pub accelerated_2d_canvas_enabled: bool,
    pub canvas_2d_layers_enabled: bool,
    pub antialiased_2d_canvas_disabled: bool,
    pub antialiased_clips_2d_canvas_enabled: bool,
    pub accelerated_filters_enabled: bool,
    pub deferred_filters_enabled: bool,
    pub container_culling_enabled: bool,
    pub allow_running_insecure_content: bool,
    /// If true, taints all `<canvas>` elements, regardless of origin.
    pub disable_reading_from_canvas: bool,
    /// Strict mixed content checking disables both displaying and running
    /// insecure mixed content, and disables embedder notifications that such
    /// content was requested (thereby preventing user override).
    pub strict_mixed_content_checking: bool,
    /// Remove when WebView no longer needs this exception (jww).
    pub allow_geolocation_on_insecure_origins: bool,
    /// Disallow user opt-in for blockable mixed content.
    pub strictly_block_blockable_mixed_content: bool,
    pub block_mixed_plugin_content: bool,
    pub password_echo_enabled_physical: bool,
    pub password_echo_enabled_touch: bool,
    pub should_print_backgrounds: bool,
    pub should_clear_document_background: bool,
    pub enable_scroll_animator: bool,
    pub prefers_reduced_motion: bool,
    pub prefers_reduced_transparency: bool,
    pub prefers_bold_text: bool,
    pub inverted_colors: bool,
    pub touch_event_feature_detection_enabled: bool,
    pub pointer_events_max_touch_points: i32,
    pub available_pointer_types: i32,
    pub primary_pointer_type: PointerType,
    pub available_hover_types: i32,
    pub primary_hover_type: HoverType,
    pub output_device_update_ability_type: OutputDeviceUpdateAbilityType,
    pub dont_send_key_events_to_javascript: bool,
    pub barrel_button_for_drag_enabled: bool,
    pub sync_xhr_in_documents_enabled: bool,
    /// Remove once Chrome Apps are deprecated (crbug.com/1163644).
    pub target_blank_implies_no_opener_enabled_will_be_removed: bool,
    /// Remove once Chrome Apps are deprecated (crbug.com/404106817).
    pub ignore_permission_for_device_changed_event: bool,
    pub number_of_cpu_cores: i32,
    pub editing_behavior: EditingBehavior,
    pub supports_multiple_windows: bool,
    pub viewport_enabled: bool,
    pub viewport_meta_enabled: bool,
    pub auto_zoom_focused_editable_to_legible_scale: bool,
    /// If true, Blink clamps the minimum scale factor to the content width,
    /// preventing zoom beyond the visible content. This is really only needed
    /// if `viewport_enabled` is on.
    pub shrinks_viewport_contents_to_fit: bool,
    pub viewport_style: ViewportStyle,
    pub always_show_context_menu_on_touch: bool,
    pub smooth_scroll_for_find_enabled: bool,
    pub main_frame_resizes_are_orientation_changes: bool,
    pub initialize_at_minimum_page_scale: bool,
    pub smart_insert_delete_enabled: bool,
    pub spatial_navigation_enabled: bool,
    pub v8_cache_options: V8CacheOptions,
    pub record_whole_document: bool,
    /// If true, stylus handwriting recognition to text input will be available
    /// in editable input fields which are non-password type.
    pub stylus_handwriting_enabled: bool,
    /// This flag corresponds to a Page's Settings' setCookieEnabled state. It
    /// only controls whether or not the "document.cookie" field is properly
    /// connected to the backing store.
    pub cookie_enabled: bool,
    /// This flag indicates whether H/W accelerated video decode is enabled.
    /// Defaults to false.
    pub accelerated_video_decode_enabled: bool,
    pub animation_policy: ImageAnimationPolicy,
    pub user_gesture_required_for_presentation: bool,
    pub text_tracks_enabled: bool,
    /// These fields specify the foreground and background color for WebVTT text
    /// tracks. Their values can be any legal CSS color descriptor.
    pub text_track_background_color: Vec<u8>,
    pub text_track_text_color: Vec<u8>,
    /// These fields specify values for CSS properties used to style WebVTT text
    /// tracks. The size is a CSS font-size in percentage.
    pub text_track_text_size: Vec<u8>,
    pub text_track_text_shadow: Vec<u8>,
    pub text_track_font_family: Vec<u8>,
    pub text_track_font_style: Vec<u8>,
    /// The value for the CSS font-variant property.
    pub text_track_font_variant: Vec<u8>,
    /// These fields specify values for CSS properties used to style the window
    /// around WebVTT text tracks. The window color can be any legal CSS color
    /// descriptor.
    pub text_track_window_color: Vec<u8>,
    /// The window radius is in pixels.
    pub text_track_window_radius: Vec<u8>,
    /// The margin for WebVTT text tracks as a percentage of media element
    /// height/width (for horizontal/vertical text respectively). Cues will not be
    /// placed in this margin area.
    pub text_track_margin_percentage: f32,
    pub immersive_mode_enabled: bool,
    pub immersive_video_playback_enabled: bool,
    pub double_tap_to_zoom_enabled: bool,
    pub fullscreen_supported: bool,
    /// When modifying behavior related to this flag, the WebView font settings
    /// owners are informed.
    pub text_size_adjust_enabled: bool,
    /// Representation of the Web App Manifest scope if any.
    pub web_app_scope: GURL,
    pub web_app_custom_manifest_url: GURL,
    /// Whether this renderer is associated with the browser's initial ("Default")
    /// profile.
    pub is_initial_profile: bool,
    pub force_dark_mode_enabled: bool,
    /// Default (used if the page or UA doesn't override these) values for page
    /// scale limits. These are set directly on the WebView so there's no analogue
    /// in WebSettings.
    pub default_minimum_page_scale_factor: f32,
    pub default_maximum_page_scale_factor: f32,
    /// Whether download UI should be hidden on this page.
    pub hide_download_ui: bool,
    /// Whether it is a presentation receiver.
    pub presentation_receiver: bool,
    /// If disabled, media controls should never be used.
    pub media_controls_enabled: bool,
    /// Whether to skip updating the selection on mutating the selection range.
    pub do_not_update_selection_on_mutating_selection_range: bool,
    /// Defines the current autoplay policy.
    pub autoplay_policy: AutoplayPolicy,
    /// `getDisplayMedia()`'s transient activation requirement can be bypassed via
    /// `ScreenCaptureWithoutGestureAllowedForOrigins` policy.
    pub require_transient_activation_for_get_display_media: bool,
    /// `show{OpenFile|SaveFile|Directory}Picker()`'s transient activation
    /// requirement can be bypassed via `FileOrDirectoryPickerWithoutGestureAllowedForOrigins`
    /// policy.
    pub require_transient_activation_for_show_file_or_directory_picker: bool,
    /// The forced colors state for the web content. It evaluates the
    /// forced-colors media query, and decides when system color overrides apply
    /// to author specified styles.
    pub in_forced_colors: bool,
    /// Whether Forced Colors mode is disabled for this page.
    pub is_forced_colors_disabled: bool,
    /// The browser's theme color, used to render root non-overlay Fluent
    /// scrollbars. Stored from an SkColor as ARGB.
    pub root_scrollbar_theme_color: Option<Color>,
    /// The preferred color scheme set by the user's browser settings, used to
    /// evaluate the used color scheme in non overlay root scrollbars.
    pub preferred_root_scrollbar_color_scheme: PreferredColorScheme,
    /// The preferred color scheme for the web content. It evaluates the
    /// prefers-color-scheme media query and resolves the UA color scheme.
    pub preferred_color_scheme: PreferredColorScheme,
    /// The preferred contrast for the web content, for the prefers-contrast
    /// media query.
    pub preferred_contrast: PreferredContrast,
    /// Network quality threshold below which resources from iframes are assigned
    /// either kVeryLow or kVeryLow Blink priority.
    pub low_priority_iframes_threshold: EffectiveConnectionType,
    pub picture_in_picture_enabled: bool,
    /// Whether a translate service is available. Blink's hrefTranslate attribute
    /// existence relies on the result.
    pub translate_service_available: bool,
    /// Whether to highlight ads on the page.
    pub highlight_ads: bool,
    /// A value other than `kEffectiveConnectionUnknownType` implies that the
    /// network quality estimate related Web APIs are in the holdback mode. The
    /// related Web APIs then return the network quality estimate of this value
    /// regardless of the actual quality.
    pub network_quality_estimator_web_holdback: EffectiveConnectionType,
    /// Whether lazy loading of frames and images is enabled.
    pub lazy_load_enabled: bool,
    /// Setting to false disables upgrades to HTTPS for HTTP resources in HTTPS
    /// sites.
    pub allow_mixed_content_upgrades: bool,
    /// Whether the focused element is always indicated (for example, by forcing
    /// :focus-visible to match regardless of focus method).
    pub always_show_focus: bool,
    /// Whether touch input can trigger HTML drag-and-drop operations.
    pub touch_drag_drop_enabled: bool,
    /// Whether the end of a drag fires a contextmenu event. Follows
    /// `touch_drag_drop_enabled` on Linux and Windows.
    pub touch_dragend_context_menu: bool,
    /// Whether WebXR's immersive-ar session creation is allowed.
    pub webxr_immersive_ar_allowed: bool,
    /// Whether lookup of frames in the associated WebView is renderer-wide.
    pub renderer_wide_named_frame_lookup: bool,
    /// Whether MIME type checking for worker scripts is strict (true) or lax
    /// (false).
    pub strict_mime_type_check_for_worker_scripts_enabled: bool,
    /// Whether modal context menu is used. A modal context menu blocks the user's
    /// access to the background web content.
    pub modal_context_menu: bool,
    /// Whether the safe-area-insets change dynamically based on the browser
    /// controls shown ratio.
    pub dynamic_safe_area_insets_enabled: bool,
    /// Whether PaymentRequest is enabled.
    pub payment_request_enabled: bool,
    /// Enables the origin trial Built-in AI APIs, for use within DevTools and
    /// devtools extension panels.
    pub ai_ot_apis_enabled: bool,
    /// Set if this is in a WebView for chrome/browser/indigo/onboarding/.
    /// Consumed only in chrome/renderer/ (not by Blink).
    pub is_indigo_onboarding: bool,
    /// True if the user dismissed the XSLT deprecation warning banner with the
    /// "Never show this warning" checkbox checked.
    pub is_xslt_deprecation_banner_suppressed: bool,
}

/// The `std::u16string` font family values of `web_preferences.cc`.
fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A map with the one entry for [`COMMON_SCRIPT`].
fn common_script_font(family: &str) -> ScriptFontFamilyMap {
    let mut map = ScriptFontFamilyMap::new();
    map.insert(COMMON_SCRIPT.to_vec(), utf16(family));
    map
}

impl WebPreferences {
    /// The defaults of a ChromeOS build. The only difference from the Linux
    /// defaults is the editing behaviour.
    pub fn for_chromeos() -> Self {
        Self {
            editing_behavior: EditingBehavior::kEditingChromeOSBehavior,
            ..Self::default()
        }
    }
}

impl Default for WebPreferences {
    /// `WebPreferences::WebPreferences()` and the default member initializers
    /// of `web_preferences.h` for a Linux build.
    fn default() -> Self {
        // The Linux branch of `web_preferences.cc`: Mac has Menlo instead.
        Self {
            standard_font_family_map: common_script_font("Times New Roman"),
            fixed_font_family_map: common_script_font("Courier New"),
            serif_font_family_map: common_script_font("Times New Roman"),
            sans_serif_font_family_map: common_script_font("Arial"),
            cursive_font_family_map: common_script_font("Script"),
            fantasy_font_family_map: common_script_font("Impact"),
            // Latin Modern Math is an open source font available in LaTeX
            // distributions, and consequently other installable system packages.
            math_font_family_map: common_script_font("Latin Modern Math"),
            default_font_size: 16,
            default_fixed_font_size: 13,
            minimum_font_size: 0,
            minimum_logical_font_size: 6,
            default_encoding: b"ISO-8859-1".to_vec(),
            context_menu_on_mouse_up: false,
            javascript_enabled: true,
            web_security_enabled: true,
            loads_images_automatically: true,
            images_enabled: true,
            plugins_enabled: true,
            dom_paste_enabled: false,
            shrinks_standalone_images_to_fit: true,
            text_areas_are_resizable: true,
            allow_scripts_to_close_windows: false,
            allow_unrestricted_window_focus: false,
            clipboard_focus_exempt: false,
            remote_fonts_enabled: true,
            javascript_can_access_clipboard: false,
            dns_prefetching_enabled: true,
            data_saver_enabled: false,
            battery_saver_enabled: false,
            preloading_disabled: false,
            local_storage_enabled: false,
            tabs_to_links: true,
            disable_ipc_flooding_protection: false,
            hyperlink_auditing_enabled: true,
            allow_file_access_from_workers: true,
            allow_universal_access_from_file_urls: false,
            allow_file_access_from_file_urls: false,
            webgl1_enabled: true,
            webgl2_enabled: true,
            webgpu_enabled: true,
            privileged_webgl_extensions_enabled: false,
            webgl_errors_to_console_enabled: true,
            hide_scrollbars: false,
            prefers_default_scrollbar_styles: false,
            accelerated_2d_canvas_enabled: false,
            canvas_2d_layers_enabled: false,
            antialiased_2d_canvas_disabled: false,
            antialiased_clips_2d_canvas_enabled: true,
            accelerated_filters_enabled: false,
            deferred_filters_enabled: false,
            container_culling_enabled: false,
            allow_running_insecure_content: false,
            disable_reading_from_canvas: false,
            strict_mixed_content_checking: false,
            allow_geolocation_on_insecure_origins: false,
            strictly_block_blockable_mixed_content: false,
            block_mixed_plugin_content: false,
            password_echo_enabled_physical: false,
            password_echo_enabled_touch: false,
            should_print_backgrounds: false,
            should_clear_document_background: true,
            enable_scroll_animator: false,
            prefers_reduced_motion: false,
            prefers_reduced_transparency: false,
            prefers_bold_text: false,
            inverted_colors: false,
            touch_event_feature_detection_enabled: false,
            pointer_events_max_touch_points: 0,
            available_pointer_types: 0,
            primary_pointer_type: PointerType::kPointerNone,
            available_hover_types: 0,
            primary_hover_type: HoverType::kHoverNone,
            output_device_update_ability_type: OutputDeviceUpdateAbilityType::kFastType,
            dont_send_key_events_to_javascript: false,
            barrel_button_for_drag_enabled: false,
            sync_xhr_in_documents_enabled: true,
            target_blank_implies_no_opener_enabled_will_be_removed: true,
            ignore_permission_for_device_changed_event: false,
            number_of_cpu_cores: 1,
            // IS_POSIX, and not ChromeOS: the Unix behaviour.
            editing_behavior: EditingBehavior::kEditingUnixBehavior,
            supports_multiple_windows: true,
            viewport_enabled: false,
            viewport_meta_enabled: false,
            auto_zoom_focused_editable_to_legible_scale: false,
            shrinks_viewport_contents_to_fit: false,
            viewport_style: ViewportStyle::kDefault,
            always_show_context_menu_on_touch: true,
            smooth_scroll_for_find_enabled: false,
            main_frame_resizes_are_orientation_changes: false,
            initialize_at_minimum_page_scale: true,
            smart_insert_delete_enabled: false,
            spatial_navigation_enabled: false,
            v8_cache_options: V8CacheOptions::kDefault,
            record_whole_document: false,
            stylus_handwriting_enabled: false,
            cookie_enabled: true,
            accelerated_video_decode_enabled: false,
            animation_policy: ImageAnimationPolicy::kImageAnimationPolicyAllowed,
            user_gesture_required_for_presentation: true,
            text_tracks_enabled: false,
            text_track_background_color: Vec::new(),
            text_track_text_color: Vec::new(),
            text_track_text_size: Vec::new(),
            text_track_text_shadow: Vec::new(),
            text_track_font_family: Vec::new(),
            text_track_font_style: Vec::new(),
            text_track_font_variant: Vec::new(),
            text_track_window_color: Vec::new(),
            text_track_window_radius: Vec::new(),
            text_track_margin_percentage: 0.0,
            immersive_mode_enabled: false,
            immersive_video_playback_enabled: false,
            double_tap_to_zoom_enabled: false,
            fullscreen_supported: true,
            text_size_adjust_enabled: false,
            web_app_scope: GURL::default(),
            web_app_custom_manifest_url: GURL::default(),
            is_initial_profile: false,
            force_dark_mode_enabled: false,
            default_minimum_page_scale_factor: 1.0,
            default_maximum_page_scale_factor: 4.0,
            hide_download_ui: false,
            presentation_receiver: false,
            media_controls_enabled: true,
            do_not_update_selection_on_mutating_selection_range: false,
            autoplay_policy: AutoplayPolicy::kDocumentUserActivationRequired,
            require_transient_activation_for_get_display_media: true,
            require_transient_activation_for_show_file_or_directory_picker: true,
            in_forced_colors: false,
            is_forced_colors_disabled: false,
            root_scrollbar_theme_color: None,
            preferred_root_scrollbar_color_scheme: PreferredColorScheme::kLight,
            preferred_color_scheme: PreferredColorScheme::kLight,
            preferred_contrast: PreferredContrast::kNoPreference,
            low_priority_iframes_threshold:
                EffectiveConnectionType::kEffectiveConnectionUnknownType,
            picture_in_picture_enabled: true,
            translate_service_available: false,
            highlight_ads: false,
            network_quality_estimator_web_holdback:
                EffectiveConnectionType::kEffectiveConnectionUnknownType,
            lazy_load_enabled: true,
            allow_mixed_content_upgrades: true,
            always_show_focus: false,
            touch_drag_drop_enabled: false,
            touch_dragend_context_menu: false,
            webxr_immersive_ar_allowed: true,
            renderer_wide_named_frame_lookup: false,
            strict_mime_type_check_for_worker_scripts_enabled: true,
            modal_context_menu: true,
            dynamic_safe_area_insets_enabled: false,
            payment_request_enabled: false,
            ai_ot_apis_enabled: false,
            is_indigo_onboarding: false,
            is_xslt_deprecation_banner_suppressed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_font_families_use_the_common_script() {
        let prefs = WebPreferences::default();
        assert_eq!(COMMON_SCRIPT, b"Zyyy");
        assert_eq!(
            prefs.fixed_font_family_map.get(COMMON_SCRIPT),
            Some(&utf16("Courier New"))
        );
        assert_eq!(
            prefs.math_font_family_map.get(COMMON_SCRIPT),
            Some(&utf16("Latin Modern Math"))
        );
        assert_eq!(prefs.standard_font_family_map.len(), 1);
    }

    #[test]
    fn default_values_match_the_header() {
        let prefs = WebPreferences::default();
        assert_eq!(prefs.default_font_size, 16);
        assert_eq!(prefs.default_fixed_font_size, 13);
        assert_eq!(prefs.minimum_logical_font_size, 6);
        assert_eq!(prefs.default_encoding, b"ISO-8859-1");
        assert!(prefs.javascript_enabled);
        assert!(!prefs.local_storage_enabled);
        assert_eq!(prefs.default_minimum_page_scale_factor, 1.0);
        assert_eq!(prefs.default_maximum_page_scale_factor, 4.0);
        assert_eq!(prefs.root_scrollbar_theme_color, None);
        assert_eq!(
            prefs.editing_behavior,
            EditingBehavior::kEditingUnixBehavior
        );
    }

    #[test]
    fn chromeos_differs_only_in_editing_behavior() {
        let linux = WebPreferences::default();
        let chromeos = WebPreferences::for_chromeos();
        assert_eq!(
            chromeos.editing_behavior,
            EditingBehavior::kEditingChromeOSBehavior
        );
        let mut same = chromeos.clone();
        same.editing_behavior = linux.editing_behavior;
        assert_eq!(same, linux);
    }
}
