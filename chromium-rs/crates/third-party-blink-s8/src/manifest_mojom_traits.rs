// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/manifest/manifest_mojom_traits.cc`: how a
//! `blink::Manifest` and its nested structs are read from their mojom form.
//!
//! The mojom structs of `manifest.mojom` have no generated code in
//! `chromium-mojom`. [`wire`] holds their fields, as the decoder gives them:
//! a nullable string is `Option<Vec<u16>>` (a `mojo_base.String16`), a
//! `map<string, T>` is a list of pairs, and a mojom `Url` is the
//! `chromium_mojom::url::mojom::url::Url` struct. Each `read_*` function is one
//! `StructTraits::Read` or `UnionTraits::Read` of the C++ file, with the same
//! checks in the same order.
//!
//! A read that fails returns [`DeserializationError`]. The C++ `MessageDispatchContext`
//! records the error, and the invariant violations carry their
//! [`ManifestInvariantError`] as the custom code.
//!
//! The C++ `ValidateInvariants()` takes no arguments. Here the URL functions,
//! the blink helpers, the IDNA library and the histogram recorder are passed in
//! through [`ReadContext`], since they are not in the source tree.
//!
//! Deviations from the C++:
//! - The C++ `TruncatedString16` rejects a string of more than 4 KiB (4096
//!   UTF-16 units). The same check is made by `truncated_string16`.
//! - `base::UTF16ToUTF8` replaces unpaired surrogates with U+FFFD, and
//!   `String::from_utf16_lossy` does the same.
//! - The `ManifestLocalizedTextObject` and `ManifestDataView` keys of the
//!   localized maps are read as the language tag text. The C++ typemap that
//!   turns the text into a `base::i18n::LanguageTag` is in the header, which
//!   is not part of this file.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use components_autofill_s18::origin_mojom_traits::{self as origin_traits, OriginData};
use third_party_api::icu::Idna;
use third_party_blink_s1::manifest::{
    DisplayOverride, FileFilter, FileHandler, HomeTab, HomeTabParams, LaunchHandler,
    LocalizedIconsMap, LocalizedTextMap, Manifest, ManifestData, ManifestLocalizedTextObject,
    MigrateFrom, MigrateTo, NewTabButtonParams, ScopeExtension, Screenshot, ShareTarget,
    ShareTargetParams, ShortcutItem, TabStrip, TranslationItem,
};
use third_party_blink_s1::manifest::{ImageResource, RelatedApplication};
use third_party_blink_s1::manifest_builder::ManifestHelpers;
use third_party_blink_s1::manifest_types::{DisplayMode, LanguageTag};
use third_party_blink_s1::safe_url_pattern::SafeUrlPattern;
use third_party_blink_s3::safe_url_pattern_mojom_traits::{
    self as url_pattern_traits, Part as PatternPart,
};
use third_party_blink_s6::manifest_util::is_valid_manifest_display_mode;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `url::kMaxURLChars`.
const MAX_URL_CHARS: usize = url_4::url_constants::MAX_URL_CHARS;

/// The histogram of the invariant violations of a manifest.
pub const INVARIANT_VIOLATION_HISTOGRAM: &str = "WebApp.Manifest.InvariantViolation";

/// `mojo::DeserializationError`. A read that fails may carry a custom code,
/// which the invariant checks set to the value of their
/// [`ManifestInvariantError`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeserializationError {
    custom_code: Option<i32>,
}

impl DeserializationError {
    /// `mojo::DeserializationError()`: no custom code.
    pub fn new() -> Self {
        Self { custom_code: None }
    }

    /// `mojo::DeserializationError::CustomCode(code)`.
    pub fn custom_code_of(code: i32) -> Self {
        Self {
            custom_code: Some(code),
        }
    }

    /// The custom code that the error carries, if any.
    pub fn custom_code(&self) -> Option<i32> {
        self.custom_code
    }
}

impl Default for DeserializationError {
    fn default() -> Self {
        Self::new()
    }
}

