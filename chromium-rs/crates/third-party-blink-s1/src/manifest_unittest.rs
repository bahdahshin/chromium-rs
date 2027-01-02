// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/manifest/manifest_unittest.cc`: the 14
//! `ManifestInvariantsTest` cases and the five `ManifestTest` cases.
//!
//! The helpers are faked in [`TestHelpers`]. Its MIME type, control character,
//! protocol scheme and display mode rules follow the C++ helpers that the
//! tests exercise: `IsValidFileHandlerMimeType` (`manifest_util.cc`),
//! `ContainsUnicodeControlOrFormat` (`base/i18n`), `IsValidCustomHandlerScheme`
//! (`custom_handlers/protocol_handler_utils.cc`) and `IsValidManifestDisplayMode`
//! (`manifest_util.cc`).

use std::collections::{BTreeMap, HashMap};
use std::ptr;

use net_base_s1::registry_controlled_domain::RuleList;
use ui_gfx_s1::geometry::size::Size;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;

use crate::manifest::*;
use crate::manifest_builder::{get_default_scope, ManifestHelpers, ProtocolHandlerSecurityLevel};
use crate::manifest_invariants::ManifestInvariantError;
use crate::manifest_types::{
    DisplayMode, FileHandlerLaunchType, ImagePurpose, LanguageTag, LaunchHandlerClientMode,
    ManifestMigrationBehavior, ScreenshotFormFactor, ShareTargetEnctype, ShareTargetMethod,
    String16, TextDirection,
};
use net_base_s1::registry_controlled_domain::SuffixSet;

/// A change of one field through the builder, as in the C++ `EXPECT_NE` lines.
type Change = Box<dyn FnOnce(&mut ManifestBuilder<u8>)>;

/// `u"..."` of the C++ test.
fn s16(text: &str) -> String16 {
    text.encode_utf16().collect()
}

/// `GetKnownLanguageTag(text)`. The tag is kept as written; see
/// `manifest_types::LanguageTag`.
fn known_language_tag(text: &str) -> LanguageTag {
    LanguageTag(text.to_string())
}

fn deps() -> url_parse_s1::Url<'static> {
    url_parse_s1::Url::default()
}

fn url(text: &str) -> GURL {
    gurl(text)
}

/// The helpers of the C++ build, as the tests exercise them.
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

/// `net::IsValidTopLevelMimeType`: the IANA media types.
const IANA_TOP_LEVEL_MIME_TYPES: &[&str] = &[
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

/// `IsValidFileHandlerMimeType`: a `type/subtype` pair with no surrounding
/// whitespace, a top-level type from the IANA list, and no `x-` prefix.
fn is_valid_file_handler_mime_type(mime_type: &str) -> bool {
    let trimmed =
        mime_type.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    if trimmed.len() != mime_type.len() {
        return false;
    }
    let Some((top_level, subtype)) = mime_type.split_once('/') else {
        return false;
    };
    let subtype_is_token = !subtype.is_empty()
        && subtype
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&b));
    let top_level_lower = top_level.to_ascii_lowercase();
    subtype_is_token
        && IANA_TOP_LEVEL_MIME_TYPES.contains(&top_level_lower.as_str())
        && !top_level_lower.starts_with("x-")
}

/// `base::i18n::ContainsUnicodeControlOrFormat` for one code point: the Unicode
/// control (Cc) and format (Cf) characters.
fn is_control_or_format(c: char) -> bool {
    let u = c as u32;
    u <= 0x1F
        || (0x7F..=0x9F).contains(&u)
        || matches!(
            u,
            0xAD | 0x600..=0x605
                | 0x61C
                | 0x6DD
                | 0x70F
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
                | 0xFFF9..=0xFFFB
        )
}

/// `IsValidCustomHandlerScheme` for the strict level: a `web+` prefix
/// (case-insensitive) followed by one or more ASCII letters.
fn is_valid_strict_custom_handler_scheme(scheme: &str) -> bool {
    let lower = scheme.to_ascii_lowercase();
    match lower.strip_prefix("web+") {
        Some(name) => !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic()),
        None => false,
    }
}

impl ManifestHelpers for TestHelpers {
    fn suffix_set(&self) -> &dyn SuffixSet {
        &self.rules
    }

