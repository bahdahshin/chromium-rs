// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/hls/tags.h` and `media/formats/hls/tags.cc`.
//!
//! Each HLS tag type has a `parse` function that takes a [`TagItem`] and
//! returns the tag, or the [`ParseStatus`] of the first error.
//!
//! Where the C++ keeps a `ResolvedSourceString` after variable substitution,
//! this module keeps an [`OwnedResolvedString`]: a copy of the bytes with the
//! same line and column. The reason is the substitution buffer, which in Rust
//! cannot be borrowed by several resolved strings at once.

use chromium_base::time::{Time, TimeDelta};
use device_bluetooth_s1::media::hls_quirks::HlsQuirks;
use gpu_command_buffer_s9::media::formats::hls::items::TagItem;
use media_base_s8::mime_util::{split_codecs, MimeUtilInternal};
use media_formats_s2::parse_status::{ParseStatus, ParseStatusCode};
use media_formats_s2::source_string::{SkipVariableSubstitution, SourceStringBase};
use media_formats_s2::types::{
    self, AttributeEntry, AttributeListIterator, AttributeMap, AudioChannels, DecimalFloatingPoint,
    DecimalInteger, DecimalResolution, InstreamId, StableId, TimeStringParser,
};
use net_disk_cache_s3::media::formats::hls::tag_name::{
    CommonTagName, MediaPlaylistTagName, MultivariantPlaylistTagName, TagName,
};
use sql_s2::hls_source_string::{ResolvedSourceString, SourceString};
use sql_s2::hls_types::VariableName;
use sql_s2::variable_dictionary::{SubstitutionBuffer, VariableDictionary};

/// An owned copy of a `ResolvedSourceString`: the bytes after variable
/// substitution, with the line and column where they started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnedResolvedString {
    line: usize,
    column: usize,
    bytes: Vec<u8>,
}

impl OwnedResolvedString {
    /// Copies `source`.
    pub fn from_resolved(source: ResolvedSourceString<'_>) -> Self {
        Self {
            line: source.line(),
            column: source.column(),
            bytes: source.str().to_vec(),
        }
    }

    /// The line where the string starts.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The column where the string starts.
    pub fn column(&self) -> usize {
        self.column
    }

    /// The bytes of the string.
    pub fn str(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the string has no bytes.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// Converts the error of a sub-parse into the one that the caller returns.
/// This is `AddHere()` in the C++.
fn here(status: ParseStatus) -> ParseStatus {
    status.add_here()
}

/// A `ParseStatus` with the code `code`.
fn fail(code: ParseStatusCode) -> ParseStatus {
    ParseStatus::from_code(code)
}

/// The `kName` of a tag type, as the `TagName` of `tag_name.h`.
fn tag_matches(tag: &TagItem<'_>, name: TagName) -> bool {
    tag.get_name() == Some(name)
}

/// `ParseEmptyTag<T>`: a tag with no content. Returns the error for content.
fn parse_empty_tag(tag: &TagItem<'_>) -> Result<(), ParseStatus> {
    if tag.get_content().is_some() {
        return Err(fail(ParseStatusCode::NoTagBody));
    }
    Ok(())
}

/// The content of `tag`, or `kNoTagBody`.
fn required_content<'a>(tag: &TagItem<'a>) -> Result<SourceString<'a>, ParseStatus> {
    tag.get_content()
        .ok_or_else(|| fail(ParseStatusCode::NoTagBody))
}

/// `ParseDecimalIntegerTag<T>`: a tag whose content is one decimal integer.
fn parse_decimal_integer_tag(tag: &TagItem<'_>) -> Result<DecimalInteger, ParseStatus> {
    let content = required_content(tag)?;
    types::parse_decimal_integer(content.skip_variable_substitution())
}

/// `ParseISO8601DateTimeTag<T>`: a tag whose content is an ISO 8601 date.
fn parse_iso8601_date_time_tag(
    tag: &TagItem<'_>,
    time_parser: &dyn TimeStringParser,
) -> Result<Time, ParseStatus> {
    let content = required_content(tag)?;
    types::iso8601_date_parse(content.skip_variable_substitution(), time_parser)
}

/// `base::Seconds(seconds)` for a value that is already checked as a number:
/// the saturating conversion of `TimeDelta::from_secs_f64`.
fn seconds(value: DecimalFloatingPoint) -> TimeDelta {
    TimeDelta::from_secs_f64(value)
}

/// The attribute enums of the C++ file. Each one lists its attributes in the
/// alphabetical order of their names, which is checked at construction.
trait AttributeEnum: Copy {
    /// The names, in the order of the variants.
    const NAMES: &'static [&'static str];

    /// The index of the variant. This is `static_cast<size_t>`.
    fn index(self) -> usize;
}

/// `TypedAttributeMap<T>`: an attribute map keyed by the enum `T`.
struct TypedAttributeMap<'a, T: AttributeEnum> {
    entries: Vec<AttributeEntry<'a>>,
    _key: std::marker::PhantomData<T>,
}

impl<'a, T: AttributeEnum> TypedAttributeMap<'a, T> {
    /// The map with no values set.
    fn new() -> Self {
        debug_assert!(T::NAMES.windows(2).all(|w| w[0] <= w[1]));
        Self {
            entries: AttributeMap::make_storage(T::NAMES),
            _key: std::marker::PhantomData,
        }
    }

    /// `FillUntilError`: reads attributes until the end of the list or an
    /// error. The error is returned, and it is `kReachedEOF` at the end.
    fn fill_until_error(&mut self, iter: &mut AttributeListIterator<'a>) -> ParseStatus {
        AttributeMap::new(&mut self.entries).fill_until_error(iter)
    }

    /// Whether the entry for `key` has a value.
    fn has_value(&self, key: T) -> bool {
        self.entries[key.index()].1.is_some()
    }

    /// The value of the entry for `key`. The caller checks `has_value` first.
    fn get_value(&self, key: T) -> Option<SourceString<'a>> {
        self.entries[key.index()].1
    }

    /// The number of entries with a value.
    fn size(&self) -> usize {
        self.entries.iter().filter(|(_, v)| v.is_some()).count()
    }
}

/// Attributes of `EXT-X-DEFINE`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XDefineTagAttribute {
    Import,
    Name,
    Value,
}

impl AttributeEnum for XDefineTagAttribute {
    const NAMES: &'static [&'static str] = &["IMPORT", "NAME", "VALUE"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-MEDIA`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XMediaTagAttribute {
    AssocLanguage,
    Autoselect,
    Channels,
    Characteristics,
    Default,
    Forced,
    GroupId,
    InstreamId,
    Language,
    Name,
    StableRenditionId,
    Type,
    Uri,
}

impl AttributeEnum for XMediaTagAttribute {
    const NAMES: &'static [&'static str] = &[
        "ASSOC-LANGUAGE",
        "AUTOSELECT",
        "CHANNELS",
        "CHARACTERISTICS",
        "DEFAULT",
        "FORCED",
        "GROUP-ID",
        "INSTREAM-ID",
        "LANGUAGE",
        "NAME",
        "STABLE-RENDITION-ID",
        "TYPE",
        "URI",
    ];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-STREAM-INF`. These must remain sorted alphabetically.
/// The variant `ProgramId` is named, so that its value is skipped, as in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XStreamInfTagAttribute {
    Audio,
    AverageBandwidth,
    Bandwidth,
    Codecs,
    FrameRate,
    /// Ignored for backwards compatibility.
    ProgramId,
    Resolution,
    Score,
    Video,
}

impl AttributeEnum for XStreamInfTagAttribute {
    const NAMES: &'static [&'static str] = &[
        "AUDIO",
        "AVERAGE-BANDWIDTH",
        "BANDWIDTH",
        "CODECS",
        "FRAME-RATE",
        "PROGRAM-ID",
        "RESOLUTION",
        "SCORE",
        "VIDEO",
    ];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-SKIP`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XSkipTagAttribute {
    RecentlyRemovedDateranges,
    SkippedSegments,
}

impl AttributeEnum for XSkipTagAttribute {
    const NAMES: &'static [&'static str] = &["RECENTLY-REMOVED-DATERANGES", "SKIPPED-SEGMENTS"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-RENDITION-REPORT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XRenditionReportTagAttribute {
    LastMsn,
    LastPart,
    Uri,
}

impl AttributeEnum for XRenditionReportTagAttribute {
    const NAMES: &'static [&'static str] = &["LAST-MSN", "LAST-PART", "URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-MAP`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XMapTagAttribute {
    ByteRange,
    Uri,
}

impl AttributeEnum for XMapTagAttribute {
    const NAMES: &'static [&'static str] = &["BYTERANGE", "URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-PART`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XPartTagAttribute {
    ByteRange,
    Duration,
    Gap,
    Independent,
    Uri,
}

impl AttributeEnum for XPartTagAttribute {
    const NAMES: &'static [&'static str] = &["BYTERANGE", "DURATION", "GAP", "INDEPENDENT", "URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-PART-INF`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XPartInfTagAttribute {
    PartTarget,
}

