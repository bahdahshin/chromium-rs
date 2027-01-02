// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the inline part of
//! `third_party/blink/public/common/manifest/manifest_mojom_traits.h`: the
//! `StructTraits` and `UnionTraits` getters that give the fields of a
//! `blink::Manifest` and its nested structs to the mojom serializer, and the
//! `mojo::internal` truncation helpers.
//!
//! Each C++ `StructTraits<...DataView, T>` specialization is one struct here,
//! named after the mojom type (`ManifestImageResourceTraits` for
//! `ManifestImageResourceDataView`), with one associated function per C++
//! static getter. The getters return borrowed values, as the C++ ones return
//! `const&`. A `std::u16string_view` is `&[u16]`, and a `std::optional` of a
//! view is `Option<&[u16]>`.
//!
//! The `Read` functions are declared in the header and defined in
//! `manifest_mojom_traits.cc`, which is not in this file. They are ported in
//! `third_party_blink_s8::manifest_mojom_traits`, which depends on this crate.
//!
//! Differences from the C++:
//! - `UnionTraits<HomeTabUnionDataView, HomeTab>::visibility` and `params` use
//!   `std::get`, which throws `std::bad_variant_access` for the other
//!   alternative. Here they return `None` for it.
//! - `StructTraits<ManifestLaunchHandlerDataView, LaunchHandler>::client_mode`
//!   reads the stored mode with the public `client_mode_valid_and_specified`
//!   and `parsed_client_mode` of `LaunchHandler`, since its field is
//!   `pub(crate)` in `third_party_blink_s1`.

use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
use std::collections::BTreeMap;
use third_party_blink_s1::manifest::{
    DisplayOverride, FileFilter, FileHandler, HomeTab, HomeTabParams, ImageResource, LaunchHandler,
    LocalizedIconsMap, LocalizedTextMap, LockScreen, Manifest, ManifestLocalizedTextObject,
    MigrateFrom, MigrateTo, NewTabButtonParams, NoteTaking, ProtocolHandler, RelatedApplication,
    ScopeExtension, Screenshot, ShareTarget, ShareTargetParams, ShortcutItem, TabStrip,
    TranslationItem,
};
use third_party_blink_s1::manifest_types::{
    DisplayMode, ImagePurpose, LanguageTag, LaunchHandlerClientMode, ManifestMigrationBehavior,
    ScreenshotFormFactor, ShareTargetEnctype, ShareTargetMethod, SkColor, String16,
    TabStripMemberVisibility, TextDirection,
};
use third_party_blink_s1::safe_url_pattern::SafeUrlPattern;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `base::i18n` and `mojo` limit of the strings of the manifest: 4 KiB, in
/// UTF-16 units (`4 * 1024`).
const MAX_STRING16_UNITS: usize = 4 * 1024;

/// `mojo::internal` of the header.
pub mod internal {
    use super::MAX_STRING16_UNITS;

    /// `TruncateString16`: the first 4 KiB of the string.
    pub fn truncate_string16(string: &[u16]) -> &[u16] {
        string.get(..MAX_STRING16_UNITS).unwrap_or(string)
    }

    /// `TruncateOptionalString16`: `None` stays `None`.
    pub fn truncate_optional_string16(string: Option<&[u16]>) -> Option<&[u16]> {
        string.map(truncate_string16)
    }

    /// `ConvertAndTruncateOptionalString`: the UTF-8 string as UTF-16, cut to
    /// 4 KiB units. A Rust `str` is always valid UTF-8, so no replacement
    /// characters are needed.
    pub fn convert_and_truncate_optional_string(string: Option<&str>) -> Option<Vec<u16>> {
        string.map(|s| s.encode_utf16().take(MAX_STRING16_UNITS).collect())
    }
}

use internal::{
    convert_and_truncate_optional_string, truncate_optional_string16, truncate_string16,
};

/// `StructTraits<blink::mojom::ManifestImageResourceDataView, ImageResource>`.
pub struct ManifestImageResourceTraits;

impl ManifestImageResourceTraits {
    pub fn src(icon: &ImageResource) -> &GURL {
        &icon.src
    }

    pub fn type_(icon: &ImageResource) -> &[u16] {
        truncate_string16(&icon.type_)
    }

    pub fn sizes(icon: &ImageResource) -> &[Size] {
        &icon.sizes
    }

    pub fn purpose(icon: &ImageResource) -> &[ImagePurpose] {
        &icon.purpose
    }
}

