// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/common/page_state/page_state_serialization.cc`: the
//! encoded form of a page state, for versions 26 and later.
//!
//! An encoded page state is a pickle whose first integer is the version. For a
//! version of 26 or later, the rest of the pickle is one length-prefixed byte
//! string, which holds the `blink.mojom.PageState` message. That message is
//! encoded and decoded by [`crate::page_state_mojom`].
//!
//! Versions 11 to 25 are the legacy pickle layouts. They are read here, and
//! `LegacyEncodePageStateForTesting` writes the last of them. `-1` is the legacy
//! form of a page that has only a URL.

use chromium_base::metrics::Histograms;
use chromium_base::pickle::{Pickle, PickleIterator};
use third_party_api::crypto::Digest;

use crate::page_state_mojom::{
    self, ElementData, FileData, FrameStateData, HttpBodyData, PageStateData, PointData,
    PointFData, RequestBodyData, ScrollRestorationType, String16, TimeData, ViewStateData,
    MAX_DEPTH,
};
use crate::unique_name_helper::{Replacement, UniqueNameHelper};
use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;

/// The exploded form of a page state, as `ExplodedPageState`.
pub type ExplodedPageState = PageStateData;
/// `ExplodedFrameState`.
pub type ExplodedFrameState = FrameStateData;
/// `ExplodedHttpBody`.
pub type ExplodedHttpBody = HttpBodyData;

/// The oldest version that is decoded.
pub const MIN_VERSION: i32 = 11;
/// The version that is written.
pub const CURRENT_VERSION: i32 = 33;
/// The first version whose payload is a `mojom::PageState` message.
pub const MOJO_VERSION: i32 = 26;

/// The version that marks a page state with only a URL.
const URL_ONLY_VERSION: i32 = -1;

/// The value of `DecodePageStateInternal` for a parse error, and for the URL-only
/// form, whose version is -1.
const PARSE_ERROR: i32 = -1;

/// `HTTPBodyElementType` of `http_body_element_type.h`: the values of its enum.
const HTTP_BODY_TYPE_DATA: i32 = 0;
const HTTP_BODY_TYPE_FILE: i32 = 1;
const HTTP_BODY_TYPE_BLOB: i32 = 2;

/// `base::Time::UnixEpoch()` in seconds, as `chromium_base::time` has it.
const UNIX_EPOCH_SECONDS: i64 = 11_644_473_600;

/// The `SessionRestore.PageStateOldVersions` histogram of `DecodePageStateInternal`.
const OLD_VERSIONS_HISTOGRAM: &str = "SessionRestore.PageStateOldVersions";

/// `kMaxScrollAnchorSelectorLength`: a longer scroll anchor selector is not
/// written, in UTF-16 units.
pub const MAX_SCROLL_ANCHOR_SELECTOR_LENGTH: usize = 500;

/// `EncodePageState`: the encoded form of `state`.
///
/// Returns `None` if a referenced file is null, which `EncodePageState`
/// rejects with a CHECK; or if the payload is too large for a pickle.
pub fn encode_page_state(state: &ExplodedPageState) -> Option<Vec<u8>> {
    if state.referenced_files.iter().any(Option::is_none) {
        return None;
    }
    let mut state = state.clone();
    normalize_referenced_files(&mut state.referenced_files);
    limit_scroll_anchors(&mut state.top);
    let payload = page_state_mojom::serialize(&state);
    let mut pickle = Pickle::new();
    pickle.write_int(CURRENT_VERSION);
    write_data(&mut pickle, &payload)?;
    Some(pickle.as_bytes())
}

/// `DecodePageState` without a digest: the exploded form of `encoded`, or `None`
/// if it is not a valid encoding of a supported version.
///
/// Versions 11 to 25 that name a frame by a long name need a digest to rebuild the
/// name. Without one, such an encoding is treated as damaged. The histogram of
/// old versions is not recorded. [`decode_page_state_with_digest`] does both.
///
/// The URL-only form (`-1`) returns `None`, as `DecodePageState` returns false for
/// it. [`decode_page_state_for_testing`] gives its state.
pub fn decode_page_state(encoded: &[u8]) -> Option<ExplodedPageState> {
    decode_succeeded(decode_internal(encoded, None, None))
}

/// `DecodePageState`: as [`decode_page_state`], with the digest that rebuilds the
/// names of legacy versions, and the histogram of old versions.
pub fn decode_page_state_with_digest(
    encoded: &[u8],
    digest: &dyn Digest,
    histograms: &Histograms,
) -> Option<ExplodedPageState> {
    decode_succeeded(decode_internal(encoded, Some(digest), Some(histograms)))
}

/// `DecodePageStateForTesting`: the state, and the version that was read, or -1
/// for a parse error. The state is the partial one that the C++ also gives.
pub fn decode_page_state_for_testing(
    encoded: &[u8],
    digest: &dyn Digest,
    histograms: &Histograms,
) -> (ExplodedPageState, i32) {
    decode_internal(encoded, Some(digest), Some(histograms))
}

/// `DecodePageState` as a bool: `None` when the version is -1.
fn decode_succeeded((state, version): (ExplodedPageState, i32)) -> Option<ExplodedPageState> {
    (version != PARSE_ERROR).then_some(state)
}

/// `DecodePageStateInternal`: the state, and the version or -1 for a parse error.
/// The empty input is the empty state, with the version 1 that C++ gives for
/// `true`.
fn decode_internal(
    encoded: &[u8],
    digest: Option<&dyn Digest>,
    histograms: Option<&Histograms>,
) -> (ExplodedPageState, i32) {
    if encoded.is_empty() {
        return (ExplodedPageState::default(), 1);
    }
    let mut obj = Deserializer::new(encoded);
    let state = read_page_state(&mut obj, digest);
    if obj.version < CURRENT_VERSION {
        // Record when a PageState with an earlier version number is decoded, to
        // estimate how long older version support should be retained.
        if let Some(histograms) = histograms {
            histograms.record(OLD_VERSIONS_HISTOGRAM, i64::from(obj.version));
        }
    }
    let result = if obj.parse_error {
        PARSE_ERROR
    } else {
        obj.version
    };
    (state, result)
}

