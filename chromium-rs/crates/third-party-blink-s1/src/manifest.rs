// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/manifest/manifest.h`.
//!
//! The C++ `Manifest` holds its data in a reference-counted `Data`. Here that
//! is `Rc<ManifestData<P>>`. `P` stands for `liburlpattern::Part`, which is
//! outside this port (see [`crate::safe_url_pattern`]).
//!
//! The functions of `manifest.cc` (the constructors, `CreateDefault`,
//! `GetDefaultScope`, `ValidateInvariants`, the `Builder` and the `operator==`
//! functions) are in [`crate::manifest_builder`].

use crate::manifest_types::{
    DisplayMode, FileHandlerLaunchType, ImagePurpose, LanguageTag, LaunchHandlerClientMode,
    ManifestMigrationBehavior, ScreenshotFormFactor, ShareTargetEnctype, ShareTargetMethod,
    SkColor, String16, TabStripMemberVisibility, TextDirection,
};
use crate::safe_url_pattern::SafeUrlPattern;
use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use ui_gfx_s1::geometry::size::Size;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `Manifest::ImageResource`. Equality is the manual `PartialEq` of
/// `manifest_builder`, which leaves out the purpose.
#[derive(Clone, Debug, Default)]
pub struct ImageResource {
    pub src: GURL,
    /// The MIME type, as `std::u16string`.
    pub type_: String16,
    pub sizes: Vec<Size>,
    pub purpose: Vec<ImagePurpose>,
}

/// `Manifest::ManifestLocalizedTextObject`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManifestLocalizedTextObject {
    pub value: String16,
    pub lang: Option<String16>,
    pub dir: Option<TextDirection>,
}

/// The localized text of the manifest, by language.
pub type LocalizedTextMap = HashMap<LanguageTag, ManifestLocalizedTextObject>;

/// The localized icons of the manifest, by language.
pub type LocalizedIconsMap = HashMap<LanguageTag, Vec<ImageResource>>;

/// `Manifest::ShortcutItem`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutItem {
    pub name: String16,
    pub short_name: Option<String16>,
    pub description: Option<String16>,
    pub url: GURL,
    pub icons: Vec<ImageResource>,
    pub icons_localized: Option<LocalizedIconsMap>,
    pub name_localized: Option<LocalizedTextMap>,
    pub short_name_localized: Option<LocalizedTextMap>,
    pub description_localized: Option<LocalizedTextMap>,
}

/// `Manifest::FileFilter`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileFilter {
    pub name: String16,
    pub accept: Vec<String16>,
}

/// `Manifest::ShareTargetParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareTargetParams {
    pub title: Option<String16>,
    pub text: Option<String16>,
    pub url: Option<String16>,
    pub files: Vec<FileFilter>,
}

/// `Manifest::ShareTarget`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareTarget {
    pub action: GURL,
    pub method: ShareTargetMethod,
    pub enctype: ShareTargetEnctype,
    pub params: ShareTargetParams,
}

/// `Manifest::RelatedApplication`.
#[derive(Clone, Debug, PartialEq)]
pub struct RelatedApplication {
    pub platform: Option<String16>,
    pub url: GURL,
    pub id: Option<String16>,
}

/// `Manifest::LaunchHandler`.
#[derive(Clone, Copy, Debug)]
pub struct LaunchHandler {
    pub(crate) client_mode: Option<LaunchHandlerClientMode>,
}

impl LaunchHandler {
    /// `LaunchHandler(std::optional<ClientMode>)`.
    pub fn new(client_mode: Option<LaunchHandlerClientMode>) -> Self {
        Self { client_mode }
    }
}

/// `Manifest::TranslationItem`. The C++ keeps these as `std::string`, which
/// is UTF-8 text in the manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranslationItem {
    pub name: Option<String>,
    pub short_name: Option<String>,
    pub description: Option<String>,
}