/// `StructTraits<blink::mojom::ManifestLocalizedTextObjectDataView, ManifestLocalizedTextObject>`.
pub struct ManifestLocalizedTextObjectTraits;

impl ManifestLocalizedTextObjectTraits {
    pub fn value(obj: &ManifestLocalizedTextObject) -> &[u16] {
        truncate_string16(&obj.value)
    }

    pub fn lang(obj: &ManifestLocalizedTextObject) -> Option<&[u16]> {
        truncate_optional_string16(obj.lang.as_deref())
    }

    pub fn dir(obj: &ManifestLocalizedTextObject) -> &Option<TextDirection> {
        &obj.dir
    }
}

/// `StructTraits<blink::mojom::ManifestShortcutItemDataView, ShortcutItem>`.
pub struct ManifestShortcutItemTraits;

impl ManifestShortcutItemTraits {
    pub fn name(shortcut: &ShortcutItem) -> &[u16] {
        truncate_string16(&shortcut.name)
    }

    pub fn short_name(shortcut: &ShortcutItem) -> Option<&[u16]> {
        truncate_optional_string16(shortcut.short_name.as_deref())
    }

    pub fn description(shortcut: &ShortcutItem) -> Option<&[u16]> {
        truncate_optional_string16(shortcut.description.as_deref())
    }

    pub fn url(shortcut: &ShortcutItem) -> &GURL {
        &shortcut.url
    }

    pub fn icons(shortcut: &ShortcutItem) -> &[ImageResource] {
        &shortcut.icons
    }

    pub fn icons_localized(shortcut: &ShortcutItem) -> &Option<LocalizedIconsMap> {
        &shortcut.icons_localized
    }

    pub fn name_localized(shortcut: &ShortcutItem) -> &Option<LocalizedTextMap> {
        &shortcut.name_localized
    }

    pub fn short_name_localized(shortcut: &ShortcutItem) -> &Option<LocalizedTextMap> {
        &shortcut.short_name_localized
    }

    pub fn description_localized(shortcut: &ShortcutItem) -> &Option<LocalizedTextMap> {
        &shortcut.description_localized
    }
}

/// `StructTraits<blink::mojom::ManifestRelatedApplicationDataView, RelatedApplication>`.
pub struct ManifestRelatedApplicationTraits;

impl ManifestRelatedApplicationTraits {
    pub fn platform(related_application: &RelatedApplication) -> Option<&[u16]> {
        truncate_optional_string16(related_application.platform.as_deref())
    }

    pub fn url(related_application: &RelatedApplication) -> &GURL {
        &related_application.url
    }

    pub fn id(related_application: &RelatedApplication) -> Option<&[u16]> {
        truncate_optional_string16(related_application.id.as_deref())
    }
}

/// `StructTraits<blink::mojom::ManifestFileFilterDataView, FileFilter>`.
pub struct ManifestFileFilterTraits;

impl ManifestFileFilterTraits {
    pub fn name(share_target_file: &FileFilter) -> &[u16] {
        truncate_string16(&share_target_file.name)
    }

    /// Each accept type is cut to 4 KiB, in the order of the list.
    pub fn accept(share_target_file: &FileFilter) -> Vec<&[u16]> {
        share_target_file
            .accept
            .iter()
            .map(|accept_type| truncate_string16(accept_type))
            .collect()
    }
}

/// `StructTraits<blink::mojom::ManifestShareTargetParamsDataView, ShareTargetParams>`.
pub struct ManifestShareTargetParamsTraits;

impl ManifestShareTargetParamsTraits {
    pub fn text(share_target_params: &ShareTargetParams) -> Option<&[u16]> {
        truncate_optional_string16(share_target_params.text.as_deref())
    }

    pub fn title(share_target_params: &ShareTargetParams) -> Option<&[u16]> {
        truncate_optional_string16(share_target_params.title.as_deref())
    }

    pub fn url(share_target_params: &ShareTargetParams) -> Option<&[u16]> {
        truncate_optional_string16(share_target_params.url.as_deref())
    }

    pub fn files(share_target_params: &ShareTargetParams) -> &[FileFilter] {
        &share_target_params.files
    }
}

/// `StructTraits<blink::mojom::ManifestShareTargetDataView, ShareTarget>`.
pub struct ManifestShareTargetTraits;

impl ManifestShareTargetTraits {
    pub fn action(share_target: &ShareTarget) -> &GURL {
        &share_target.action
    }