/// `ReadPageState`.
fn read_page_state(obj: &mut Deserializer<'_>, digest: Option<&dyn Digest>) -> ExplodedPageState {
    obj.version = obj.read_int();

    if obj.version == URL_ONLY_VERSION {
        let spec = obj.read_string_view();
        let mut state = ExplodedPageState::default();
        // NOTE: `possibly_invalid_spec()` always gives valid UTF-8, as the
        // canonical URL is ASCII.
        let url = url_parse_s1::gurl(&String::from_utf8_lossy(spec.unwrap_or_default()));
        state.top.url_string = Some(utf8_to_utf16(url.possibly_invalid_spec()));
        return state;
    }

    if obj.version > CURRENT_VERSION || obj.version < MIN_VERSION {
        obj.parse_error = true;
        return ExplodedPageState::default();
    }

    if obj.version >= MOJO_VERSION {
        return read_mojo_page_state(obj);
    }

    let mut referenced_files = if obj.version >= 14 {
        obj.read_u16_string_vector()
    } else {
        Vec::new()
    };

    let mut replacements = Vec::new();
    let top = obj.read_legacy_frame(true, &mut replacements, digest, 0);

    if obj.version < 14 {
        // As in C++, the result is not checked here.
        let _ = recursively_append_referenced_files(&top, &mut referenced_files);
    }

    let mut state = ExplodedPageState {
        referenced_files,
        top,
    };
    normalize_referenced_files(&mut state.referenced_files);
    state
}

/// `ReadMojoPageState`, for versions 26 and later.
fn read_mojo_page_state(obj: &mut Deserializer<'_>) -> ExplodedPageState {
    let Some(data) = obj.read_data() else {
        return ExplodedPageState::default();
    };
    let Some(mut state) = page_state_mojom::deserialize(data) else {
        obj.parse_error = true;
        return ExplodedPageState::default();
    };
    normalize_referenced_files(&mut state.referenced_files);
    state
}

/// `ExplodedPageState::referenced_files` is a `base::flat_set`, so it is sorted
/// and holds no duplicates. Null entries sort first, as `std::nullopt` does.
fn normalize_referenced_files(files: &mut Vec<Option<String16>>) {
    files.sort();
    files.dedup();
}

/// `WriteMojoFrameState`, for the scroll anchor: it is kept only if its selector
/// is shorter than the limit. Otherwise the selector, the offset and the simhash
/// are all dropped. Children are done in the same way.
fn limit_scroll_anchors(frame: &mut FrameStateData) {
    if let Some(view) = &mut frame.view_state {
        let kept = view
            .scroll_anchor_selector
            .as_ref()
            .is_some_and(|selector| selector.len() < MAX_SCROLL_ANCHOR_SELECTOR_LENGTH);
        if !kept {
            view.scroll_anchor_selector = None;
            view.scroll_anchor_offset = None;
            view.scroll_anchor_simhash = 0;
        }
    }
    for child in &mut frame.children {
        limit_scroll_anchors(child);
    }
}

/// Writes `data` as `Pickle::WriteData` does: an `int` length, then the bytes.
fn write_data(pickle: &mut Pickle, data: &[u8]) -> Option<()> {
    let len = i32::try_from(data.len()).ok()?;
    pickle.write_int(len);
    pickle.write_bytes(data);
    Some(())
}

/// `base::UTF8ToUTF16`. The input is a URL spec, which is always valid UTF-8, so
/// the replacement character is never used for it.
pub(crate) fn utf8_to_utf16(text: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(text).encode_utf16().collect()
}

/// `DeserializeObject`: a reader over an encoded page state, with its version and
/// its parse error. A read after a parse error returns a default value, as in C++.
struct Deserializer<'a> {
    iter: PickleIterator<'a>,
    version: i32,
    parse_error: bool,
}