impl AttributeEnum for XPartInfTagAttribute {
    const NAMES: &'static [&'static str] = &["PART-TARGET"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-SERVER-CONTROL`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XServerControlTagAttribute {
    CanBlockReload,
    CanSkipDateRanges,
    CanSkipUntil,
    HoldBack,
    PartHoldBack,
}

impl AttributeEnum for XServerControlTagAttribute {
    const NAMES: &'static [&'static str] = &[
        "CAN-BLOCK-RELOAD",
        "CAN-SKIP-DATERANGES",
        "CAN-SKIP-UNTIL",
        "HOLD-BACK",
        "PART-HOLD-BACK",
    ];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-KEY`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XKeyTagAttribute {
    Iv,
    KeyFormat,
    KeyFormatVersions,
    Method,
    Uri,
}

impl AttributeEnum for XKeyTagAttribute {
    const NAMES: &'static [&'static str] =
        &["IV", "KEYFORMAT", "KEYFORMATVERSIONS", "METHOD", "URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-PRELOAD-HINT`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XPreloadHintTagAttribute {
    ByterangeLength,
    ByterangeStart,
    Type,
    Uri,
}

impl AttributeEnum for XPreloadHintTagAttribute {
    const NAMES: &'static [&'static str] = &["BYTERANGE-LENGTH", "BYTERANGE-START", "TYPE", "URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-DATERANGE`. These must remain sorted alphabetically.
/// The `SCTE35-*` variants are named, so that they are skipped, as in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XDateRangeTagAttribute {
    Class,
    Cue,
    Duration,
    EndDate,
    EndOnNext,
    Id,
    PlannedDuration,
    Scte35Cmd,
    Scte35In,
    Scte35Out,
    StartDate,
}

impl AttributeEnum for XDateRangeTagAttribute {
    const NAMES: &'static [&'static str] = &[
        "CLASS",
        "CUE",
        "DURATION",
        "END-DATE",
        "END-ON-NEXT",
        "ID",
        "PLANNED-DURATION",
        "SCTE35-CMD",
        "SCTE35-IN",
        "SCTE35-OUT",
        "START-DATE",
    ];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-SESSION-DATA`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XSessionDataTagAttribute {
    DataId,
    Format,
    Language,
    Uri,
    Value,
}

impl AttributeEnum for XSessionDataTagAttribute {
    const NAMES: &'static [&'static str] = &["DATA-ID", "FORMAT", "LANGUAGE", "URI", "VALUE"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-I-FRAME-STREAM-INF`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XIFrameStreamInfTagAttribute {
    AverageBandwidth,
    Bandwidth,
    Codecs,
    Resolution,
    Score,
    Uri,
    Video,
}

impl AttributeEnum for XIFrameStreamInfTagAttribute {
    const NAMES: &'static [&'static str] = &[
        "AVERAGE-BANDWIDTH",
        "BANDWIDTH",
        "CODECS",
        "RESOLUTION",
        "SCORE",
        "URI",
        "VIDEO",
    ];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-START`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XStartTagAttribute {
    Precise,
    TimeOffset,
}

impl AttributeEnum for XStartTagAttribute {
    const NAMES: &'static [&'static str] = &["PRECISE", "TIME-OFFSET"];
    fn index(self) -> usize {
        self as usize
    }
}

/// Attributes of `EXT-X-CONTENT-STEERING`. These must remain sorted alphabetically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XContentSteeringTagAttribute {
    PathwayId,
    ServerUri,
}

impl AttributeEnum for XContentSteeringTagAttribute {
    const NAMES: &'static [&'static str] = &["PATHWAY-ID", "SERVER-URI"];
    fn index(self) -> usize {
        self as usize
    }
}

/// `ParseField` with an optional field: `None` when the attribute is absent.
fn parse_optional_field<'a, T: AttributeEnum, R>(
    key: T,
    map: &TypedAttributeMap<'a, T>,
    parser: impl FnOnce(SourceString<'a>) -> Result<R, ParseStatus>,
) -> Result<Option<R>, ParseStatus> {
    match map.get_value(key) {
        Some(value) => parser(value).map(Some).map_err(here),
        None => Ok(None),
    }
}

/// `ParseField` with a required field: `missing` when the attribute is absent.
fn parse_required_field<'a, T: AttributeEnum, R>(
    key: T,
    map: &TypedAttributeMap<'a, T>,
    missing: ParseStatusCode,
    parser: impl FnOnce(SourceString<'a>) -> Result<R, ParseStatus>,
) -> Result<R, ParseStatus> {
    match map.get_value(key) {
        Some(value) => parser(value).map_err(here),
        None => Err(fail(missing)),
    }
}

/// `RequireNonEmptyMap`: the attribute map of a tag with attributes. An absent
/// content gives `missing`; a malformed list gives `invalid`.
fn require_non_empty_map<'a, T: AttributeEnum>(
    content: Option<SourceString<'a>>,
    missing: ParseStatusCode,
    invalid: ParseStatusCode,
) -> Result<TypedAttributeMap<'a, T>, ParseStatus> {
    let Some(content) = content else {
        return Err(fail(missing));
    };
    let mut map = TypedAttributeMap::new();
    let mut iter = AttributeListIterator::new(content);
    if map.fill_until_error(&mut iter).code() != Some(ParseStatusCode::ReachedEOF) {
        return Err(fail(invalid));
    }
    Ok(map)
}

/// `FillUntilError` of a tag's attribute list, which must end with `kReachedEOF`.
/// Any other error is returned with `AddHere()`.
fn fill_attribute_list<'a, T: AttributeEnum>(
    tag: &TagItem<'a>,
) -> Result<TypedAttributeMap<'a, T>, ParseStatus> {
    let content = required_content(tag)?;
    let mut map = TypedAttributeMap::new();
    let mut iter = AttributeListIterator::new(content);
    let result = map.fill_until_error(&mut iter);
    if result.code() != Some(ParseStatusCode::ReachedEOF) {
        return Err(here(result));
    }
    Ok(map)
}

/// `Quoted<RawStr>::ParseWithSubstitution`: a quoted string whose variables are
/// replaced. The result must not be empty.
fn quoted_with_substitution(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<OwnedResolvedString, ParseStatus> {
    types::parse_with_substitution(source, dict, buf, |resolved| {
        types::quoted_parse(resolved, false, types::raw_str_parse)
    })
    .map(OwnedResolvedString::from_resolved)
}

/// `RawStr::ParseWithSubstitution`: the string, with its variables replaced.
fn raw_with_substitution(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<OwnedResolvedString, ParseStatus> {
    types::parse_with_substitution(source, dict, buf, types::raw_str_parse)
        .map(OwnedResolvedString::from_resolved)
}

/// `ParseQuotedString` with variables: a quoted string whose variables are
/// replaced, as the C++ default (`allow_empty` false).
fn quoted_string(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<OwnedResolvedString, ParseStatus> {
    types::parse_quoted_string(source, dict, buf, false).map(OwnedResolvedString::from_resolved)
}

/// `Quoted<RawStr>::ParseWithoutSubstitution`: the content of a quoted string,
/// with no variables replaced. Empty content is an error.
fn quoted_raw_without_substitution(
    source: SourceString<'_>,
) -> Result<OwnedResolvedString, ParseStatus> {
    types::parse_without_substitution(source, |resolved| {
        types::quoted_parse(resolved, false, types::raw_str_parse)
    })
    .map(OwnedResolvedString::from_resolved)
}

/// `RawStr::ParseWithoutSubstitution`: the string, with no variables replaced.
fn raw_without_substitution(source: SourceString<'_>) -> Result<OwnedResolvedString, ParseStatus> {
    types::parse_without_substitution(source, types::raw_str_parse)
        .map(OwnedResolvedString::from_resolved)
}

/// `EnumeratedStringList<T>`-style list of quoted values, with no variables.
fn enumerated_list_without_substitution<T>(
    source: SourceString<'_>,
    item: impl Fn(ResolvedSourceString<'_>) -> Result<T, ParseStatus>,
) -> Result<Vec<T>, ParseStatus> {
    types::parse_without_substitution(source, |resolved| {
        types::enumerated_string_list_parse(resolved, item)
    })
}

/// The `SplitCodecs` of `media/base/mime_util.h`, through `util`.
fn split_codecs_list(
    util: &impl MimeUtilInternal,
    codecs: &[u8],
) -> Result<Vec<String>, ParseStatus> {
    let text = String::from_utf8_lossy(codecs);
    let mut out = Vec::new();
    split_codecs(util, &text, &mut out);
    Ok(out)
}

/// Parses an `IV` or other hexadecimal value with no variables.
fn hex_without_substitution<const BITS: u32>(
    source: SourceString<'_>,
) -> Result<Vec<u64>, ParseStatus> {
    types::parse_without_substitution(source, |resolved| {
        types::HexRepr::<BITS>::parse(resolved, false, true)
    })
}

/// The `TagName` of `CommonTagName`, `MultivariantPlaylistTagName` or
/// `MediaPlaylistTagName`.
impl M3uTag {
    /// `M3uTag::kName`.
    pub const NAME: CommonTagName = CommonTagName::M3u;

    /// `M3uTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXTM3U`: the first line of a playlist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct M3uTag;

/// `#EXT-X-DEFINE`: a variable definition or import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XDefineTag<'a> {
    /// The name of the variable being defined.
    pub name: VariableName,
    /// The value of the variable. If this is `None`, then the value is being
    /// IMPORTed and must be defined in the parent playlist.
    pub value: Option<&'a [u8]>,
}