    pub fn method(share_target: &ShareTarget) -> ShareTargetMethod {
        share_target.method
    }

    pub fn enctype(share_target: &ShareTarget) -> ShareTargetEnctype {
        share_target.enctype
    }

    pub fn params(share_target: &ShareTarget) -> &ShareTargetParams {
        &share_target.params
    }
}

/// `StructTraits<blink::mojom::ManifestLaunchHandlerDataView, LaunchHandler>`.
pub struct ManifestLaunchHandlerTraits;

impl ManifestLaunchHandlerTraits {
    /// `client_mode`: the stored mode, or `None` where the C++ `std::optional`
    /// is empty. The field itself is private to `third_party_blink_s1`, so the
    /// value is read with `client_mode_valid_and_specified` and
    /// `parsed_client_mode`. The second returns the stored mode exactly when the
    /// first is true.
    pub fn client_mode(launch_handler: &LaunchHandler) -> Option<LaunchHandlerClientMode> {
        if launch_handler.client_mode_valid_and_specified() {
            Some(launch_handler.parsed_client_mode())
        } else {
            None
        }
    }
}

/// `StructTraits<blink::mojom::ManifestTranslationItemDataView, TranslationItem>`.
pub struct ManifestTranslationItemTraits;

impl ManifestTranslationItemTraits {
    pub fn name(translation: &TranslationItem) -> Option<Vec<u16>> {
        convert_and_truncate_optional_string(translation.name.as_deref())
    }

    pub fn short_name(translation: &TranslationItem) -> Option<Vec<u16>> {
        convert_and_truncate_optional_string(translation.short_name.as_deref())
    }

    pub fn description(translation: &TranslationItem) -> Option<Vec<u16>> {
        convert_and_truncate_optional_string(translation.description.as_deref())
    }
}

/// `StructTraits<blink::mojom::HomeTabParamsDataView, HomeTabParams>`.
pub struct HomeTabParamsTraits;

impl HomeTabParamsTraits {
    pub fn icons<P>(params: &HomeTabParams<P>) -> &[ImageResource] {
        &params.icons
    }

    pub fn scope_patterns<P>(params: &HomeTabParams<P>) -> &[SafeUrlPattern<P>] {
        &params.scope_patterns
    }
}

/// `StructTraits<blink::mojom::NewTabButtonParamsDataView, NewTabButtonParams>`.
pub struct NewTabButtonParamsTraits;

impl NewTabButtonParamsTraits {
    pub fn url(params: &NewTabButtonParams) -> &Option<GURL> {
        &params.url
    }
}

/// `UnionTraits<blink::mojom::HomeTabUnionDataView, TabStrip::HomeTab>`. The
/// `GetTag` function is defined in `manifest_mojom_traits.cc`.
pub struct HomeTabUnionTraits;

impl HomeTabUnionTraits {
    /// `std::get<TabStripMemberVisibility>`. `None` where C++ throws for the
    /// other alternative.
    pub fn visibility<P>(value: &HomeTab<P>) -> Option<TabStripMemberVisibility> {
        match value {
            HomeTab::Visibility(visibility) => Some(*visibility),
            HomeTab::Params(_) => None,
        }
    }

    /// `std::get<HomeTabParams>`. `None` where C++ throws for the other
    /// alternative.
    pub fn params<P>(value: &HomeTab<P>) -> Option<&HomeTabParams<P>> {
        match value {
            HomeTab::Visibility(_) => None,
            HomeTab::Params(params) => Some(params),
        }
    }
}

/// `StructTraits<blink::mojom::ManifestTabStripDataView, TabStrip>`.
pub struct ManifestTabStripTraits;

impl ManifestTabStripTraits {
    pub fn home_tab<P>(tab_strip: &TabStrip<P>) -> &HomeTab<P> {
        &tab_strip.home_tab
    }

    pub fn new_tab_button<P>(tab_strip: &TabStrip<P>) -> &NewTabButtonParams {
        &tab_strip.new_tab_button
    }
}

/// `StructTraits<blink::mojom::DisplayOverrideItemDataView, DisplayOverride>`.
pub struct DisplayOverrideItemTraits;

impl DisplayOverrideItemTraits {
    pub fn display<P>(item: &DisplayOverride<P>) -> DisplayMode {
        item.display()
    }

    pub fn url_patterns<P>(item: &DisplayOverride<P>) -> &[SafeUrlPattern<P>] {
        item.url_patterns()
    }
}

