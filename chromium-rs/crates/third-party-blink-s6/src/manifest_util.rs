// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/manifest/manifest_util.h` and
//! `third_party/blink/common/manifest/manifest_util.cc`.
//!
//! The conversions between strings and the enums of the manifest are here, as
//! are [`is_default_manifest`] and [`is_valid_file_handler_mime_type`]. The
//! enums are the ones of `third_party_blink_s1::manifest_types`.
//!
//! The MIME parsing of `net/base/mime_util.cc` is not in a crate, so the
//! functions it provides are taken as the trait [`MimeUtil`].

use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
use third_party_blink_s1::manifest::Manifest;
use third_party_blink_s1::manifest::ManifestBuilder;
use third_party_blink_s1::manifest_builder::ManifestHelpers;
use third_party_blink_s1::manifest_types::{DisplayMode, LaunchHandlerClientMode, TextDirection};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The functions of `net/base/mime_util.h` that [`is_valid_file_handler_mime_type`]
/// calls. No crate has them: the caller supplies them.
pub trait MimeUtil {
    /// `net::ParseMimeTypeWithoutParameter`. Returns the top-level type and the
    /// subtype, or `None` if the text is not a `type/subtype` pair of tokens.
    fn parse_mime_type_without_parameter(&self, type_string: &str) -> Option<(String, String)>;

    /// `net::IsValidTopLevelMimeType`.
    fn is_valid_top_level_mime_type(&self, type_string: &str) -> bool;
}

/// Returns if the given manifest matches the default manifest.
pub fn is_default_manifest<P: PartialEq, D: UrlFunctions, H: ManifestHelpers>(
    deps: &D,
    helpers: &H,
    manifest: &Manifest<P>,
    document_url: &GURL,
) -> bool {
    match ManifestBuilder::<P>::create_default(deps, helpers, document_url) {
        Some(default_manifest) => manifest == &default_manifest,
        None => false,
    }
}

/// Returns the [`TextDirection`] which matches `dir`. `dir` should be one of
/// <https://www.w3.org/TR/appmanifest/#dfn-text-directions>. It is case
/// insensitive. Returns `None` if there is no match.
pub fn text_direction_from_string(dir: &str) -> Option<TextDirection> {
    if dir.eq_ignore_ascii_case("auto") {
        Some(TextDirection::Auto)
    } else if dir.eq_ignore_ascii_case("ltr") {
        Some(TextDirection::Ltr)
    } else if dir.eq_ignore_ascii_case("rtl") {
        Some(TextDirection::Rtl)
    } else {
        None
    }
}

/// Converts a [`TextDirection`] to a string. Returns one of
/// <https://www.w3.org/TR/appmanifest/#dfn-text-directions>. The values are
/// lowercase.
pub fn text_direction_to_string(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Auto => "auto",
        TextDirection::Ltr => "ltr",
        TextDirection::Rtl => "rtl",
    }
}

/// Converts a [`DisplayMode`] to a string. Returns one of
/// <https://www.w3.org/TR/appmanifest/#dfn-display-modes-values>. The values are
/// lowercase. Returns an empty string for `DisplayMode::Undefined`.
pub fn display_mode_to_string(display: DisplayMode) -> &'static str {
    match display {
        DisplayMode::Undefined => "",
        DisplayMode::Browser => "browser",
        DisplayMode::MinimalUi => "minimal-ui",
        DisplayMode::Standalone => "standalone",
        DisplayMode::Fullscreen => "fullscreen",
        DisplayMode::WindowControlsOverlay => "window-controls-overlay",
        DisplayMode::Tabbed => "tabbed",
        DisplayMode::Unframed => "unframed",
        DisplayMode::PictureInPicture => "picture-in-picture",
    }
}

/// Returns the [`DisplayMode`] which matches `display`. `display` should be one
/// of <https://www.w3.org/TR/appmanifest/#dfn-display-modes-values>. It is case
/// insensitive. Returns `DisplayMode::Undefined` if there is no match.
pub fn display_mode_from_string(display: &str) -> DisplayMode {
    if display.eq_ignore_ascii_case("browser") {
        DisplayMode::Browser
    } else if display.eq_ignore_ascii_case("minimal-ui") {
        DisplayMode::MinimalUi
    } else if display.eq_ignore_ascii_case("standalone") {
        DisplayMode::Standalone
    } else if display.eq_ignore_ascii_case("fullscreen") {
        DisplayMode::Fullscreen
    } else if display.eq_ignore_ascii_case("window-controls-overlay") {
        DisplayMode::WindowControlsOverlay
    } else if display.eq_ignore_ascii_case("tabbed") {
        DisplayMode::Tabbed
    } else if display.eq_ignore_ascii_case("unframed") {
        DisplayMode::Unframed
    } else {
        // `PictureInPicture` is CSS media-feature-only and is not valid in Web App
        // Manifests.
        DisplayMode::Undefined
    }
}