/// The reads of a manifest need these services, which the C++ gets from
/// globals and from the message dispatch.
pub struct ReadContext<'a, D: UrlFunctions, H: ManifestHelpers> {
    /// The URL functions that `ValidateInvariants` uses for origins and
    /// same-origin checks.
    pub deps: &'a D,
    /// The blink helpers that `ValidateInvariants` and `DisplayOverride` use.
    pub helpers: &'a H,
    /// The IDNA library that the origin traits use.
    pub idna: &'a dyn Idna,
    /// The histograms that the invariant check records.
    pub histograms: &'a Histograms,
}

/// The pattern type of the manifest: a part of a `SafeUrlPattern`.
pub type Pattern = PatternPart;

/// The mojom structs and unions of `manifest.mojom`, and of the other mojom
/// files that the manifest uses, as the decoder gives them.
pub mod wire {
    use chromium_base::token::UnguessableToken;
    use chromium_mojom::services::device::public::mojom::screen_orientation_lock_types::ScreenOrientationLockType;
    use chromium_mojom::url::mojom::url::Url as MojomUrl;
    use third_party_blink_s1::manifest_types::{
        DisplayMode, FileHandlerLaunchType, ImagePurpose, LaunchHandlerClientMode,
        ManifestMigrationBehavior, ScreenshotFormFactor, ShareTargetEnctype, ShareTargetMethod,
        TabStripMemberVisibility, TextDirection,
    };
    pub use third_party_blink_s3::safe_url_pattern_mojom_traits::wire::SafeUrlPattern;
    use ui_gfx_s1::geometry::size::Size;

    /// A nullable `mojo_base.mojom.String16`.
    pub type String16 = Option<Vec<u16>>;