impl<'a> XDefineTag<'a> {
    /// `XDefineTag::kName`.
    pub const NAME: CommonTagName = CommonTagName::XDefine;

    /// `XDefineTag::CreateDefinition`: a variable definition.
    pub fn create_definition(name: VariableName, value: &'a [u8]) -> Self {
        Self {
            name,
            value: Some(value),
        }
    }

    /// `XDefineTag::CreateImport`: an imported variable definition.
    pub fn create_import(name: VariableName) -> Self {
        Self { name, value: None }
    }

    /// `XDefineTag::Parse`.
    pub fn parse(tag: TagItem<'a>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let content = required_content(&tag)?;

        // Quoted strings in EXT-X-DEFINE are not subject to variable
        // substitution.
        let map: TypedAttributeMap<'a, XDefineTagAttribute> = {
            let mut map = TypedAttributeMap::new();
            let mut iter = AttributeListIterator::new(content);
            let result = map.fill_until_error(&mut iter);
            if result.code() != Some(ParseStatusCode::ReachedEOF) {
                return Err(here(result));
            }
            map
        };

        // "NAME" and "IMPORT" are mutually exclusive.
        if map.has_value(XDefineTagAttribute::Name) && map.has_value(XDefineTagAttribute::Import) {
            return Err(fail(ParseStatusCode::ConflictingDefineTags));
        }

        if let Some(name_value) = map.get_value(XDefineTagAttribute::Name) {
            let name = parse_quoted_without_substitution_name(name_value)?;

            // If "NAME" is defined, "VALUE" must also be defined.
            let Some(value) = map.get_value(XDefineTagAttribute::Value) else {
                return Err(fail(ParseStatusCode::MissingDefineAttribute));
            };
            let value =
                types::parse_quoted_string_without_substitution(value, true).map_err(here)?;
            return Ok(Self::create_definition(name, value.str()));
        }

        if let Some(import_value) = map.get_value(XDefineTagAttribute::Import) {
            let name = parse_quoted_without_substitution_name(import_value)?;
            // "VALUE" has no meaning here, but the spec does not forbid it, so
            // it is not an error.
            return Ok(Self::create_import(name));
        }

        // Without "NAME" or "IMPORT", the tag is malformed.
        Err(fail(ParseStatusCode::MissingDefineAttribute))
    }
}

/// `types::ParseQuotedStringWithoutSubstitution(v).and_then(VariableName::Parse)`.
fn parse_quoted_without_substitution_name(
    value: SourceString<'_>,
) -> Result<VariableName, ParseStatus> {
    let inner = types::parse_quoted_string_without_substitution(value, false).map_err(here)?;
    VariableName::parse(inner).map_err(here)
}

/// `#EXT-X-INDEPENDENT-SEGMENTS`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XIndependentSegmentsTag;

impl XIndependentSegmentsTag {
    /// `XIndependentSegmentsTag::kName`.
    pub const NAME: CommonTagName = CommonTagName::XIndependentSegments;

    /// `XIndependentSegmentsTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXT-X-VERSION`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XVersionTag {
    pub version: DecimalInteger,
}

impl XVersionTag {
    /// `XVersionTag::kName`.
    pub const NAME: CommonTagName = CommonTagName::XVersion;

    /// `XVersionTag::Parse`. A version of 0 is rejected here; the caller
    /// decides whether the version is supported.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let version = parse_decimal_integer_tag(&tag)?;
        if version == 0 {
            return Err(fail(ParseStatusCode::InvalidPlaylistVersion));
        }
        Ok(Self { version })
    }
}

/// `MediaType`: the `TYPE` of an `EXT-X-MEDIA` tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Audio,
    Video,
    Subtitles,
    ClosedCaptions,
}

/// `#EXT-X-MEDIA`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XMediaTag {
    /// The type of media this tag represents.
    pub r#type: MediaType,
    /// The URI of the media playlist for this rendition. See the C++ comment:
    /// it is required for `Subtitles`, optional for `Audio` and `Video`, and
    /// absent for `ClosedCaptions`.
    pub uri: Option<OwnedResolvedString>,
    /// For renditions of type `ClosedCaptions`, the rendition within the
    /// segments of an associated media playlist.
    pub instream_id: Option<InstreamId>,
    /// The group to which this rendition belongs.
    pub group_id: OwnedResolvedString,
    /// The primary language used in the rendition.
    pub language: Option<OwnedResolvedString>,
    /// A language associated with the rendition, in a different role.
    pub associated_language: Option<OwnedResolvedString>,
    /// A human-readable description of this rendition.
    pub name: OwnedResolvedString,
    /// A stable identifier for the URI of this rendition.
    pub stable_rendition_id: Option<StableId>,
    /// Whether the client should play this rendition by default.
    pub is_default: bool,
    /// Whether the client may choose to play this rendition.
    pub autoselect: bool,
    /// Whether this rendition contains content that is essential to play.
    pub forced: bool,
    /// The media characteristic tags of the rendition.
    pub characteristics: Vec<String>,
    /// The channel information. Only `Audio` renditions have it.
    pub channels: Option<AudioChannels>,
}

impl XMediaTag {
    /// `XMediaTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XMedia;
    /// `DECLARE_FAILURE_STATUS(Media)`.
    pub const MISSING_ATTRIBUTE_ERROR: ParseStatusCode = ParseStatusCode::MissingMediaAttribute;
    /// `DECLARE_FAILURE_STATUS(Media)`.
    pub const INVALID_ATTRIBUTE_ERROR: ParseStatusCode = ParseStatusCode::InvalidMediaAttribute;

    /// `XMediaTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XMediaTagAttribute>(&tag)?;

        // The 'TYPE' attribute.
        let r#type = match map.get_value(XMediaTagAttribute::Type) {
            Some(value) => match value.str() {
                b"AUDIO" => MediaType::Audio,
                b"VIDEO" => MediaType::Video,
                b"SUBTITLES" => MediaType::Subtitles,
                b"CLOSED-CAPTIONS" => MediaType::ClosedCaptions,
                _ => return Err(fail(ParseStatusCode::InvalidMediaAttribute)),
            },
            None => return Err(fail(ParseStatusCode::MissingMediaAttribute)),
        };

        // The 'URI' attribute.
        let uri = if map.has_value(XMediaTagAttribute::Uri) {
            // This attribute MUST NOT be defined for closed-captions renditions.
            if r#type == MediaType::ClosedCaptions {
                return Err(fail(ParseStatusCode::MissingMediaAttribute));
            }
            Some(parse_required_quoted(
                &map,
                XMediaTagAttribute::Uri,
                dict,
                buf,
            )?)
        } else {
            // URI MUST be defined for subtitle renditions.
            if r#type == MediaType::Subtitles {
                return Err(fail(ParseStatusCode::MissingMediaAttribute));
            }
            None
        };

        // The 'GROUP-ID' attribute, which is required.
        let group_id = match map.get_value(XMediaTagAttribute::GroupId) {
            Some(_) => parse_required_quoted(&map, XMediaTagAttribute::GroupId, dict, buf)?,
            None => return Err(fail(ParseStatusCode::MissingMediaAttribute)),
        };

        // The 'LANGUAGE' and 'ASSOC-LANGUAGE' attributes.
        let language = parse_optional_quoted(&map, XMediaTagAttribute::Language, dict, buf)?;
        let associated_language =
            parse_optional_quoted(&map, XMediaTagAttribute::AssocLanguage, dict, buf)?;

        // The 'NAME' attribute, which is required.
        let name = match map.get_value(XMediaTagAttribute::Name) {
            Some(_) => parse_required_quoted(&map, XMediaTagAttribute::Name, dict, buf)?,
            None => return Err(fail(ParseStatusCode::MissingMediaAttribute)),
        };

        // The 'STABLE-RENDITION-ID' attribute.
        let stable_rendition_id = match map.get_value(XMediaTagAttribute::StableRenditionId) {
            Some(value) => {
                let resolved = types::parse_quoted_string(value, dict, buf, false).map_err(here)?;
                Some(StableId::parse(resolved).map_err(here)?)
            }
            None => None,
        };

        // The 'DEFAULT' attribute.
        let is_default = map
            .get_value(XMediaTagAttribute::Default)
            .is_some_and(|v| v.str() == b"YES");

        // The 'AUTOSELECT' attribute.
        let mut autoselect = is_default;
        if let Some(value) = map.get_value(XMediaTagAttribute::Autoselect) {
            if value.str() == b"YES" {
                autoselect = true;
            } else if is_default {
                // If 'DEFAULT' is YES, then 'AUTOSELECT' must also be YES.
                return Err(fail(ParseStatusCode::ConflictingMediaAttributes));
            }
        }

        // The 'FORCED' attribute.
        let mut forced = false;
        if let Some(value) = map.get_value(XMediaTagAttribute::Forced) {
            // FORCED MUST NOT be present unless TYPE=SUBTITLES.
            if r#type != MediaType::Subtitles {
                return Err(fail(ParseStatusCode::ConflictingMediaAttributes));
            }
            forced = value.str() == b"YES";
        }

        // The 'INSTREAM-ID' attribute.
        let instream_id = if map.has_value(XMediaTagAttribute::InstreamId) {
            // INSTREAM-ID MUST NOT be present unless TYPE=CLOSED-CAPTIONS.
            if r#type != MediaType::ClosedCaptions {
                return Err(fail(ParseStatusCode::ConflictingMediaAttributes));
            }
            Some(
                with_quoted(
                    map.get_value(XMediaTagAttribute::InstreamId)
                        .ok_or_else(|| fail(ParseStatusCode::NoTagBody))?,
                    dict,
                    buf,
                    InstreamId::parse,
                )
                .map_err(here)?,
            )
        } else if r#type == MediaType::ClosedCaptions {
            // This attribute is REQUIRED if TYPE=CLOSED-CAPTIONS.
            return Err(fail(ParseStatusCode::MissingMediaAttribute));
        } else {
            None
        };

        // The 'CHARACTERISTICS' attribute.
        let mut characteristics = Vec::new();
        if map.has_value(XMediaTagAttribute::Characteristics) {
            let value =
                parse_required_quoted(&map, XMediaTagAttribute::Characteristics, dict, buf)?;
            let mut rest = value.str();
            while !rest.is_empty() {
                let end = rest.iter().position(|&b| b == b',').unwrap_or(rest.len());
                let item = &rest[..end];
                if item.is_empty() {
                    return Err(fail(ParseStatusCode::InvalidMediaAttribute));
                }
                characteristics.push(String::from_utf8_lossy(item).into_owned());
                rest = rest.get(end + 1..).unwrap_or(&[]);
            }
        }

        // The 'CHANNELS' attribute. Only audio renditions keep it.
        let mut channels = None;
        if map.has_value(XMediaTagAttribute::Channels) && r#type == MediaType::Audio {
            let value = map
                .get_value(XMediaTagAttribute::Channels)
                .ok_or_else(|| fail(ParseStatusCode::NoTagBody))?;
            channels = Some(with_quoted(value, dict, buf, AudioChannels::parse).map_err(here)?);
        }

        Ok(Self {
            r#type,
            uri,
            instream_id,
            group_id,
            language,
            associated_language,
            name,
            stable_rendition_id,
            is_default,
            autoselect,
            forced,
            characteristics,
            channels,
        })
    }
}

