// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/manifest/manifest_mojom_traits_unittest.cc`.
//!
//! The C++ tests serialize with `mojo::test::SerializeAndDeserialize`. Here
//! the serialization is the `to_wire_*` functions below, which do what the
//! generated mojom code does with the fields of each struct (and the
//! `StructTraits` getters of `manifest_mojom_traits.h`). The read side is the
//! code under test.

use std::collections::HashMap;

use chromium_base::metrics::Histograms;
use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use components_autofill_s18::origin_mojom_traits as origin_traits;
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use third_party_blink_s1::manifest::ManifestBuilder;
use third_party_blink_s1::manifest::{
    DisplayOverride, FileHandler, HomeTab, HomeTabParams, LaunchHandler, LocalizedIconsMap,
    LocalizedTextMap, Manifest, ManifestLocalizedTextObject, MigrateFrom, MigrateTo,
    NewTabButtonParams, NoteTaking, ProtocolHandler, ScopeExtension, Screenshot, ShareTarget,
    ShareTargetParams, ShortcutItem, TabStrip, TranslationItem,
};
use third_party_blink_s1::manifest::{FileFilter, ImageResource, LockScreen, RelatedApplication};
use third_party_blink_s1::manifest_builder::{ManifestHelpers, ProtocolHandlerSecurityLevel};
use third_party_blink_s1::manifest_invariants::ManifestInvariantError;
use third_party_blink_s1::manifest_types::{
    DisplayMode, FileHandlerLaunchType, ImagePurpose, LanguageTag, LaunchHandlerClientMode,
    ManifestMigrationBehavior, ScreenshotFormFactor, ShareTargetEnctype, ShareTargetMethod,
    TextDirection,
};
use third_party_blink_s6::manifest_util::is_valid_manifest_display_mode;
use ui_gfx_s1::geometry::size::Size;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::manifest_mojom_traits::{
    self as traits, read_display_override, read_file_handler, read_image_resource,
    read_lock_screen, read_manifest, read_migrate_from, read_migrate_to, read_note_taking,
    read_protocol_handler, read_scope_extension, read_screenshot, read_shortcut_item, wire,
    DeserializationError, ReadContext, INVARIANT_VIOLATION_HISTOGRAM,
};

/// The blink helpers that the tests use. The suffix list and the rules of
/// the custom schemes are those that the manifests of the tests need.
struct Helpers {
    suffixes: RuleList,
}

impl Helpers {
    fn new() -> Self {
        Self {
            suffixes: RuleList::new(&["com"], &[]),
        }
    }
}

impl ManifestHelpers for Helpers {
    fn suffix_set(&self) -> &dyn net_base_s1::registry_controlled_domain::SuffixSet {
        &self.suffixes
    }

    fn is_valid_file_handler_mime_type(&self, mime_type: &str) -> bool {
        mime_type.contains('/')
    }

    fn is_valid_custom_handler_scheme(
        &self,
        scheme: &str,
        _security_level: ProtocolHandlerSecurityLevel,
    ) -> bool {
        scheme.starts_with("web+")
    }

    fn is_isolated_app_scheme(&self, _scheme: &[u8]) -> bool {
        false
    }

    fn contains_unicode_control_or_format(&self, _text: &[u16]) -> bool {
        false
    }

    fn is_valid_manifest_display_mode(&self, display_mode: DisplayMode) -> bool {
        is_valid_manifest_display_mode(display_mode)
    }
}

/// The IDNA library of the tests: ASCII host names in lower case.
struct Idn;

impl Idna for Idn {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        host.iter()
            .map(|&unit| {
                u8::try_from(unit)
                    .ok()
                    .map(|c| u16::from(c.to_ascii_lowercase()))
            })
            .collect()
    }
}

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn url(spec: &str) -> GURL {
    gurl(spec)
}

/// The `mojo::test::SerializeAndDeserialize` of a `url::mojom::Url`.
fn wire_url(value: &GURL) -> MojomUrl {
    let spec = value.spec();
    let text = match std::str::from_utf8(spec) {
        Ok(text) if spec.len() <= url_4::url_constants::MAX_URL_CHARS && value.is_valid() => {
            text.to_owned()
        }
        _ => String::new(),
    };
    MojomUrl { url: text }
}