    fn is_valid_file_handler_mime_type(&self, mime_type: &str) -> bool {
        is_valid_file_handler_mime_type(mime_type)
    }

    fn is_valid_custom_handler_scheme(
        &self,
        scheme: &str,
        _security_level: ProtocolHandlerSecurityLevel,
    ) -> bool {
        is_valid_strict_custom_handler_scheme(scheme)
    }

    fn is_isolated_app_scheme(&self, scheme: &[u8]) -> bool {
        scheme == b"isolated-app"
    }

    fn contains_unicode_control_or_format(&self, text: &[u16]) -> bool {
        char::decode_utf16(text.iter().copied()).any(|c| match c {
            Ok(c) => is_control_or_format(c),
            Err(_) => false,
        })
    }

    fn is_valid_manifest_display_mode(&self, display_mode: DisplayMode) -> bool {
        !matches!(
            display_mode,
            DisplayMode::Undefined | DisplayMode::PictureInPicture
        )
    }
}

/// `Manifest::Builder` of the C++ fixture, with the valid URLs.
fn create_valid_builder() -> ManifestBuilder<u8> {
    ManifestBuilder::new(
        url("https://example.com/app/index.html"),
        url("https://example.com/app/id"),
        url("https://example.com/app/"),
    )
}

fn build(builder: ManifestBuilder<u8>) -> Result<Manifest<u8>, ManifestInvariantError> {
    builder.build(&deps(), &TestHelpers::new())
}

fn build_checked(builder: ManifestBuilder<u8>) -> Manifest<u8> {
    builder.build_checked(&deps(), &TestHelpers::new())
}

/// A copy of `full` with one field changed through the builder.
fn with_change(full: &Manifest<u8>, change: impl FnOnce(&mut ManifestBuilder<u8>)) -> Manifest<u8> {
    let mut builder = full.to_builder();
    change(&mut builder);
    build_checked(builder)
}

fn image(src: GURL) -> ImageResource {
    ImageResource {
        src,
        type_: Vec::new(),
        sizes: Vec::new(),
        purpose: Vec::new(),
    }
}

fn share_target(action: &str) -> ShareTarget {
    ShareTarget {
        action: url(action),
        method: ShareTargetMethod::Get,
        enctype: ShareTargetEnctype::FormUrlEncoded,
        params: ShareTargetParams {
            title: None,
            text: None,
            url: None,
            files: Vec::new(),
        },
    }
}

/// A file handler for one MIME type with the given extensions. The C++ test
/// writes `fh.accept[mime].push_back(...)`.
fn file_handler(action: &str, mime_type: &str, extensions: &[&str]) -> FileHandler {
    let mut accept = BTreeMap::new();
    accept.insert(
        s16(mime_type),
        extensions.iter().map(|e| s16(e)).collect::<Vec<String16>>(),
    );
    FileHandler {
        action: url(action),
        name: Vec::new(),
        accept,
        launch_type: FileHandlerLaunchType::SingleClient,
    }
}

fn protocol_handler(protocol: &str, url_text: &str) -> ProtocolHandler {
    ProtocolHandler {
        protocol: s16(protocol),
        url: url(url_text),
    }
}

fn shortcut(name: &str, url_text: &str) -> ShortcutItem {
    ShortcutItem {
        name: s16(name),
        short_name: None,
        description: None,
        url: url(url_text),
        icons: Vec::new(),
        icons_localized: None,
        name_localized: None,
        short_name_localized: None,
        description_localized: None,
    }
}

fn migrate_from(id: &str, install_url: Option<&str>) -> MigrateFrom {
    MigrateFrom {
        id: url(id),
        install_url: install_url.map(url),
        behavior: ManifestMigrationBehavior::Suggest,
    }
}

fn migrate_to(id: &str, install_url: &str) -> MigrateTo {
    MigrateTo {
        id: url(id),
        install_url: url(install_url),
    }
}