    /// `blink::mojom::ManifestImageResource`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ImageResource {
        pub src: MojomUrl,
        pub type_: String16,
        pub sizes: Vec<Size>,
        pub purpose: Vec<ImagePurpose>,
    }

    /// `blink::mojom::ManifestLocalizedTextObject`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct LocalizedTextObject {
        pub value: String16,
        pub lang: String16,
        pub dir: Option<TextDirection>,
    }

    /// A `map<string, T>`: the pairs, in any order.
    pub type LocalizedTextMap = Vec<(String, LocalizedTextObject)>;

    /// A `map<string, array<ManifestImageResource>>`.
    pub type LocalizedIconsMap = Vec<(String, Vec<ImageResource>)>;

    /// `blink::mojom::ManifestShortcutItem`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ShortcutItem {
        pub name: String16,
        pub short_name: String16,
        pub description: String16,
        pub url: MojomUrl,
        pub icons: Vec<ImageResource>,
        pub icons_localized: Option<LocalizedIconsMap>,
        pub name_localized: Option<LocalizedTextMap>,
        pub short_name_localized: Option<LocalizedTextMap>,
        pub description_localized: Option<LocalizedTextMap>,
    }

    /// `blink::mojom::ManifestRelatedApplication`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct RelatedApplication {
        pub platform: String16,
        pub url: Option<MojomUrl>,
        pub id: String16,
    }

    /// `blink::mojom::ManifestFileFilter`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct FileFilter {
        pub name: String16,
        pub accept: Vec<Vec<u16>>,
    }

    /// `blink::mojom::ManifestShareTargetParams`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ShareTargetParams {
        pub text: String16,
        pub title: String16,
        pub url: String16,
        pub files: Vec<FileFilter>,
    }

    /// `blink::mojom::ManifestShareTarget`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ShareTarget {
        pub action: MojomUrl,
        pub method: ShareTargetMethod,
        pub enctype: ShareTargetEnctype,
        pub params: ShareTargetParams,
    }

    /// `blink::mojom::ManifestLaunchHandler`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct LaunchHandler {
        pub client_mode: Option<LaunchHandlerClientMode>,
    }

    /// `blink::mojom::ManifestTranslationItem`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct TranslationItem {
        pub name: String16,
        pub short_name: String16,
        pub description: String16,
    }

    /// `blink::mojom::HomeTabParams`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct HomeTabParams {
        pub icons: Vec<ImageResource>,
        pub scope_patterns: Vec<SafeUrlPattern>,
    }

    /// `blink::mojom::NewTabButtonParams`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct NewTabButtonParams {
        pub url: Option<MojomUrl>,
    }

    /// `blink::mojom::HomeTabUnion`.
    #[derive(Clone, Debug, PartialEq)]
    pub enum HomeTabUnion {
        Visibility(TabStripMemberVisibility),
        Params(HomeTabParams),
    }

    /// `blink::mojom::ManifestTabStrip`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct TabStrip {
        pub home_tab: HomeTabUnion,
        pub new_tab_button: NewTabButtonParams,
    }

    /// `blink::mojom::DisplayOverrideItem`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct DisplayOverrideItem {
        pub display: DisplayMode,
        pub url_patterns: Vec<SafeUrlPattern>,
    }

    /// `blink::mojom::ManifestScreenshot`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Screenshot {
        pub image: ImageResource,
        pub form_factor: ScreenshotFormFactor,
        pub label: Option<Vec<u16>>,
    }

    /// `blink::mojom::ManifestFileHandler`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct FileHandler {
        pub action: MojomUrl,
        pub name: Vec<u16>,
        pub accept: Vec<(Vec<u16>, Vec<Vec<u16>>)>,
        pub launch_type: FileHandlerLaunchType,
    }

    /// `blink::mojom::ManifestProtocolHandler`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ProtocolHandler {
        pub protocol: Vec<u16>,
        pub url: MojomUrl,
    }

    /// `url.mojom.Origin`: the fields that `origin_traits::read` reads.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Origin {
        pub scheme: Vec<u8>,
        pub host: Vec<u8>,
        pub port: u16,
        pub nonce_if_opaque: Option<UnguessableToken>,
    }

    /// `blink::mojom::ManifestScopeExtension`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ScopeExtension {
        pub origin: Origin,
        pub has_origin_wildcard: bool,
    }

    /// `blink::mojom::ManifestLockScreen`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct LockScreen {
        pub start_url: MojomUrl,
    }

    /// `blink::mojom::ManifestNoteTaking`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct NoteTaking {
        pub new_note_url: MojomUrl,
    }

    /// `blink::mojom::ManifestMigrateFrom`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct MigrateFrom {
        pub id: MojomUrl,
        pub install_url: Option<MojomUrl>,
        pub behavior: ManifestMigrationBehavior,
    }

    /// `blink::mojom::ManifestMigrateTo`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct MigrateTo {
        pub id: MojomUrl,
        pub install_url: MojomUrl,
    }

    /// `blink::mojom::Manifest`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Manifest {
        pub manifest_url: MojomUrl,
        pub dir: TextDirection,
        pub lang: Option<String>,
        pub name: String16,
        pub short_name: String16,
        pub description: String16,
        pub id: MojomUrl,
        pub has_custom_id: bool,
        pub start_url: MojomUrl,
        pub has_valid_specified_start_url: bool,
        pub display: DisplayMode,
        pub display_override: Vec<DisplayOverrideItem>,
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
        pub theme_color: Option<u32>,
        pub background_color: Option<u32>,
        pub gcm_sender_id: String16,
        pub scope: MojomUrl,
        pub update_manifest_url: Option<MojomUrl>,
        pub launch_handler: Option<LaunchHandler>,
        pub translations: Vec<(Vec<u16>, TranslationItem)>,
        pub dark_theme_color: Option<u32>,
        pub dark_background_color: Option<u32>,
        pub tab_strip: Option<TabStrip>,
        pub version: String16,
        pub name_localized: Option<LocalizedTextMap>,
        pub short_name_localized: Option<LocalizedTextMap>,
        pub description_localized: Option<LocalizedTextMap>,
        pub icons_localized: Option<LocalizedIconsMap>,
    }
}