fn wire_opt_url(value: &Option<GURL>) -> Option<MojomUrl> {
    value.as_ref().map(wire_url)
}

fn wire_image(value: &ImageResource) -> wire::ImageResource {
    wire::ImageResource {
        src: wire_url(&value.src),
        type_: Some(value.type_.clone()),
        sizes: value.sizes.clone(),
        purpose: value.purpose.clone(),
    }
}

fn wire_text_object(value: &ManifestLocalizedTextObject) -> wire::LocalizedTextObject {
    wire::LocalizedTextObject {
        value: Some(value.value.clone()),
        lang: value.lang.clone(),
        dir: value.dir,
    }
}

fn wire_text_map(value: &Option<LocalizedTextMap>) -> Option<wire::LocalizedTextMap> {
    value.as_ref().map(|map| {
        map.iter()
            .map(|(key, item)| (key.0.clone(), wire_text_object(item)))
            .collect()
    })
}

fn wire_icons_map(value: &Option<LocalizedIconsMap>) -> Option<wire::LocalizedIconsMap> {
    value.as_ref().map(|map| {
        map.iter()
            .map(|(key, icons)| (key.0.clone(), icons.iter().map(wire_image).collect()))
            .collect()
    })
}

fn wire_shortcut(value: &ShortcutItem) -> wire::ShortcutItem {
    wire::ShortcutItem {
        name: Some(value.name.clone()),
        short_name: value.short_name.clone(),
        description: value.description.clone(),
        url: wire_url(&value.url),
        icons: value.icons.iter().map(wire_image).collect(),
        icons_localized: wire_icons_map(&value.icons_localized),
        name_localized: wire_text_map(&value.name_localized),
        short_name_localized: wire_text_map(&value.short_name_localized),
        description_localized: wire_text_map(&value.description_localized),
    }
}

/// `url.mojom.Origin` of an origin, from the accessors of the origin traits.
fn wire_origin(value: &Origin) -> wire::Origin {
    wire::Origin {
        scheme: origin_traits::scheme(value).to_vec(),
        host: origin_traits::host(value).to_vec(),
        port: origin_traits::port(value),
        nonce_if_opaque: origin_traits::nonce_if_opaque(value),
    }
}

/// The patterns of the tests are all empty: the helpers write no patterns.
fn wire_patterns(
    value: &[third_party_blink_s1::safe_url_pattern::SafeUrlPattern<traits::Pattern>],
) -> Vec<wire::SafeUrlPattern> {
    assert!(value.is_empty(), "the test helpers write no URL patterns");
    Vec::new()
}

fn wire_file_filter(value: &FileFilter) -> wire::FileFilter {
    wire::FileFilter {
        name: Some(value.name.clone()),
        accept: value.accept.clone(),
    }
}

fn wire_share_target(value: &ShareTarget) -> wire::ShareTarget {
    wire::ShareTarget {
        action: wire_url(&value.action),
        method: value.method,
        enctype: value.enctype,
        params: wire::ShareTargetParams {
            text: value.params.text.clone(),
            title: value.params.title.clone(),
            url: value.params.url.clone(),
            files: value.params.files.iter().map(wire_file_filter).collect(),
        },
    }
}

fn wire_related_application(value: &RelatedApplication) -> wire::RelatedApplication {
    wire::RelatedApplication {
        platform: value.platform.clone(),
        url: Some(wire_url(&value.url)),
        id: value.id.clone(),
    }
}

fn wire_screenshot(value: &Screenshot) -> wire::Screenshot {
    wire::Screenshot {
        image: wire_image(&value.image),
        form_factor: value.form_factor,
        label: value.label.clone(),
    }
}

fn wire_file_handler(value: &FileHandler) -> wire::FileHandler {
    wire::FileHandler {
        action: wire_url(&value.action),
        name: value.name.clone(),
        accept: value
            .accept
            .iter()
            .map(|(key, types)| (key.clone(), types.clone()))
            .collect(),
        launch_type: value.launch_type,
    }
}

fn wire_protocol_handler(value: &ProtocolHandler) -> wire::ProtocolHandler {
    wire::ProtocolHandler {
        protocol: value.protocol.clone(),
        url: wire_url(&value.url),
    }
}