/// `StructTraits<blink::mojom::ManifestScreenshotDataView, Screenshot>`.
pub struct ManifestScreenshotTraits;

impl ManifestScreenshotTraits {
    pub fn image(screenshot: &Screenshot) -> &ImageResource {
        &screenshot.image
    }

    pub fn form_factor(screenshot: &Screenshot) -> ScreenshotFormFactor {
        screenshot.form_factor
    }

    pub fn label(screenshot: &Screenshot) -> &Option<String16> {
        &screenshot.label
    }
}

/// `StructTraits<blink::mojom::ManifestFileHandlerDataView, FileHandler>`.
pub struct ManifestFileHandlerTraits;

impl ManifestFileHandlerTraits {
    pub fn action(handler: &FileHandler) -> &GURL {
        &handler.action
    }

    pub fn name(handler: &FileHandler) -> &[u16] {
        &handler.name
    }

    pub fn accept(handler: &FileHandler) -> &BTreeMap<String16, Vec<String16>> {
        &handler.accept
    }

    pub fn launch_type(
        handler: &FileHandler,
    ) -> third_party_blink_s1::manifest_types::FileHandlerLaunchType {
        handler.launch_type
    }
}

/// `StructTraits<blink::mojom::ManifestProtocolHandlerDataView, ProtocolHandler>`.
pub struct ManifestProtocolHandlerTraits;

impl ManifestProtocolHandlerTraits {
    pub fn protocol(handler: &ProtocolHandler) -> &[u16] {
        &handler.protocol
    }

    pub fn url(handler: &ProtocolHandler) -> &GURL {
        &handler.url
    }
}

/// `StructTraits<blink::mojom::ManifestScopeExtensionDataView, ScopeExtension>`.
pub struct ManifestScopeExtensionTraits;

impl ManifestScopeExtensionTraits {
    pub fn origin(ext: &ScopeExtension) -> &Origin {
        &ext.origin
    }

    pub fn has_origin_wildcard(ext: &ScopeExtension) -> bool {
        ext.has_origin_wildcard
    }
}

/// `StructTraits<blink::mojom::ManifestLockScreenDataView, LockScreen>`.
pub struct ManifestLockScreenTraits;

impl ManifestLockScreenTraits {
    pub fn start_url(lock_screen: &LockScreen) -> &GURL {
        &lock_screen.start_url
    }
}

/// `StructTraits<blink::mojom::ManifestNoteTakingDataView, NoteTaking>`.
pub struct ManifestNoteTakingTraits;

impl ManifestNoteTakingTraits {
    pub fn new_note_url(note_taking: &NoteTaking) -> &GURL {
        &note_taking.new_note_url
    }
}

/// `StructTraits<blink::mojom::ManifestMigrateFromDataView, MigrateFrom>`.
pub struct ManifestMigrateFromTraits;

impl ManifestMigrateFromTraits {
    pub fn id(migrate_from: &MigrateFrom) -> &GURL {
        &migrate_from.id
    }

    pub fn install_url(migrate_from: &MigrateFrom) -> &Option<GURL> {
        &migrate_from.install_url
    }

    pub fn behavior(migrate_from: &MigrateFrom) -> ManifestMigrationBehavior {
        migrate_from.behavior
    }
}

/// `StructTraits<blink::mojom::ManifestMigrateToDataView, MigrateTo>`.
pub struct ManifestMigrateToTraits;

impl ManifestMigrateToTraits {
    pub fn id(migrate_to: &MigrateTo) -> &GURL {
        &migrate_to.id
    }

    pub fn install_url(migrate_to: &MigrateTo) -> &GURL {
        &migrate_to.install_url
    }
}

/// `StructTraits<blink::mojom::ManifestDataView, blink::Manifest>`. The `Read`
/// function is in `manifest_mojom_traits.cc`.
pub struct ManifestTraits;

impl ManifestTraits {
    pub fn manifest_url<P>(manifest: &Manifest<P>) -> &GURL {
        manifest.manifest_url()
    }

    pub fn dir<P>(manifest: &Manifest<P>) -> TextDirection {
        manifest.dir()
    }

    pub fn lang<P>(manifest: &Manifest<P>) -> &Option<LanguageTag> {
        manifest.lang()
    }

    pub fn name<P>(manifest: &Manifest<P>) -> &Option<String16> {
        manifest.name()
    }

    pub fn short_name<P>(manifest: &Manifest<P>) -> &Option<String16> {
        manifest.short_name()
    }