impl<'a> Deserializer<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            iter: PickleIterator::with_data(data),
            version: 0,
            parse_error: false,
        }
    }

    /// `ReadInteger`.
    fn read_int(&mut self) -> i32 {
        match self.iter.read_int() {
            Some(value) => value,
            None => {
                self.parse_error = true;
                0
            }
        }
    }

    /// `ReadInteger64`.
    fn read_int64(&mut self) -> i64 {
        match self.iter.read_i64() {
            Some(value) => value,
            None => {
                self.parse_error = true;
                0
            }
        }
    }

    /// `ReadBoolean`: a bool in 1 byte, which the iterator reads as C++ does.
    fn read_boolean(&mut self) -> bool {
        match self.iter.read_bool() {
            Some(value) => value,
            None => {
                self.parse_error = true;
                false
            }
        }
    }

    /// `ReadData`: a length-prefixed byte string.
    fn read_data(&mut self) -> Option<&'a [u8]> {
        match self.iter.read_string() {
            Some(data) => Some(data),
            None => {
                self.parse_error = true;
                None
            }
        }
    }

    /// `ReadStringView`, and `ReadGURL` which reads the same bytes.
    fn read_string_view(&mut self) -> Option<&'a [u8]> {
        self.read_data()
    }

    /// `ReadReal`: a double in a length-prefixed field of 8 bytes.
    fn read_real(&mut self) -> f64 {
        let value = self
            .read_data()
            .and_then(|data| <[u8; 8]>::try_from(data).ok());
        match value {
            Some(bytes) => f64::from_le_bytes(bytes),
            None => {
                self.parse_error = true;
                0.0
            }
        }
    }

    /// `ReadU16StringView` and `ReadU16String`: a byte length, then the UTF-16
    /// units. A negative length is the null string, which is not an error. An odd
    /// byte at the end is dropped, as `length_in_bytes / sizeof(char16_t)` does.
    fn read_u16_string(&mut self) -> Option<String16> {
        let length = self.read_int();
        if self.parse_error {
            return None;
        }
        let Ok(length) = usize::try_from(length) else {
            return None;
        };
        match self.iter.read_bytes(length) {
            Some(bytes) => Some(
                bytes
                    .chunks_exact(2)
                    .filter_map(|unit| Some(u16::from_le_bytes(unit.try_into().ok()?)))
                    .collect(),
            ),
            None => {
                self.parse_error = true;
                None
            }
        }
    }

    /// `ReadAndValidateVectorSize`: a count that is not larger than the pickle can
    /// hold, with one 4-byte field for each element.
    fn read_vector_size(&mut self, element_size: usize) -> usize {
        let Some(count) = self.iter.read_length() else {
            self.parse_error = true;
            return 0;
        };
        let too_large = (i32::MAX as usize)
            .checked_div(element_size)
            .is_none_or(|limit| limit <= count);
        if too_large || self.iter.remaining_bytes() / 4 < count {
            self.parse_error = true;
            return 0;
        }
        count
    }

    /// `ReadU16StringVector`.
    fn read_u16_string_vector(&mut self) -> Vec<Option<String16>> {
        let count = self.read_vector_size(std::mem::size_of::<Option<String16>>());
        let mut result = Vec::new();
        for _ in 0..count {
            if self.parse_error {
                break;
            }
            result.push(self.read_u16_string());
        }
        result
    }

    /// `ReadResourceRequestBody` of versions below 26. Blob elements are skipped,
    /// and so are element types that are not data, files or blobs.
    fn read_legacy_request_body(&mut self) -> RequestBodyData {
        let count = self.read_vector_size(std::mem::size_of::<ElementData>());
        let mut elements = Vec::new();
        for _ in 0..count {
            if self.parse_error {
                break;
            }
            match self.read_int() {
                HTTP_BODY_TYPE_DATA => {
                    if let Some(data) = self.read_data() {
                        elements.push(ElementData::Bytes(data.to_vec()));
                    }
                }
                HTTP_BODY_TYPE_FILE => {
                    let path = self.read_u16_string();
                    let file_start = self.read_int64();
                    let file_length = self.read_int64();
                    let modification_time = self.read_real();
                    elements.push(ElementData::File(FileData {
                        path: path.unwrap_or_default(),
                        offset: file_start as u64,
                        length: file_length as u64,
                        modification_time: time_from_seconds(modification_time),
                    }));
                }
                HTTP_BODY_TYPE_BLOB => {
                    // The obsolete blob values are skipped.
                    self.read_string_view();
                }
                _ => {}
            }
        }
        let identifier = self.read_int64();
        RequestBodyData {
            elements,
            identifier,
            contains_sensitive_info: false,
        }
    }

    /// `ReadHttpBody` of versions below 26. The content type is read by the
    /// caller, as in C++.
    fn read_legacy_http_body(&mut self) -> HttpBodyData {
        let mut http_body = HttpBodyData::default();
        if !self.read_boolean() {
            return http_body;
        }
        http_body.request_body = Some(self.read_legacy_request_body());
        if self.version >= 12 {
            http_body.contains_passwords = self.read_boolean();
        }
        http_body
    }

    /// `ReadLegacyFrameState`. The obsolete fields are read and dropped, as C++
    /// does. A frame nested deeper than `MAX_DEPTH` is a parse error, which the
    /// C++ does not have: it would use the stack without limit.
    fn read_legacy_frame(
        &mut self,
        is_top: bool,
        replacements: &mut Vec<Replacement>,
        digest: Option<&dyn Digest>,
        depth: usize,
    ) -> FrameStateData {
        if depth > MAX_DEPTH {
            self.parse_error = true;
            return FrameStateData::default();
        }
        if self.version < 14 && !is_top {
            self.read_int(); // The redundant version field.
        }

        let url_string = self.read_u16_string();
        if self.version < 19 {
            self.read_u16_string(); // The obsolete original URL string.
        }

        let mut target = self.read_u16_string();
        if self.version < 25 {
            if let Some(units) = target.take() {
                let name = String::from_utf16_lossy(&units);
                let updated = match digest {
                    Some(digest) => Some(UniqueNameHelper::update_legacy_name_from_v24(
                        name,
                        replacements,
                        digest,
                    )),
                    None => UniqueNameHelper::update_legacy_name_from_v24_without_digest(
                        name,
                        replacements,
                    ),
                };
                match updated {
                    Some(name) => target = Some(name.encode_utf16().collect()),
                    // A long name needs the digest, which the caller did not give.
                    None => self.parse_error = true,
                }
            }
        }

        if self.version < 15 {
            // The obsolete parent, title, alternate title and visited time.
            self.read_u16_string();
            self.read_u16_string();
            self.read_u16_string();
            self.read_real();
        }

        // The scroll state is saved for every version before 24.
        let did_save_scroll_or_scale_state = if self.version >= 24 {
            self.read_boolean()
        } else {
            true
        };
        let scroll = if did_save_scroll_or_scale_state {
            let x = self.read_int();
            let y = self.read_int();
            Some((x, y))
        } else {
            None
        };

        if self.version < 15 {
            self.read_boolean(); // The obsolete target item flag.
            self.read_int(); // The obsolete visit count.
        }
        let referrer = self.read_u16_string();
        let document_state = self.read_u16_string_vector();

        let page_scale_factor = if did_save_scroll_or_scale_state {
            self.read_real()
        } else {
            0.0
        };
        let item_sequence_number = self.read_int64();
        let document_sequence_number = self.read_int64();
        if (21..23).contains(&self.version) {
            self.read_int64(); // The obsolete frame sequence number.
        }
        if (17..19).contains(&self.version) {
            self.read_int64(); // The obsolete target frame id.
        }

        let referrer_policy = if self.version >= 18 {
            // `ConvertIntToMojoEnum`, with the default for an unknown value.
            ReferrerPolicy::from_i32(self.read_int()).unwrap_or(ReferrerPolicy::kDefault)
        } else {
            ReferrerPolicy::kDefault
        };

        let visual_viewport_scroll_offset = if self.version >= 20 && did_save_scroll_or_scale_state
        {
            // `gfx::PointF` holds floats, so the doubles of the pickle are narrowed.
            PointFData {
                x: self.read_real() as f32,
                y: self.read_real() as f32,
            }
        } else {
            PointFData { x: -1.0, y: -1.0 }
        };

        let scroll_restoration_type = if self.version >= 22 {
            ScrollRestorationType(self.read_int())
        } else {
            ScrollRestorationType::AUTO
        };

        let state_object = if self.read_boolean() {
            self.read_u16_string()
        } else {
            None
        };

        let mut http_body = self.read_legacy_http_body();
        // It is a quirk of the format that the content type is read even when
        // the HTTP body is null.
        http_body.http_content_type = self.read_u16_string();
        if self.version < 14 {
            self.read_u16_string(); // The unused referrer string.
        }

        let view_state = scroll.map(|(x, y)| ViewStateData {
            visual_viewport_scroll_offset,
            scroll_offset: PointData { x, y },
            page_scale_factor,
            // The scroll anchor is not in the legacy layout.
            scroll_anchor_selector: None,
            scroll_anchor_offset: None,
            scroll_anchor_simhash: 0,
        });

        let child_count = self.read_vector_size(std::mem::size_of::<FrameStateData>());
        let mut children = Vec::new();
        for _ in 0..child_count {
            if self.parse_error {
                break;
            }
            children.push(self.read_legacy_frame(false, replacements, digest, depth + 1));
        }

        FrameStateData {
            url_string,
            referrer,
            target,
            state_object,
            document_state,
            scroll_restoration_type,
            view_state,
            item_sequence_number,
            document_sequence_number,
            referrer_policy,
            http_body,
            children,
            initiator_origin: None,
            navigation_api_key: None,
            navigation_api_id: None,
            navigation_api_state: None,
            protect_url_in_navigation_api: false,
            initiator_base_url_string: None,
        }
    }
}