fn wire_scope_extension(value: &ScopeExtension) -> wire::ScopeExtension {
    wire::ScopeExtension {
        origin: wire_origin(&value.origin),
        has_origin_wildcard: value.has_origin_wildcard,
    }
}

fn wire_lock_screen(value: &LockScreen) -> wire::LockScreen {
    wire::LockScreen {
        start_url: wire_url(&value.start_url),
    }
}

fn wire_note_taking(value: &NoteTaking) -> wire::NoteTaking {
    wire::NoteTaking {
        new_note_url: wire_url(&value.new_note_url),
    }
}

fn wire_migrate_from(value: &MigrateFrom) -> wire::MigrateFrom {
    wire::MigrateFrom {
        id: wire_url(&value.id),
        install_url: wire_opt_url(&value.install_url),
        behavior: value.behavior,
    }
}

fn wire_migrate_to(value: &MigrateTo) -> wire::MigrateTo {
    wire::MigrateTo {
        id: wire_url(&value.id),
        install_url: wire_url(&value.install_url),
    }
}

fn wire_translation(value: &TranslationItem) -> wire::TranslationItem {
    wire::TranslationItem {
        name: value.name.as_ref().map(|text| u16s(text)),
        short_name: value.short_name.as_ref().map(|text| u16s(text)),
        description: value.description.as_ref().map(|text| u16s(text)),
    }
}

fn wire_display_override(value: &DisplayOverride<traits::Pattern>) -> wire::DisplayOverrideItem {
    wire::DisplayOverrideItem {
        display: value.display(),
        url_patterns: wire_patterns(value.url_patterns()),
    }
}

fn wire_tab_strip(value: &TabStrip<traits::Pattern>) -> wire::TabStrip {
    let home_tab = match &value.home_tab {
        HomeTab::Visibility(visibility) => wire::HomeTabUnion::Visibility(*visibility),
        HomeTab::Params(params) => wire::HomeTabUnion::Params(wire::HomeTabParams {
            icons: params.icons.iter().map(wire_image).collect(),
            scope_patterns: wire_patterns(&params.scope_patterns),
        }),
    };
    wire::TabStrip {
        home_tab,
        new_tab_button: wire::NewTabButtonParams {
            url: wire_opt_url(&value.new_tab_button.url),
        },
    }
}

/// The `mojom::Manifest` of a manifest, with every field of its struct.
fn wire_manifest(value: &Manifest<traits::Pattern>) -> wire::Manifest {
    let data = value.data();
    wire::Manifest {
        manifest_url: wire_url(&data.manifest_url),
        dir: data.dir,
        lang: data.lang.as_ref().map(|lang| lang.0.clone()),
        name: data.name.clone(),
        short_name: data.short_name.clone(),
        description: data.description.clone(),
        id: wire_url(&data.id),
        has_custom_id: data.has_custom_id,
        start_url: wire_url(&data.start_url),
        has_valid_specified_start_url: data.has_valid_specified_start_url,
        display: data.display,
        display_override: data
            .display_override
            .iter()
            .map(wire_display_override)
            .collect(),
        orientation: data.orientation,
        icons: data.icons.iter().map(wire_image).collect(),
        screenshots: data.screenshots.iter().map(wire_screenshot).collect(),
        shortcuts: data.shortcuts.iter().map(wire_shortcut).collect(),
        share_target: data.share_target.as_ref().map(wire_share_target),
        file_handlers: data.file_handlers.iter().map(wire_file_handler).collect(),
        protocol_handlers: data
            .protocol_handlers
            .iter()
            .map(wire_protocol_handler)
            .collect(),
        scope_extensions: data
            .scope_extensions
            .iter()
            .map(wire_scope_extension)
            .collect(),
        lock_screen: data.lock_screen.as_ref().map(wire_lock_screen),
        note_taking: data.note_taking.as_ref().map(wire_note_taking),
        related_applications: data
            .related_applications
            .iter()
            .map(wire_related_application)
            .collect(),
        prefer_related_applications: data.prefer_related_applications,
        migrate_from: data.migrate_from.iter().map(wire_migrate_from).collect(),
        migrate_to: data.migrate_to.as_ref().map(wire_migrate_to),
        theme_color: data.theme_color,
        background_color: data.background_color,
        gcm_sender_id: data.gcm_sender_id.clone(),
        scope: wire_url(&data.scope),
        update_manifest_url: wire_opt_url(&data.update_manifest_url),
        // `client_mode_` is private to the blink crate. The parsed mode is the
        // value that a manifest with a client mode has.
        launch_handler: data
            .launch_handler
            .as_ref()
            .map(|handler| wire::LaunchHandler {
                client_mode: Some(handler.parsed_client_mode()),
            }),
        translations: data
            .translations
            .iter()
            .map(|(key, item)| (key.clone(), wire_translation(item)))
            .collect(),
        dark_theme_color: data.dark_theme_color,
        dark_background_color: data.dark_background_color,
        tab_strip: data.tab_strip.as_ref().map(wire_tab_strip),
        version: data.version.clone(),
        name_localized: wire_text_map(&data.name_localized),
        short_name_localized: wire_text_map(&data.short_name_localized),
        description_localized: wire_text_map(&data.description_localized),
        icons_localized: wire_icons_map(&data.icons_localized),
    }
}