/// `TruncatedString16` and its `StructTraits::Read`: a null string stays null,
/// and a string of more than 4 KiB fails the read.
fn truncated_string16(input: &wire::String16) -> Result<Option<Vec<u16>>, DeserializationError> {
    match input {
        None => Ok(None),
        Some(buffer) if buffer.len() > 4 * 1024 => Err(DeserializationError::new()),
        Some(buffer) => Ok(Some(buffer.clone())),
    }
}

/// A `std::u16string` field that is not truncated. A null string is empty.
fn plain_string16(input: &wire::String16) -> Vec<u16> {
    input.clone().unwrap_or_default()
}

/// `ConvertOptionalString16`: UTF-16 text to UTF-8, which replaces unpaired
/// surrogates.
fn convert_optional_string16(string: Option<Vec<u16>>) -> Option<String> {
    string.map(|units| String::from_utf16_lossy(&units))
}

/// `StructTraits<url::mojom::UrlDataView, GURL>::Read`. An empty string is the
/// empty GURL. Any other string must be valid and no longer than
/// `url::kMaxURLChars`, or the read fails.
fn read_url(url: &MojomUrl) -> Option<GURL> {
    if url.url.len() > MAX_URL_CHARS {
        return None;
    }
    let parsed = gurl(&url.url);
    if !url.url.is_empty() && (!parsed.is_valid() || parsed.spec().len() > MAX_URL_CHARS) {
        return None;
    }
    Some(parsed)
}

/// A mojom URL that is not nullable.
fn read_required_url(url: &MojomUrl) -> Result<GURL, DeserializationError> {
    read_url(url).ok_or_else(DeserializationError::new)
}

/// A nullable mojom URL.
fn read_optional_url(url: &Option<MojomUrl>) -> Result<Option<GURL>, DeserializationError> {
    match url {
        None => Ok(None),
        Some(url) => read_required_url(url).map(Some),
    }
}

/// `StructTraits<blink::mojom::ManifestImageResourceDataView, ...>::Read`.
pub fn read_image_resource(
    data: &wire::ImageResource,
) -> Result<ImageResource, DeserializationError> {
    let src = read_required_url(&data.src)?;
    if !src.is_valid() {
        return Err(DeserializationError::new());
    }
    let type_ = truncated_string16(&data.type_)?.ok_or_else(DeserializationError::new)?;
    Ok(ImageResource {
        src,
        type_,
        sizes: data.sizes.clone(),
        purpose: data.purpose.clone(),
    })
}

/// `StructTraits<blink::mojom::ManifestLocalizedTextObjectDataView, ...>::Read`.
pub fn read_localized_text_object(
    data: &wire::LocalizedTextObject,
) -> Result<ManifestLocalizedTextObject, DeserializationError> {
    Ok(ManifestLocalizedTextObject {
        value: plain_string16(&data.value),
        lang: data.lang.clone(),
        dir: data.dir,
    })
}

/// `StructTraits<blink::mojom::ManifestShortcutItemDataView, ...>::Read`.
pub fn read_shortcut_item(data: &wire::ShortcutItem) -> Result<ShortcutItem, DeserializationError> {
    let name = plain_string16(&data.name);
    let short_name = truncated_string16(&data.short_name)?;
    let description = truncated_string16(&data.description)?;
    let url = read_required_url(&data.url)?;
    let icons = data
        .icons
        .iter()
        .map(read_image_resource)
        .collect::<Result<Vec<_>, _>>()?;
    let icons_localized = read_icons_map(&data.icons_localized)?;
    let name_localized = read_text_map(&data.name_localized)?;
    let short_name_localized = read_text_map(&data.short_name_localized)?;
    let description_localized = read_text_map(&data.description_localized)?;
    Ok(ShortcutItem {
        name,
        short_name,
        description,
        url,
        icons,
        icons_localized,
        name_localized,
        short_name_localized,
        description_localized,
    })
}