/// Returns true when `display` is one of
/// <https://www.w3.org/TR/appmanifest/#dfn-display-modes-values>. This
/// differentiates the basic display modes from enhanced display modes that can
/// be declared in the `display_overrides` member of the manifest.
pub fn is_basic_display_mode(display: DisplayMode) -> bool {
    matches!(
        display,
        DisplayMode::Browser
            | DisplayMode::MinimalUi
            | DisplayMode::Standalone
            | DisplayMode::Fullscreen
    )
}

/// Returns true when `display` is a valid concrete Web App Manifest display
/// mode (excluding `Undefined` and CSS-only `PictureInPicture`).
pub fn is_valid_manifest_display_mode(display: DisplayMode) -> bool {
    match display {
        DisplayMode::Undefined | DisplayMode::PictureInPicture => false,
        DisplayMode::Browser
        | DisplayMode::MinimalUi
        | DisplayMode::Standalone
        | DisplayMode::Fullscreen
        | DisplayMode::WindowControlsOverlay
        | DisplayMode::Tabbed
        | DisplayMode::Unframed => true,
    }
}

/// Converts a [`ScreenOrientationLockType`] to a string. Returns one of
/// <https://www.w3.org/TR/screen-orientation/#orientationlocktype-enum>. The
/// values are lowercase. Returns an empty string for
/// `ScreenOrientationLockType::DEFAULT`.
pub fn web_screen_orientation_lock_type_to_string(
    orientation: ScreenOrientationLockType,
) -> &'static str {
    match orientation {
        ScreenOrientationLockType::DEFAULT => "",
        ScreenOrientationLockType::PORTRAIT_PRIMARY => "portrait-primary",
        ScreenOrientationLockType::PORTRAIT_SECONDARY => "portrait-secondary",
        ScreenOrientationLockType::LANDSCAPE_PRIMARY => "landscape-primary",
        ScreenOrientationLockType::LANDSCAPE_SECONDARY => "landscape-secondary",
        ScreenOrientationLockType::ANY => "any",
        ScreenOrientationLockType::LANDSCAPE => "landscape",
        ScreenOrientationLockType::PORTRAIT => "portrait",
        ScreenOrientationLockType::NATURAL => "natural",
    }
}

/// Returns the [`ScreenOrientationLockType`] which matches `orientation`.
/// `orientation` should be one of
/// <https://www.w3.org/TR/screen-orientation/#orientationlocktype-enum>. It is
/// case insensitive. Returns `ScreenOrientationLockType::DEFAULT` if there is no
/// match.
pub fn web_screen_orientation_lock_type_from_string(
    orientation: &str,
) -> ScreenOrientationLockType {
    if orientation.eq_ignore_ascii_case("portrait-primary") {
        ScreenOrientationLockType::PORTRAIT_PRIMARY
    } else if orientation.eq_ignore_ascii_case("portrait-secondary") {
        ScreenOrientationLockType::PORTRAIT_SECONDARY
    } else if orientation.eq_ignore_ascii_case("landscape-primary") {
        ScreenOrientationLockType::LANDSCAPE_PRIMARY
    } else if orientation.eq_ignore_ascii_case("landscape-secondary") {
        ScreenOrientationLockType::LANDSCAPE_SECONDARY
    } else if orientation.eq_ignore_ascii_case("any") {
        ScreenOrientationLockType::ANY
    } else if orientation.eq_ignore_ascii_case("landscape") {
        ScreenOrientationLockType::LANDSCAPE
    } else if orientation.eq_ignore_ascii_case("portrait") {
        ScreenOrientationLockType::PORTRAIT
    } else if orientation.eq_ignore_ascii_case("natural") {
        ScreenOrientationLockType::NATURAL
    } else {
        ScreenOrientationLockType::DEFAULT
    }
}