/// A quoted attribute value with variables replaced, or `None` when absent.
fn parse_optional_quoted<T: AttributeEnum>(
    map: &TypedAttributeMap<'_, T>,
    key: T,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<Option<OwnedResolvedString>, ParseStatus> {
    match map.get_value(key) {
        Some(value) => quoted_string(value, dict, buf).map(Some).map_err(here),
        None => Ok(None),
    }
}

/// A quoted attribute value with variables replaced. The attribute must be
/// present; callers check it first.
fn parse_required_quoted<T: AttributeEnum>(
    map: &TypedAttributeMap<'_, T>,
    key: T,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<OwnedResolvedString, ParseStatus> {
    match map.get_value(key) {
        Some(value) => quoted_string(value, dict, buf).map_err(here),
        None => Err(fail(ParseStatusCode::NoTagBody)),
    }
}

/// `ParseQuotedString`, then `parse` of the resolved content. The result of
/// `parse` must not borrow from the substitution buffer.
fn with_quoted<T>(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
    parse: impl FnOnce(ResolvedSourceString<'_>) -> Result<T, ParseStatus>,
) -> Result<T, ParseStatus> {
    let resolved = types::parse_quoted_string(source, dict, buf, false)?;
    parse(resolved)
}

/// `Quoted<ISO8601Date>::ParseWithSubstitution`.
fn quoted_date_with_substitution(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
    time_parser: &dyn TimeStringParser,
) -> Result<Time, ParseStatus> {
    types::parse_with_substitution(source, dict, buf, |resolved| {
        types::quoted_parse(resolved, false, |inner| {
            types::iso8601_date_parse(inner, time_parser)
        })
    })
}

/// `Quoted<ByteRangeExpression>::ParseWithSubstitution`.
fn quoted_byte_range_with_substitution(
    source: SourceString<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
) -> Result<types::ByteRangeExpression, ParseStatus> {
    types::parse_with_substitution(source, dict, buf, |resolved| {
        types::quoted_parse(resolved, false, types::ByteRangeExpression::parse)
    })
}

/// `RawInt::ParseWithoutSubstitution`.
fn raw_int_without_substitution(source: SourceString<'_>) -> Result<DecimalInteger, ParseStatus> {
    types::parse_without_substitution(source, types::raw_int_parse)
}

/// `RawFloat::ParseWithoutSubstitution`.
fn raw_float_without_substitution(
    source: SourceString<'_>,
) -> Result<DecimalFloatingPoint, ParseStatus> {
    types::parse_without_substitution(source, types::raw_float_parse)
}

/// `YesOrNo::ParseWithoutSubstitution`.
fn yes_or_no_without_substitution(source: SourceString<'_>) -> Result<bool, ParseStatus> {
    types::parse_without_substitution(source, types::yes_or_no_parse)
}

/// `TimeDelta::ParseWithoutSubstitution`.
fn time_delta_without_substitution(source: SourceString<'_>) -> Result<TimeDelta, ParseStatus> {
    types::parse_without_substitution(source, types::time_delta_parse)
}

/// `DecimalResolution::ParseWithoutSubstitution`.
fn decimal_resolution_without_substitution(
    source: SourceString<'_>,
) -> Result<DecimalResolution, ParseStatus> {
    types::parse_without_substitution(source, DecimalResolution::parse)
}

/// `ParseDecimalFloatingPoint` of the content, with no substitution.
fn decimal_float_content(source: SourceString<'_>) -> Result<DecimalFloatingPoint, ParseStatus> {
    types::parse_decimal_floating_point(source.skip_variable_substitution())
}

/// `ParseDecimalFloatingPoint` as a time in seconds: `base::Seconds`, which is
/// an error when the result is the maximum time.
fn seconds_checked(value: DecimalFloatingPoint) -> Result<TimeDelta, ParseStatus> {
    let delta = seconds(value);
    // `is_max()` in the C++: only the maximum is an overflow. A minimum is
    // returned as it is, and the caller then rejects it as negative.
    if delta.in_micros() == i64::MAX {
        return Err(fail(ParseStatusCode::ValueOverflowsTimeDelta));
    }
    Ok(delta)
}

/// `#EXTINF`: a media segment's duration and title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InfTag<'a> {
    /// The duration of the media segment.
    pub duration: TimeDelta,
    /// The human-readable title of the media segment.
    pub title: SourceString<'a>,
}

impl<'a> InfTag<'a> {
    /// `InfTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::Inf;

    /// `InfTag::Parse`.
    pub fn parse(tag: TagItem<'a>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let content = required_content(&tag)?;

        // Inf tags have the form #EXTINF:<duration>,[<title>].
        let (duration_str, title_str) = match content.str().iter().position(|&b| b == b',') {
            None => {
                if !HlsQuirks::allow_missing_segment_inf_commas() {
                    return Err(fail(
                        ParseStatusCode::MissingRequiredSegmentInfoTrailingComma,
                    ));
                }
                // Many sites leave out the comma when there is no title. The
                // duration is then the whole content, without trailing space.
                let mut duration = content;
                duration.trim_end();
                (duration, content.substr(0, 0))
            }
            Some(comma) => (
                content.substr(0, comma),
                content.substr(comma + 1, usize::MAX),
            ),
        };

        let mut duration_str = duration_str;
        if HlsQuirks::allow_space_between_extinf_and_timestamp() {
            duration_str.trim_start();
        }

        // Note: below version 3 the C++ says this should be rounded to an
        // integer. It is not rounded here.
        let duration_value = decimal_float_content(duration_str)?;
        let duration = seconds_checked(duration_value)?;

        if duration.in_micros() < 0 {
            return Err(ParseStatus::from_code_with_message(
                ParseStatusCode::FailedToParseDecimalFloatingPoint,
                "EXTINF duration values must be >= 0",
            ));
        }

        Ok(Self {
            duration,
            title: title_str,
        })
    }
}

/// `#EXT-X-BITRATE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XBitrateTag {
    /// The approximate bitrate of the following media segments, in kilobits
    /// per second.
    pub bitrate: DecimalInteger,
}

impl XBitrateTag {
    /// `XBitrateTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XBitrate;

    /// `XBitrateTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        Ok(Self {
            bitrate: parse_decimal_integer_tag(&tag)?,
        })
    }
}

/// `#EXT-X-BYTERANGE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XByteRangeTag {
    pub range: types::ByteRangeExpression,
}

impl XByteRangeTag {
    /// `XByteRangeTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XByteRange;

    /// `XByteRangeTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let content = required_content(&tag)?;
        let range = types::ByteRangeExpression::parse(content.skip_variable_substitution())
            .map_err(here)?;
        Ok(Self { range })
    }
}

