// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the functions of `third_party/blink/common/manifest/manifest.cc`
//! that are not data accessors: the equality of the manifest and of its
//! nested types, `CreateDefault`, `GetDefaultScope`, the `Builder`, the
//! `LaunchHandler` and `DisplayOverride` functions, and `ValidateInvariants`
//! of `manifest_invariants.cc`.
//!
//! The C++ code calls the URL functions (`GURL` parsing, `url::Origin`), the
//! public suffix list, and some blink helpers that are not in the source tree.
//! Each is a parameter: the URL functions are generic over [`UrlFunctions`],
//! the suffix list is [`ManifestHelpers::suffix_set`], and the helpers are
//! methods of [`ManifestHelpers`].

use std::rc::Rc;

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_parse_s1::url_parse::{count_characters_before, extract_file_name};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::{is_same_origin_with, Origin};

use crate::manifest::*;
use crate::manifest_invariants::ManifestInvariantError;
use crate::manifest_types::{
    DisplayMode, LanguageTag, LaunchHandlerClientMode, SkColor, String16, TextDirection,
};
use crate::safe_url_pattern::SafeUrlPattern;
use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
use std::collections::BTreeMap;

/// The security level of a custom protocol handler scheme, which the blink
/// `ProtocolHandlerSecurityLevel` enum gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolHandlerSecurityLevel {
    /// The scheme must be in the list of allowed custom schemes.
    Strict,
    /// The scheme may also be one of the schemes of isolated apps.
    IsolatedAppFeatures,
}

/// The blink helpers that `manifest.cc` and `manifest_invariants.cc` call and
/// that are not in the source tree, plus the public suffix list.
///
/// A caller supplies them. The tests use a fake that follows the rules of the
/// C++ helpers that the tests exercise.
pub trait ManifestHelpers {
    /// The public suffix list, as `net::SchemefulSite` needs it.
    fn suffix_set(&self) -> &dyn SuffixSet;

    /// `blink::IsValidFileHandlerMimeType`.
    fn is_valid_file_handler_mime_type(&self, mime_type: &str) -> bool;

    /// `blink::IsValidCustomHandlerScheme`.
    fn is_valid_custom_handler_scheme(
        &self,
        scheme: &str,
        security_level: ProtocolHandlerSecurityLevel,
    ) -> bool;

    /// `blink::CommonSchemeRegistry::IsIsolatedAppScheme`.
    fn is_isolated_app_scheme(&self, scheme: &[u8]) -> bool;

    /// `base::i18n::ContainsUnicodeControlOrFormat`.
    fn contains_unicode_control_or_format(&self, text: &[u16]) -> bool;

    /// `blink::IsValidManifestDisplayMode`.
    fn is_valid_manifest_display_mode(&self, display_mode: DisplayMode) -> bool;
}

impl Default for LaunchHandler {
    /// `LaunchHandler()`: no client mode is given.
    fn default() -> Self {
        Self::new(None)
    }
}

impl PartialEq for LaunchHandler {
    /// `LaunchHandler::operator==`: compares the parsed client modes, so that an
    /// omitted mode equals `auto`.
    fn eq(&self, other: &Self) -> bool {
        self.parsed_client_mode() == other.parsed_client_mode()
    }
}

impl Eq for LaunchHandler {}

impl LaunchHandler {
    /// `LaunchHandler::parsed_client_mode()`: the client mode, or `auto` when
    /// none is given.
    pub fn parsed_client_mode(&self) -> LaunchHandlerClientMode {
        self.client_mode.unwrap_or_default()
    }

    /// `LaunchHandler::client_mode_valid_and_specified()`.
    pub fn client_mode_valid_and_specified(&self) -> bool {
        self.client_mode.is_some()
    }

    /// `LaunchHandler::TargetsExistingClients()`.
    pub fn targets_existing_clients(&self) -> bool {
        match self.parsed_client_mode() {
            LaunchHandlerClientMode::Auto | LaunchHandlerClientMode::NavigateNew => false,
            LaunchHandlerClientMode::NavigateExisting | LaunchHandlerClientMode::FocusExisting => {
                true
            }
        }
    }

    /// `LaunchHandler::NeverNavigateExistingClients()`.
    pub fn never_navigate_existing_clients(&self) -> bool {
        match self.parsed_client_mode() {
            LaunchHandlerClientMode::Auto
            | LaunchHandlerClientMode::NavigateNew
            | LaunchHandlerClientMode::NavigateExisting => false,
            LaunchHandlerClientMode::FocusExisting => true,
        }
    }
}