/// Returns the [`LaunchHandlerClientMode`] which matches `client_mode`, or `None`
/// if there is no match. It is case insensitive.
pub fn client_mode_from_string(client_mode: &str) -> Option<LaunchHandlerClientMode> {
    if client_mode.eq_ignore_ascii_case("auto") {
        Some(LaunchHandlerClientMode::Auto)
    } else if client_mode.eq_ignore_ascii_case("navigate-new") {
        Some(LaunchHandlerClientMode::NavigateNew)
    } else if client_mode.eq_ignore_ascii_case("navigate-existing") {
        Some(LaunchHandlerClientMode::NavigateExisting)
    } else if client_mode.eq_ignore_ascii_case("focus-existing") {
        Some(LaunchHandlerClientMode::FocusExisting)
    } else {
        None
    }
}

/// Returns true if `mime_type` is a valid MIME type for a web app file handler
/// entry: it must parse as a parameterless `type/subtype` HTTP token pair
/// (with no leading or trailing whitespace) whose top-level type is a registered
/// IANA top-level media type (excluding `x-*` top-level types, such as
/// FreeDesktop pseudo-MIME types like `x-scheme-handler/*` or `x-content/*`).
pub fn is_valid_file_handler_mime_type(mime_util: &dyn MimeUtil, mime_type: &str) -> bool {
    // `net::ParseMimeTypeWithoutParameter()` trims leading and trailing ASCII
    // whitespace before splitting on '/', so also verify that the parsed
    // top-level type and subtype (plus the '/' separator) account for the
    // entire input `mime_type` with no surrounding whitespace.
    let Some((top_level_mime_type, subtype)) =
        mime_util.parse_mime_type_without_parameter(mime_type)
    else {
        return false;
    };
    top_level_mime_type.len() + 1 + subtype.len() == mime_type.len()
        && mime_util.is_valid_top_level_mime_type(&top_level_mime_type)
        && !top_level_mime_type.to_ascii_lowercase().starts_with("x-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_util::is_token;
    use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
    use url_parse_s1::gurl;

    /// `net::IsValidTopLevelMimeType`: the IANA top-level media types, which
    /// `kLegalTopLevelTypes` lists.
    const LEGAL_TOP_LEVEL_TYPES: [&str; 10] = [
        "application",
        "audio",
        "example",
        "font",
        "image",
        "message",
        "model",
        "multipart",
        "text",
        "video",
    ];

    /// A `MimeUtil` that follows `net/base/mime_util.cc`.
    struct NetMimeUtil;

    impl MimeUtil for NetMimeUtil {
        fn parse_mime_type_without_parameter(&self, type_string: &str) -> Option<(String, String)> {
            // `base::SplitStringPiece(..., "/", KEEP_WHITESPACE, SPLIT_WANT_ALL)`
            let components: Vec<&str> = type_string.split('/').collect();
            let [top, sub] = components.as_slice() else {
                return None;
            };
            // `TrimWhitespaceASCII` with TRIM_LEADING on the first component and
            // TRIM_TRAILING on the second.
            let top = top.trim_start_matches(is_ascii_trim_char);
            let sub = sub.trim_end_matches(is_ascii_trim_char);
            if !is_token(top.as_bytes()) || !is_token(sub.as_bytes()) {
                return None;
            }
            Some((top.to_owned(), sub.to_owned()))
        }

        fn is_valid_top_level_mime_type(&self, type_string: &str) -> bool {
            let lower = type_string.to_ascii_lowercase();
            if LEGAL_TOP_LEVEL_TYPES.contains(&lower.as_str()) {
                return true;
            }
            // FreeDesktop pseudo-MIME types are not IANA media types.
            if matches!(
                lower.as_str(),
                "x-scheme-handler" | "x-content" | "x-directory" | "x-special"
            ) {
                return false;
            }
            lower.len() > 2 && lower.starts_with("x-")
        }
    }

    fn is_ascii_trim_char(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
    }

    /// The helpers that the manifest calls, for the tests.
    struct TestHelpers {
        rules: RuleList,
    }

    impl TestHelpers {
        fn new() -> Self {
            Self {
                rules: RuleList::new(&[], &[]),
            }
        }
    }

    impl ManifestHelpers for TestHelpers {
        fn suffix_set(&self) -> &dyn SuffixSet {
            &self.rules
        }

        fn is_valid_file_handler_mime_type(&self, mime_type: &str) -> bool {
            is_valid_file_handler_mime_type(&NetMimeUtil, mime_type)
        }

        fn is_valid_custom_handler_scheme(
            &self,
            _scheme: &str,
            _security_level: third_party_blink_s1::manifest_builder::ProtocolHandlerSecurityLevel,
        ) -> bool {
            false
        }

        fn is_isolated_app_scheme(&self, _scheme: &[u8]) -> bool {
            false
        }

        fn contains_unicode_control_or_format(&self, text: &[u16]) -> bool {
            text.iter().any(|&unit| unit < 0x20 || unit == 0x7f)
        }

        fn is_valid_manifest_display_mode(&self, display_mode: DisplayMode) -> bool {
            is_valid_manifest_display_mode(display_mode)
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn display_mode_conversions() {
        // (display mode, lowercase string) pairs that convert in both directions.
        let reversible_conversions = [
            (DisplayMode::Undefined, ""),
            (DisplayMode::Browser, "browser"),
            (DisplayMode::MinimalUi, "minimal-ui"),
            (DisplayMode::Standalone, "standalone"),
            (DisplayMode::Fullscreen, "fullscreen"),
            (
                DisplayMode::WindowControlsOverlay,
                "window-controls-overlay",
            ),
            (DisplayMode::Tabbed, "tabbed"),
            (DisplayMode::Unframed, "unframed"),
        ];
        for (display_mode, lowercase) in reversible_conversions {
            assert_eq!(display_mode, display_mode_from_string(lowercase));
            assert_eq!(lowercase, display_mode_to_string(display_mode));
        }

        // display_mode_from_string() should work with non-lowercase strings.
        assert_eq!(
            DisplayMode::Fullscreen,
            display_mode_from_string("Fullscreen")
        );
        // display_mode_from_string() should return DisplayMode::Undefined if the
        // string isn't known.
        assert_eq!(DisplayMode::Undefined, display_mode_from_string("random"));
        // "picture-in-picture" is CSS media-feature-only and is not valid in Web App
        // Manifests, though display_mode_to_string() still formats PictureInPicture.
        assert_eq!(
            DisplayMode::Undefined,
            display_mode_from_string("picture-in-picture")
        );
        assert_eq!(
            DisplayMode::Undefined,
            display_mode_from_string("PICTURE-IN-PICTURE")
        );
        assert_eq!(
            "picture-in-picture",
            display_mode_to_string(DisplayMode::PictureInPicture)
        );
    }

    #[test]
    fn is_valid_manifest_display_mode_cases() {
        assert!(is_valid_manifest_display_mode(DisplayMode::Browser));
        assert!(is_valid_manifest_display_mode(DisplayMode::MinimalUi));
        assert!(is_valid_manifest_display_mode(DisplayMode::Standalone));
        assert!(is_valid_manifest_display_mode(DisplayMode::Fullscreen));
        assert!(is_valid_manifest_display_mode(
            DisplayMode::WindowControlsOverlay
        ));
        assert!(is_valid_manifest_display_mode(DisplayMode::Tabbed));
        assert!(is_valid_manifest_display_mode(DisplayMode::Unframed));
        assert!(!is_valid_manifest_display_mode(DisplayMode::Undefined));
        assert!(!is_valid_manifest_display_mode(
            DisplayMode::PictureInPicture
        ));
    }

    #[test]
    fn web_screen_orientation_lock_type_conversions() {
        let reversible_conversions = [
            (ScreenOrientationLockType::DEFAULT, ""),
            (
                ScreenOrientationLockType::PORTRAIT_PRIMARY,
                "portrait-primary",
            ),
            (
                ScreenOrientationLockType::PORTRAIT_SECONDARY,
                "portrait-secondary",
            ),
            (
                ScreenOrientationLockType::LANDSCAPE_PRIMARY,
                "landscape-primary",
            ),
            (
                ScreenOrientationLockType::LANDSCAPE_SECONDARY,
                "landscape-secondary",
            ),
            (ScreenOrientationLockType::ANY, "any"),
            (ScreenOrientationLockType::LANDSCAPE, "landscape"),
            (ScreenOrientationLockType::PORTRAIT, "portrait"),
            (ScreenOrientationLockType::NATURAL, "natural"),
        ];
        for (orientation, lowercase) in reversible_conversions {
            assert_eq!(
                orientation,
                web_screen_orientation_lock_type_from_string(lowercase)
            );
            assert_eq!(
                lowercase,
                web_screen_orientation_lock_type_to_string(orientation)
            );
        }

        // The conversion from a string should work with non-lowercase strings.
        assert_eq!(
            ScreenOrientationLockType::NATURAL,
            web_screen_orientation_lock_type_from_string("Natural")
        );
        // Returns DEFAULT if the string isn't known.
        assert_eq!(
            ScreenOrientationLockType::DEFAULT,
            web_screen_orientation_lock_type_from_string("random")
        );
    }

    #[test]
    fn launch_handler_client_mode_from_string() {
        assert_eq!(None, client_mode_from_string(""));
        assert_eq!(
            Some(LaunchHandlerClientMode::Auto),
            client_mode_from_string("auto")
        );
        assert_eq!(
            Some(LaunchHandlerClientMode::NavigateNew),
            client_mode_from_string("navigate-new")
        );
        assert_eq!(
            Some(LaunchHandlerClientMode::NavigateExisting),
            client_mode_from_string("navigate-existing")
        );
        assert_eq!(
            Some(LaunchHandlerClientMode::FocusExisting),
            client_mode_from_string("focus-existing")
        );
        // Uppercase spelling.
        assert_eq!(
            Some(LaunchHandlerClientMode::NavigateNew),
            client_mode_from_string("NAVIGATE-NEW")
        );
        // Unknown value.
        assert_eq!(None, client_mode_from_string("unknown-value"));
    }

    #[test]
    fn is_default_manifest_cases() {
        let deps = url_parse_s1::Url::default();
        let helpers = TestHelpers::new();
        let document_url = gurl("https://example.com/app/index.html");
        let default_manifest: Manifest<u8> =
            ManifestBuilder::<u8>::create_default(&deps, &helpers, &document_url)
                .expect("the default manifest of a web document");

        // An unmodified default manifest is recognized as default.
        assert!(is_default_manifest(
            &deps,
            &helpers,
            &default_manifest,
            &document_url
        ));
        // Mismatched document URL returns false.
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &default_manifest,
            &gurl("https://example.com/other/index.html")
        ));

        // Specifying has_custom_id makes it non-default.
        let mut custom_id_builder = default_manifest.to_builder();
        custom_id_builder.set_has_custom_id(true);
        let custom_id_manifest = custom_id_builder.build_checked(&deps, &helpers);
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &custom_id_manifest,
            &document_url
        ));

        // Specifying has_valid_specified_start_url makes it non-default.
        let mut specified_start_url_builder = default_manifest.to_builder();
        specified_start_url_builder.set_has_valid_specified_start_url(true);
        let specified_start_url_manifest =
            specified_start_url_builder.build_checked(&deps, &helpers);
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &specified_start_url_manifest,
            &document_url
        ));

        // Setting a name makes it non-default.
        let mut named_builder = default_manifest.to_builder();
        named_builder.set_name(Some(utf16("App Name")));
        let named_manifest = named_builder.build_checked(&deps, &helpers);
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &named_manifest,
            &document_url
        ));

        // Calling with an invalid or opaque document URL returns false.
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &default_manifest,
            &GURL::default()
        ));
        assert!(!is_default_manifest(
            &deps,
            &helpers,
            &default_manifest,
            &gurl("data:text/html,Hello")
        ));
    }

    #[test]
    fn is_valid_file_handler_mime_type_cases() {
        let mime = NetMimeUtil;
        let valid = |text: &str| is_valid_file_handler_mime_type(&mime, text);

        assert!(valid("text/plain"));
        assert!(valid("image/png"));
        assert!(valid("application/x-custom"));
        assert!(valid("TEXT/PLAIN"));

        assert!(!valid(""));
        assert!(!valid("text"));
        assert!(!valid(" text/plain"));
        assert!(!valid("text/plain "));
        assert!(!valid("text/plain\n"));
        assert!(!valid("text/plain; charset=utf-8"));
        assert!(!valid("invalid/type"));
        assert!(!valid("x-custom/foo"));
        assert!(!valid("X-Custom/foo"));
        assert!(!valid("x-scheme-handler/http"));
        assert!(!valid("x-content/unix-software"));
        assert!(!valid("x-directory/normal"));
        assert!(!valid("x-special/device-block"));
        assert!(!valid("inode/directory"));
    }
}