    pub fn description<P>(manifest: &Manifest<P>) -> &Option<String16> {
        manifest.description()
    }

    pub fn id<P>(manifest: &Manifest<P>) -> &GURL {
        manifest.id()
    }

    pub fn has_custom_id<P>(manifest: &Manifest<P>) -> bool {
        manifest.has_custom_id()
    }

    pub fn start_url<P>(manifest: &Manifest<P>) -> &GURL {
        manifest.start_url()
    }

    pub fn has_valid_specified_start_url<P>(manifest: &Manifest<P>) -> bool {
        manifest.has_valid_specified_start_url()
    }

    pub fn display<P>(manifest: &Manifest<P>) -> DisplayMode {
        manifest.display()
    }

    pub fn display_override<P>(manifest: &Manifest<P>) -> &[DisplayOverride<P>] {
        manifest.display_override()
    }

    pub fn orientation<P>(manifest: &Manifest<P>) -> ScreenOrientationLockType {
        manifest.orientation()
    }

    pub fn icons<P>(manifest: &Manifest<P>) -> &[ImageResource] {
        manifest.icons()
    }

    pub fn screenshots<P>(manifest: &Manifest<P>) -> &[Screenshot] {
        manifest.screenshots()
    }

    pub fn shortcuts<P>(manifest: &Manifest<P>) -> &[ShortcutItem] {
        manifest.shortcuts()
    }

    pub fn share_target<P>(manifest: &Manifest<P>) -> &Option<ShareTarget> {
        manifest.share_target()
    }

    pub fn file_handlers<P>(manifest: &Manifest<P>) -> &[FileHandler] {
        manifest.file_handlers()
    }

    pub fn protocol_handlers<P>(manifest: &Manifest<P>) -> &[ProtocolHandler] {
        manifest.protocol_handlers()
    }

    pub fn scope_extensions<P>(manifest: &Manifest<P>) -> &[ScopeExtension] {
        manifest.scope_extensions()
    }

    pub fn lock_screen<P>(manifest: &Manifest<P>) -> &Option<LockScreen> {
        manifest.lock_screen()
    }

    pub fn note_taking<P>(manifest: &Manifest<P>) -> &Option<NoteTaking> {
        manifest.note_taking()
    }

    pub fn related_applications<P>(manifest: &Manifest<P>) -> &[RelatedApplication] {
        manifest.related_applications()
    }

    pub fn prefer_related_applications<P>(manifest: &Manifest<P>) -> bool {
        manifest.prefer_related_applications()
    }

    pub fn migrate_from<P>(manifest: &Manifest<P>) -> &[MigrateFrom] {
        manifest.migrate_from()
    }

    pub fn migrate_to<P>(manifest: &Manifest<P>) -> &Option<MigrateTo> {
        manifest.migrate_to()
    }

    pub fn theme_color<P>(manifest: &Manifest<P>) -> Option<SkColor> {
        manifest.theme_color()
    }

    pub fn background_color<P>(manifest: &Manifest<P>) -> Option<SkColor> {
        manifest.background_color()
    }

    pub fn gcm_sender_id<P>(manifest: &Manifest<P>) -> &Option<String16> {
        manifest.gcm_sender_id()
    }

    pub fn scope<P>(manifest: &Manifest<P>) -> &GURL {
        manifest.scope()
    }

    pub fn update_manifest_url<P>(manifest: &Manifest<P>) -> &Option<GURL> {
        manifest.update_manifest_url()
    }

    pub fn launch_handler<P>(
        manifest: &Manifest<P>,
    ) -> &Option<third_party_blink_s1::manifest::LaunchHandler> {
        manifest.launch_handler()
    }

    pub fn translations<P>(manifest: &Manifest<P>) -> &BTreeMap<String16, TranslationItem> {
        manifest.translations()
    }

    pub fn dark_theme_color<P>(manifest: &Manifest<P>) -> Option<SkColor> {
        manifest.dark_theme_color()
    }

    pub fn dark_background_color<P>(manifest: &Manifest<P>) -> Option<SkColor> {
        manifest.dark_background_color()
    }

    pub fn tab_strip<P>(manifest: &Manifest<P>) -> &Option<TabStrip<P>> {
        manifest.tab_strip()
    }

    pub fn version<P>(manifest: &Manifest<P>) -> &Option<String16> {
        manifest.version()
    }