/// `base::Time::FromSecondsSinceUnixEpoch`, as the internal microseconds since
/// 1601. Zero and NaN are the null time. Other values are truncated to
/// microseconds, and the sum saturates.
fn time_from_seconds(seconds: f64) -> TimeData {
    if seconds == 0.0 || seconds.is_nan() {
        return TimeData { internal_value: 0 };
    }
    let micros = (seconds * 1_000_000.0) as i64;
    TimeData {
        internal_value: unix_epoch_micros().saturating_add(micros),
    }
}

/// `base::Time::InSecondsFSinceUnixEpoch`.
fn seconds_since_unix_epoch(time: TimeData) -> f64 {
    match time.internal_value {
        0 => 0.0,
        i64::MAX => f64::INFINITY,
        i64::MIN => f64::NEG_INFINITY,
        micros => micros.saturating_sub(unix_epoch_micros()) as f64 / 1_000_000.0,
    }
}

fn unix_epoch_micros() -> i64 {
    UNIX_EPOCH_SECONDS * 1_000_000
}

/// `WriteU16String`: a length in bytes, then the data. `None` is `-1`.
fn write_u16_string(pickle: &mut Pickle, text: Option<&[u16]>) -> Option<()> {
    match text {
        None => {
            pickle.write_int(-1);
            Some(())
        }
        Some(units) => {
            let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            write_data(pickle, &bytes)
        }
    }
}

/// `WriteU16StringVector`.
fn write_u16_string_vector(pickle: &mut Pickle, data: &[Option<String16>]) -> Option<()> {
    pickle.write_int(i32::try_from(data.len()).ok()?);
    for text in data {
        write_u16_string(pickle, text.as_deref())?;
    }
    Some(())
}

/// `WriteReal`: a double, as 8 bytes of data.
fn write_real(pickle: &mut Pickle, value: f64) -> Option<()> {
    write_data(pickle, &value.to_le_bytes())
}

/// `WriteBoolean`: an int of 0 or 1.
fn write_boolean(pickle: &mut Pickle, value: bool) {
    pickle.write_int(i32::from(value));
}

/// `WriteResourceRequestBody` of versions below 26. Blob elements have no legacy
/// form, and are not written.
fn write_legacy_request_body(pickle: &mut Pickle, body: &RequestBodyData) -> Option<()> {
    let written = body
        .elements
        .iter()
        .filter(|element| matches!(element, ElementData::Bytes(_) | ElementData::File(_)))
        .count();
    pickle.write_int(i32::try_from(written).ok()?);
    for element in &body.elements {
        match element {
            ElementData::Bytes(bytes) => {
                pickle.write_int(HTTP_BODY_TYPE_DATA);
                write_data(pickle, bytes)?;
            }
            ElementData::File(file) => {
                pickle.write_int(HTTP_BODY_TYPE_FILE);
                write_u16_string(pickle, Some(file.path.as_slice()))?;
                pickle.write_i64(file.offset as i64);
                pickle.write_i64(file.length as i64);
                write_real(pickle, seconds_since_unix_epoch(file.modification_time))?;
            }
            ElementData::BlobUuid(_) | ElementData::DeprecatedFileSystemFile(_) => {}
        }
    }
    pickle.write_i64(body.identifier);
    Some(())
}

/// `WriteHttpBody` of versions below 26. The content type is written by the
/// caller, as in C++.
fn write_legacy_http_body(pickle: &mut Pickle, http_body: &HttpBodyData) -> Option<()> {
    let Some(request_body) = &http_body.request_body else {
        write_boolean(pickle, false);
        return Some(());
    };
    write_boolean(pickle, true);
    write_legacy_request_body(pickle, request_body)?;
    write_boolean(pickle, http_body.contains_passwords);
    Some(())
}

/// `WriteLegacyFrameState`. This is the frozen layout: it is the one of version
/// 25, whatever the version that is written.
fn write_legacy_frame(pickle: &mut Pickle, state: &FrameStateData) -> Option<()> {
    write_u16_string(pickle, state.url_string.as_deref())?;
    write_u16_string(pickle, state.target.as_deref())?;
    let view = state.view_state.as_ref();
    write_boolean(pickle, view.is_some());
    if let Some(view) = view {
        pickle.write_int(view.scroll_offset.x);
        pickle.write_int(view.scroll_offset.y);
    }
    write_u16_string(pickle, state.referrer.as_deref())?;
    write_u16_string_vector(pickle, &state.document_state)?;
    if let Some(view) = view {
        write_real(pickle, view.page_scale_factor)?;
    }
    pickle.write_i64(state.item_sequence_number);
    pickle.write_i64(state.document_sequence_number);
    pickle.write_int(state.referrer_policy as i32);
    if let Some(view) = view {
        write_real(pickle, f64::from(view.visual_viewport_scroll_offset.x))?;
        write_real(pickle, f64::from(view.visual_viewport_scroll_offset.y))?;
    }
    pickle.write_int(state.scroll_restoration_type.0);
    write_boolean(pickle, state.state_object.is_some());
    if let Some(state_object) = &state.state_object {
        write_u16_string(pickle, Some(state_object.as_slice()))?;
    }
    write_legacy_http_body(pickle, &state.http_body)?;
    write_u16_string(pickle, state.http_body.http_content_type.as_deref())?;
    pickle.write_int(i32::try_from(state.children.len()).ok()?);
    for child in &state.children {
        write_legacy_frame(pickle, child)?;
    }
    Some(())
}

/// `WriteLegacyPageState`.
fn write_legacy_page_state(
    pickle: &mut Pickle,
    state: &ExplodedPageState,
    version: i32,
) -> Option<()> {
    pickle.write_int(version);
    write_u16_string_vector(pickle, &state.referenced_files)?;
    write_legacy_frame(pickle, &state.top)
}