/// A `mojom::Manifest` with every field at its default, as `New()` makes it.
fn default_wire_manifest() -> wire::Manifest {
    let empty = || MojomUrl { url: String::new() };
    wire::Manifest {
        manifest_url: empty(),
        dir: TextDirection::Auto,
        lang: None,
        name: None,
        short_name: None,
        description: None,
        id: empty(),
        has_custom_id: false,
        start_url: empty(),
        has_valid_specified_start_url: false,
        display: DisplayMode::Undefined,
        display_override: Vec::new(),
        orientation: ScreenOrientationLockType::ANY,
        icons: Vec::new(),
        screenshots: Vec::new(),
        shortcuts: Vec::new(),
        share_target: None,
        file_handlers: Vec::new(),
        protocol_handlers: Vec::new(),
        scope_extensions: Vec::new(),
        lock_screen: None,
        note_taking: None,
        related_applications: Vec::new(),
        prefer_related_applications: false,
        migrate_from: Vec::new(),
        migrate_to: None,
        theme_color: None,
        background_color: None,
        gcm_sender_id: None,
        scope: empty(),
        update_manifest_url: None,
        launch_handler: None,
        translations: Vec::new(),
        dark_theme_color: None,
        dark_background_color: None,
        tab_strip: None,
        version: None,
        name_localized: None,
        short_name_localized: None,
        description_localized: None,
        icons_localized: None,
    }
}