/// `#EXT-X-DISCONTINUITY`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XDiscontinuityTag;

impl XDiscontinuityTag {
    /// `XDiscontinuityTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XDiscontinuity;

    /// `XDiscontinuityTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXT-X-DISCONTINUITY-SEQUENCE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XDiscontinuitySequenceTag {
    /// The discontinuity sequence number of the first segment.
    pub number: DecimalInteger,
}

impl XDiscontinuitySequenceTag {
    /// `XDiscontinuitySequenceTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XDiscontinuitySequence;

    /// `XDiscontinuitySequenceTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        Ok(Self {
            number: parse_decimal_integer_tag(&tag)?,
        })
    }
}

/// `#EXT-X-ENDLIST`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XEndListTag;

impl XEndListTag {
    /// `XEndListTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XEndList;

    /// `XEndListTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXT-X-GAP`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XGapTag;

impl XGapTag {
    /// `XGapTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XGap;

    /// `XGapTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXT-X-I-FRAMES-ONLY`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XIFramesOnlyTag;

impl XIFramesOnlyTag {
    /// `XIFramesOnlyTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XIFramesOnly;

    /// `XIFramesOnlyTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        parse_empty_tag(&tag)?;
        Ok(Self)
    }
}

/// `#EXT-X-MAP`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XMapTag {
    /// The URI of the resource containing the media initialization section.
    pub uri: OwnedResolvedString,
    /// A byte range into the resource.
    pub byte_range: Option<types::ByteRangeExpression>,
}

impl XMapTag {
    /// `XMapTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XMap;

    /// `XMapTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XMapTagAttribute>(&tag)?;

        let uri = match map.get_value(XMapTagAttribute::Uri) {
            Some(value) => quoted_string(value, dict, buf).map_err(here)?,
            None => return Err(fail(ParseStatusCode::MissingMapAttribute)),
        };

        let byte_range = match map.get_value(XMapTagAttribute::ByteRange) {
            Some(value) => Some(
                with_quoted(value, dict, buf, |resolved| {
                    types::ByteRangeExpression::parse(resolved)
                })
                .map_err(here)?,
            ),
            None => None,
        };

        Ok(Self { uri, byte_range })
    }
}

/// `#EXT-X-MEDIA-SEQUENCE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XMediaSequenceTag {
    /// The media sequence number of the first segment.
    pub number: DecimalInteger,
}

impl XMediaSequenceTag {
    /// `XMediaSequenceTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XMediaSequence;

    /// `XMediaSequenceTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        Ok(Self {
            number: parse_decimal_integer_tag(&tag)?,
        })
    }
}

/// `#EXT-X-PART`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XPartTag {
    /// The resource URI for the partial segment.
    pub uri: OwnedResolvedString,
    /// The duration of the partial segment.
    pub duration: TimeDelta,
    /// The subrange of the resource, if the partial segment is one.
    pub byte_range: Option<types::ByteRangeExpression>,
    /// Whether the partial segment contains an independent frame.
    pub independent: bool,
    /// Whether this partial segment is unavailable.
    pub gap: bool,
}

impl XPartTag {
    /// `XPartTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XPart;

    /// `XPartTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XPartTagAttribute>(&tag)?;
        let missing = ParseStatusCode::MissingPartAttribute;

        let uri = parse_required_field(XPartTagAttribute::Uri, &map, missing, |v| {
            quoted_string(v, dict, buf)
        })?;
        let duration = parse_required_field(XPartTagAttribute::Duration, &map, missing, |v| {
            time_delta_without_substitution(v)
        })?;
        let byte_range = parse_optional_field(XPartTagAttribute::ByteRange, &map, |v| {
            quoted_byte_range_with_substitution(v, dict, buf)
        })?;
        let independent = parse_optional_field(XPartTagAttribute::Independent, &map, |v| {
            yes_or_no_without_substitution(v)
        })?;
        let gap = parse_optional_field(XPartTagAttribute::Gap, &map, |v| {
            yes_or_no_without_substitution(v)
        })?;

        Ok(Self {
            uri,
            duration,
            byte_range,
            independent: independent.unwrap_or(false),
            gap: gap.unwrap_or(false),
        })
    }
}

/// `#EXT-PART-INF`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XPartInfTag {
    /// The target duration for partial media segments.
    pub target_duration: TimeDelta,
}

impl XPartInfTag {
    /// `XPartInfTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XPartInf;

    /// `XPartInfTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XPartInfTagAttribute>(&tag)?;

        let Some(value) = map.get_value(XPartInfTagAttribute::PartTarget) else {
            return Err(fail(ParseStatusCode::MissingPartInfAttribute));
        };
        let part_target = seconds_checked(decimal_float_content(value).map_err(here)?)?;
        Ok(Self {
            target_duration: part_target,
        })
    }
}

/// `PlaylistType`: the type of a media playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistType {
    /// Segments may be appended on reload, until `#EXT-X-ENDLIST`, but are not
    /// removed.
    Event,
    /// The playlist is static.
    Vod,
}

/// `#EXT-X-PLAYLIST-TYPE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XPlaylistTypeTag {
    pub r#type: PlaylistType,
}

impl XPlaylistTypeTag {
    /// `XPlaylistTypeTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XPlaylistType;

    /// `XPlaylistTypeTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        // This tag requires content.
        let content = match tag.get_content() {
            Some(content) if !content.str().is_empty() => content,
            _ => return Err(fail(ParseStatusCode::NoTagBody)),
        };
        match content.str() {
            b"EVENT" => Ok(Self {
                r#type: PlaylistType::Event,
            }),
            b"VOD" => Ok(Self {
                r#type: PlaylistType::Vod,
            }),
            _ => Err(fail(ParseStatusCode::UnknownPlaylistType)),
        }
    }
}

/// `#EXT-X-SERVER-CONTROL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XServerControlTag {
    /// The distance from the last segment at which a delta update can be made.
    pub skip_boundary: Option<TimeDelta>,
    /// Whether the server can skip EXT-X-DATERANGE tags in delta updates.
    pub can_skip_dateranges: bool,
    /// The distance from the end of the playlist at which playback begins.
    pub hold_back: Option<TimeDelta>,
    /// The distance from the end of the playlist for low-latency playback.
    pub part_hold_back: Option<TimeDelta>,
    /// Whether the server supports blocking playlist reloads.
    pub can_block_reload: bool,
}

impl XServerControlTag {
    /// `XServerControlTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XServerControl;

    /// `XServerControlTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XServerControlTagAttribute>(&tag)?;

        let can_skip_until = match map.get_value(XServerControlTagAttribute::CanSkipUntil) {
            Some(v) => Some(seconds_checked(decimal_float_content(v).map_err(here)?)?),
            None => None,
        };

        // CAN-SKIP-DATERANGES requires CAN-SKIP-UNTIL.
        let mut can_skip_dateranges = false;
        if let Some(v) = map.get_value(XServerControlTagAttribute::CanSkipDateRanges) {
            if v.str() == b"YES" {
                if can_skip_until.is_none() {
                    return Err(fail(ParseStatusCode::ConflictingServerControlAttributes));
                }
                can_skip_dateranges = true;
            }
        }

        let hold_back = match map.get_value(XServerControlTagAttribute::HoldBack) {
            Some(v) => Some(seconds_checked(decimal_float_content(v).map_err(here)?)?),
            None => None,
        };
        let part_hold_back = match map.get_value(XServerControlTagAttribute::PartHoldBack) {
            Some(v) => Some(seconds_checked(decimal_float_content(v).map_err(here)?)?),
            None => None,
        };

        let can_block_reload = map
            .get_value(XServerControlTagAttribute::CanBlockReload)
            .is_some_and(|v| v.str() == b"YES");

        Ok(Self {
            skip_boundary: can_skip_until,
            can_skip_dateranges,
            hold_back,
            part_hold_back,
            can_block_reload,
        })
    }
}

/// `#EXT-X-TARGETDURATION`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XTargetDurationTag {
    /// The upper bound on the duration of all media segments.
    pub duration: TimeDelta,
}

impl XTargetDurationTag {
    /// `XTargetDurationTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XTargetDuration;

    /// `XTargetDurationTag::Parse`.
    pub fn parse(tag: TagItem<'_>) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let content = required_content(&tag)?;
        let value = types::parse_decimal_integer(content.skip_variable_substitution())?;
        // `base::Seconds(int64)` saturates; a saturated value is the error.
        let micros = i64::try_from(value)
            .ok()
            .and_then(|secs| secs.checked_mul(1_000_000))
            .ok_or_else(|| fail(ParseStatusCode::ValueOverflowsTimeDelta))?;
        Ok(Self {
            duration: TimeDelta::from_micros(micros),
        })
    }
}

/// `#EXT-X-SKIP`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XSkipTag {
    /// The number of media segments replaced by the tag.
    pub skipped_segments: DecimalInteger,
    /// The IDs of the EXT-X-DATERANGE tags removed recently, if present.
    pub recently_removed_dateranges: Option<Vec<String>>,
}

impl XSkipTag {
    /// `XSkipTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XSkip;

    /// `XSkipTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XSkipTagAttribute>(&tag)?;