/// A `map<LanguageTag, ManifestLocalizedTextObject>`, nullable.
fn read_text_map(
    map: &Option<wire::LocalizedTextMap>,
) -> Result<Option<LocalizedTextMap>, DeserializationError> {
    let Some(entries) = map else {
        return Ok(None);
    };
    let mut out = HashMap::new();
    for (key, value) in entries {
        out.insert(LanguageTag(key.clone()), read_localized_text_object(value)?);
    }
    Ok(Some(out))
}

/// A `map<LanguageTag, array<ManifestImageResource>>`, nullable.
fn read_icons_map(
    map: &Option<wire::LocalizedIconsMap>,
) -> Result<Option<LocalizedIconsMap>, DeserializationError> {
    let Some(entries) = map else {
        return Ok(None);
    };
    let mut out = HashMap::new();
    for (key, icons) in entries {
        let icons = icons
            .iter()
            .map(read_image_resource)
            .collect::<Result<Vec<_>, _>>()?;
        out.insert(LanguageTag(key.clone()), icons);
    }
    Ok(Some(out))
}

/// `StructTraits<blink::mojom::ManifestRelatedApplicationDataView, ...>::Read`.
pub fn read_related_application(
    data: &wire::RelatedApplication,
) -> Result<RelatedApplication, DeserializationError> {
    let platform = truncated_string16(&data.platform)?;
    let url = read_optional_url(&data.url)?.unwrap_or_default();
    let id = truncated_string16(&data.id)?;
    if url.is_empty() && id.is_none() {
        return Err(DeserializationError::new());
    }
    Ok(RelatedApplication { platform, url, id })
}

/// `StructTraits<blink::mojom::ManifestFileFilterDataView, ...>::Read`.
pub fn read_file_filter(data: &wire::FileFilter) -> Result<FileFilter, DeserializationError> {
    let name = truncated_string16(&data.name)?.ok_or_else(DeserializationError::new)?;
    Ok(FileFilter {
        name,
        accept: data.accept.clone(),
    })
}

/// `StructTraits<blink::mojom::ManifestShareTargetParamsDataView, ...>::Read`.
pub fn read_share_target_params(
    data: &wire::ShareTargetParams,
) -> Result<ShareTargetParams, DeserializationError> {
    let text = truncated_string16(&data.text)?;
    let title = truncated_string16(&data.title)?;
    let url = truncated_string16(&data.url)?;
    let files = data
        .files
        .iter()
        .map(read_file_filter)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ShareTargetParams {
        text,
        title,
        url,
        files,
    })
}

/// `StructTraits<blink::mojom::ManifestShareTargetDataView, ...>::Read`.
pub fn read_share_target(data: &wire::ShareTarget) -> Result<ShareTarget, DeserializationError> {
    let action = read_required_url(&data.action)?;
    let params = read_share_target_params(&data.params)?;
    Ok(ShareTarget {
        action,
        method: data.method,
        enctype: data.enctype,
        params,
    })
}

/// `StructTraits<blink::mojom::ManifestLaunchHandlerDataView, ...>::Read`.
pub fn read_launch_handler(
    data: &wire::LaunchHandler,
) -> Result<LaunchHandler, DeserializationError> {
    Ok(LaunchHandler::new(data.client_mode))
}

/// `StructTraits<blink::mojom::ManifestTranslationItemDataView, ...>::Read`.
pub fn read_translation_item(
    data: &wire::TranslationItem,
) -> Result<TranslationItem, DeserializationError> {
    let name = convert_optional_string16(truncated_string16(&data.name)?);
    let short_name = convert_optional_string16(truncated_string16(&data.short_name)?);
    let description = convert_optional_string16(truncated_string16(&data.description)?);
    Ok(TranslationItem {
        name,
        short_name,
        description,
    })
}

/// `StructTraits<blink::mojom::HomeTabParamsDataView, ...>::Read`.
pub fn read_home_tab_params(
    data: &wire::HomeTabParams,
) -> Result<HomeTabParams<Pattern>, DeserializationError> {
    let icons = data
        .icons
        .iter()
        .map(read_image_resource)
        .collect::<Result<Vec<_>, _>>()?;
    let scope_patterns = data
        .scope_patterns
        .iter()
        .map(read_safe_url_pattern)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(HomeTabParams {
        icons,
        scope_patterns,
    })
}