/// `Manifest::HomeTabParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeTabParams<P> {
    pub icons: Vec<ImageResource>,
    pub scope_patterns: Vec<SafeUrlPattern<P>>,
}

/// `Manifest::NewTabButtonParams`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewTabButtonParams {
    pub url: Option<GURL>,
}

/// The home tab of a tab strip: a visibility, or the parameters of the tab.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeTab<P> {
    Visibility(TabStripMemberVisibility),
    Params(HomeTabParams<P>),
}

impl<P> Default for HomeTab<P> {
    /// The first alternative of the C++ `std::variant`, which is `kAuto`.
    fn default() -> Self {
        Self::Visibility(TabStripMemberVisibility::Auto)
    }
}

/// `Manifest::TabStrip`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabStrip<P> {
    pub home_tab: HomeTab<P>,
    pub new_tab_button: NewTabButtonParams,
}

/// `Manifest::DisplayOverride`: a display mode, with the URL patterns of the
/// scope when the mode is unframed.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayOverride<P> {
    display: DisplayMode,
    url_patterns: Vec<SafeUrlPattern<P>>,
}

impl<P> DisplayOverride<P> {
    /// The C++ private constructor, which `Create` uses. The `Create` functions
    /// are in `manifest.cc`.
    pub fn new(display: DisplayMode, url_patterns: Vec<SafeUrlPattern<P>>) -> Self {
        Self {
            display,
            url_patterns,
        }
    }

    /// `DisplayOverride::display()`.
    pub fn display(&self) -> DisplayMode {
        self.display
    }

    /// `DisplayOverride::url_patterns()`.
    pub fn url_patterns(&self) -> &[SafeUrlPattern<P>] {
        &self.url_patterns
    }
}

/// `Manifest::Screenshot`. The default form factor is `kUnknown`, as in C++.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screenshot {
    pub image: ImageResource,
    pub form_factor: ScreenshotFormFactor,
    pub label: Option<String16>,
}

/// `Manifest::FileHandler`. The default launch type is `kSingleClient`, as in
/// C++.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileHandler {
    pub action: GURL,
    pub name: String16,
    pub accept: BTreeMap<String16, Vec<String16>>,
    pub launch_type: FileHandlerLaunchType,
}

/// `Manifest::ProtocolHandler`.
#[derive(Clone, Debug, PartialEq)]
pub struct ProtocolHandler {
    pub protocol: String16,
    pub url: GURL,
}

/// `Manifest::ScopeExtension`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScopeExtension {
    pub origin: Origin,
    pub has_origin_wildcard: bool,
}

/// `Manifest::LockScreen`.
#[derive(Clone, Debug, PartialEq)]
pub struct LockScreen {
    pub start_url: GURL,
}

/// `Manifest::NoteTaking`.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteTaking {
    pub new_note_url: GURL,
}

/// `Manifest::MigrateFrom`. The default behavior is `kSuggest`, as in C++.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigrateFrom {
    pub id: GURL,
    pub install_url: Option<GURL>,
    pub behavior: ManifestMigrationBehavior,
}

/// `Manifest::MigrateTo`.
#[derive(Clone, Debug, PartialEq)]
pub struct MigrateTo {
    pub id: GURL,
    pub install_url: GURL,
}