/// `CreateFullManifest()` of the C++ test. Every field is set to a value that
/// differs from the default.
fn create_full_manifest() -> Manifest<u8> {
    let helpers = TestHelpers::new();
    // `"https://example.com/"` differs from `GetDefaultScope(start_url)`
    // (`"https://example.com/app/"`), as in the C++ test.
    let mut builder = ManifestBuilder::new(
        url("https://example.com/app/index.html"),
        url("https://example.com/app/id"),
        url("https://example.com/"),
    );

    builder.set_manifest_url(url("https://example.com/app/manifest.json"));
    builder.set_dir(TextDirection::Ltr);
    builder.set_lang(Some(known_language_tag("fr-FR")));
    builder.set_name(Some(s16("Test App Name")));
    builder.set_short_name(Some(s16("Test App")));
    builder.set_description(Some(s16("A complete test app description.")));
    builder.set_has_custom_id(true);
    builder.set_has_valid_specified_start_url(true);
    builder.set_display(DisplayMode::Standalone);

    builder.set_display_override(vec![
        DisplayOverride::create(DisplayMode::MinimalUi, &helpers),
        DisplayOverride::create(DisplayMode::Standalone, &helpers),
    ]);

    builder.set_orientation(ScreenOrientationLockType::PORTRAIT_PRIMARY);

    let icon = ImageResource {
        src: url("https://example.com/app/icon.png"),
        type_: s16("image/png"),
        sizes: vec![Size::new(192, 192)],
        purpose: vec![ImagePurpose::Any],
    };
    let icons = vec![icon];
    builder.set_icons(icons.clone());

    builder.set_screenshots(vec![Screenshot {
        image: ImageResource {
            src: url("https://example.com/app/screenshot.png"),
            type_: s16("image/png"),
            sizes: vec![Size::new(800, 600)],
            purpose: Vec::new(),
        },
        form_factor: ScreenshotFormFactor::Wide,
        label: Some(s16("Desktop Screenshot")),
    }]);

    builder.set_shortcuts(vec![shortcut(
        "App Shortcut",
        "https://example.com/app/shortcut",
    )]);

    builder.set_share_target(Some(ShareTarget {
        action: url("https://example.com/app/share"),
        method: ShareTargetMethod::Post,
        enctype: ShareTargetEnctype::MultipartFormData,
        params: ShareTargetParams {
            title: Some(s16("title")),
            text: Some(s16("text")),
            url: None,
            files: Vec::new(),
        },
    }));

    builder.set_file_handlers(vec![file_handler(
        "https://example.com/app/open-file",
        "text/plain",
        &[".txt"],
    )]);

    builder.set_protocol_handlers(vec![protocol_handler(
        "web+custom",
        "https://example.com/app/handle?proto=%s",
    )]);

    builder.set_scope_extensions(vec![ScopeExtension {
        origin: Origin::create(&deps(), &url("https://example-sub.com")),
        has_origin_wildcard: false,
    }]);

    builder.set_lock_screen(Some(LockScreen {
        start_url: url("https://example.com/app/lock"),
    }));

    builder.set_note_taking(Some(NoteTaking {
        new_note_url: url("https://example.com/app/new-note"),
    }));

    builder.set_related_applications(vec![RelatedApplication {
        platform: Some(s16("play")),
        url: url("https://play.google.com/store/apps/details?id=com.example.app"),
        id: Some(s16("com.example.app")),
    }]);
    builder.set_prefer_related_applications(true);

    builder.set_migrate_from(vec![migrate_from(
        "https://example.com/old/id",
        Some("https://example.com/old/install"),
    )]);

    builder.set_migrate_to(Some(migrate_to(
        "https://example.com/new/id",
        "https://example.com/new/install",
    )));

    builder.set_theme_color(Some(0xFF00FF00));
    builder.set_background_color(Some(0xFFFFFFFF));
    builder.set_gcm_sender_id(Some(s16("1234567890")));
    builder.set_update_manifest_url(Some(url("https://example.com/app/update_manifest.json")));

    builder.set_launch_handler(Some(LaunchHandler::new(Some(
        LaunchHandlerClientMode::NavigateExisting,
    ))));

    let mut translations = BTreeMap::new();
    translations.insert(
        s16("fr"),
        TranslationItem {
            name: Some("Nom de l'application".to_string()),
            short_name: Some("App".to_string()),
            description: Some("Description en francais".to_string()),
        },
    );
    builder.set_translations(translations);

    builder.set_dark_theme_color(Some(0xFF003300));
    builder.set_dark_background_color(Some(0xFF111111));

    builder.set_tab_strip(Some(TabStrip {
        home_tab: HomeTab::Params(HomeTabParams {
            icons: vec![icons[0].clone()],
            scope_patterns: Vec::new(),
        }),
        new_tab_button: NewTabButtonParams {
            url: Some(url("https://example.com/app/new-tab")),
        },
    }));

    builder.set_version(Some(s16("1.2.3")));

    let localized_text = |value: &str| ManifestLocalizedTextObject {
        value: s16(value),
        lang: Some(s16("en")),
        dir: Some(TextDirection::Ltr),
    };

    let mut name_localized: LocalizedTextMap = HashMap::new();
    name_localized.insert(known_language_tag("en"), localized_text("App (EN)"));
    builder.set_name_localized(Some(name_localized));

    let mut short_name_localized: LocalizedTextMap = HashMap::new();
    short_name_localized.insert(known_language_tag("en"), localized_text("App"));
    builder.set_short_name_localized(Some(short_name_localized));

    let mut description_localized: LocalizedTextMap = HashMap::new();
    description_localized.insert(
        known_language_tag("en"),
        localized_text("A complete test app description."),
    );
    builder.set_description_localized(Some(description_localized));

    let mut icons_localized: LocalizedIconsMap = HashMap::new();
    icons_localized.insert(known_language_tag("en"), vec![icons[0].clone()]);
    builder.set_icons_localized(Some(icons_localized));

    build_checked(builder)
}