/// The manifest of `CreateFullManifest()`.
fn create_full_manifest(helpers: &Helpers) -> Manifest<traits::Pattern> {
    let deps = Url::default();
    let mut builder = ManifestBuilder::new(
        url("https://example.com/app/index.html"),
        url("https://example.com/app/id"),
        url("https://example.com/"),
    );

    builder.set_manifest_url(url("https://example.com/app/manifest.json"));
    builder.set_dir(TextDirection::Ltr);
    builder.set_lang(Some(LanguageTag("fr-FR".to_owned())));
    builder.set_name(Some(u16s("Test App Name")));
    builder.set_short_name(Some(u16s("Test App")));
    builder.set_description(Some(u16s("A complete test app description.")));
    builder.set_has_custom_id(true);
    builder.set_has_valid_specified_start_url(true);
    builder.set_display(DisplayMode::Standalone);

    let overrides = vec![
        DisplayOverride::create(DisplayMode::MinimalUi, helpers),
        DisplayOverride::create(DisplayMode::Standalone, helpers),
    ];
    builder.set_display_override(overrides);

    builder.set_orientation(ScreenOrientationLockType::PORTRAIT_PRIMARY);

    let icon = ImageResource {
        src: url("https://example.com/app/icon.png"),
        type_: u16s("image/png"),
        sizes: vec![Size::new(192, 192)],
        purpose: vec![ImagePurpose::Any],
    };
    let icons = vec![icon.clone()];
    builder.set_icons(icons.clone());

    let screenshot = Screenshot {
        image: ImageResource {
            src: url("https://example.com/app/screenshot.png"),
            type_: u16s("image/png"),
            sizes: vec![Size::new(800, 600)],
            purpose: Vec::new(),
        },
        form_factor: ScreenshotFormFactor::Wide,
        label: Some(u16s("Desktop Screenshot")),
    };
    builder.set_screenshots(vec![screenshot]);

    let shortcut = ShortcutItem {
        name: u16s("App Shortcut"),
        short_name: None,
        description: None,
        url: url("https://example.com/app/shortcut"),
        icons: Vec::new(),
        icons_localized: None,
        name_localized: None,
        short_name_localized: None,
        description_localized: None,
    };
    builder.set_shortcuts(vec![shortcut]);

    builder.set_share_target(Some(ShareTarget {
        action: url("https://example.com/app/share"),
        method: ShareTargetMethod::Post,
        enctype: ShareTargetEnctype::MultipartFormData,
        params: ShareTargetParams {
            title: Some(u16s("title")),
            text: Some(u16s("text")),
            url: None,
            files: Vec::new(),
        },
    }));

    let mut accept = std::collections::BTreeMap::new();
    accept.insert(u16s("text/plain"), vec![u16s(".txt")]);
    builder.set_file_handlers(vec![FileHandler {
        action: url("https://example.com/app/open-file"),
        name: u16s("Text files"),
        accept,
        launch_type: FileHandlerLaunchType::SingleClient,
    }]);

    builder.set_protocol_handlers(vec![ProtocolHandler {
        protocol: u16s("web+custom"),
        url: url("https://example.com/app/handle?proto=%s"),
    }]);

    builder.set_scope_extensions(vec![ScopeExtension {
        origin: Origin::create(&deps, &url("https://example-sub.com")),
        has_origin_wildcard: false,
    }]);

    builder.set_lock_screen(Some(LockScreen {
        start_url: url("https://example.com/app/lock"),
    }));

    builder.set_note_taking(Some(NoteTaking {
        new_note_url: url("https://example.com/app/new-note"),
    }));

    builder.set_related_applications(vec![RelatedApplication {
        platform: Some(u16s("play")),
        url: url("https://play.google.com/store/apps/details?id=com.example.app"),
        id: Some(u16s("com.example.app")),
    }]);
    builder.set_prefer_related_applications(true);

    builder.set_migrate_from(vec![MigrateFrom {
        id: url("https://example.com/old/id"),
        install_url: Some(url("https://example.com/old/install")),
        behavior: ManifestMigrationBehavior::Suggest,
    }]);

    builder.set_migrate_to(Some(MigrateTo {
        id: url("https://example.com/new/id"),
        install_url: url("https://example.com/new/install"),
    }));

    builder.set_theme_color(Some(0xFF00_FF00));
    builder.set_background_color(Some(0xFFFF_FFFF));
    builder.set_gcm_sender_id(Some(u16s("1234567890")));

    builder.set_update_manifest_url(Some(url("https://example.com/app/update_manifest.json")));

    builder.set_launch_handler(Some(LaunchHandler::new(Some(
        LaunchHandlerClientMode::NavigateExisting,
    ))));

    let mut translations = std::collections::BTreeMap::new();
    translations.insert(
        u16s("fr"),
        TranslationItem {
            name: Some("Nom de l'application".to_owned()),
            short_name: Some("App".to_owned()),
            description: Some("Description en francais".to_owned()),
        },
    );
    builder.set_translations(translations);

    builder.set_dark_theme_color(Some(0xFF00_3300));
    builder.set_dark_background_color(Some(0xFF11_1111));

    builder.set_tab_strip(Some(TabStrip {
        home_tab: HomeTab::Params(HomeTabParams {
            icons: vec![icon.clone()],
            scope_patterns: Vec::new(),
        }),
        new_tab_button: NewTabButtonParams {
            url: Some(url("https://example.com/app/new-tab")),
        },
    }));

    builder.set_version(Some(u16s("1.2.3")));

    let localized = |value: &str| ManifestLocalizedTextObject {
        value: u16s(value),
        lang: Some(u16s("en")),
        dir: Some(TextDirection::Ltr),
    };
    let en = LanguageTag("en".to_owned());
    let mut name_localized = HashMap::new();
    name_localized.insert(en.clone(), localized("App (EN)"));
    builder.set_name_localized(Some(name_localized));

    let mut short_name_localized = HashMap::new();
    short_name_localized.insert(en.clone(), localized("App"));
    builder.set_short_name_localized(Some(short_name_localized));

    let mut description_localized = HashMap::new();
    description_localized.insert(en.clone(), localized("A complete test app description."));
    builder.set_description_localized(Some(description_localized));

    let mut icons_localized = HashMap::new();
    icons_localized.insert(en, icons);
    builder.set_icons_localized(Some(icons_localized));

    builder.build_checked(&deps, helpers)
}