        let Some(skipped) = map.get_value(XSkipTagAttribute::SkippedSegments) else {
            return Err(fail(ParseStatusCode::MissingSkipAttribute));
        };
        let skipped_segments =
            types::parse_decimal_integer(skipped.skip_variable_substitution()).map_err(here)?;

        let mut recently_removed_dateranges = None;
        if let Some(value) = map.get_value(XSkipTagAttribute::RecentlyRemovedDateranges) {
            // Note: the C++ does not say whether this list has substitution. It does.
            let joined = types::parse_quoted_string(value, dict, buf, true)
                .map(OwnedResolvedString::from_resolved)
                .map_err(here)?;
            let mut removed = Vec::new();
            let mut rest = joined.str();
            while !rest.is_empty() {
                let end = rest.iter().position(|&b| b == b'\t').unwrap_or(rest.len());
                let id = &rest[..end];
                if id.is_empty() {
                    return Err(fail(ParseStatusCode::MalformedDateRange));
                }
                removed.push(String::from_utf8_lossy(id).into_owned());
                rest = rest.get(end + 1..).unwrap_or(&[]);
            }
            recently_removed_dateranges = Some(removed);
        }

        Ok(Self {
            skipped_segments,
            recently_removed_dateranges,
        })
    }
}

/// `#EXT-X-RENDITION-REPORT`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XRenditionReportTag {
    /// The URI of the media playlist of the rendition, relative to this one.
    pub uri: Option<OwnedResolvedString>,
    /// The last media sequence number in the rendition.
    pub last_msn: Option<DecimalInteger>,
    /// The Part Index of the last partial segment of the rendition.
    pub last_part: Option<DecimalInteger>,
}

impl XRenditionReportTag {
    /// `XRenditionReportTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XRenditionReport;

    /// `XRenditionReportTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XRenditionReportTagAttribute>(&tag)?;

        let uri = parse_optional_quoted(&map, XRenditionReportTagAttribute::Uri, dict, buf)?;
        let last_msn = match map.get_value(XRenditionReportTagAttribute::LastMsn) {
            Some(v) => {
                Some(types::parse_decimal_integer(v.skip_variable_substitution()).map_err(here)?)
            }
            None => None,
        };
        let last_part = match map.get_value(XRenditionReportTagAttribute::LastPart) {
            Some(v) => {
                Some(types::parse_decimal_integer(v.skip_variable_substitution()).map_err(here)?)
            }
            None => None,
        };

        Ok(Self {
            uri,
            last_msn,
            last_part,
        })
    }
}

/// `#EXT-X-PROGRAM-DATE-TIME`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XProgramDateTimeTag {
    pub time: Time,
}

impl XProgramDateTimeTag {
    /// `XProgramDateTimeTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XProgramDateTime;

    /// `XProgramDateTimeTag::Parse`. `time_parser` is `base::Time::FromString`.
    pub fn parse(
        tag: TagItem<'_>,
        time_parser: &dyn TimeStringParser,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        Ok(Self {
            time: parse_iso8601_date_time_tag(&tag, time_parser)?,
        })
    }
}

/// `XKeyTagMethod`: the `METHOD` of an EXT-X-KEY tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XKeyTagMethod {
    None,
    /// AES-128 in CBC mode with PKCS7 padding.
    Aes128,
    Aes256,
    /// Sample encryption: only media sample data is encrypted.
    SampleAes,
    /// SAMPLE-AES with the 'cenc' scheme of Common Encryption.
    SampleAesCtr,
    SampleAesCenc,
    /// Appears in some sample manifests. The C++ does not document it.
    Iso230017,
}

/// `XKeyTagKeyFormat`: the `KEYFORMAT` of an EXT-X-KEY tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XKeyTagKeyFormat {
    Identity,
    ClearKey,
    ClearKeyCenc,
    ClearKeyCbcs,
    Widevine,
    Unsupported,
}

/// The `IVHex` of `XKeyTag`: a 128-bit value, as two 64-bit units.
pub type IvHex = Vec<u64>;

/// `#EXT-X-KEY`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XKeyTag {
    /// If the method is NONE, other attributes must not be present.
    pub method: XKeyTagMethod,
    /// The URI of the key. Required unless the method is NONE.
    pub uri: Option<OwnedResolvedString>,
    /// The initialization vector.
    pub iv: Option<IvHex>,
    /// The format of the key.
    pub keyformat: XKeyTagKeyFormat,
    /// The versions of the format, if present.
    pub keyformat_versions: Option<OwnedResolvedString>,
}

/// `#EXT-X-SESSION-KEY`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XSessionKeyTag {
    /// The method. It must not be NONE.
    pub method: XKeyTagMethod,
    /// The URI of the key.
    pub uri: OwnedResolvedString,
    /// The initialization vector.
    pub iv: Option<IvHex>,
    /// The format of the key.
    pub keyformat: XKeyTagKeyFormat,
    /// The versions of the format, if present.
    pub keyformat_versions: Option<OwnedResolvedString>,
}

/// `RecognizeMethod`.
fn recognize_method(content: SourceString<'_>) -> Result<XKeyTagMethod, ParseStatus> {
    match content.str() {
        b"NONE" => Ok(XKeyTagMethod::None),
        b"AES-128" => Ok(XKeyTagMethod::Aes128),
        b"AES-256" => Ok(XKeyTagMethod::Aes256),
        b"SAMPLE-AES" => Ok(XKeyTagMethod::SampleAes),
        b"SAMPLE-AES-CTR" => Ok(XKeyTagMethod::SampleAesCtr),
        b"SAMPLE-AES-CENC" => Ok(XKeyTagMethod::SampleAesCenc),
        b"ISO-23001-7" => Ok(XKeyTagMethod::Iso230017),
        _ => Err(fail(ParseStatusCode::UnsupportedEncryptionMethod)),
    }
}

/// `RecognizeFormat`: an absent format is `identity`.
fn recognize_format(content: Option<OwnedResolvedString>) -> XKeyTagKeyFormat {
    let Some(content) = content else {
        return XKeyTagKeyFormat::Identity;
    };
    match content.str() {
        // The UUIDs are from https://dashif.org/identifiers/content_protection/
        b"urn:uuid:3ea8778f-7742-4bf9-b18b-e834b2acbd47" => XKeyTagKeyFormat::ClearKeyCenc,
        b"urn:uuid:be58615b-19c4-4684-88b3-c8c57e99e957" => XKeyTagKeyFormat::ClearKeyCbcs,
        // This appears in the wild.
        b"org.w3.clearkey" => XKeyTagKeyFormat::ClearKey,
        b"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed" => XKeyTagKeyFormat::Widevine,
        b"identity" => XKeyTagKeyFormat::Identity,
        _ => XKeyTagKeyFormat::Unsupported,
    }
}

/// `ValidateKeyTag`: checks that the fields are compatible.
fn validate_key_tag(
    method: XKeyTagMethod,
    iv: Option<&IvHex>,
    keyformat: XKeyTagKeyFormat,
) -> Result<(), ParseStatus> {
    let conflict = || fail(ParseStatusCode::ConflictingKeyTagAttributes);
    // Some methods must not have an IV.
    if iv.is_some()
        && matches!(
            method,
            XKeyTagMethod::SampleAesCtr | XKeyTagMethod::SampleAesCenc | XKeyTagMethod::Iso230017
        )
    {
        return Err(conflict());
    }
    match keyformat {
        // Identity and unsupported formats are always acceptable.
        XKeyTagKeyFormat::Identity | XKeyTagKeyFormat::Unsupported => Ok(()),
        XKeyTagKeyFormat::ClearKeyCenc => match method {
            XKeyTagMethod::SampleAesCtr | XKeyTagMethod::SampleAesCenc | XKeyTagMethod::Aes128 => {
                Ok(())
            }
            _ => Err(conflict()),
        },
        XKeyTagKeyFormat::ClearKeyCbcs => match method {
            XKeyTagMethod::SampleAes => Ok(()),
            _ => Err(conflict()),
        },
        XKeyTagKeyFormat::ClearKey | XKeyTagKeyFormat::Widevine => match method {
            XKeyTagMethod::SampleAes
            | XKeyTagMethod::SampleAesCtr
            | XKeyTagMethod::SampleAesCenc
            | XKeyTagMethod::Iso230017 => Ok(()),
            XKeyTagMethod::None | XKeyTagMethod::Aes128 | XKeyTagMethod::Aes256 => Err(conflict()),
        },
    }
}

/// `ParseKeyTag` for `XKeyTag` and `XSessionKeyTag`. Returns the fields, which
/// the caller places in its own struct.
struct KeyFields {
    method: XKeyTagMethod,
    uri: Option<OwnedResolvedString>,
    iv: Option<IvHex>,
    keyformat: XKeyTagKeyFormat,
    keyformat_versions: Option<OwnedResolvedString>,
}