/// `Manifest::Data`: every field of a manifest.
#[derive(Clone, Debug)]
pub struct ManifestData<P> {
    pub manifest_url: GURL,
    pub dir: TextDirection,
    pub lang: Option<LanguageTag>,
    pub name: Option<String16>,
    pub short_name: Option<String16>,
    pub description: Option<String16>,
    pub id: GURL,
    pub has_custom_id: bool,
    pub start_url: GURL,
    pub has_valid_specified_start_url: bool,
    pub display: DisplayMode,
    pub display_override: Vec<DisplayOverride<P>>,
    pub orientation: ScreenOrientationLockType,
    pub icons: Vec<ImageResource>,
    pub screenshots: Vec<Screenshot>,
    pub shortcuts: Vec<ShortcutItem>,
    pub share_target: Option<ShareTarget>,
    pub file_handlers: Vec<FileHandler>,
    pub protocol_handlers: Vec<ProtocolHandler>,
    pub scope_extensions: Vec<ScopeExtension>,
    pub lock_screen: Option<LockScreen>,
    pub note_taking: Option<NoteTaking>,
    pub related_applications: Vec<RelatedApplication>,
    pub prefer_related_applications: bool,
    pub migrate_from: Vec<MigrateFrom>,
    pub migrate_to: Option<MigrateTo>,
    pub theme_color: Option<SkColor>,
    pub background_color: Option<SkColor>,
    pub gcm_sender_id: Option<String16>,
    pub scope: GURL,
    pub update_manifest_url: Option<GURL>,
    pub launch_handler: Option<LaunchHandler>,
    pub translations: BTreeMap<String16, TranslationItem>,
    pub dark_theme_color: Option<SkColor>,
    pub dark_background_color: Option<SkColor>,
    pub tab_strip: Option<TabStrip<P>>,
    pub version: Option<String16>,
    pub name_localized: Option<LocalizedTextMap>,
    pub short_name_localized: Option<LocalizedTextMap>,
    pub description_localized: Option<LocalizedTextMap>,
    pub icons_localized: Option<LocalizedIconsMap>,
    pub origin: Origin,
}

/// `blink::Manifest`: a web app manifest. The data is shared, as in the C++.
#[derive(Clone, Debug)]
pub struct Manifest<P> {
    data: Rc<ManifestData<P>>,
}

impl<P> Manifest<P> {
    /// Makes a manifest from its shared data. The C++ constructor is private,
    /// and it also sets the origin from the start URL. This one does not: the
    /// origin is kept as it is in the data. `ManifestBuilder::build` sets it
    /// before it calls this function.
    pub fn from_data(data: Rc<ManifestData<P>>) -> Self {
        Self { data }
    }

    /// The shared data, for the equality and the builder.
    pub(crate) fn data_rc(&self) -> &Rc<ManifestData<P>> {
        &self.data
    }

    /// `data()`: the data of the manifest.
    pub fn data(&self) -> &ManifestData<P> {
        &self.data
    }

    /// `GetOrigin()`.
    pub fn get_origin(&self) -> &Origin {
        &self.data().origin
    }

    /// `manifest_url()`.
    pub fn manifest_url(&self) -> &GURL {
        &self.data().manifest_url
    }

    /// `dir()`.
    pub fn dir(&self) -> TextDirection {
        self.data().dir
    }

    /// `lang()`.
    pub fn lang(&self) -> &Option<LanguageTag> {
        &self.data().lang
    }

    /// `name()`.
    pub fn name(&self) -> &Option<String16> {
        &self.data().name
    }

    /// `short_name()`.
    pub fn short_name(&self) -> &Option<String16> {
        &self.data().short_name
    }

    /// `description()`.
    pub fn description(&self) -> &Option<String16> {
        &self.data().description
    }

    /// `id()`.
    pub fn id(&self) -> &GURL {
        &self.data().id
    }

    /// `has_custom_id()`.
    pub fn has_custom_id(&self) -> bool {
        self.data().has_custom_id
    }

    /// `start_url()`.
    pub fn start_url(&self) -> &GURL {
        &self.data().start_url
    }

    /// `has_valid_specified_start_url()`.
    pub fn has_valid_specified_start_url(&self) -> bool {
        self.data().has_valid_specified_start_url
    }

    /// `display()`.
    pub fn display(&self) -> DisplayMode {
        self.data().display
    }

    /// `display_override()`.
    pub fn display_override(&self) -> &[DisplayOverride<P>] {
        &self.data().display_override
    }

    /// `orientation()`.
    pub fn orientation(&self) -> ScreenOrientationLockType {
        self.data().orientation
    }

    /// `icons()`.
    pub fn icons(&self) -> &[ImageResource] {
        &self.data().icons
    }