/// `CreateEmptyValidManifest()`.
fn create_empty_valid_manifest(helpers: &Helpers) -> Manifest<traits::Pattern> {
    ManifestBuilder::new(
        url("https://example.com/app/index.html"),
        url("https://example.com/app/id"),
        url("https://example.com/"),
    )
    .build_checked(&Url::default(), helpers)
}

#[test]
fn shortcut_item_localized_round_trip() {
    let mut original = ShortcutItem {
        name: u16s("Shortcut"),
        short_name: None,
        description: None,
        url: url("https://example.com/shortcut"),
        icons: Vec::new(),
        icons_localized: None,
        name_localized: None,
        short_name_localized: None,
        description_localized: None,
    };

    let mut name_localized: LocalizedTextMap = HashMap::new();
    name_localized.insert(
        LanguageTag("en".to_owned()),
        ManifestLocalizedTextObject {
            value: u16s("English Shortcut"),
            lang: Some(u16s("en")),
            dir: Some(TextDirection::Ltr),
        },
    );
    name_localized.insert(
        LanguageTag("zh-Hans-CN".to_owned()),
        ManifestLocalizedTextObject {
            value: u16s("简体中文快捷方式"),
            lang: Some(u16s("zh-Hans-CN")),
            dir: None,
        },
    );
    original.name_localized = Some(name_localized);

    let round_tripped =
        read_shortcut_item(&wire_shortcut(&original)).expect("the shortcut round trip succeeds");

    let names = round_tripped.name_localized.expect("name_localized is set");
    assert_eq!(2, names.len());
    let en = names
        .get(&LanguageTag("en".to_owned()))
        .expect("the en entry exists");
    assert_eq!(u16s("English Shortcut"), en.value);
    assert_eq!(Some(u16s("en")), en.lang);
    assert_eq!(Some(TextDirection::Ltr), en.dir);
    let zh = names
        .get(&LanguageTag("zh-Hans-CN".to_owned()))
        .expect("the zh-Hans-CN entry exists");
    assert_eq!(u16s("简体中文快捷方式"), zh.value);
    assert_eq!(Some(u16s("zh-Hans-CN")), zh.lang);
}

#[test]
fn shortcut_item_icons_localized_round_trip() {
    let mut original = ShortcutItem {
        name: u16s("Shortcut"),
        short_name: None,
        description: None,
        url: url("https://example.com/shortcut"),
        icons: Vec::new(),
        icons_localized: None,
        name_localized: None,
        short_name_localized: None,
        description_localized: None,
    };
    let icon = |src: &str| ImageResource {
        src: url(src),
        type_: u16s("image/png"),
        sizes: vec![Size::new(192, 192)],
        purpose: vec![ImagePurpose::Any],
    };
    let mut icons_localized: LocalizedIconsMap = HashMap::new();
    icons_localized.insert(
        LanguageTag("en".to_owned()),
        vec![icon("https://example.com/icon-en.png")],
    );
    icons_localized.insert(
        LanguageTag("fr".to_owned()),
        vec![icon("https://example.com/icon-fr.png")],
    );
    original.icons_localized = Some(icons_localized);

    let round_tripped =
        read_shortcut_item(&wire_shortcut(&original)).expect("the shortcut round trip succeeds");

    let icons = round_tripped
        .icons_localized
        .expect("icons_localized is set");
    assert_eq!(2, icons.len());
    let en = icons
        .get(&LanguageTag("en".to_owned()))
        .expect("the en entry exists");
    assert_eq!(1, en.len());
    assert_eq!(url("https://example.com/icon-en.png"), en[0].src);
    let fr = icons
        .get(&LanguageTag("fr".to_owned()))
        .expect("the fr entry exists");
    assert_eq!(1, fr.len());
    assert_eq!(url("https://example.com/icon-fr.png"), fr[0].src);
}