impl PartialEq for ImageResource {
    /// `Manifest::ImageResource::operator==`: compares the source, the type and
    /// the sizes, and not the purpose.
    fn eq(&self, other: &Self) -> bool {
        self.src == other.src && self.type_ == other.type_ && self.sizes == other.sizes
    }
}

impl<P> DisplayOverride<P> {
    /// `DisplayOverride::Create(display_mode)`.
    ///
    /// # Panics
    ///
    /// Panics when the display mode is not valid, as the C++ `CHECK` does.
    pub fn create(display_mode: DisplayMode, helpers: &dyn ManifestHelpers) -> Self {
        Self::create_checked(display_mode, Vec::new(), helpers)
    }

    /// `DisplayOverride::CreateUnframed(url_patterns)`.
    ///
    /// # Panics
    ///
    /// Panics when the unframed mode is not valid, as the C++ `CHECK` does.
    pub fn create_unframed(
        url_patterns: Vec<SafeUrlPattern<P>>,
        helpers: &dyn ManifestHelpers,
    ) -> Self {
        Self::create_checked(DisplayMode::Unframed, url_patterns, helpers)
    }

    /// The constructor of the C++ class, with its two `CHECK`s.
    ///
    /// # Panics
    ///
    /// Panics when the display mode is not valid, or when URL patterns are
    /// given for a mode other than `unframed`.
    fn create_checked(
        display_mode: DisplayMode,
        url_patterns: Vec<SafeUrlPattern<P>>,
        helpers: &dyn ManifestHelpers,
    ) -> Self {
        assert!(
            helpers.is_valid_manifest_display_mode(display_mode),
            "DisplayOverride: the display mode is not valid"
        );
        assert!(
            url_patterns.is_empty() || display_mode == DisplayMode::Unframed,
            "url_patterns is not allowed in display modes other than 'unframed'"
        );
        DisplayOverride::new(display_mode, url_patterns)
    }
}

impl<P: PartialEq> PartialEq for Manifest<P> {
    /// `Manifest::operator==`. The origin is not compared, since it is derived
    /// from the start URL. The comparison of the same data is `true`.
    fn eq(&self, other: &Self) -> bool {
        if Rc::ptr_eq(self.data_rc(), other.data_rc()) {
            return true;
        }
        let (lhs, rhs) = (self.data(), other.data());
        lhs.id == rhs.id
            && lhs.start_url == rhs.start_url
            && lhs.scope == rhs.scope
            && lhs.display == rhs.display
            && lhs.display_override == rhs.display_override
            && lhs.manifest_url == rhs.manifest_url
            && lhs.dir == rhs.dir
            && lhs.lang == rhs.lang
            && lhs.name == rhs.name
            && lhs.short_name == rhs.short_name
            && lhs.description == rhs.description
            && lhs.has_custom_id == rhs.has_custom_id
            && lhs.has_valid_specified_start_url == rhs.has_valid_specified_start_url
            && lhs.orientation == rhs.orientation
            && lhs.icons == rhs.icons
            && lhs.screenshots == rhs.screenshots
            && lhs.shortcuts == rhs.shortcuts
            && lhs.share_target == rhs.share_target
            && lhs.file_handlers == rhs.file_handlers
            && lhs.protocol_handlers == rhs.protocol_handlers
            && lhs.scope_extensions == rhs.scope_extensions
            && lhs.lock_screen == rhs.lock_screen
            && lhs.note_taking == rhs.note_taking
            && lhs.related_applications == rhs.related_applications
            && lhs.prefer_related_applications == rhs.prefer_related_applications
            && lhs.migrate_from == rhs.migrate_from
            && lhs.migrate_to == rhs.migrate_to
            && lhs.theme_color == rhs.theme_color
            && lhs.background_color == rhs.background_color
            && lhs.gcm_sender_id == rhs.gcm_sender_id
            && lhs.update_manifest_url == rhs.update_manifest_url
            && lhs.launch_handler == rhs.launch_handler
            && lhs.translations == rhs.translations
            && lhs.dark_theme_color == rhs.dark_theme_color
            && lhs.dark_background_color == rhs.dark_background_color
            && lhs.tab_strip == rhs.tab_strip
            && lhs.version == rhs.version
            && lhs.name_localized == rhs.name_localized
            && lhs.short_name_localized == rhs.short_name_localized
            && lhs.description_localized == rhs.description_localized
            && lhs.icons_localized == rhs.icons_localized
    }
}