    /// `screenshots()`.
    pub fn screenshots(&self) -> &[Screenshot] {
        &self.data().screenshots
    }

    /// `shortcuts()`.
    pub fn shortcuts(&self) -> &[ShortcutItem] {
        &self.data().shortcuts
    }

    /// `share_target()`.
    pub fn share_target(&self) -> &Option<ShareTarget> {
        &self.data().share_target
    }

    /// `file_handlers()`.
    pub fn file_handlers(&self) -> &[FileHandler] {
        &self.data().file_handlers
    }

    /// `protocol_handlers()`.
    pub fn protocol_handlers(&self) -> &[ProtocolHandler] {
        &self.data().protocol_handlers
    }

    /// `scope_extensions()`.
    pub fn scope_extensions(&self) -> &[ScopeExtension] {
        &self.data().scope_extensions
    }

    /// `lock_screen()`.
    pub fn lock_screen(&self) -> &Option<LockScreen> {
        &self.data().lock_screen
    }

    /// `note_taking()`.
    pub fn note_taking(&self) -> &Option<NoteTaking> {
        &self.data().note_taking
    }

    /// `related_applications()`.
    pub fn related_applications(&self) -> &[RelatedApplication] {
        &self.data().related_applications
    }

    /// `prefer_related_applications()`.
    pub fn prefer_related_applications(&self) -> bool {
        self.data().prefer_related_applications
    }

    /// `migrate_from()`.
    pub fn migrate_from(&self) -> &[MigrateFrom] {
        &self.data().migrate_from
    }

    /// `migrate_to()`.
    pub fn migrate_to(&self) -> &Option<MigrateTo> {
        &self.data().migrate_to
    }

    /// `theme_color()`.
    pub fn theme_color(&self) -> Option<SkColor> {
        self.data().theme_color
    }

    /// `background_color()`.
    pub fn background_color(&self) -> Option<SkColor> {
        self.data().background_color
    }

    /// `gcm_sender_id()`.
    pub fn gcm_sender_id(&self) -> &Option<String16> {
        &self.data().gcm_sender_id
    }

    /// `scope()`.
    pub fn scope(&self) -> &GURL {
        &self.data().scope
    }

    /// `update_manifest_url()`.
    pub fn update_manifest_url(&self) -> &Option<GURL> {
        &self.data().update_manifest_url
    }

    /// `launch_handler()`.
    pub fn launch_handler(&self) -> &Option<LaunchHandler> {
        &self.data().launch_handler
    }

    /// `translations()`.
    pub fn translations(&self) -> &BTreeMap<String16, TranslationItem> {
        &self.data().translations
    }

    /// `dark_theme_color()`.
    pub fn dark_theme_color(&self) -> Option<SkColor> {
        self.data().dark_theme_color
    }

    /// `dark_background_color()`.
    pub fn dark_background_color(&self) -> Option<SkColor> {
        self.data().dark_background_color
    }

    /// `tab_strip()`.
    pub fn tab_strip(&self) -> &Option<TabStrip<P>> {
        &self.data().tab_strip
    }

    /// `version()`.
    pub fn version(&self) -> &Option<String16> {
        &self.data().version
    }

    /// `name_localized()`.
    pub fn name_localized(&self) -> &Option<LocalizedTextMap> {
        &self.data().name_localized
    }

    /// `short_name_localized()`.
    pub fn short_name_localized(&self) -> &Option<LocalizedTextMap> {
        &self.data().short_name_localized
    }

    /// `description_localized()`.
    pub fn description_localized(&self) -> &Option<LocalizedTextMap> {
        &self.data().description_localized
    }

    /// `icons_localized()`.
    pub fn icons_localized(&self) -> &Option<LocalizedIconsMap> {
        &self.data().icons_localized
    }
}

/// `Manifest::Builder`: builds a manifest while it holds the only reference to
/// its data.
#[derive(Debug)]
pub struct ManifestBuilder<P> {
    data: Rc<ManifestData<P>>,
}