/// `ParseKeyTag<T>`. `allow_empty_method` is `T::kAllowEmptyMethod`.
fn parse_key_tag(
    tag: &TagItem<'_>,
    dict: &VariableDictionary,
    buf: &mut SubstitutionBuffer,
    allow_empty_method: bool,
) -> Result<KeyFields, ParseStatus> {
    let map = require_non_empty_map::<XKeyTagAttribute>(
        tag.get_content(),
        ParseStatusCode::MissingKeyAttribute,
        ParseStatusCode::InvalidKeyAttribute,
    )?;
    let missing = ParseStatusCode::MissingKeyAttribute;

    let method = parse_required_field(XKeyTagAttribute::Method, &map, missing, recognize_method)?;
    if allow_empty_method && method == XKeyTagMethod::None {
        if map.size() != 1 {
            return Err(fail(ParseStatusCode::ConflictingKeyTagAttributes));
        }
        return Ok(KeyFields {
            method,
            uri: None,
            iv: None,
            keyformat: XKeyTagKeyFormat::Identity,
            keyformat_versions: None,
        });
    }

    let uri = parse_required_field(XKeyTagAttribute::Uri, &map, missing, |v| {
        quoted_with_substitution(v, dict, buf)
    })?;
    let iv = parse_optional_field(XKeyTagAttribute::Iv, &map, |v| {
        hex_without_substitution::<128>(v)
    })?;
    let keyformat_raw = parse_optional_field(XKeyTagAttribute::KeyFormat, &map, |v| {
        quoted_raw_without_substitution(v)
    })?;
    let keyformat = recognize_format(keyformat_raw);
    let keyformat_versions =
        parse_optional_field(XKeyTagAttribute::KeyFormatVersions, &map, |v| {
            raw_without_substitution(v)
        })?;

    validate_key_tag(method, iv.as_ref(), keyformat)?;
    Ok(KeyFields {
        method,
        uri: Some(uri),
        iv,
        keyformat,
        keyformat_versions,
    })
}

impl XKeyTag {
    /// `XKeyTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XKey;

    /// `XKeyTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let f = parse_key_tag(&tag, dict, buf, true)?;
        Ok(Self {
            method: f.method,
            uri: f.uri,
            iv: f.iv,
            keyformat: f.keyformat,
            keyformat_versions: f.keyformat_versions,
        })
    }
}

impl XSessionKeyTag {
    /// `XSessionKeyTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XSessionKey;

    /// `XSessionKeyTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let f = parse_key_tag(&tag, dict, buf, false)?;
        // The URI is required for every method that reaches this point.
        let Some(uri) = f.uri else {
            return Err(fail(ParseStatusCode::MissingKeyAttribute));
        };
        Ok(Self {
            method: f.method,
            uri,
            iv: f.iv,
            keyformat: f.keyformat,
            keyformat_versions: f.keyformat_versions,
        })
    }
}

/// `XPreloadHintType`: the `TYPE` of an EXT-X-PRELOAD-HINT tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XPreloadHintType {
    Part,
    Map,
}

/// `RecognizePreloadHintType`.
fn recognize_preload_hint_type(content: SourceString<'_>) -> Result<XPreloadHintType, ParseStatus> {
    match content.str() {
        b"PART" => Ok(XPreloadHintType::Part),
        b"MAP" => Ok(XPreloadHintType::Map),
        _ => Err(fail(ParseStatusCode::InvalidPreloadHintType)),
    }
}

/// `#EXT-X-PRELOAD-HINT`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XPreloadHintTag {
    pub r#type: XPreloadHintType,
    pub uri: OwnedResolvedString,
    pub byterange_start: Option<DecimalInteger>,
    pub byterange_length: Option<DecimalInteger>,
}

impl XPreloadHintTag {
    /// `XPreloadHintTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XPreloadHint;

    /// `XPreloadHintTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XPreloadHintTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingPreloadHintAttribute,
            ParseStatusCode::InvalidPreloadHintAttribute,
        )?;
        let missing = ParseStatusCode::MissingPreloadHintAttribute;

        let uri = parse_required_field(XPreloadHintTagAttribute::Uri, &map, missing, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let r#type = parse_required_field(
            XPreloadHintTagAttribute::Type,
            &map,
            missing,
            recognize_preload_hint_type,
        )?;
        let byterange_start = parse_optional_field(
            XPreloadHintTagAttribute::ByterangeStart,
            &map,
            raw_int_without_substitution,
        )?;
        let byterange_length = parse_optional_field(
            XPreloadHintTagAttribute::ByterangeLength,
            &map,
            raw_int_without_substitution,
        )?;

        Ok(Self {
            r#type,
            uri,
            byterange_start,
            byterange_length,
        })
    }
}

/// `XDateRangeTag::Cue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Pre,
    Post,
    Once,
}

/// `CueImpl::Parse`.
fn parse_cue(content: ResolvedSourceString<'_>) -> Result<Cue, ParseStatus> {
    match content.str() {
        b"PRE" => Ok(Cue::Pre),
        b"POST" => Ok(Cue::Post),
        b"ONCE" => Ok(Cue::Once),
        _ => Err(fail(ParseStatusCode::InvalidDateRangeAttribute)),
    }
}

/// `#EXT-X-DATERANGE`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XDateRangeTag {
    pub id: OwnedResolvedString,
    pub client_class: Option<OwnedResolvedString>,
    pub start_date: Time,
    pub cue: Option<Vec<Cue>>,
    pub end_date: Option<Time>,
    pub duration: Option<DecimalInteger>,
    pub planned_duration: Option<DecimalInteger>,
    pub end_on_next: bool,
    /// The C++ `attributes` map. As in the C++, `parse` never fills it.
    pub attributes: Vec<(OwnedResolvedString, OwnedResolvedString)>,
}

impl XDateRangeTag {
    /// `XDateRangeTag::kName`.
    pub const NAME: MediaPlaylistTagName = MediaPlaylistTagName::XDateRange;

    /// `XDateRangeTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
        time_parser: &dyn TimeStringParser,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XDateRangeTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingDateRangeAttribute,
            ParseStatusCode::InvalidDateRangeAttribute,
        )?;
        let missing = ParseStatusCode::MissingDateRangeAttribute;
        // The SCTE35 attributes are skipped, as in the C++.
        let _skipped = [
            XDateRangeTagAttribute::Scte35Cmd,
            XDateRangeTagAttribute::Scte35In,
            XDateRangeTagAttribute::Scte35Out,
        ];

        let id = parse_required_field(XDateRangeTagAttribute::Id, &map, missing, |v| {
            quoted_raw_without_substitution(v)
        })?;
        let client_class = parse_optional_field(XDateRangeTagAttribute::Class, &map, |v| {
            quoted_raw_without_substitution(v)
        })?;
        let cue = parse_optional_field(XDateRangeTagAttribute::Cue, &map, |v| {
            enumerated_list_without_substitution(v, parse_cue)
        })?;
        let start_date =
            parse_required_field(XDateRangeTagAttribute::StartDate, &map, missing, |v| {
                quoted_date_with_substitution(v, dict, buf, time_parser)
            })?;
        let end_date = parse_optional_field(XDateRangeTagAttribute::EndDate, &map, |v| {
            quoted_date_with_substitution(v, dict, buf, time_parser)
        })?;
        let duration = parse_optional_field(XDateRangeTagAttribute::Duration, &map, |v| {
            raw_int_without_substitution(v)
        })?;
        let planned_duration = parse_optional_field(
            XDateRangeTagAttribute::PlannedDuration,
            &map,
            raw_int_without_substitution,
        )?;
        let end_on_next = parse_optional_field(XDateRangeTagAttribute::EndOnNext, &map, |v| {
            yes_or_no_without_substitution(v)
        })?;

        // END-ON-NEXT, if present, must be YES.
        if end_on_next == Some(false) {
            return Err(fail(ParseStatusCode::InvalidDateRangeAttribute));
        }

        // The Cue list must not contain both PRE and POST.
        if let Some(list) = &cue {
            if list.contains(&Cue::Pre) && list.contains(&Cue::Post) {
                return Err(fail(ParseStatusCode::InvalidDateRangeAttribute));
            }
        }

        // A tag with END-ON-NEXT must have a CLASS.
        let end_on_next = end_on_next.unwrap_or(false);
        if end_on_next && client_class.is_none() {
            return Err(fail(ParseStatusCode::InvalidDateRangeAttribute));
        }

        Ok(Self {
            id,
            client_class,
            start_date,
            cue,
            end_date,
            duration,
            planned_duration,
            end_on_next,
            attributes: Vec::new(),
        })
    }
}

/// `#EXT-X-SESSION-DATA`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XSessionDataTag {
    /// A reverse-DNS identifier.
    pub data_id: OwnedResolvedString,
    /// The value. Must be present unless `uri` is.
    pub value: Option<OwnedResolvedString>,
    pub language: Option<OwnedResolvedString>,
    pub uri: Option<OwnedResolvedString>,
    /// Whether `FORMAT` is `JSON`.
    pub format_is_json: bool,
}

impl XSessionDataTag {
    /// `XSessionDataTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XSessionData;