    pub fn name_localized<P>(manifest: &Manifest<P>) -> &Option<LocalizedTextMap> {
        manifest.name_localized()
    }

    pub fn short_name_localized<P>(manifest: &Manifest<P>) -> &Option<LocalizedTextMap> {
        manifest.short_name_localized()
    }

    pub fn description_localized<P>(manifest: &Manifest<P>) -> &Option<LocalizedTextMap> {
        manifest.description_localized()
    }

    pub fn icons_localized<P>(manifest: &Manifest<P>) -> &Option<LocalizedIconsMap> {
        manifest.icons_localized()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn truncate_string16_keeps_4_kib() {
        let long = vec![b'a' as u16; 5000];
        assert_eq!(truncate_string16(&long).len(), 4096);
        let exact = vec![b'a' as u16; 4096];
        assert_eq!(truncate_string16(&exact).len(), 4096);
        let short = utf16("short");
        assert_eq!(truncate_string16(&short), short.as_slice());
    }

    #[test]
    fn truncate_optional_string16_keeps_none() {
        assert_eq!(truncate_optional_string16(None), None);
        let long = vec![b'a' as u16; 5000];
        let cut = truncate_optional_string16(Some(&long));
        assert_eq!(cut.map(|s| s.len()), Some(4096));
    }

    #[test]
    fn convert_and_truncate_counts_utf16_units() {
        assert_eq!(convert_and_truncate_optional_string(None), None);
        // "é" is one UTF-16 unit.
        assert_eq!(
            convert_and_truncate_optional_string(Some("é")),
            Some(vec![0x00E9])
        );
        // Each emoji is a surrogate pair of two units: 3000 of them are
        // 6000 units, cut to 4096 units, which is exactly 2048 emoji.
        let emoji = "😀".repeat(3000);
        let cut = convert_and_truncate_optional_string(Some(&emoji));
        assert_eq!(cut.as_ref().map(|v| v.len()), Some(4096));
        assert_eq!(
            cut,
            Some("😀".repeat(2048).encode_utf16().collect::<Vec<u16>>())
        );
    }

    #[test]
    fn image_resource_type_is_truncated() {
        let icon = ImageResource {
            src: url_parse_s1::gurl("https://a.com/icon.png"),
            type_: vec![b'i' as u16; 5000],
            sizes: Vec::new(),
            purpose: Vec::new(),
        };
        assert_eq!(ManifestImageResourceTraits::type_(&icon).len(), 4096);
        assert_eq!(
            ManifestImageResourceTraits::src(&icon).spec(),
            b"https://a.com/icon.png"
        );
    }

    #[test]
    fn file_filter_accept_truncates_each_type() {
        let filter = FileFilter {
            name: utf16("files"),
            accept: vec![vec![b'a' as u16; 5000], utf16(".txt")],
        };
        let accept = ManifestFileFilterTraits::accept(&filter);
        assert_eq!(accept.len(), 2);
        assert_eq!(accept[0].len(), 4096);
        assert_eq!(accept[1], utf16(".txt").as_slice());
    }

    #[test]
    fn launch_handler_client_mode_is_the_stored_option() {
        let unset = LaunchHandler::new(None);
        assert_eq!(ManifestLaunchHandlerTraits::client_mode(&unset), None);

        let auto = LaunchHandler::new(Some(LaunchHandlerClientMode::Auto));
        assert_eq!(
            ManifestLaunchHandlerTraits::client_mode(&auto),
            Some(LaunchHandlerClientMode::Auto)
        );

        let existing = LaunchHandler::new(Some(LaunchHandlerClientMode::NavigateExisting));
        assert_eq!(
            ManifestLaunchHandlerTraits::client_mode(&existing),
            Some(LaunchHandlerClientMode::NavigateExisting)
        );
    }

    #[test]
    fn home_tab_union_returns_the_matching_alternative_only() {
        let visibility: HomeTab<()> = HomeTab::Visibility(TabStripMemberVisibility::Auto);
        assert_eq!(
            HomeTabUnionTraits::visibility(&visibility),
            Some(TabStripMemberVisibility::Auto)
        );
        assert!(HomeTabUnionTraits::params(&visibility).is_none());

        let params: HomeTab<()> = HomeTab::Params(HomeTabParams {
            icons: Vec::new(),
            scope_patterns: Vec::new(),
        });
        assert!(HomeTabUnionTraits::visibility(&params).is_none());
        assert!(HomeTabUnionTraits::params(&params).is_some());
    }
}