#[cfg(test)]
mod invariants {
    use super::*;

    #[test]
    fn invariant1_valid_and_non_empty() {
        // start_url invalid/empty
        let b = ManifestBuilder::new(
            GURL::default(),
            url("https://example.com/id"),
            url("https://example.com/"),
        );
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::StartUrlInvalid)
        );
        let b = ManifestBuilder::new(
            url("invalid-url"),
            url("https://example.com/id"),
            url("https://example.com/"),
        );
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::StartUrlInvalid)
        );

        // id invalid/empty
        let b = ManifestBuilder::new(
            url("https://example.com/start"),
            GURL::default(),
            url("https://example.com/"),
        );
        assert_eq!(build(b).err(), Some(ManifestInvariantError::IdInvalid));

        // scope invalid/empty
        let b = ManifestBuilder::new(
            url("https://example.com/start"),
            url("https://example.com/id"),
            GURL::default(),
        );
        assert_eq!(build(b).err(), Some(ManifestInvariantError::ScopeInvalid));
    }

    #[test]
    fn invariant2_start_url_origin_not_opaque() {
        let b = ManifestBuilder::new(
            url("data:text/html,Hello"),
            url("data:text/html,Hello"),
            url("data:text/html,Hello"),
        );
        assert_eq!(build(b).err(), Some(ManifestInvariantError::OriginOpaque));
    }

    #[test]
    fn invariant3_id_and_scope_same_origin() {
        // id cross-origin
        let b = ManifestBuilder::new(
            url("https://example.com/start"),
            url("https://attacker.com/id"),
            url("https://example.com/"),
        );
        assert_eq!(build(b).err(), Some(ManifestInvariantError::IdCrossOrigin));

        // scope cross-origin
        let b = ManifestBuilder::new(
            url("https://example.com/start"),
            url("https://example.com/id"),
            url("https://attacker.com/"),
        );
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ScopeCrossOrigin)
        );
    }

    #[test]
    fn invariant4_share_target_action_same_origin() {
        let mut b = create_valid_builder();
        b.set_share_target(Some(share_target("https://attacker.com/share")));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ShareTargetActionCrossOrigin)
        );

        // Same origin passes
        let mut b2 = create_valid_builder();
        b2.set_share_target(Some(share_target("https://example.com/share")));
        assert!(build(b2).is_ok());
    }

    #[test]
    fn invariant5_file_handlers() {
        // Action cross-origin
        let mut b = create_valid_builder();
        b.set_file_handlers(vec![file_handler(
            "https://attacker.com/open",
            "text/plain",
            &[".txt"],
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::FileHandlerActionCrossOrigin)
        );

        // Invalid MIME types (malformed, FreeDesktop pseudo-MIME, and non-IANA
        // top-level types)
        for invalid_mime_type in [
            "invalid-mime",
            "x-scheme-handler/mailto",
            "x-content/image-dcf",
            "x-directory/normal",
            "x-special/socket",
            "x-custom/foo",
            "X-Custom/foo",
            "inode/directory",
        ] {
            let mut b = create_valid_builder();
            b.set_file_handlers(vec![file_handler(
                "https://example.com/open",
                invalid_mime_type,
                &[".txt"],
            )]);
            assert_eq!(
                build(b).err(),
                Some(ManifestInvariantError::FileHandlerInvalidMimeType),
                "{invalid_mime_type}"
            );
        }

        // Empty extension list
        let mut b = create_valid_builder();
        b.set_file_handlers(vec![file_handler(
            "https://example.com/open",
            "text/plain",
            &[],
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::FileHandlerEmptyExtensionList)
        );

        // Invalid extension (no dot or only dot)
        let mut b = create_valid_builder();
        b.set_file_handlers(vec![file_handler(
            "https://example.com/open",
            "text/plain",
            &["txt"],
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::FileHandlerInvalidExtension)
        );
        let mut b = create_valid_builder();
        b.set_file_handlers(vec![file_handler(
            "https://example.com/open",
            "text/plain",
            &["."],
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::FileHandlerInvalidExtension)
        );

        // Extension with control character
        let mut b = create_valid_builder();
        let mut fh = file_handler("https://example.com/open", "text/plain", &[]);
        fh.accept
            .get_mut(&s16("text/plain"))
            .expect("text/plain entry")
            .push(s16(".tx\u{0001}t"));
        b.set_file_handlers(vec![fh]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::FileHandlerExtensionContainsControlOrFormat)
        );
    }

    #[test]
    fn invariant6_protocol_handlers() {
        // Action cross-origin
        let mut b = create_valid_builder();
        b.set_protocol_handlers(vec![protocol_handler(
            "web+custom",
            "https://attacker.com/handle?p=%s",
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ProtocolHandlerUrlCrossOrigin)
        );

        // Invalid protocol scheme (e.g. http or https)
        let mut b = create_valid_builder();
        b.set_protocol_handlers(vec![protocol_handler(
            "https",
            "https://example.com/handle?p=%s",
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ProtocolHandlerInvalidScheme)
        );

        // Valid protocol handler
        let mut b = create_valid_builder();
        b.set_protocol_handlers(vec![protocol_handler(
            "web+custom",
            "https://example.com/handle?p=%s",
        )]);
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant7_note_taking() {
        // Empty new_note_url passes (boundary condition from parser)
        let mut b = create_valid_builder();
        b.set_note_taking(Some(NoteTaking {
            new_note_url: GURL::default(),
        }));
        assert!(build(b).is_ok());

        // Cross-origin fails
        let mut b = create_valid_builder();
        b.set_note_taking(Some(NoteTaking {
            new_note_url: url("https://attacker.com/note"),
        }));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::NoteTakingUrlCrossOrigin)
        );

        // Same-origin passes
        let mut b = create_valid_builder();
        b.set_note_taking(Some(NoteTaking {
            new_note_url: url("https://example.com/app/note"),
        }));
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant8_lock_screen() {
        // Empty start_url passes (boundary condition)
        let mut b = create_valid_builder();
        b.set_lock_screen(Some(LockScreen {
            start_url: GURL::default(),
        }));
        assert!(build(b).is_ok());

        // Cross-origin fails
        let mut b = create_valid_builder();
        b.set_lock_screen(Some(LockScreen {
            start_url: url("https://attacker.com/lock"),
        }));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::LockScreenStartUrlCrossOrigin)
        );

        // Same-origin passes
        let mut b = create_valid_builder();
        b.set_lock_screen(Some(LockScreen {
            start_url: url("https://example.com/app/lock"),
        }));
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant9_migrate_from() {
        // id invalid
        let mut b = create_valid_builder();
        b.set_migrate_from(vec![migrate_from("", None)]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateFromIdInvalid)
        );

        // id cross-site
        let mut b = create_valid_builder();
        b.set_migrate_from(vec![migrate_from("https://otherdomain.com/id", None)]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateFromIdCrossSite)
        );

        // install_url cross-site
        let mut b = create_valid_builder();
        b.set_migrate_from(vec![migrate_from(
            "https://sub.example.com/id",
            Some("https://otherdomain.com/install"),
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateFromInstallUrlCrossSite)
        );

        // install_url cross-origin with id
        let mut b = create_valid_builder();
        b.set_migrate_from(vec![migrate_from(
            "https://sub1.example.com/id",
            Some("https://sub2.example.com/install"),
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateFromInstallUrlCrossOriginWithId)
        );

        // Valid migrate_from
        let mut b = create_valid_builder();
        b.set_migrate_from(vec![migrate_from(
            "https://sub.example.com/id",
            Some("https://sub.example.com/install"),
        )]);
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant10_migrate_to() {
        // id invalid
        let mut b = create_valid_builder();
        b.set_migrate_to(Some(migrate_to("", "https://example.com/install")));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateToIdInvalid)
        );

        // id cross-site
        let mut b = create_valid_builder();
        b.set_migrate_to(Some(migrate_to(
            "https://otherdomain.com/id",
            "https://otherdomain.com/install",
        )));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateToIdCrossSite)
        );

        // install_url cross-origin with id
        let mut b = create_valid_builder();
        b.set_migrate_to(Some(migrate_to(
            "https://sub1.example.com/id",
            "https://sub2.example.com/install",
        )));
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::MigrateToInstallUrlCrossOriginWithId)
        );

        // Valid migrate_to
        let mut b = create_valid_builder();
        b.set_migrate_to(Some(migrate_to(
            "https://sub.example.com/id",
            "https://sub.example.com/install",
        )));
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant11_shortcuts() {
        // Shortcut URL invalid
        let mut b = create_valid_builder();
        b.set_shortcuts(vec![shortcut("Shortcut", "")]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ShortcutUrlInvalid)
        );

        // Shortcut URL cross-origin
        let mut b = create_valid_builder();
        b.set_shortcuts(vec![shortcut(
            "Shortcut",
            "https://otherdomain.com/app/shortcut",
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ShortcutUrlOutOfScope)
        );

        // Shortcut URL not in scope
        let mut b = create_valid_builder();
        b.set_shortcuts(vec![shortcut(
            "Shortcut",
            "https://example.com/other/shortcut",
        )]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ShortcutUrlOutOfScope)
        );

        // Boundary condition: scope "/app", shortcut "/application" follows plain
        // string prefix semantics and passes!
        let mut b = ManifestBuilder::new(
            url("https://example.com/app/index.html"),
            url("https://example.com/app/id"),
            url("https://example.com/app"),
        );
        b.set_shortcuts(vec![shortcut(
            "Shortcut",
            "https://example.com/application",
        )]);
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant12_scope_extensions() {
        // Opaque origin
        let mut b = create_valid_builder();
        b.set_scope_extensions(vec![ScopeExtension {
            origin: Origin::new(),
            has_origin_wildcard: false,
        }]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ScopeExtensionOriginOpaque)
        );

        // Non-https origin
        let mut b = create_valid_builder();
        b.set_scope_extensions(vec![ScopeExtension {
            origin: Origin::create(&deps(), &url("http://example.com")),
            has_origin_wildcard: false,
        }]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::ScopeExtensionSchemeNotHttps)
        );

        // Valid https origin passes
        let mut b = create_valid_builder();
        b.set_scope_extensions(vec![ScopeExtension {
            origin: Origin::create(&deps(), &url("https://other.com")),
            has_origin_wildcard: false,
        }]);
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant13_icons() {
        // Invalid src
        let mut b = create_valid_builder();
        b.set_icons(vec![image(GURL::default())]);
        assert_eq!(build(b).err(), Some(ManifestInvariantError::IconSrcInvalid));

        // Invalid scheme (e.g. ftp:)
        let mut b = create_valid_builder();
        b.set_icons(vec![image(url("ftp://example.com/icon.png"))]);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::IconSrcInvalidScheme)
        );

        // Valid schemes: http, https, data, document_origin.scheme()
        let mut b = create_valid_builder();
        b.set_icons(vec![
            image(url("http://example.com/icon1.png")),
            image(url("https://example.com/icon2.png")),
            image(url("data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==")),
        ]);
        assert!(build(b).is_ok());
    }

    #[test]
    fn invariant14_display_mode() {
        // kPictureInPicture is CSS media-feature-only and invalid in
        // Manifest::display.
        let mut b = create_valid_builder();
        b.set_display(DisplayMode::PictureInPicture);
        assert_eq!(
            build(b).err(),
            Some(ManifestInvariantError::DisplayModeInvalid)
        );

        // kUndefined and valid manifest display modes pass.
        let mut b = create_valid_builder();
        b.set_display(DisplayMode::Undefined);
        assert!(build(b).is_ok());
        let mut b = create_valid_builder();
        b.set_display(DisplayMode::Standalone);
        assert!(build(b).is_ok());
    }
}