/// `StructTraits<blink::mojom::NewTabButtonParamsDataView, ...>::Read`.
pub fn read_new_tab_button_params(
    data: &wire::NewTabButtonParams,
) -> Result<NewTabButtonParams, DeserializationError> {
    Ok(NewTabButtonParams {
        url: read_optional_url(&data.url)?,
    })
}

/// `blink::SafeUrlPattern` from its mojom form, through the traits of
/// `third-party-blink-s3`.
pub fn read_safe_url_pattern(
    data: &wire::SafeUrlPattern,
) -> Result<SafeUrlPattern<Pattern>, DeserializationError> {
    let mut out = SafeUrlPattern::default();
    if url_pattern_traits::safe_url_pattern_read(data, &mut out) {
        Ok(out)
    } else {
        Err(DeserializationError::new())
    }
}

/// `UnionTraits<blink::mojom::HomeTabUnionDataView, ...>::Read`.
pub fn read_home_tab(data: &wire::HomeTabUnion) -> Result<HomeTab<Pattern>, DeserializationError> {
    match data {
        wire::HomeTabUnion::Visibility(visibility) => Ok(HomeTab::Visibility(*visibility)),
        wire::HomeTabUnion::Params(params) => read_home_tab_params(params).map(HomeTab::Params),
    }
}

/// `StructTraits<blink::mojom::ManifestTabStripDataView, ...>::Read`.
pub fn read_tab_strip(data: &wire::TabStrip) -> Result<TabStrip<Pattern>, DeserializationError> {
    let home_tab = read_home_tab(&data.home_tab)?;
    let new_tab_button = read_new_tab_button_params(&data.new_tab_button)?;
    Ok(TabStrip {
        home_tab,
        new_tab_button,
    })
}

/// `StructTraits<blink::mojom::DisplayOverrideItemDataView, ...>::Read`.
pub fn read_display_override<H: ManifestHelpers>(
    helpers: &H,
    data: &wire::DisplayOverrideItem,
) -> Result<DisplayOverride<Pattern>, DeserializationError> {
    let display_mode = data.display;
    if !is_valid_manifest_display_mode(display_mode) {
        return Err(DeserializationError::new());
    }
    let url_patterns = data
        .url_patterns
        .iter()
        .map(read_safe_url_pattern)
        .collect::<Result<Vec<_>, _>>()?;
    // `url_patterns` are only allowed in `kUnframed` display mode.
    if display_mode != DisplayMode::Unframed && !url_patterns.is_empty() {
        return Err(DeserializationError::new());
    }
    if display_mode == DisplayMode::Unframed {
        Ok(DisplayOverride::create_unframed(url_patterns, helpers))
    } else {
        Ok(DisplayOverride::create(display_mode, helpers))
    }
}

/// `StructTraits<blink::mojom::ManifestScreenshotDataView, ...>::Read`.
pub fn read_screenshot(data: &wire::Screenshot) -> Result<Screenshot, DeserializationError> {
    let image = read_image_resource(&data.image)?;
    let label = data.label.clone();
    Ok(Screenshot {
        image,
        form_factor: data.form_factor,
        label,
    })
}

/// `StructTraits<blink::mojom::ManifestFileHandlerDataView, ...>::Read`.
pub fn read_file_handler(data: &wire::FileHandler) -> Result<FileHandler, DeserializationError> {
    let action = read_required_url(&data.action)?;
    let name = data.name.clone();
    let accept = data.accept.iter().cloned().collect::<BTreeMap<_, _>>();
    Ok(FileHandler {
        action,
        name,
        accept,
        launch_type: data.launch_type,
    })
}