/// `LegacyEncodePageStateForTesting`: the encoding of `state` in the legacy layout,
/// with `version` as its version number. The layout does not change with the
/// version. `None` if the data is too large for a pickle.
pub fn legacy_encode_page_state_for_testing(
    state: &ExplodedPageState,
    version: i32,
) -> Option<Vec<u8>> {
    let mut pickle = Pickle::new();
    write_legacy_page_state(&mut pickle, state, version)?;
    Some(pickle.as_bytes())
}

/// `AppendReferencedFilesFromDocumentState`: the file paths of a document state.
/// Returns false if the document state cannot be parsed.
fn append_referenced_files_from_document_state(
    document_state: &[Option<String16>],
    referenced_files: &mut Vec<Option<String16>>,
) -> bool {
    if document_state.is_empty() {
        return true;
    }
    // This algorithm is adapted from Blink's FormController code, as it was when
    // PageState version 14 was added.
    if document_state.len() < 3 {
        return false;
    }

    // The magic signature and the form key.
    let mut index = 2;

    let Some(item_count_text) = document_state.get(index).and_then(Option::as_ref) else {
        return false;
    };
    index += 1;
    let Some(mut item_count) = parse_size(item_count_text) else {
        return false;
    };

    while item_count > 0 {
        item_count -= 1;
        if index + 1 >= document_state.len() {
            return false;
        }
        index += 1; // The name.
        let is_file = document_state
            .get(index)
            .and_then(Option::as_deref)
            .is_some_and(|kind| kind.iter().copied().eq("file".encode_utf16()));
        index += 1;

        if index >= document_state.len() {
            return false;
        }
        let Some(value_size_text) = document_state.get(index).and_then(Option::as_ref) else {
            return false;
        };
        index += 1;
        let Some(value_size) = parse_size(value_size_text) else {
            return false;
        };
        // Check for overflow, as well as for the end of the data.
        match index.checked_add(value_size) {
            Some(end) if end <= document_state.len() => {}
            _ => return false,
        }

        if is_file {
            // `value_size` is 0 for an empty file field, 2 for the PageState
            // versions before 14, which hold a path and a display name, and a
            // multiple of 3 from version 14, which holds (path, name, relative
            // path) triples.
            if value_size == 2 {
                let Some(path) = document_state.get(index) else {
                    return false;
                };
                referenced_files.push(path.clone());
                index += 2;
            } else if value_size > 2 && value_size % 3 == 0 {
                for _ in 0..value_size / 3 {
                    let Some(path) = document_state.get(index) else {
                        return false;
                    };
                    referenced_files.push(path.clone());
                    index += 3;
                }
            } else if value_size != 0 {
                return false;
            }
        } else {
            index += value_size;
        }
    }
    true
}

/// `base::StringToSizeT`. A leading `+` is accepted. Text that is not UTF-8 is
/// not a number.
fn parse_size(text: &[u16]) -> Option<usize> {
    String::from_utf16(text).ok()?.parse().ok()
}

/// `RecursivelyAppendReferencedFiles`: the file paths of the request bodies and of
/// the document states of a frame and of its children.
fn recursively_append_referenced_files(
    frame: &FrameStateData,
    referenced_files: &mut Vec<Option<String16>>,
) -> bool {
    if let Some(request_body) = &frame.http_body.request_body {
        for element in &request_body.elements {
            if let ElementData::File(file) = element {
                referenced_files.push(Some(file.path.clone()));
            }
        }
    }
    if !append_referenced_files_from_document_state(&frame.document_state, referenced_files) {
        return false;
    }
    for child in &frame.children {
        if !recursively_append_referenced_files(child, referenced_files) {
            return false;
        }
    }
    true
}

/// `VerifyReferencedFilesInPageState` for an exploded state: every file that the
/// frames name must be in the list of referenced files.
pub fn verify_referenced_files_in_page_state(state: &ExplodedPageState) -> bool {
    let mut all_files = Vec::new();
    if !recursively_append_referenced_files(&state.top, &mut all_files) {
        // The document state could not be parsed, so the files are not known.
        return false;
    }
    all_files
        .iter()
        .all(|file| file.is_none() || state.referenced_files.contains(file))
}