impl<P> Default for ManifestData<P> {
    /// `Manifest::Data()`, with the default member values of the C++ struct.
    fn default() -> Self {
        Self {
            manifest_url: GURL::default(),
            dir: TextDirection::Auto,
            lang: None,
            name: None,
            short_name: None,
            description: None,
            id: GURL::default(),
            has_custom_id: false,
            start_url: GURL::default(),
            has_valid_specified_start_url: false,
            display: DisplayMode::Undefined,
            display_override: Vec::new(),
            orientation: Default::default(),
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
            scope: GURL::default(),
            update_manifest_url: None,
            launch_handler: None,
            translations: Default::default(),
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
}

/// `Manifest::GetDefaultScope`: the document URL up to its last path segment,
/// without the query and the fragment, or the empty URL when the URL is not
/// valid.
pub fn get_default_scope<D: UrlFunctions>(deps: &D, document_url: &GURL) -> GURL {
    if !document_url.is_valid() {
        return GURL::default();
    }
    let spec = document_url.possibly_invalid_spec();
    let parsed = document_url.parsed_for_possibly_invalid_spec();
    let end_pos = if parsed.path.is_valid() {
        let filename = extract_file_name(spec, &parsed.path);
        filename.begin
    } else {
        count_characters_before(parsed, url_parse_s1::url_parse::ComponentType::Path, false)
    };
    let end = usize::try_from(end_pos).unwrap_or(0).min(spec.len());
    GURL::from_bytes(deps, &spec[..end])
}

impl<P: Clone> Manifest<P> {
    /// `Manifest::ToBuilder()`: a builder with a copy of the data.
    pub fn to_builder(&self) -> ManifestBuilder<P> {
        ManifestBuilder::from_data(Rc::new(self.data().clone()))
    }
}

impl<P> Manifest<P> {
    /// `Manifest::ValidateInvariants()`: the first violation of the invariants
    /// of the manifest, or `None`.
    pub fn validate_invariants<D: UrlFunctions, H: ManifestHelpers>(
        &self,
        deps: &D,
        helpers: &H,
    ) -> Option<ManifestInvariantError> {
        use ManifestInvariantError as E;
        // `start_url`, `id`, and `scope` must be valid.
        if !self.start_url().is_valid() {
            return Some(E::StartUrlInvalid);
        }
        if !self.id().is_valid() {
            return Some(E::IdInvalid);
        }
        if !self.scope().is_valid() {
            return Some(E::ScopeInvalid);
        }
        // Origin of `start_url` must be non-opaque.
        let origin = self.get_origin();
        if origin.opaque() {
            return Some(E::OriginOpaque);
        }
        // `id` and `scope` must be same-origin with `start_url`.
        if !origin.is_same_origin_with_url(deps, self.id()) {
            return Some(E::IdCrossOrigin);
        }
        if !origin.is_same_origin_with_url(deps, self.scope()) {
            return Some(E::ScopeCrossOrigin);
        }
        // `share_target.action` must be same-origin with `start_url`.
        if let Some(share_target) = self.share_target() {
            if !origin.is_same_origin_with_url(deps, &share_target.action) {
                return Some(E::ShareTargetActionCrossOrigin);
            }
        }
        // File handlers validation.
        for file_handler in self.file_handlers() {
            if !origin.is_same_origin_with_url(deps, &file_handler.action) {
                return Some(E::FileHandlerActionCrossOrigin);
            }
            for (mime_type, extensions) in &file_handler.accept {
                let mime_type = String::from_utf16_lossy(mime_type);
                if !helpers.is_valid_file_handler_mime_type(&mime_type) {
                    return Some(E::FileHandlerInvalidMimeType);
                }
                if extensions.is_empty() {
                    return Some(E::FileHandlerEmptyExtensionList);
                }
                for extension in extensions {
                    if extension.first() != Some(&u16::from(b'.')) || extension.len() <= 1 {
                        return Some(E::FileHandlerInvalidExtension);
                    }
                    if helpers.contains_unicode_control_or_format(extension) {
                        return Some(E::FileHandlerExtensionContainsControlOrFormat);
                    }
                }
            }
        }
        // Protocol handlers validation.
        if !self.protocol_handlers().is_empty() {
            let is_isolated_app = helpers.is_isolated_app_scheme(origin.scheme());
            let security_level = if is_isolated_app {
                ProtocolHandlerSecurityLevel::IsolatedAppFeatures
            } else {
                ProtocolHandlerSecurityLevel::Strict
            };
            for protocol_handler in self.protocol_handlers() {
                if !origin.is_same_origin_with_url(deps, &protocol_handler.url) {
                    return Some(E::ProtocolHandlerUrlCrossOrigin);
                }
                let protocol = String::from_utf16_lossy(&protocol_handler.protocol);
                if !helpers.is_valid_custom_handler_scheme(&protocol, security_level) {
                    return Some(E::ProtocolHandlerInvalidScheme);
                }
            }
        }
        // Note taking validation (if new_note_url is valid, must be same-origin).
        if let Some(note_taking) = self.note_taking() {
            if note_taking.new_note_url.is_valid()
                && !origin.is_same_origin_with_url(deps, &note_taking.new_note_url)
            {
                return Some(E::NoteTakingUrlCrossOrigin);
            }
        }
        // Lock screen validation (if start_url is valid, must be same-origin).
        if let Some(lock_screen) = self.lock_screen() {
            if lock_screen.start_url.is_valid()
                && !origin.is_same_origin_with_url(deps, &lock_screen.start_url)
            {
                return Some(E::LockScreenStartUrlCrossOrigin);
            }
        }
        // migrate-from and migrate-to validation.
        if !self.migrate_from().is_empty() || self.migrate_to().is_some() {
            let site = SchemefulSite::from_origin(deps, helpers.suffix_set(), origin);
            for migrate_from_item in self.migrate_from() {
                if !migrate_from_item.id.is_valid() {
                    return Some(E::MigrateFromIdInvalid);
                }
                if !site.is_same_site_with_url(deps, helpers.suffix_set(), &migrate_from_item.id) {
                    return Some(E::MigrateFromIdCrossSite);
                }
                if let Some(install_url) = &migrate_from_item.install_url {
                    if !install_url.is_valid() {
                        return Some(E::MigrateFromInstallUrlInvalid);
                    }
                    if !site.is_same_site_with_url(deps, helpers.suffix_set(), install_url) {
                        return Some(E::MigrateFromInstallUrlCrossSite);
                    }
                    if !is_same_origin_with(deps, &migrate_from_item.id, install_url) {
                        return Some(E::MigrateFromInstallUrlCrossOriginWithId);
                    }
                }
            }
            if let Some(migrate_to) = self.migrate_to() {
                if !migrate_to.id.is_valid() {
                    return Some(E::MigrateToIdInvalid);
                }
                if !site.is_same_site_with_url(deps, helpers.suffix_set(), &migrate_to.id) {
                    return Some(E::MigrateToIdCrossSite);
                }
                if !migrate_to.install_url.is_valid() {
                    return Some(E::MigrateToInstallUrlInvalid);
                }
                if !site.is_same_site_with_url(deps, helpers.suffix_set(), &migrate_to.install_url)
                {
                    return Some(E::MigrateToInstallUrlCrossSite);
                }
                if !is_same_origin_with(deps, &migrate_to.id, &migrate_to.install_url) {
                    return Some(E::MigrateToInstallUrlCrossOriginWithId);
                }
            }
        }
        // Shortcuts validation.
        if !self.shortcuts().is_empty() {
            let scope_path = self.scope().path();
            for shortcut in self.shortcuts() {
                if !shortcut.url.is_valid() {
                    return Some(E::ShortcutUrlInvalid);
                }
                if !(origin.is_same_origin_with_url(deps, &shortcut.url)
                    && shortcut.url.path().starts_with(scope_path))
                {
                    return Some(E::ShortcutUrlOutOfScope);
                }
            }
        }
        // Scope extensions validation.
        for scope_extension in self.scope_extensions() {
            if scope_extension.origin.opaque() {
                return Some(E::ScopeExtensionOriginOpaque);
            }
            if scope_extension.origin.scheme() != b"https" {
                return Some(E::ScopeExtensionSchemeNotHttps);
            }
        }
        // Icons validation.
        for icon in self.icons() {
            if !icon.src.is_valid() {
                return Some(E::IconSrcInvalid);
            }
            if !icon.src.scheme_is_http_or_https()
                && !icon.src.scheme_is(b"data")
                && !icon.src.scheme_is(origin.scheme())
            {
                return Some(E::IconSrcInvalidScheme);
            }
        }
        // `display` may be `kUndefined` (omitted) or a valid manifest display mode,
        // not CSS-only modes such as `kPictureInPicture`.
        if self.display() != DisplayMode::Undefined
            && !helpers.is_valid_manifest_display_mode(self.display())
        {
            return Some(E::DisplayModeInvalid);
        }
        None
    }
}

impl<P> ManifestBuilder<P> {
    /// `Builder(GURL start_url, GURL id, GURL scope)`.
    pub fn new(start_url: GURL, id: GURL, scope: GURL) -> Self {
        let data = ManifestData {
            id,
            start_url,
            scope,
            ..Default::default()
        };
        Self::from_data(Rc::new(data))
    }

    /// `Builder(GURL start_url)`: the id is the start URL without its fragment,
    /// and the scope is the default scope of the start URL.
    pub fn from_start_url<D: UrlFunctions>(deps: &D, start_url: GURL) -> Self {
        let id = start_url.get_without_ref(deps);
        let scope = get_default_scope(deps, &start_url);
        let data = ManifestData {
            id,
            start_url,
            scope,
            ..Default::default()
        };
        Self::from_data(Rc::new(data))
    }

    /// `Builder::Build()`: the manifest, or the first invariant violation.
    /// The origin is made from the start URL, as the `Manifest` constructor
    /// does, and the data moves into the manifest.
    ///
    /// # Panics
    ///
    /// Panics when the data is shared, as the C++ `CHECK` does.
    pub fn build<D: UrlFunctions, H: ManifestHelpers>(
        mut self,
        deps: &D,
        helpers: &H,
    ) -> Result<Manifest<P>, ManifestInvariantError> {
        let origin = Origin::create(deps, &self.data().start_url);
        self.data_mut().origin = origin;
        let manifest = Manifest::from_data(self.into_data());
        match manifest.validate_invariants(deps, helpers) {
            Some(error) => Err(error),
            None => Ok(manifest),
        }
    }

    /// `Builder::BuildChecked()`.
    ///
    /// # Panics
    ///
    /// Panics when an invariant is violated, as the C++ `CHECK` does.
    pub fn build_checked<D: UrlFunctions, H: ManifestHelpers>(
        self,
        deps: &D,
        helpers: &H,
    ) -> Manifest<P> {
        match self.build(deps, helpers) {
            Ok(manifest) => manifest,
            Err(error) => panic!(
                "Manifest invariants violated: {}",
                crate::manifest_invariants::manifest_invariant_error_to_string(error)
            ),
        }
    }

    /// `Manifest::CreateDefault(document_url)`: the manifest of a document that
    /// has no manifest file, or `None` for an invalid, `about:` or opaque URL.
    pub fn create_default<D: UrlFunctions, H: ManifestHelpers>(
        deps: &D,
        helpers: &H,
        document_url: &GURL,
    ) -> Option<Manifest<P>> {
        if !document_url.is_valid() || document_url.scheme_is(b"about") {
            return None;
        }
        let origin = Origin::create(deps, document_url);
        if origin.opaque() {
            return None;
        }
        let start_url = document_url.clone();
        let id = document_url.get_without_ref(deps);
        let scope = get_default_scope(deps, document_url);
        Self::new(start_url, id, scope).build(deps, helpers).ok()
    }
}

/// The setters of `Manifest::Builder`. Each one replaces a field of the data and
/// returns the builder, as the C++ setters return `Builder&`.
impl<P> ManifestBuilder<P> {
    /// `Builder::SetManifestUrl`.
    pub fn set_manifest_url(&mut self, manifest_url: GURL) -> &mut Self {
        self.data_mut().manifest_url = manifest_url;
        self
    }

    /// `Builder::SetDir`.
    pub fn set_dir(&mut self, dir: TextDirection) -> &mut Self {
        self.data_mut().dir = dir;
        self
    }

    /// `Builder::SetLang`.
    pub fn set_lang(&mut self, lang: Option<LanguageTag>) -> &mut Self {
        self.data_mut().lang = lang;
        self
    }

    /// `Builder::SetName`.
    pub fn set_name(&mut self, name: Option<String16>) -> &mut Self {
        self.data_mut().name = name;
        self
    }

    /// `Builder::SetShortName`.
    pub fn set_short_name(&mut self, short_name: Option<String16>) -> &mut Self {
        self.data_mut().short_name = short_name;
        self
    }

    /// `Builder::SetDescription`.
    pub fn set_description(&mut self, description: Option<String16>) -> &mut Self {
        self.data_mut().description = description;
        self
    }

    /// `Builder::SetId`.
    pub fn set_id(&mut self, id: GURL) -> &mut Self {
        self.data_mut().id = id;
        self
    }

    /// `Builder::SetHasCustomId`.
    pub fn set_has_custom_id(&mut self, has_custom_id: bool) -> &mut Self {
        self.data_mut().has_custom_id = has_custom_id;
        self
    }

    /// `Builder::SetStartUrl`.
    pub fn set_start_url(&mut self, start_url: GURL) -> &mut Self {
        self.data_mut().start_url = start_url;
        self
    }

    /// `Builder::SetHasValidSpecifiedStartUrl`.
    pub fn set_has_valid_specified_start_url(
        &mut self,
        has_valid_specified_start_url: bool,
    ) -> &mut Self {
        self.data_mut().has_valid_specified_start_url = has_valid_specified_start_url;
        self
    }

    /// `Builder::SetDisplay`.
    pub fn set_display(&mut self, display: DisplayMode) -> &mut Self {
        self.data_mut().display = display;
        self
    }

    /// `Builder::SetDisplayOverride`.
    pub fn set_display_override(&mut self, display_override: Vec<DisplayOverride<P>>) -> &mut Self {
        self.data_mut().display_override = display_override;
        self
    }

    /// `Builder::SetOrientation`.
    pub fn set_orientation(&mut self, orientation: ScreenOrientationLockType) -> &mut Self {
        self.data_mut().orientation = orientation;
        self
    }

    /// `Builder::SetIcons`.
    pub fn set_icons(&mut self, icons: Vec<ImageResource>) -> &mut Self {
        self.data_mut().icons = icons;
        self
    }

    /// `Builder::SetScreenshots`.
    pub fn set_screenshots(&mut self, screenshots: Vec<Screenshot>) -> &mut Self {
        self.data_mut().screenshots = screenshots;
        self
    }

    /// `Builder::SetShortcuts`.
    pub fn set_shortcuts(&mut self, shortcuts: Vec<ShortcutItem>) -> &mut Self {
        self.data_mut().shortcuts = shortcuts;
        self
    }

    /// `Builder::SetShareTarget`.
    pub fn set_share_target(&mut self, share_target: Option<ShareTarget>) -> &mut Self {
        self.data_mut().share_target = share_target;
        self
    }

    /// `Builder::SetFileHandlers`.
    pub fn set_file_handlers(&mut self, file_handlers: Vec<FileHandler>) -> &mut Self {
        self.data_mut().file_handlers = file_handlers;
        self
    }

    /// `Builder::SetProtocolHandlers`.
    pub fn set_protocol_handlers(&mut self, protocol_handlers: Vec<ProtocolHandler>) -> &mut Self {
        self.data_mut().protocol_handlers = protocol_handlers;
        self
    }

    /// `Builder::SetScopeExtensions`.
    pub fn set_scope_extensions(&mut self, scope_extensions: Vec<ScopeExtension>) -> &mut Self {
        self.data_mut().scope_extensions = scope_extensions;
        self
    }

    /// `Builder::SetLockScreen`.
    pub fn set_lock_screen(&mut self, lock_screen: Option<LockScreen>) -> &mut Self {
        self.data_mut().lock_screen = lock_screen;
        self
    }

    /// `Builder::SetNoteTaking`.
    pub fn set_note_taking(&mut self, note_taking: Option<NoteTaking>) -> &mut Self {
        self.data_mut().note_taking = note_taking;
        self
    }

    /// `Builder::SetRelatedApplications`.
    pub fn set_related_applications(
        &mut self,
        related_applications: Vec<RelatedApplication>,
    ) -> &mut Self {
        self.data_mut().related_applications = related_applications;
        self
    }

    /// `Builder::SetPreferRelatedApplications`.
    pub fn set_prefer_related_applications(
        &mut self,
        prefer_related_applications: bool,
    ) -> &mut Self {
        self.data_mut().prefer_related_applications = prefer_related_applications;
        self
    }

    /// `Builder::SetMigrateFrom`.
    pub fn set_migrate_from(&mut self, migrate_from: Vec<MigrateFrom>) -> &mut Self {
        self.data_mut().migrate_from = migrate_from;
        self
    }

    /// `Builder::SetMigrateTo`.
    pub fn set_migrate_to(&mut self, migrate_to: Option<MigrateTo>) -> &mut Self {
        self.data_mut().migrate_to = migrate_to;
        self
    }

    /// `Builder::SetThemeColor`.
    pub fn set_theme_color(&mut self, theme_color: Option<SkColor>) -> &mut Self {
        self.data_mut().theme_color = theme_color;
        self
    }

    /// `Builder::SetBackgroundColor`.
    pub fn set_background_color(&mut self, background_color: Option<SkColor>) -> &mut Self {
        self.data_mut().background_color = background_color;
        self
    }

    /// `Builder::SetGcmSenderId`.
    pub fn set_gcm_sender_id(&mut self, gcm_sender_id: Option<String16>) -> &mut Self {
        self.data_mut().gcm_sender_id = gcm_sender_id;
        self
    }

    /// `Builder::SetScope`.
    pub fn set_scope(&mut self, scope: GURL) -> &mut Self {
        self.data_mut().scope = scope;
        self
    }

    /// `Builder::SetUpdateManifestUrl`.
    pub fn set_update_manifest_url(&mut self, update_manifest_url: Option<GURL>) -> &mut Self {
        self.data_mut().update_manifest_url = update_manifest_url;
        self
    }

    /// `Builder::SetLaunchHandler`.
    pub fn set_launch_handler(&mut self, launch_handler: Option<LaunchHandler>) -> &mut Self {
        self.data_mut().launch_handler = launch_handler;
        self
    }

    /// `Builder::SetTranslations`.
    pub fn set_translations(
        &mut self,
        translations: BTreeMap<String16, TranslationItem>,
    ) -> &mut Self {
        self.data_mut().translations = translations;
        self
    }

    /// `Builder::SetDarkThemeColor`.
    pub fn set_dark_theme_color(&mut self, dark_theme_color: Option<SkColor>) -> &mut Self {
        self.data_mut().dark_theme_color = dark_theme_color;
        self
    }

    /// `Builder::SetDarkBackgroundColor`.
    pub fn set_dark_background_color(
        &mut self,
        dark_background_color: Option<SkColor>,
    ) -> &mut Self {
        self.data_mut().dark_background_color = dark_background_color;
        self
    }

    /// `Builder::SetTabStrip`.
    pub fn set_tab_strip(&mut self, tab_strip: Option<TabStrip<P>>) -> &mut Self {
        self.data_mut().tab_strip = tab_strip;
        self
    }

    /// `Builder::SetVersion`.
    pub fn set_version(&mut self, version: Option<String16>) -> &mut Self {
        self.data_mut().version = version;
        self
    }

    /// `Builder::SetNameLocalized`.
    pub fn set_name_localized(&mut self, name_localized: Option<LocalizedTextMap>) -> &mut Self {
        self.data_mut().name_localized = name_localized;
        self
    }

    /// `Builder::SetShortNameLocalized`.
    pub fn set_short_name_localized(
        &mut self,
        short_name_localized: Option<LocalizedTextMap>,
    ) -> &mut Self {
        self.data_mut().short_name_localized = short_name_localized;
        self
    }

    /// `Builder::SetDescriptionLocalized`.
    pub fn set_description_localized(
        &mut self,
        description_localized: Option<LocalizedTextMap>,
    ) -> &mut Self {
        self.data_mut().description_localized = description_localized;
        self
    }

    /// `Builder::SetIconsLocalized`.
    pub fn set_icons_localized(&mut self, icons_localized: Option<LocalizedIconsMap>) -> &mut Self {
        self.data_mut().icons_localized = icons_localized;
        self
    }
}

impl<P: Clone> Clone for ManifestBuilder<P> {
    /// `Builder(const Builder& other)`: the builder gets a copy of the data.
    fn clone(&self) -> Self {
        Self::from_data(Rc::new(self.data().clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::gurl;

    /// Helpers that accept any MIME type and any display mode, and have an
    /// empty public suffix list.
    struct FakeHelpers {
        rules: RuleList,
    }

    impl FakeHelpers {
        fn new() -> Self {
            Self {
                rules: RuleList::new(&[], &[]),
            }
        }
    }

    impl ManifestHelpers for FakeHelpers {
        fn suffix_set(&self) -> &dyn SuffixSet {
            &self.rules
        }

        fn is_valid_file_handler_mime_type(&self, mime_type: &str) -> bool {
            mime_type.contains('/')
        }

        fn is_valid_custom_handler_scheme(
            &self,
            scheme: &str,
            _security_level: ProtocolHandlerSecurityLevel,
        ) -> bool {
            !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric())
        }

        fn is_isolated_app_scheme(&self, scheme: &[u8]) -> bool {
            scheme == b"isolated-app"
        }

        fn contains_unicode_control_or_format(&self, _text: &[u16]) -> bool {
            false
        }

        fn is_valid_manifest_display_mode(&self, display_mode: DisplayMode) -> bool {
            display_mode != DisplayMode::Undefined
        }
    }

    fn builder(start_url: &str) -> ManifestBuilder<u8> {
        let deps = url_parse_s1::Url::default();
        ManifestBuilder::from_start_url(&deps, gurl(start_url))
    }

    #[test]
    fn launch_handler_compares_parsed_client_modes() {
        let omitted = LaunchHandler::new(None);
        let auto = LaunchHandler::new(Some(LaunchHandlerClientMode::Auto));
        let focus = LaunchHandler::new(Some(LaunchHandlerClientMode::FocusExisting));
        assert_eq!(omitted, auto);
        assert_ne!(omitted, focus);
        assert!(!omitted.client_mode_valid_and_specified());
        assert!(focus.never_navigate_existing_clients());
        assert!(focus.targets_existing_clients());
        assert!(!auto.targets_existing_clients());
    }

    #[test]
    fn image_resource_equality_ignores_the_purpose() {
        let a = ImageResource {
            src: gurl("https://a.test/i.png"),
            type_: Vec::new(),
            sizes: Vec::new(),
            purpose: Vec::new(),
        };
        let mut b = a.clone();
        b.purpose
            .push(crate::manifest_types::ImagePurpose::Maskable);
        assert!(a == b);
    }

    #[test]
    fn default_scope_drops_the_last_path_segment() {
        let deps = url_parse_s1::Url::default();
        let scope = get_default_scope(&deps, &gurl("https://a.test/dir/page.html?x=1#y"));
        assert_eq!(scope.spec(), b"https://a.test/dir/");
        assert!(get_default_scope(&deps, &GURL::default()).spec().is_empty());
    }

    #[test]
    fn builder_from_start_url_sets_id_and_scope() {
        let b = builder("https://a.test/app/start#frag");
        assert_eq!(b.data().id.spec(), b"https://a.test/app/start");
        assert_eq!(b.data().scope.spec(), b"https://a.test/app/");
    }

    #[test]
    fn build_sets_origin_and_accepts_valid_data() {
        let deps = url_parse_s1::Url::default();
        let manifest = builder("https://a.test/app/start")
            .build(&deps, &FakeHelpers::new())
            .expect("valid manifest");
        assert_eq!(
            manifest.get_origin().serialize(),
            b"https://a.test".to_vec()
        );
    }

    #[test]
    fn build_reports_the_first_invariant_violation() {
        let deps = url_parse_s1::Url::default();
        let result = ManifestBuilder::<u8>::new(
            GURL::default(),
            gurl("https://a.test/"),
            gurl("https://a.test/"),
        )
        .build(&deps, &FakeHelpers::new());
        assert_eq!(result.err(), Some(ManifestInvariantError::StartUrlInvalid));
    }

    #[test]
    fn build_rejects_a_cross_origin_id() {
        let deps = url_parse_s1::Url::default();
        let mut b = builder("https://a.test/app");
        b.data_mut().id = gurl("https://b.test/app");
        assert_eq!(
            b.build(&deps, &FakeHelpers::new()).err(),
            Some(ManifestInvariantError::IdCrossOrigin)
        );
    }

    #[test]
    fn create_default_is_none_for_about_blank() {
        let deps = url_parse_s1::Url::default();
        let helpers = FakeHelpers::new();
        assert!(
            ManifestBuilder::<u8>::create_default(&deps, &helpers, &gurl("about:blank")).is_none()
        );
        let default = ManifestBuilder::<u8>::create_default(
            &deps,
            &helpers,
            &gurl("https://a.test/dir/page.html"),
        )
        .expect("default manifest");
        assert_eq!(default.data().scope.spec(), b"https://a.test/dir/");
    }

    #[test]
    fn equality_ignores_the_cached_origin() {
        let deps = url_parse_s1::Url::default();
        let helpers = FakeHelpers::new();
        let a = builder("https://a.test/app")
            .build(&deps, &helpers)
            .expect("a");
        let mut data = a.data().clone();
        data.origin = Origin::new();
        let b = Manifest::from_data(Rc::new(data));
        assert!(a == b);
        let mut changed = a.to_builder();
        changed.data_mut().name = Some(vec![0x41]);
        let changed = changed.build(&deps, &helpers).expect("changed");
        assert!(a != changed);
    }
}