/// `StructTraits<blink::mojom::ManifestProtocolHandlerDataView, ...>::Read`.
pub fn read_protocol_handler(
    data: &wire::ProtocolHandler,
) -> Result<third_party_blink_s1::manifest::ProtocolHandler, DeserializationError> {
    let protocol = data.protocol.clone();
    let url = read_required_url(&data.url)?;
    Ok(third_party_blink_s1::manifest::ProtocolHandler { protocol, url })
}

/// `StructTraits<blink::mojom::ManifestScopeExtensionDataView, ...>::Read`.
pub fn read_scope_extension<D: UrlFunctions, H: ManifestHelpers>(
    cx: &ReadContext<'_, D, H>,
    data: &wire::ScopeExtension,
) -> Result<ScopeExtension, DeserializationError> {
    let origin = origin_traits::read(
        cx.idna,
        OriginData {
            scheme: &data.origin.scheme,
            host: &data.origin.host,
            port: data.origin.port,
            nonce_if_opaque: data.origin.nonce_if_opaque,
        },
    )
    .ok_or_else(DeserializationError::new)?;
    Ok(ScopeExtension {
        origin,
        has_origin_wildcard: data.has_origin_wildcard,
    })
}

/// `StructTraits<blink::mojom::ManifestLockScreenDataView, ...>::Read`.
pub fn read_lock_screen(
    data: &wire::LockScreen,
) -> Result<third_party_blink_s1::manifest::LockScreen, DeserializationError> {
    Ok(third_party_blink_s1::manifest::LockScreen {
        start_url: read_required_url(&data.start_url)?,
    })
}

/// `StructTraits<blink::mojom::ManifestNoteTakingDataView, ...>::Read`.
pub fn read_note_taking(
    data: &wire::NoteTaking,
) -> Result<third_party_blink_s1::manifest::NoteTaking, DeserializationError> {
    Ok(third_party_blink_s1::manifest::NoteTaking {
        new_note_url: read_required_url(&data.new_note_url)?,
    })
}

/// `StructTraits<blink::mojom::ManifestMigrateFromDataView, ...>::Read`.
pub fn read_migrate_from(data: &wire::MigrateFrom) -> Result<MigrateFrom, DeserializationError> {
    let id = read_required_url(&data.id)?;
    let install_url = read_optional_url(&data.install_url)?;
    Ok(MigrateFrom {
        id,
        install_url,
        behavior: data.behavior,
    })
}

/// `StructTraits<blink::mojom::ManifestMigrateToDataView, ...>::Read`.
pub fn read_migrate_to(data: &wire::MigrateTo) -> Result<MigrateTo, DeserializationError> {
    let id = read_required_url(&data.id)?;
    let install_url = read_required_url(&data.install_url)?;
    Ok(MigrateTo { id, install_url })
}