/// `VerifyReferencedFilesInPageState` for an encoding. An encoding that does not
/// decode holds no usable files, and is accepted.
pub fn verify_referenced_files_in_encoded_page_state(
    encoded: &[u8],
    digest: &dyn Digest,
    histograms: &Histograms,
) -> bool {
    match decode_page_state_with_digest(encoded, digest, histograms) {
        Some(state) => verify_referenced_files_in_page_state(&state),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_state_mojom::{
        DeprecatedFileSystemFileData, ElementData, FileData, FrameStateData, HttpBodyData,
        PointData, PointFData, RequestBodyData, ScrollRestorationType, TimeData, UrlData,
        ViewStateData,
    };
    use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
    use third_party_api::crypto::HashKind;

    fn text(value: &str) -> Option<Vec<u16>> {
        Some(value.encode_utf16().collect())
    }

    fn round_trip(state: &ExplodedPageState) -> ExplodedPageState {
        let encoded = encode_page_state(state).expect("encodes");
        decode_page_state(&encoded).expect("decodes")
    }

    #[test]
    fn basic_empty() {
        let state = ExplodedPageState::default();
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame() {
        let top = FrameStateData {
            url_string: text("http://www.example.com/"),
            referrer: text("http://referrer.example.com/"),
            target: text("main"),
            state_object: text("{\"a\":1}"),
            document_state: vec![text("form"), None, text("")],
            scroll_restoration_type: ScrollRestorationType::MANUAL,
            view_state: Some(ViewStateData {
                visual_viewport_scroll_offset: PointFData { x: 1.5, y: -2.0 },
                scroll_offset: PointData { x: 10, y: 20 },
                page_scale_factor: 1.25,
                scroll_anchor_selector: text("#anchor"),
                scroll_anchor_offset: Some(PointFData { x: 3.0, y: 4.0 }),
                scroll_anchor_simhash: 0xdead_beef,
            }),
            item_sequence_number: 7,
            document_sequence_number: 9,
            referrer_policy: ReferrerPolicy::kNever,
            initiator_origin: Some("https://initiator.example".to_string()),
            navigation_api_key: text("key"),
            navigation_api_id: text("id"),
            navigation_api_state: text("state"),
            protect_url_in_navigation_api: true,
            initiator_base_url_string: text("https://base.example/"),
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top,
        };
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame_post_with_every_body_element() {
        let body = RequestBodyData {
            elements: vec![
                ElementData::Bytes(b"payload".to_vec()),
                ElementData::BlobUuid("0f0e0d0c-blob".to_string()),
                ElementData::File(FileData {
                    path: text("/tmp/file.txt").unwrap(),
                    offset: 5,
                    length: u64::MAX,
                    modification_time: TimeData { internal_value: 42 },
                }),
                ElementData::DeprecatedFileSystemFile(DeprecatedFileSystemFileData {
                    filesystem_url: UrlData {
                        url: "filesystem:http://a.example/".to_string(),
                    },
                    offset: 1,
                    length: 2,
                    modification_time: TimeData { internal_value: -3 },
                }),
            ],
            identifier: 12,
            contains_sensitive_info: true,
        };
        let state = ExplodedPageState {
            referenced_files: vec![text("/tmp/file.txt")],
            top: FrameStateData {
                url_string: text("http://post.example/"),
                http_body: HttpBodyData {
                    http_content_type: text("multipart/form-data"),
                    request_body: Some(body),
                    contains_passwords: true,
                },
                ..Default::default()
            },
        };
        assert_eq!(round_trip(&state), state);
    }

    #[test]
    fn basic_frame_set() {
        let child = FrameStateData {
            url_string: text("http://child.example/"),
            referrer: text("http://top.example/"),
            referrer_policy: ReferrerPolicy::kAlways,
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://top.example/"),
                children: vec![
                    child.clone(),
                    FrameStateData {
                        children: vec![child],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        };
        assert_eq!(round_trip(&state), state);
    }

    /// `PopulateFrameState` of the C++ test.
    fn populated_frame_state() -> FrameStateData {
        FrameStateData {
            url_string: text("http://dev.chromium.org/"),
            referrer: text("https://www.google.com/search?q=dev.chromium.org"),
            referrer_policy: ReferrerPolicy::kAlways,
            target: text("foo"),
            state_object: None,
            document_state: vec![text("1"), text("q"), text("text"), text("dev.chromium.org")],
            scroll_restoration_type: ScrollRestorationType::MANUAL,
            view_state: Some(ViewStateData {
                visual_viewport_scroll_offset: PointFData { x: 10.0, y: 15.0 },
                scroll_offset: PointData { x: 0, y: 100 },
                page_scale_factor: 2.0,
                scroll_anchor_selector: text("#selector"),
                scroll_anchor_offset: Some(PointFData { x: 2.5, y: 3.5 }),
                scroll_anchor_simhash: 12345,
            }),
            item_sequence_number: 1,
            document_sequence_number: 2,
            initiator_origin: Some("https://initiator.example.com".to_string()),
            navigation_api_key: text("abcd"),
            navigation_api_id: text("wxyz"),
            navigation_api_state: None,
            protect_url_in_navigation_api: false,
            initiator_base_url_string: text("https://initiator.example.com/"),
            ..Default::default()
        }
    }

    /// `PopulateHttpBody` of the C++ test. Its file is added to the referenced
    /// files, as the C++ flat set does.
    fn populate_http_body(http_body: &mut HttpBodyData, referenced: &mut Vec<Option<String16>>) {
        http_body.request_body = Some(RequestBodyData {
            elements: vec![
                ElementData::Bytes(b"foo".to_vec()),
                ElementData::File(FileData {
                    path: text("file.txt").unwrap(),
                    offset: 100,
                    length: 1024,
                    // base::Time::FromSecondsSinceUnixEpoch(9999.0), in
                    // microseconds since 1601.
                    modification_time: TimeData {
                        internal_value: 11_644_483_599_000_000,
                    },
                }),
            ],
            identifier: 12345,
            contains_sensitive_info: false,
        });
        http_body.contains_passwords = false;
        http_body.http_content_type = text("text/foo");
        referenced.push(text("file.txt"));
    }

    #[test]
    fn initiator_origin_assign() {
        let a = FrameStateData {
            initiator_origin: Some("https://initiator.example.com".to_string()),
            ..Default::default()
        };
        let mut b = FrameStateData::default();
        b.clone_from(&a);
        assert_eq!(a, b);
        let c = b.clone();
        assert_eq!(a, c);
    }

    #[test]
    fn basic_frame_post() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        populate_http_body(&mut input.top.http_body, &mut input.referenced_files);
        assert_eq!(round_trip(&input), input);
    }

    #[test]
    fn basic_frame_set_post() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        // Add some child frames. Child 2 simulates a form POST.
        for i in 0..4 {
            let mut child = populated_frame_state();
            if i == 2 {
                populate_http_body(&mut child.http_body, &mut input.referenced_files);
            }
            input.top.children.push(child);
        }
        assert_eq!(round_trip(&input), input);
    }

    #[test]
    fn bad_messages_test1() {
        let mut pickle = Pickle::new();
        // Version 14, a legacy version that is decoded. The state is rejected
        // because of the bad real number below.
        pickle.write_int(14);
        // Empty strings.
        for _ in 0..6 {
            pickle.write_int(-1);
        }
        // Bad real number.
        pickle.write_int(-1);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn bad_messages_test2() {
        let mut pickle = Pickle::new();
        pickle.write_int(14);
        for _ in 0..6 {
            pickle.write_int(-1);
        }
        // More misc fields: the double, then ints.
        write_data(&mut pickle, &0f64.to_le_bytes()).expect("writes");
        pickle.write_int(1);
        pickle.write_int(1);
        pickle.write_int(0);
        pickle.write_int(0);
        pickle.write_int(-1);
        pickle.write_int(0);
        // WebForm, with the data type.
        pickle.write_int(1);
        pickle.write_int(0);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn scroll_anchor_selector_length_limited() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        input
            .top
            .view_state
            .as_mut()
            .expect("view state")
            .scroll_anchor_selector =
            Some(vec![u16::from(b'a'); MAX_SCROLL_ANCHOR_SELECTOR_LENGTH + 1]);

        let output = round_trip(&input);

        // All the scroll anchor data is dropped if the selector is over the limit.
        let view = output.top.view_state.expect("view state");
        assert_eq!(view.scroll_anchor_selector, None);
        assert_eq!(view.scroll_anchor_offset, None);
        assert_eq!(view.scroll_anchor_simhash, 0);
        assert_eq!(view.scroll_offset, PointData { x: 0, y: 100 });
    }

    #[test]
    fn scroll_anchor_selector_at_the_limit_is_dropped() {
        let mut input = ExplodedPageState {
            referenced_files: Vec::new(),
            top: populated_frame_state(),
        };
        input
            .top
            .view_state
            .as_mut()
            .expect("view state")
            .scroll_anchor_selector =
            Some(vec![u16::from(b'a'); MAX_SCROLL_ANCHOR_SELECTOR_LENGTH]);
        let output = round_trip(&input);
        let view = output.top.view_state.expect("view state");
        assert_eq!(view.scroll_anchor_selector, None);
        assert_eq!(view.scroll_anchor_simhash, 0);
    }

    #[test]
    fn deduplicate_referenced_files() {
        // Non-adjacent duplicates, as a mojom message (version 26 and later).
        let state = ExplodedPageState {
            referenced_files: vec![text("file2.txt"), text("file1.txt"), text("file2.txt")],
            top: FrameStateData::default(),
        };
        let mut pickle = Pickle::new();
        pickle.write_int(CURRENT_VERSION);
        write_data(&mut pickle, &page_state_mojom::serialize(&state)).expect("writes");

        let output = decode_page_state(&pickle.as_bytes()).expect("decodes");
        assert_eq!(
            output.referenced_files,
            vec![text("file1.txt"), text("file2.txt")]
        );
    }

    #[test]
    fn rejects_a_null_referenced_file() {
        let state = ExplodedPageState {
            referenced_files: vec![None],
            top: FrameStateData::default(),
        };
        assert_eq!(encode_page_state(&state), None);
    }

    #[test]
    fn rejects_unsupported_versions() {
        let mut pickle = Pickle::new();
        pickle.write_int(10);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);

        let mut pickle = Pickle::new();
        pickle.write_int(CURRENT_VERSION + 1);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn url_only_form_is_not_decoded_but_has_its_state() {
        let mut pickle = Pickle::new();
        pickle.write_int(URL_ONLY_VERSION);
        pickle.write_string(b"http://only.example/");
        let encoded = pickle.as_bytes();
        // `DecodePageState` returns false for the version -1, as it is not a
        // version that can be decoded.
        assert_eq!(decode_page_state(&encoded), None);
        let histograms = Histograms::default();
        let (state, version) = decode_page_state_for_testing(&encoded, &NoDigest, &histograms);
        assert_eq!(version, -1);
        assert_eq!(state.top.url_string, text("http://only.example/"));
        assert_eq!(
            histograms.samples(OLD_VERSIONS_HISTOGRAM),
            vec![i64::from(URL_ONLY_VERSION)]
        );
    }

    #[test]
    fn empty_input_decodes_to_the_empty_state() {
        assert_eq!(decode_page_state(&[]), Some(ExplodedPageState::default()));
    }

    /// A digest for the tests that never hash a name. It must not be called.
    struct NoDigest;

    impl Digest for NoDigest {
        fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
            unreachable!("the digest is not used by this test")
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            unreachable!("the digest is not used by this test")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            unreachable!("the digest is not used by this test")
        }
    }

    /// A digest that gives the same 32 bytes for every input, for the long names.
    struct FixedDigest;

    impl Digest for FixedDigest {
        fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
            vec![0x5a; 32]
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            unreachable!("the digest is not used by this test")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            unreachable!("the digest is not used by this test")
        }
    }

    /// `PopulateFrameStateForBackwardsCompatTest` of the C++ test.
    fn populate_frame_state_for_backwards_compat(is_child: bool, version: i32) -> FrameStateData {
        let initiator = Some("https://initiator.example.com".to_string());
        let initiator_origin = if version < 28 {
            None
        } else if version < 32 {
            // Only the parent has an initiator origin before version 32.
            if is_child {
                None
            } else {
                initiator
            }
        } else {
            initiator
        };
        let mut frame = FrameStateData {
            initiator_origin,
            url_string: text("http://chromium.org/"),
            referrer: text("http://google.com/"),
            referrer_policy: ReferrerPolicy::kDefault,
            target: if is_child { None } else { text("target") },
            scroll_restoration_type: ScrollRestorationType::AUTO,
            view_state: Some(ViewStateData {
                visual_viewport_scroll_offset: PointFData { x: -1.0, y: -1.0 },
                scroll_offset: PointData { x: 42, y: -42 },
                page_scale_factor: 2.0,
                scroll_anchor_selector: None,
                scroll_anchor_offset: None,
                scroll_anchor_simhash: 0,
            }),
            item_sequence_number: 123,
            document_sequence_number: 456,
            document_state: vec![
                text("\n\r?% WebKit serialized form state version 8 \n\r=&"),
                text("form key"),
                text("1"),
                text("foo"),
                text("file"),
                text("2"),
                text("file.txt"),
                text("displayName"),
            ],
            ..Default::default()
        };
        if version >= 29 {
            frame.navigation_api_key = text("abcdef");
            frame.navigation_api_id = text("uvwxyz");
        }
        if version >= 30 {
            frame.navigation_api_state = text("js_serialized_state");
        }
        if version >= 31 {
            frame.protect_url_in_navigation_api = true;
        }
        if version >= 33 {
            frame.initiator_base_url_string = text("https://initiator.example.com/");
        }
        if !is_child {
            frame.http_body = HttpBodyData {
                http_content_type: text("foo/bar"),
                request_body: Some(RequestBodyData {
                    elements: vec![
                        ElementData::Bytes(b"first data block".to_vec()),
                        ElementData::File(FileData {
                            path: text("file.txt").unwrap_or_default(),
                            offset: 0,
                            length: u64::MAX,
                            // base::Time::FromSecondsSinceUnixEpoch(0.0) is the null time.
                            modification_time: TimeData { internal_value: 0 },
                        }),
                        ElementData::Bytes(b"data the second".to_vec()),
                    ],
                    identifier: 789,
                    contains_sensitive_info: false,
                }),
                contains_passwords: false,
            };
            frame
                .children
                .push(populate_frame_state_for_backwards_compat(true, version));
        }
        frame
    }

    /// `PopulatePageStateForBackwardsCompatTest` of the C++ test.
    fn populate_page_state_for_backwards_compat(version: i32) -> ExplodedPageState {
        ExplodedPageState {
            referenced_files: vec![text("file.txt")],
            top: populate_frame_state_for_backwards_compat(false, version),
        }
    }

    /// The legacy layout of version 25, round trip. The C++ test compares the
    /// bytes with `test_data/serialized_v25.dat`, which is not in the source tree.
    #[test]
    fn legacy_round_trip_of_the_version_25_state() {
        let expected = populate_page_state_for_backwards_compat(25);
        let encoded = legacy_encode_page_state_for_testing(&expected, 25).expect("encodes");
        let histograms = Histograms::default();
        let decoded =
            decode_page_state_with_digest(&encoded, &NoDigest, &histograms).expect("decodes");
        assert_eq!(decoded, expected);
        assert_eq!(histograms.samples(OLD_VERSIONS_HISTOGRAM), vec![25]);
    }

    /// The legacy part of `DeduplicateReferencedFiles`.
    #[test]
    fn deduplicate_referenced_files_legacy() {
        let empty_legacy = legacy_encode_page_state_for_testing(&ExplodedPageState::default(), 25)
            .expect("encodes");

        let mut pickle = Pickle::new();
        pickle.write_int(25);
        // Three referenced files, with non-adjacent duplicates.
        pickle.write_int(3);
        write_data(&mut pickle, &utf16_bytes("file2.txt")).expect("writes");
        write_data(&mut pickle, &utf16_bytes("file1.txt")).expect("writes");
        write_data(&mut pickle, &utf16_bytes("file2.txt")).expect("writes");
        // The serialized empty frame, without the pickle header, the version and
        // the empty referenced files.
        pickle.write_bytes(&empty_legacy[12..]);

        let output = decode_page_state(&pickle.as_bytes()).expect("decodes");
        assert_eq!(
            output.referenced_files,
            vec![text("file1.txt"), text("file2.txt")]
        );
    }

    fn utf16_bytes(value: &str) -> Vec<u8> {
        value.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// A document state with a form file, as version 14 and later write it.
    fn document_state_with_file(value_size: &str, values: &[&str]) -> Vec<Option<String16>> {
        let mut document_state = vec![
            text("magic"),
            text("form key"),
            text("1"),
            text("field"),
            text("file"),
            text(value_size),
        ];
        document_state.extend(values.iter().map(|value| text(value)));
        document_state
    }

    #[test]
    fn verify_referenced_files_reads_the_document_state() {
        // A triple (path, name, relative path), as version 14 and later write it.
        let top = FrameStateData {
            document_state: document_state_with_file("3", &["/tmp/a.txt", "a.txt", "rel"]),
            ..Default::default()
        };
        let mut state = ExplodedPageState {
            referenced_files: Vec::new(),
            top,
        };
        assert!(!verify_referenced_files_in_page_state(&state));
        state.referenced_files = vec![text("/tmp/a.txt")];
        assert!(verify_referenced_files_in_page_state(&state));
    }

    #[test]
    fn verify_referenced_files_accepts_the_version_13_pair() {
        // A pair of (path, display name), as versions before 14 write it.
        let top = FrameStateData {
            document_state: document_state_with_file("2", &["/tmp/b.txt", "b"]),
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: vec![text("/tmp/b.txt")],
            top,
        };
        assert!(verify_referenced_files_in_page_state(&state));
    }

    #[test]
    fn verify_referenced_files_rejects_a_bad_document_state() {
        // The value size 4 is neither 0, 2, nor a multiple of 3.
        let top = FrameStateData {
            document_state: document_state_with_file("4", &["a", "b", "c", "d"]),
            ..Default::default()
        };
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top,
        };
        assert!(!verify_referenced_files_in_page_state(&state));
    }

    #[test]
    fn verify_referenced_files_of_an_encoding_accepts_what_does_not_decode() {
        let histograms = Histograms::default();
        assert!(verify_referenced_files_in_encoded_page_state(
            &[1, 2, 3],
            &NoDigest,
            &histograms
        ));
    }

    #[test]
    fn legacy_long_target_needs_the_digest() {
        let long_name = "a".repeat(100);
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                target: text(&long_name),
                ..Default::default()
            },
        };
        // The names of version 24 and earlier are rebuilt. The layout of version 24
        // is the one of version 25.
        let encoded = legacy_encode_page_state_for_testing(&state, 24).expect("encodes");
        // Without a digest, the long name cannot be rebuilt, so it is damaged.
        assert_eq!(decode_page_state(&encoded), None);

        let histograms = Histograms::default();
        let decoded =
            decode_page_state_with_digest(&encoded, &FixedDigest, &histograms).expect("decodes");
        let target = decoded.top.target.expect("has a target");
        assert_ne!(target, text(&long_name).expect("text"));
    }

    #[test]
    fn legacy_count_is_checked_against_the_data() {
        // A count of referenced files far larger than the data that follows.
        let mut pickle = Pickle::new();
        pickle.write_int(25);
        pickle.write_int(i32::MAX);
        assert_eq!(decode_page_state(&pickle.as_bytes()), None);
    }

    #[test]
    fn legacy_frames_nested_too_deep_are_rejected() {
        let mut top = FrameStateData::default();
        for _ in 0..=MAX_DEPTH + 1 {
            top = FrameStateData {
                children: vec![top],
                ..Default::default()
            };
        }
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top,
        };
        let encoded = legacy_encode_page_state_for_testing(&state, 25).expect("encodes");
        assert_eq!(decode_page_state(&encoded), None);
    }

    #[test]
    fn truncated_data_is_rejected() {
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://truncated.example/"),
                ..Default::default()
            },
        };
        let encoded = encode_page_state(&state).expect("encodes");
        // The empty input is the empty state, so it is not truncated data.
        for len in 1..encoded.len() {
            assert_eq!(decode_page_state(&encoded[..len]), None, "length {len}");
        }
    }

    #[test]
    fn damaged_payload_is_rejected() {
        let state = ExplodedPageState {
            referenced_files: Vec::new(),
            top: FrameStateData {
                url_string: text("http://damaged.example/"),
                ..Default::default()
            },
        };
        let encoded = encode_page_state(&state).expect("encodes");
        // Every byte is changed to each value in turn. No change may make the
        // decoder panic; a change that still decodes is accepted.
        for at in 0..encoded.len() {
            for value in [0u8, 0xff, 0x80] {
                let mut damaged = encoded.clone();
                damaged[at] = value;
                let _ = decode_page_state(&damaged);
            }
        }
    }
}