#[test]
fn image_resource_ftp_scheme_succeeds() {
    let original = ImageResource {
        src: url("ftp://example.com/icon.png"),
        type_: u16s("image/png"),
        sizes: Vec::new(),
        purpose: vec![ImagePurpose::Any],
    };

    // The traits check only that the URL is valid, not its scheme.
    let round_tripped = read_image_resource(&wire_image(&original)).expect("an ftp icon is read");
    assert_eq!(original.src, round_tripped.src);
}

#[test]
fn image_resource_valid_scheme_succeeds() {
    let original = ImageResource {
        src: url("https://example.com/icon.png"),
        type_: u16s("image/png"),
        sizes: Vec::new(),
        purpose: vec![ImagePurpose::Any],
    };

    let round_tripped = read_image_resource(&wire_image(&original)).expect("an https icon is read");
    assert_eq!(original.src, round_tripped.src);
}

#[test]
fn image_resource_empty_src_fails() {
    let original = ImageResource {
        src: GURL::default(),
        type_: u16s("image/png"),
        sizes: Vec::new(),
        purpose: vec![ImagePurpose::Any],
    };

    // The empty URL is not valid, so the read fails.
    assert!(read_image_resource(&wire_image(&original)).is_err());
}

#[test]
fn nested_struct_traits_round_trip() {
    let helpers = Helpers::new();
    let idna = Idn;
    let histograms = Histograms::default();
    let deps = Url::default();
    let cx = ReadContext {
        deps: &deps,
        helpers: &helpers,
        idna: &idna,
        histograms: &histograms,
    };

    // Screenshot
    {
        let original = Screenshot {
            image: ImageResource {
                src: url("https://example.com/screenshot.png"),
                type_: u16s("image/png"),
                sizes: vec![Size::new(1280, 720)],
                purpose: Vec::new(),
            },
            form_factor: ScreenshotFormFactor::Wide,
            label: Some(u16s("Wide screenshot")),
        };
        let round_tripped = read_screenshot(&wire_screenshot(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // FileHandler
    {
        let mut accept = std::collections::BTreeMap::new();
        accept.insert(u16s("text/plain"), vec![u16s(".txt"), u16s(".text")]);
        let original = FileHandler {
            action: url("https://example.com/open"),
            name: u16s("Text files"),
            accept,
            launch_type: FileHandlerLaunchType::MultipleClients,
        };
        let round_tripped = read_file_handler(&wire_file_handler(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // ProtocolHandler
    {
        let original = ProtocolHandler {
            protocol: u16s("web+custom"),
            url: url("https://example.com/handle?p=%s"),
        };
        let round_tripped = read_protocol_handler(&wire_protocol_handler(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // ScopeExtension
    {
        let original = ScopeExtension {
            origin: Origin::create(&deps, &url("https://sub.example.com")),
            has_origin_wildcard: true,
        };
        let round_tripped =
            read_scope_extension(&cx, &wire_scope_extension(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // LockScreen
    {
        let original = LockScreen {
            start_url: url("https://example.com/lock"),
        };
        let round_tripped = read_lock_screen(&wire_lock_screen(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // NoteTaking
    {
        let original = NoteTaking {
            new_note_url: url("https://example.com/new-note"),
        };
        let round_tripped = read_note_taking(&wire_note_taking(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // MigrateFrom
    {
        let original = MigrateFrom {
            id: url("https://example.com/old/id"),
            install_url: Some(url("https://example.com/old/install")),
            behavior: ManifestMigrationBehavior::Force,
        };
        let round_tripped = read_migrate_from(&wire_migrate_from(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }

    // MigrateTo
    {
        let original = MigrateTo {
            id: url("https://example.com/new/id"),
            install_url: url("https://example.com/new/install"),
        };
        let round_tripped = read_migrate_to(&wire_migrate_to(&original)).expect("read");
        assert_eq!(original, round_tripped);
    }
}

#[test]
fn full_manifest_round_trip() {
    let helpers = Helpers::new();
    let idna = Idn;
    let histograms = Histograms::default();
    let deps = Url::default();
    let cx = ReadContext {
        deps: &deps,
        helpers: &helpers,
        idna: &idna,
        histograms: &histograms,
    };

    let original = create_full_manifest(&helpers);
    let round_tripped_empty = create_empty_valid_manifest(&helpers);
    assert_ne!(original, round_tripped_empty);

    let round_tripped =
        read_manifest(&cx, &wire_manifest(&original)).expect("the full manifest is read");
    assert_eq!(original, round_tripped);
}

#[test]
fn invalid_manifest_fails_to_deserialize() {
    let helpers = Helpers::new();
    let idna = Idn;
    let histograms = Histograms::default();
    let deps = Url::default();
    let cx = ReadContext {
        deps: &deps,
        helpers: &helpers,
        idna: &idna,
        histograms: &histograms,
    };

    // start_url is empty, violating the start_url validity invariant.
    let bad_manifest = default_wire_manifest();
    let error = read_manifest(&cx, &bad_manifest).expect_err("the read fails");

    let code = ManifestInvariantError::StartUrlInvalid as i32;
    assert_eq!(
        1,
        histograms.count(INVARIANT_VIOLATION_HISTOGRAM, code as i64)
    );
    assert_eq!(Some(code), error.custom_code());
}

#[test]
fn cross_origin_id_fails_to_deserialize() {
    let helpers = Helpers::new();
    let idna = Idn;
    let histograms = Histograms::default();
    let deps = Url::default();
    let cx = ReadContext {
        deps: &deps,
        helpers: &helpers,
        idna: &idna,
        histograms: &histograms,
    };

    let mut bad_manifest = default_wire_manifest();
    bad_manifest.start_url = wire_url(&url("https://example.com/start"));
    bad_manifest.id = wire_url(&url("https://evil.com/id"));
    bad_manifest.scope = wire_url(&url("https://example.com/"));

    let error = read_manifest(&cx, &bad_manifest).expect_err("the read fails");

    let code = ManifestInvariantError::IdCrossOrigin as i32;
    assert_eq!(
        1,
        histograms.count(INVARIANT_VIOLATION_HISTOGRAM, code as i64)
    );
    assert_eq!(Some(code), error.custom_code());
}

#[test]
fn display_override_item_rejects_invalid_modes() {
    let helpers = Helpers::new();
    {
        let bad_item = wire::DisplayOverrideItem {
            display: DisplayMode::Undefined,
            url_patterns: Vec::new(),
        };
        assert_eq!(
            Err(DeserializationError::new()),
            read_display_override(&helpers, &bad_item)
        );
    }
    {
        let bad_item = wire::DisplayOverrideItem {
            display: DisplayMode::PictureInPicture,
            url_patterns: Vec::new(),
        };
        assert_eq!(
            Err(DeserializationError::new()),
            read_display_override(&helpers, &bad_item)
        );
    }
    {
        let valid_item = wire::DisplayOverrideItem {
            display: DisplayMode::MinimalUi,
            url_patterns: Vec::new(),
        };
        let out = read_display_override(&helpers, &valid_item).expect("the mode is valid");
        assert_eq!(
            out,
            DisplayOverride::create(DisplayMode::MinimalUi, &helpers)
        );
    }
}

#[test]
fn manifest_rejects_picture_in_picture_display() {
    let helpers = Helpers::new();
    let idna = Idn;
    let histograms = Histograms::default();
    let deps = Url::default();
    let cx = ReadContext {
        deps: &deps,
        helpers: &helpers,
        idna: &idna,
        histograms: &histograms,
    };

    let mut bad_manifest = default_wire_manifest();
    bad_manifest.start_url = wire_url(&url("https://example.com/start"));
    bad_manifest.id = wire_url(&url("https://example.com/id"));
    bad_manifest.scope = wire_url(&url("https://example.com/"));
    bad_manifest.display = DisplayMode::PictureInPicture;

    let error = read_manifest(&cx, &bad_manifest).expect_err("the read fails");

    let code = ManifestInvariantError::DisplayModeInvalid as i32;
    assert_eq!(
        1,
        histograms.count(INVARIANT_VIOLATION_HISTOGRAM, code as i64)
    );
    assert_eq!(Some(code), error.custom_code());
}