/// `StructTraits<blink::mojom::ManifestDataView, ::blink::Manifest>::Read`.
///
/// The fields are read in the order of the C++ file. The result is checked
/// with `ValidateInvariants`, and a violation is recorded in
/// [`INVARIANT_VIOLATION_HISTOGRAM`] and fails with its code.
pub fn read_manifest<D: UrlFunctions, H: ManifestHelpers>(
    cx: &ReadContext<'_, D, H>,
    data: &wire::Manifest,
) -> Result<Manifest<Pattern>, DeserializationError> {
    let manifest_url = read_required_url(&data.manifest_url)?;
    let dir = data.dir;
    let lang = data.lang.clone().map(LanguageTag);
    let name = data.name.clone();
    let short_name = data.short_name.clone();
    let description = data.description.clone();
    let id = read_required_url(&data.id)?;
    let has_custom_id = data.has_custom_id;
    let start_url = read_required_url(&data.start_url)?;
    let has_valid_specified_start_url = data.has_valid_specified_start_url;
    let display = data.display;
    let display_override = data
        .display_override
        .iter()
        .map(|item| read_display_override(cx.helpers, item))
        .collect::<Result<Vec<_>, _>>()?;
    let orientation = data.orientation;
    let icons = data
        .icons
        .iter()
        .map(read_image_resource)
        .collect::<Result<Vec<_>, _>>()?;
    let screenshots = data
        .screenshots
        .iter()
        .map(read_screenshot)
        .collect::<Result<Vec<_>, _>>()?;
    let shortcuts = data
        .shortcuts
        .iter()
        .map(read_shortcut_item)
        .collect::<Result<Vec<_>, _>>()?;
    let share_target = data
        .share_target
        .as_ref()
        .map(read_share_target)
        .transpose()?;
    let file_handlers = data
        .file_handlers
        .iter()
        .map(read_file_handler)
        .collect::<Result<Vec<_>, _>>()?;
    let protocol_handlers = data
        .protocol_handlers
        .iter()
        .map(read_protocol_handler)
        .collect::<Result<Vec<_>, _>>()?;
    let scope_extensions = data
        .scope_extensions
        .iter()
        .map(|extension| read_scope_extension(cx, extension))
        .collect::<Result<Vec<_>, _>>()?;
    let lock_screen = data
        .lock_screen
        .as_ref()
        .map(read_lock_screen)
        .transpose()?;
    let note_taking = data
        .note_taking
        .as_ref()
        .map(read_note_taking)
        .transpose()?;
    let related_applications = data
        .related_applications
        .iter()
        .map(read_related_application)
        .collect::<Result<Vec<_>, _>>()?;
    let prefer_related_applications = data.prefer_related_applications;
    let migrate_from = data
        .migrate_from
        .iter()
        .map(read_migrate_from)
        .collect::<Result<Vec<_>, _>>()?;
    let migrate_to = data.migrate_to.as_ref().map(read_migrate_to).transpose()?;
    let theme_color = data.theme_color;
    let background_color = data.background_color;
    let gcm_sender_id = data.gcm_sender_id.clone();
    let scope = read_required_url(&data.scope)?;
    let update_manifest_url = read_optional_url(&data.update_manifest_url)?;
    let launch_handler = data
        .launch_handler
        .as_ref()
        .map(read_launch_handler)
        .transpose()?;
    let translations = data
        .translations
        .iter()
        .map(|(key, item)| read_translation_item(item).map(|item| (key.clone(), item)))
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let dark_theme_color = data.dark_theme_color;
    let dark_background_color = data.dark_background_color;
    let tab_strip = data.tab_strip.as_ref().map(read_tab_strip).transpose()?;
    let version = data.version.clone();
    let name_localized = read_text_map(&data.name_localized)?;
    let short_name_localized = read_text_map(&data.short_name_localized)?;
    let description_localized = read_text_map(&data.description_localized)?;
    let icons_localized = read_icons_map(&data.icons_localized)?;

    // The origin of `start_url`, as `Manifest::Builder::Build` sets it.
    let origin = Origin::create(cx.deps, &start_url);
    let manifest_data = ManifestData {
        manifest_url,
        dir,
        lang,
        name,
        short_name,
        description,
        id,
        has_custom_id,
        start_url,
        has_valid_specified_start_url,
        display,
        display_override,
        orientation,
        icons,
        screenshots,
        shortcuts,
        share_target,
        file_handlers,
        protocol_handlers,
        scope_extensions,
        lock_screen,
        note_taking,
        related_applications,
        prefer_related_applications,
        migrate_from,
        migrate_to,
        theme_color,
        background_color,
        gcm_sender_id,
        scope,
        update_manifest_url,
        launch_handler,
        translations,
        dark_theme_color,
        dark_background_color,
        tab_strip,
        version,
        name_localized,
        short_name_localized,
        description_localized,
        icons_localized,
        origin,
    };
    let candidate = Manifest::from_data(Rc::new(manifest_data));
    if let Some(error) = candidate.validate_invariants(cx.deps, cx.helpers) {
        cx.histograms
            .record(INVARIANT_VIOLATION_HISTOGRAM, error as i64);
        return Err(DeserializationError::custom_code_of(error as i32));
    }
    Ok(candidate)
}