impl<P> ManifestBuilder<P> {
    /// Makes a builder that owns `data`. The C++ constructor is private.
    pub fn from_data(data: Rc<ManifestData<P>>) -> Self {
        Self { data }
    }

    /// Gives the data to the manifest that `build` makes.
    pub(crate) fn into_data(self) -> Rc<ManifestData<P>> {
        self.data
    }

    /// `Builder::data()`.
    ///
    /// # Panics
    ///
    /// Panics when the data is shared, as the C++ `CHECK(data_->HasOneRef())`.
    pub fn data(&self) -> &ManifestData<P> {
        assert!(
            Rc::strong_count(&self.data) == 1,
            "ManifestBuilder: the data is shared"
        );
        &self.data
    }

    /// `Builder::data()` for a builder that is changed.
    ///
    /// # Panics
    ///
    /// Panics when the data is shared, as the C++ `CHECK(data_->HasOneRef())`.
    pub fn data_mut(&mut self) -> &mut ManifestData<P> {
        match Rc::get_mut(&mut self.data) {
            Some(data) => data,
            None => panic!("ManifestBuilder: the data is shared"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest_types::ImagePurpose;

    fn empty_data<P>() -> ManifestData<P> {
        ManifestData {
            manifest_url: GURL::default(),
            dir: TextDirection::Auto,
            lang: None,
            name: Some(vec![0x41, 0x42]),
            short_name: None,
            description: None,
            id: GURL::default(),
            has_custom_id: true,
            start_url: GURL::default(),
            has_valid_specified_start_url: false,
            display: DisplayMode::Standalone,
            display_override: Vec::new(),
            orientation: ScreenOrientationLockType::default(),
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
            theme_color: Some(0xff00_ff00),
            background_color: None,
            gcm_sender_id: None,
            scope: GURL::default(),
            update_manifest_url: None,
            launch_handler: None,
            translations: BTreeMap::new(),
            dark_theme_color: None,
            dark_background_color: None,
            tab_strip: None,
            version: None,
            name_localized: None,
            short_name_localized: None,
            description_localized: None,
            icons_localized: None,
            origin: Origin::new(),
        }
    }

    #[test]
    fn getters_read_the_data() {
        let manifest: Manifest<u8> = Manifest::from_data(Rc::new(empty_data()));
        assert_eq!(manifest.name(), &Some(vec![0x41, 0x42]));
        assert!(manifest.has_custom_id());
        assert_eq!(manifest.display(), DisplayMode::Standalone);
        assert_eq!(manifest.theme_color(), Some(0xff00_ff00));
        assert_eq!(manifest.background_color(), None);
        assert!(manifest.icons().is_empty());
        assert_eq!(manifest.dir(), TextDirection::Auto);
    }

    #[test]
    fn builder_changes_only_an_unshared_manifest() {
        let mut builder: ManifestBuilder<u8> = ManifestBuilder::from_data(Rc::new(empty_data()));
        builder.data_mut().prefer_related_applications = true;
        assert!(builder.data().prefer_related_applications);
    }

    #[test]
    #[should_panic]
    fn builder_panics_when_the_data_is_shared() {
        let shared = Rc::new(empty_data::<u8>());
        let _other = Rc::clone(&shared);
        let builder: ManifestBuilder<u8> = ManifestBuilder::from_data(shared);
        let _ = builder.data();
    }

    #[test]
    fn display_override_returns_its_mode_and_patterns() {
        let overridden: DisplayOverride<u8> = DisplayOverride::new(DisplayMode::Tabbed, Vec::new());
        assert_eq!(overridden.display(), DisplayMode::Tabbed);
        assert!(overridden.url_patterns().is_empty());
    }

    #[test]
    fn image_purpose_values_follow_the_mojom_order() {
        assert_eq!(ImagePurpose::Maskable as i32, 2);
        assert_eq!(LaunchHandler::new(None).client_mode, None);
    }
}