#[cfg(test)]
mod manifest_tests {
    use super::*;

    #[test]
    fn create_default() {
        let helpers = TestHelpers::new();
        // Valid schemes
        let valid_urls = [
            "http://example.com/path/index.html",
            "https://example.com/path/index.html",
            "file:///path/to/file.html",
            "blob:https://example.com/f81d4fae-7dec-11d0-a765-00a0c91e6bf6",
            "filesystem:https://example.com/temporary/path.html",
        ];
        for url_str in valid_urls {
            let doc_url = url(url_str);
            let manifest = ManifestBuilder::<u8>::create_default(&deps(), &helpers, &doc_url)
                .unwrap_or_else(|| panic!("Failed for url: {url_str}"));
            assert_eq!(manifest.start_url(), &doc_url);
            assert_eq!(manifest.id(), &doc_url.get_without_ref(&deps()));
            assert_eq!(manifest.scope(), &get_default_scope(&deps(), &doc_url));
            assert_eq!(manifest.display(), DisplayMode::Undefined);
            assert!(!manifest.has_custom_id());
            assert!(!manifest.has_valid_specified_start_url());
        }

        // Invalid, about:, and data: schemes return None
        for invalid in ["", "about:blank", "data:text/html,Hello", "invalid-url"] {
            assert!(
                ManifestBuilder::<u8>::create_default(&deps(), &helpers, &url(invalid)).is_none(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn default_scope_cases() {
        let deps = deps();
        assert_eq!(
            get_default_scope(&deps, &url("https://example.com/a/b/c.html")),
            url("https://example.com/a/b/")
        );
        assert_eq!(
            get_default_scope(&deps, &url("https://example.com/a/b/")),
            url("https://example.com/a/b/")
        );
        assert_eq!(
            get_default_scope(&deps, &url("https://example.com")),
            url("https://example.com/")
        );
        assert!(!get_default_scope(&deps, &GURL::default()).is_valid());
        assert!(!get_default_scope(&deps, &url("https://example.com:invalid/a/b")).is_valid());
    }

    #[test]
    fn to_builder_round_trip() {
        let original = create_full_manifest();
        let round_tripped = build_checked(original.to_builder());
        assert!(original == round_tripped);
    }

    #[test]
    fn shared_data_copy_and_builder_isolation() {
        let original = create_full_manifest();
        let copy = original.clone();
        assert!(original == copy);
        assert!(ptr::eq(original.start_url(), copy.start_url()));
        assert!(ptr::eq(original.name(), copy.name()));

        let mut builder = original.to_builder();
        let mut builder_copy = builder.clone();
        // The C++ test constructs a builder for another URL and then assigns
        // `builder` to it. The result is the same as a clone.
        let mut builder_assigned = builder.clone();
        builder.set_name(Some(s16("Modified App Name")));
        builder_copy.set_name(Some(s16("Second Modified Name")));
        builder_assigned.set_name(Some(s16("Third Modified Name")));

        let modified = build_checked(builder);
        let second_modified = build_checked(builder_copy);
        let third_modified = build_checked(builder_assigned);

        assert_eq!(original.name(), &Some(s16("Test App Name")));
        assert_eq!(copy.name(), &Some(s16("Test App Name")));
        assert_eq!(modified.name(), &Some(s16("Modified App Name")));
        assert_eq!(second_modified.name(), &Some(s16("Second Modified Name")));
        assert_eq!(third_modified.name(), &Some(s16("Third Modified Name")));
        assert_eq!(third_modified.get_origin(), original.get_origin());
        assert!(!ptr::eq(original.start_url(), modified.start_url()));
        assert!(!ptr::eq(modified.start_url(), second_modified.start_url()));
        assert!(!ptr::eq(modified.start_url(), third_modified.start_url()));
        assert!(!ptr::eq(
            second_modified.start_url(),
            third_modified.start_url()
        ));
    }

    #[test]
    fn equality() {
        let full = create_full_manifest();
        let shared_copy = full.clone();
        assert!(full == full);
        assert!(full == shared_copy);

        let deep_copy = build_checked(full.to_builder());
        assert!(!ptr::eq(full.start_url(), deep_copy.start_url()));
        assert!(full == deep_copy);

        // Mutating each of the 41 fields produces an unequal Manifest.
        let scope = get_default_scope(&deps(), full.start_url());
        let changes: Vec<Change> = vec![
            Box::new(|b| {
                b.set_manifest_url(GURL::default());
            }),
            Box::new(|b| {
                b.set_dir(TextDirection::Auto);
            }),
            Box::new(|b| {
                b.set_lang(None);
            }),
            Box::new(|b| {
                b.set_name(None);
            }),
            Box::new(|b| {
                b.set_short_name(None);
            }),
            Box::new(|b| {
                b.set_description(None);
            }),
            Box::new(|b| {
                b.set_id(url("https://example.com/app/other_id"));
            }),
            Box::new(|b| {
                b.set_has_custom_id(false);
            }),
            Box::new(|b| {
                b.set_start_url(url("https://example.com/app/other.html"));
            }),
            Box::new(|b| {
                b.set_has_valid_specified_start_url(false);
            }),
            Box::new(|b| {
                b.set_display(DisplayMode::Undefined);
            }),
            Box::new(|b| {
                b.set_display_override(Vec::new());
            }),
            Box::new(|b| {
                b.set_orientation(ScreenOrientationLockType::DEFAULT);
            }),
            Box::new(|b| {
                b.set_icons(Vec::new());
            }),
            Box::new(|b| {
                b.set_screenshots(Vec::new());
            }),
            Box::new(|b| {
                b.set_shortcuts(Vec::new());
            }),
            Box::new(|b| {
                b.set_share_target(None);
            }),
            Box::new(|b| {
                b.set_file_handlers(Vec::new());
            }),
            Box::new(|b| {
                b.set_protocol_handlers(Vec::new());
            }),
            Box::new(|b| {
                b.set_scope_extensions(Vec::new());
            }),
            Box::new(|b| {
                b.set_lock_screen(None);
            }),
            Box::new(|b| {
                b.set_note_taking(None);
            }),
            Box::new(|b| {
                b.set_related_applications(Vec::new());
            }),
            Box::new(|b| {
                b.set_prefer_related_applications(false);
            }),
            Box::new(|b| {
                b.set_migrate_from(Vec::new());
            }),
            Box::new(|b| {
                b.set_migrate_to(None);
            }),
            Box::new(|b| {
                b.set_theme_color(None);
            }),
            Box::new(|b| {
                b.set_background_color(None);
            }),
            Box::new(|b| {
                b.set_gcm_sender_id(None);
            }),
            Box::new(move |b| {
                b.set_scope(scope);
            }),
            Box::new(|b| {
                b.set_update_manifest_url(None);
            }),
            Box::new(|b| {
                b.set_launch_handler(None);
            }),
            Box::new(|b| {
                b.set_translations(BTreeMap::new());
            }),
            Box::new(|b| {
                b.set_dark_theme_color(None);
            }),
            Box::new(|b| {
                b.set_dark_background_color(None);
            }),
            Box::new(|b| {
                b.set_tab_strip(None);
            }),
            Box::new(|b| {
                b.set_version(None);
            }),
            Box::new(|b| {
                b.set_name_localized(None);
            }),
            Box::new(|b| {
                b.set_short_name_localized(None);
            }),
            Box::new(|b| {
                b.set_description_localized(None);
            }),
            Box::new(|b| {
                b.set_icons_localized(None);
            }),
        ];
        assert_eq!(changes.len(), 41);
        for change in changes {
            assert!(full != with_change(&full, change));
        }
    }
}