    /// `XSessionDataTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XSessionDataTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingSessionDataAttribute,
            ParseStatusCode::InvalidSessionDataAttribute,
        )?;
        let missing = ParseStatusCode::MissingSessionDataAttribute;

        let data_id = parse_required_field(XSessionDataTagAttribute::DataId, &map, missing, |v| {
            quoted_raw_without_substitution(v)
        })?;
        let value = parse_optional_field(XSessionDataTagAttribute::Value, &map, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let language = parse_optional_field(XSessionDataTagAttribute::Language, &map, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let uri = parse_optional_field(XSessionDataTagAttribute::Uri, &map, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let format = parse_optional_field(XSessionDataTagAttribute::Format, &map, |v| {
            raw_with_substitution(v, dict, buf)
        })?;

        if value.is_some() && uri.is_some() {
            return Err(fail(ParseStatusCode::InvalidSessionDateAttribute));
        }
        if language.is_some() && value.is_none() {
            return Err(fail(ParseStatusCode::InvalidSessionDateAttribute));
        }

        Ok(Self {
            data_id,
            value,
            language,
            uri,
            format_is_json: format.is_some_and(|f| f.str() == b"JSON"),
        })
    }
}

/// `#EXT-X-I-FRAME-STREAM-INF`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XIFrameStreamInfTag {
    pub uri: OwnedResolvedString,
    /// The peak bitrate, in bits per second.
    pub bandwidth: DecimalInteger,
    /// The average bitrate, in bits per second.
    pub average_bandwidth: Option<DecimalInteger>,
    pub score: Option<DecimalFloatingPoint>,
    /// The codecs, when `CODECS` is present. An empty value gives an empty list.
    pub codecs: Option<Vec<String>>,
    pub resolution: Option<DecimalResolution>,
    pub video: Option<OwnedResolvedString>,
}

impl XIFrameStreamInfTag {
    /// `XIFrameStreamInfTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XIFrameStreamInf;

    /// `XIFrameStreamInfTag::Parse`. `util` is the `MimeUtil` used by
    /// `SplitCodecs`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
        util: &impl MimeUtilInternal,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XIFrameStreamInfTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingIFrameStreamInfAttribute,
            ParseStatusCode::InvalidIFrameStreamInfAttribute,
        )?;
        let missing = ParseStatusCode::MissingIFrameStreamInfAttribute;

        let uri = parse_required_field(XIFrameStreamInfTagAttribute::Uri, &map, missing, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let bandwidth = parse_required_field(
            XIFrameStreamInfTagAttribute::Bandwidth,
            &map,
            missing,
            raw_int_without_substitution,
        )?;
        let average_bandwidth = parse_optional_field(
            XIFrameStreamInfTagAttribute::AverageBandwidth,
            &map,
            raw_int_without_substitution,
        )?;
        let score = parse_optional_field(
            XIFrameStreamInfTagAttribute::Score,
            &map,
            raw_float_without_substitution,
        )?;
        let codecs_csv = parse_optional_field(XIFrameStreamInfTagAttribute::Codecs, &map, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;
        let codecs = match codecs_csv {
            Some(csv) => Some(split_codecs_list(util, csv.str())?),
            None => None,
        };
        let resolution = parse_optional_field(
            XIFrameStreamInfTagAttribute::Resolution,
            &map,
            decimal_resolution_without_substitution,
        )?;
        let video = parse_optional_field(XIFrameStreamInfTagAttribute::Video, &map, |v| {
            quoted_with_substitution(v, dict, buf)
        })?;

        Ok(Self {
            uri,
            bandwidth,
            average_bandwidth,
            score,
            codecs,
            resolution,
            video,
        })
    }
}

/// `#EXT-X-START`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XStartTag {
    pub time_offset: DecimalFloatingPoint,
    pub precise: bool,
}

impl XStartTag {
    /// `XStartTag::kName`.
    pub const NAME: CommonTagName = CommonTagName::XStart;

    /// `XStartTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XStartTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingStartAttribute,
            ParseStatusCode::InvalidStartAttribute,
        )?;

        let time_offset = parse_required_field(
            XStartTagAttribute::TimeOffset,
            &map,
            ParseStatusCode::MissingStartAttribute,
            raw_float_without_substitution,
        )?;
        let precise = parse_optional_field(XStartTagAttribute::Precise, &map, |v| {
            raw_with_substitution(v, dict, buf)
        })?;
        if let Some(p) = &precise {
            if p.str() != b"YES" && p.str() != b"NO" {
                return Err(fail(ParseStatusCode::InvalidStartAttribute));
            }
        }

        Ok(Self {
            time_offset,
            precise: precise.is_some_and(|p| p.str() == b"YES"),
        })
    }
}

/// `#EXT-X-CONTENT-STEERING`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XContentSteeringTag {
    pub server_uri: OwnedResolvedString,
    pub pathway_id: Option<OwnedResolvedString>,
}

impl XContentSteeringTag {
    /// `XContentSteeringTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XContentSteering;

    /// `XContentSteeringTag::Parse`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        let map = require_non_empty_map::<XContentSteeringTagAttribute>(
            tag.get_content(),
            ParseStatusCode::MissingContentSteeringAttribute,
            ParseStatusCode::InvalidContentSteeringAttribute,
        )?;

        let server_uri = parse_required_field(
            XContentSteeringTagAttribute::ServerUri,
            &map,
            ParseStatusCode::MissingContentSteeringAttribute,
            |v| quoted_with_substitution(v, dict, buf),
        )?;
        let pathway_id =
            parse_optional_field(XContentSteeringTagAttribute::PathwayId, &map, |v| {
                quoted_with_substitution(v, dict, buf)
            })?;

        Ok(Self {
            server_uri,
            pathway_id,
        })
    }
}

/// `#EXT-X-STREAM-INF`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XStreamInfTag {
    /// The peak bitrate, in bits per second.
    pub bandwidth: DecimalInteger,
    /// The average bitrate, in bits per second.
    pub average_bandwidth: Option<DecimalInteger>,
    /// A relative measure of quality. Higher is better.
    pub score: Option<DecimalFloatingPoint>,
    /// The codecs, when `CODECS` is present.
    pub codecs: Option<Vec<String>>,
    /// The optimal pixel resolution for the video of this variant.
    pub resolution: Option<DecimalResolution>,
    /// The maximum framerate of the video of this variant.
    pub frame_rate: Option<DecimalFloatingPoint>,
    /// The audio rendition group of this variant.
    pub audio: Option<OwnedResolvedString>,
    /// The video rendition group of this variant.
    pub video: Option<OwnedResolvedString>,
}

impl XStreamInfTag {
    /// `XStreamInfTag::kName`.
    pub const NAME: MultivariantPlaylistTagName = MultivariantPlaylistTagName::XStreamInf;

    /// `XStreamInfTag::Parse`. `util` is the `MimeUtil` used by `SplitCodecs`.
    pub fn parse(
        tag: TagItem<'_>,
        dict: &VariableDictionary,
        buf: &mut SubstitutionBuffer,
        util: &impl MimeUtilInternal,
    ) -> Result<Self, ParseStatus> {
        debug_assert!(tag_matches(&tag, Self::NAME.to_tag_name()));
        if tag.get_content().is_none() {
            return Err(fail(ParseStatusCode::NoTagBody));
        }
        let map = fill_attribute_list::<XStreamInfTagAttribute>(&tag)?;
        // PROGRAM-ID is read by no field. It is ignored, as in the C++.
        let _ignored = XStreamInfTagAttribute::ProgramId;

        // BANDWIDTH is required.
        let bandwidth = match map.get_value(XStreamInfTagAttribute::Bandwidth) {
            Some(v) => {
                types::parse_decimal_integer(v.skip_variable_substitution()).map_err(here)?
            }
            None => return Err(fail(ParseStatusCode::MissingStreamInfAttribute)),
        };

        let average_bandwidth = match map.get_value(XStreamInfTagAttribute::AverageBandwidth) {
            Some(v) => {
                Some(types::parse_decimal_integer(v.skip_variable_substitution()).map_err(here)?)
            }
            None => None,
        };
        let score = match map.get_value(XStreamInfTagAttribute::Score) {
            Some(v) => Some(
                types::parse_decimal_floating_point(v.skip_variable_substitution())
                    .map_err(here)?,
            ),
            None => None,
        };

        let codecs = match map.get_value(XStreamInfTagAttribute::Codecs) {
            Some(v) => {
                let csv = quoted_string(v, dict, buf).map_err(here)?;
                Some(split_codecs_list(util, csv.str())?)
            }
            None => None,
        };

        let resolution = match map.get_value(XStreamInfTagAttribute::Resolution) {
            Some(v) => {
                Some(DecimalResolution::parse(v.skip_variable_substitution()).map_err(here)?)
            }
            None => None,
        };
        let frame_rate = match map.get_value(XStreamInfTagAttribute::FrameRate) {
            Some(v) => Some(
                types::parse_decimal_floating_point(v.skip_variable_substitution())
                    .map_err(here)?,
            ),
            None => None,
        };

        let audio = parse_optional_quoted(&map, XStreamInfTagAttribute::Audio, dict, buf)?;
        let video = parse_optional_quoted(&map, XStreamInfTagAttribute::Video, dict, buf)?;

        Ok(Self {
            bandwidth,
            average_bandwidth,
            score,
            codecs,
            resolution,
            frame_rate,
            audio,
            video,
        })
    }
}

#[cfg(test)]
mod tests;
