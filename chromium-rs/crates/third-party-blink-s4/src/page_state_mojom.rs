// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `third_party/blink/public/mojom/page_state/page_state.mojom`,
//! and their Mojo binary encoding: `mojom::PageState::Serialize` and
//! `mojom::PageState::Deserialize` of the C++ code.
//!
//! The generated code for this file is not in `chromium-mojom`, so the types
//! are written here with the names of the mojom file. The struct layout follows
//! `mojo/public/tools/mojom/mojom/generate/pack.py`, which computes the offset of
//! each field: the fields are placed in ordinal order, each in the first gap
//! that it fits in, and a nullable reference is a `bool` flag followed by its
//! pointer. Pointers are relative to their own position. A `String16` and a
//! `Time` are structs (their typemaps read the struct), so each of them is a
//! pointer to a struct.
//!
//! Decoding checks the sizes, the alignment, the bounds and the UTF-8 of every
//! `string`, and refuses a value that the generated code would reject. The
//! nesting of frames is limited to [`MAX_DEPTH`], so that a damaged message
//! cannot exhaust the stack.
//!
//! The packing of the generator is not checked against generated C++ code, since
//! that code is not in the source tree.

use std::sync::OnceLock;

use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;

/// `mojo_base.mojom.String16`: the text of a `std::u16string`. The code units may
/// be any values, so it is not a Rust `String`.
pub type String16 = Vec<u16>;

/// The nesting of frames that decoding accepts.
pub const MAX_DEPTH: usize = 512;

/// `blink.mojom.ScrollRestorationType`, which is extensible: a value that this
/// code does not know is kept as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollRestorationType(pub i32);

impl ScrollRestorationType {
    pub const AUTO: Self = Self(0);
    pub const MANUAL: Self = Self(1);
}

/// `mojo_base.mojom.Time`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeData {
    pub internal_value: i64,
}

/// `gfx.mojom.Point`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointData {
    pub x: i32,
    pub y: i32,
}

/// `gfx.mojom.PointF`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointFData {
    pub x: f32,
    pub y: f32,
}

/// `url.mojom.Url`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlData {
    pub url: String,
}

/// `blink.mojom.File`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileData {
    pub path: String16,
    pub offset: u64,
    pub length: u64,
    pub modification_time: TimeData,
}

/// `blink.mojom.DEPRECATED_FileSystemFile`. It is read and then ignored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeprecatedFileSystemFileData {
    pub filesystem_url: UrlData,
    pub offset: u64,
    pub length: u64,
    pub modification_time: TimeData,
}

/// `blink.mojom.Element`, a union.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElementData {
    BlobUuid(String),
    Bytes(Vec<u8>),
    File(FileData),
    DeprecatedFileSystemFile(DeprecatedFileSystemFileData),
}

/// `blink.mojom.RequestBody`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestBodyData {
    pub elements: Vec<ElementData>,
    pub identifier: i64,
    pub contains_sensitive_info: bool,
}

/// `blink.mojom.HttpBody`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpBodyData {
    pub http_content_type: Option<String16>,
    pub request_body: Option<RequestBodyData>,
    pub contains_passwords: bool,
}

/// `blink.mojom.ViewState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewStateData {
    pub visual_viewport_scroll_offset: PointFData,
    pub scroll_offset: PointData,
    pub page_scale_factor: f64,
    pub scroll_anchor_selector: Option<String16>,
    pub scroll_anchor_offset: Option<PointFData>,
    pub scroll_anchor_simhash: u64,
}

/// `blink.mojom.FrameState`.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameStateData {
    pub url_string: Option<String16>,
    pub referrer: Option<String16>,
    pub target: Option<String16>,
    pub state_object: Option<String16>,
    pub document_state: Vec<Option<String16>>,
    pub scroll_restoration_type: ScrollRestorationType,
    pub view_state: Option<ViewStateData>,
    pub item_sequence_number: i64,
    pub document_sequence_number: i64,
    pub referrer_policy: ReferrerPolicy,
    pub http_body: HttpBodyData,
    pub children: Vec<FrameStateData>,
    /// `string?`: the serialized origin, which is UTF-8 text.
    pub initiator_origin: Option<String>,
    pub navigation_api_key: Option<String16>,
    pub navigation_api_id: Option<String16>,
    pub navigation_api_state: Option<String16>,
    pub protect_url_in_navigation_api: bool,
    pub initiator_base_url_string: Option<String16>,
}

impl Default for FrameStateData {
    /// The defaults of `ExplodedFrameState`: the referrer policy is `kDefault`,
    /// and the scroll restoration is `kAuto`.
    fn default() -> Self {
        Self {
            url_string: None,
            referrer: None,
            target: None,
            state_object: None,
            document_state: Vec::new(),
            scroll_restoration_type: ScrollRestorationType::AUTO,
            view_state: None,
            item_sequence_number: 0,
            document_sequence_number: 0,
            referrer_policy: ReferrerPolicy::kDefault,
            http_body: HttpBodyData::default(),
            children: Vec::new(),
            initiator_origin: None,
            navigation_api_key: None,
            navigation_api_id: None,
            navigation_api_state: None,
            protect_url_in_navigation_api: false,
            initiator_base_url_string: None,
        }
    }
}

/// `blink.mojom.PageState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageStateData {
    pub referenced_files: Vec<Option<String16>>,
    pub top: FrameStateData,
}

/// The kinds of the fields, with their sizes in the struct, as `pack.py`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bool,
    /// `int32`, `uint32`, `float` and enums.
    Four,
    /// `int64`, `uint64`, `double`, and every reference (a pointer).
    Eight,
}

impl Kind {
    fn size(self) -> usize {
        match self {
            Kind::Bool => 1,
            Kind::Four => 4,
            Kind::Eight => 8,
        }
    }

    fn align(self) -> usize {
        match self {
            Kind::Bool => 1,
            Kind::Four => 4,
            Kind::Eight => 8,
        }
    }
}

/// A field as declared in the mojom file. The ordinal is the index in the list.
#[derive(Clone, Copy, Debug)]
struct Decl {
    kind: Kind,
    /// A `?` reference: it is a `bool` flag and a pointer.
    nullable: bool,
    min_version: u32,
}

const fn field(kind: Kind) -> Decl {
    Decl {
        kind,
        nullable: false,
        min_version: 0,
    }
}

const fn nullable(kind: Kind) -> Decl {
    Decl {
        kind,
        nullable: true,
        min_version: 0,
    }
}

const fn since(decl: Decl, min_version: u32) -> Decl {
    Decl {
        min_version,
        ..decl
    }
}

/// A packed field, as `PackedField` of `pack.py`.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The index of the declaration.
    decl: usize,
    /// 0 for the flag of a nullable field or any other field, 1 for its value.
    sub: u8,
    kind: Kind,
    min_version: u32,
    offset: usize,
    bit: u8,
}

impl Place {
    fn new(decl: usize, sub: u8, kind: Kind, min_version: u32) -> Self {
        Self {
            decl,
            sub,
            kind,
            min_version,
            offset: 0,
            bit: 0,
        }
    }
}

/// The layout of a struct: the offset of each field, from the end of the header.
#[derive(Debug)]
struct Layout {
    places: Vec<Place>,
    version: u32,
}

/// `GetPad`.
fn pad(offset: usize, alignment: usize) -> usize {
    (alignment - offset % alignment) % alignment
}

/// `GetFieldOffset`: the offset and the bit of `field` after `last`.
fn field_offset_after(field: &Place, last: &Place) -> (usize, u8) {
    if field.kind == Kind::Bool && last.kind == Kind::Bool && last.bit < 7 {
        return (last.offset, last.bit + 1);
    }
    let offset = last.offset + last.kind.size();
    (offset + pad(offset, field.kind.align()), 0)
}

/// `PackedStruct`: the packing of the fields of a struct.
fn pack(decls: &[Decl]) -> Layout {
    let mut src = Vec::new();
    for (index, decl) in decls.iter().enumerate() {
        if decl.nullable {
            src.push(Place::new(index, 0, Kind::Bool, decl.min_version));
            src.push(Place::new(index, 1, decl.kind, decl.min_version));
        } else {
            src.push(Place::new(index, 0, decl.kind, decl.min_version));
        }
    }
    // Every field is placed in the first gap that it fits in.
    let mut dst: Vec<Place> = Vec::with_capacity(src.len());
    for (n, candidate) in src.into_iter().enumerate() {
        let mut field = candidate;
        if n == 0 {
            dst.push(field);
            continue;
        }
        let mut placed = false;
        for i in 1..dst.len() {
            let (offset, bit) = field_offset_after(&field, &dst[i - 1]);
            if offset + field.kind.size() <= dst[i].offset {
                field.offset = offset;
                field.bit = bit;
                dst.insert(i, field);
                placed = true;
                break;
            }
        }
        if !placed {
            let last = dst[dst.len() - 1];
            let (offset, bit) = field_offset_after(&field, &last);
            field.offset = offset;
            field.bit = bit;
            dst.push(field);
        }
    }
    let version = decls.iter().map(|decl| decl.min_version).max().unwrap_or(0);
    Layout {
        places: dst,
        version,
    }
}

impl Layout {
    /// `GetPayloadSizeUpToField` over the fields of `version` or earlier: the
    /// size of the payload, which follows the 8-byte header.
    fn payload_size(&self, version: u32) -> usize {
        let end = self
            .places
            .iter()
            .filter(|place| place.min_version <= version)
            .map(|place| place.offset + place.kind.size())
            .max()
            .unwrap_or(0);
        end + pad(end, 8)
    }

    /// The place of the field `decl`, with sub ordinal `sub`.
    fn place(&self, decl: usize, sub: u8) -> Place {
        match self
            .places
            .iter()
            .find(|place| place.decl == decl && place.sub == sub)
        {
            Some(place) => *place,
            // Every declaration has a placed field for each sub ordinal that
            // `pack` creates, and the callers use only those.
            None => unreachable!("no placed field {decl} {sub}"),
        }
    }
}

/// The header of a struct or an array, which is 8 bytes.
const HEADER_SIZE: usize = 8;

fn round8(size: usize) -> usize {
    size + pad(size, 8)
}

fn layout_of(cell: &'static OnceLock<Layout>, decls: &[Decl]) -> &'static Layout {
    cell.get_or_init(|| pack(decls))
}

const TIME_DECLS: &[Decl] = &[field(Kind::Eight)];
const STRING16_DECLS: &[Decl] = &[field(Kind::Eight)];
const POINT_DECLS: &[Decl] = &[field(Kind::Four), field(Kind::Four)];
const POINTF_DECLS: &[Decl] = &[field(Kind::Four), field(Kind::Four)];
const URL_DECLS: &[Decl] = &[field(Kind::Eight)];
const FILE_DECLS: &[Decl] = &[
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
];
const DEPRECATED_FILE_DECLS: &[Decl] = &[
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
];
const REQUEST_BODY_DECLS: &[Decl] = &[field(Kind::Eight), field(Kind::Eight), field(Kind::Bool)];
const HTTP_BODY_DECLS: &[Decl] = &[
    nullable(Kind::Eight),
    nullable(Kind::Eight),
    field(Kind::Bool),
];
const VIEW_STATE_DECLS: &[Decl] = &[
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
    since(nullable(Kind::Eight), 1),
    since(nullable(Kind::Eight), 1),
    since(field(Kind::Eight), 1),
];
const FRAME_STATE_DECLS: &[Decl] = &[
    nullable(Kind::Eight),
    nullable(Kind::Eight),
    nullable(Kind::Eight),
    nullable(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Four),
    nullable(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Eight),
    field(Kind::Four),
    field(Kind::Eight),
    field(Kind::Eight),
    since(nullable(Kind::Eight), 2),
    since(nullable(Kind::Eight), 3),
    since(nullable(Kind::Eight), 3),
    since(nullable(Kind::Eight), 4),
    since(field(Kind::Bool), 5),
    since(nullable(Kind::Eight), 6),
];
const PAGE_STATE_DECLS: &[Decl] = &[field(Kind::Eight), field(Kind::Eight)];

/// The decl indexes of the fields of each struct.
mod index {
    pub const TIME_VALUE: usize = 0;
    pub const POINT_X: usize = 0;
    pub const POINT_Y: usize = 1;
    pub const URL_URL: usize = 0;
    pub const FILE_PATH: usize = 0;
    pub const FILE_OFFSET: usize = 1;
    pub const FILE_LENGTH: usize = 2;
    pub const FILE_TIME: usize = 3;
    pub const DEPRECATED_URL: usize = 0;
    pub const DEPRECATED_OFFSET: usize = 1;
    pub const DEPRECATED_LENGTH: usize = 2;
    pub const DEPRECATED_TIME: usize = 3;
    pub const REQUEST_ELEMENTS: usize = 0;
    pub const REQUEST_IDENTIFIER: usize = 1;
    pub const REQUEST_CONTAINS_SENSITIVE: usize = 2;
    pub const HTTP_CONTENT_TYPE: usize = 0;
    pub const HTTP_REQUEST_BODY: usize = 1;
    pub const HTTP_CONTAINS_PASSWORDS: usize = 2;
    pub const VIEW_VISUAL_OFFSET: usize = 0;
    pub const VIEW_SCROLL_OFFSET: usize = 1;
    pub const VIEW_SCALE: usize = 2;
    pub const VIEW_ANCHOR_SELECTOR: usize = 3;
    pub const VIEW_ANCHOR_OFFSET: usize = 4;
    pub const VIEW_SIMHASH: usize = 5;
    pub const FRAME_URL: usize = 0;
    pub const FRAME_REFERRER: usize = 1;
    pub const FRAME_TARGET: usize = 2;
    pub const FRAME_STATE_OBJECT: usize = 3;
    pub const FRAME_DOCUMENT_STATE: usize = 4;
    pub const FRAME_SCROLL_RESTORATION: usize = 5;
    pub const FRAME_VIEW_STATE: usize = 6;
    pub const FRAME_ITEM_SEQUENCE: usize = 7;
    pub const FRAME_DOCUMENT_SEQUENCE: usize = 8;
    pub const FRAME_REFERRER_POLICY: usize = 9;
    pub const FRAME_HTTP_BODY: usize = 10;
    pub const FRAME_CHILDREN: usize = 11;
    pub const FRAME_INITIATOR_ORIGIN: usize = 12;
    pub const FRAME_NAVIGATION_API_KEY: usize = 13;
    pub const FRAME_NAVIGATION_API_ID: usize = 14;
    pub const FRAME_NAVIGATION_API_STATE: usize = 15;
    pub const FRAME_PROTECT_URL: usize = 16;
    pub const FRAME_INITIATOR_BASE_URL: usize = 17;
    pub const PAGE_REFERENCED_FILES: usize = 0;
    pub const PAGE_TOP: usize = 1;
}

static TIME_LAYOUT: OnceLock<Layout> = OnceLock::new();
static STRING16_LAYOUT: OnceLock<Layout> = OnceLock::new();
static POINT_LAYOUT: OnceLock<Layout> = OnceLock::new();
static POINTF_LAYOUT: OnceLock<Layout> = OnceLock::new();
static URL_LAYOUT: OnceLock<Layout> = OnceLock::new();
static FILE_LAYOUT: OnceLock<Layout> = OnceLock::new();
static DEPRECATED_FILE_LAYOUT: OnceLock<Layout> = OnceLock::new();
static REQUEST_BODY_LAYOUT: OnceLock<Layout> = OnceLock::new();
static HTTP_BODY_LAYOUT: OnceLock<Layout> = OnceLock::new();
static VIEW_STATE_LAYOUT: OnceLock<Layout> = OnceLock::new();
static FRAME_STATE_LAYOUT: OnceLock<Layout> = OnceLock::new();
static PAGE_STATE_LAYOUT: OnceLock<Layout> = OnceLock::new();

fn time_layout() -> &'static Layout {
    layout_of(&TIME_LAYOUT, TIME_DECLS)
}
fn string16_layout() -> &'static Layout {
    layout_of(&STRING16_LAYOUT, STRING16_DECLS)
}
fn point_layout() -> &'static Layout {
    layout_of(&POINT_LAYOUT, POINT_DECLS)
}
fn pointf_layout() -> &'static Layout {
    layout_of(&POINTF_LAYOUT, POINTF_DECLS)
}
fn url_layout() -> &'static Layout {
    layout_of(&URL_LAYOUT, URL_DECLS)
}
fn file_layout() -> &'static Layout {
    layout_of(&FILE_LAYOUT, FILE_DECLS)
}
fn deprecated_file_layout() -> &'static Layout {
    layout_of(&DEPRECATED_FILE_LAYOUT, DEPRECATED_FILE_DECLS)
}
fn request_body_layout() -> &'static Layout {
    layout_of(&REQUEST_BODY_LAYOUT, REQUEST_BODY_DECLS)
}
fn http_body_layout() -> &'static Layout {
    layout_of(&HTTP_BODY_LAYOUT, HTTP_BODY_DECLS)
}
fn view_state_layout() -> &'static Layout {
    layout_of(&VIEW_STATE_LAYOUT, VIEW_STATE_DECLS)
}
fn frame_state_layout() -> &'static Layout {
    layout_of(&FRAME_STATE_LAYOUT, FRAME_STATE_DECLS)
}
fn page_state_layout() -> &'static Layout {
    layout_of(&PAGE_STATE_LAYOUT, PAGE_STATE_DECLS)
}

/// The union tags of `Element`, which are the ordinals of its members.
const ELEMENT_BLOB_UUID: u32 = 0;
const ELEMENT_BYTES: u32 = 1;
const ELEMENT_FILE: u32 = 2;
const ELEMENT_DEPRECATED_FILE_SYSTEM_FILE: u32 = 3;

// ----------------------------------------------------------------------------
// Encoding

/// The bytes of a message that is being encoded. Objects are appended, as the
/// Mojo encoder does, so each pointer points forward.
struct Encoder {
    buf: Vec<u8>,
}

impl Encoder {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Appends a zeroed object of `size` bytes, rounded up to 8, and returns its
    /// position.
    fn alloc(&mut self, size: usize) -> usize {
        let pos = self.buf.len();
        self.buf.resize(pos + round8(size), 0);
        pos
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.buf[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// Writes a pointer at `at` to the object at `target`: the offset of the
    /// object from the pointer.
    fn put_pointer(&mut self, at: usize, target: usize) {
        let offset = (target - at) as u64;
        self.put(at, &offset.to_le_bytes());
    }

    fn put_bool(&mut self, at: usize, bit: u8, value: bool) {
        if value {
            self.buf[at] |= 1 << bit;
        }
    }

    fn put_header(&mut self, pos: usize, num_bytes: usize, version: u32) {
        self.put(pos, &(num_bytes as u32).to_le_bytes());
        self.put(pos + 4, &version.to_le_bytes());
    }

    /// Allocates a struct with `layout` and writes its header.
    fn start_struct(&mut self, layout: &Layout) -> usize {
        let payload = layout.payload_size(layout.version);
        let pos = self.alloc(HEADER_SIZE + payload);
        self.put_header(pos, HEADER_SIZE + payload, layout.version);
        pos
    }

    /// Allocates an array of `count` elements of `elem_size` bytes, writes its
    /// header and returns its position.
    fn start_array(&mut self, count: usize, elem_size: usize) -> usize {
        let num_bytes = HEADER_SIZE + count * elem_size;
        let pos = self.alloc(num_bytes);
        self.put(pos, &(num_bytes as u32).to_le_bytes());
        self.put(pos + 4, &(count as u32).to_le_bytes());
        pos
    }
}

/// The position of the field `decl` of the struct at `pos`.
fn field_pos(layout: &Layout, pos: usize, decl: usize, sub: u8) -> (usize, u8) {
    let place = layout.place(decl, sub);
    (pos + HEADER_SIZE + place.offset, place.bit)
}

fn encode_time(enc: &mut Encoder, time: &TimeData) -> usize {
    let layout = time_layout();
    let pos = enc.start_struct(layout);
    let (at, _) = field_pos(layout, pos, index::TIME_VALUE, 0);
    enc.put(at, &time.internal_value.to_le_bytes());
    pos
}

/// Writes a `String16` struct for `text`.
fn encode_string16(enc: &mut Encoder, text: &[u16]) -> usize {
    let layout = string16_layout();
    let pos = enc.start_struct(layout);
    let array = encode_array_of_u16(enc, text);
    let (at, _) = field_pos(layout, pos, 0, 0);
    enc.put_pointer(at, array);
    pos
}

fn encode_array_of_u16(enc: &mut Encoder, units: &[u16]) -> usize {
    let pos = enc.start_array(units.len(), 2);
    for (i, unit) in units.iter().enumerate() {
        enc.put(pos + HEADER_SIZE + 2 * i, &unit.to_le_bytes());
    }
    pos
}

/// Writes an `array<uint8>`, which is the wire form of a `string` too.
fn encode_array_of_u8(enc: &mut Encoder, bytes: &[u8]) -> usize {
    let pos = enc.start_array(bytes.len(), 1);
    enc.put(pos + HEADER_SIZE, bytes);
    pos
}

fn encode_point(enc: &mut Encoder, point: &PointData) -> usize {
    let layout = point_layout();
    let pos = enc.start_struct(layout);
    let (x, _) = field_pos(layout, pos, index::POINT_X, 0);
    enc.put(x, &point.x.to_le_bytes());
    let (y, _) = field_pos(layout, pos, index::POINT_Y, 0);
    enc.put(y, &point.y.to_le_bytes());
    pos
}

fn encode_point_f(enc: &mut Encoder, point: &PointFData) -> usize {
    let layout = pointf_layout();
    let pos = enc.start_struct(layout);
    let (x, _) = field_pos(layout, pos, index::POINT_X, 0);
    enc.put(x, &point.x.to_le_bytes());
    let (y, _) = field_pos(layout, pos, index::POINT_Y, 0);
    enc.put(y, &point.y.to_le_bytes());
    pos
}

fn encode_url(enc: &mut Encoder, url: &UrlData) -> usize {
    let layout = url_layout();
    let pos = enc.start_struct(layout);
    let text = encode_array_of_u8(enc, url.url.as_bytes());
    let (at, _) = field_pos(layout, pos, index::URL_URL, 0);
    enc.put_pointer(at, text);
    pos
}

fn encode_file(enc: &mut Encoder, file: &FileData) -> usize {
    let layout = file_layout();
    let pos = enc.start_struct(layout);
    let path = encode_string16(enc, &file.path);
    let (at, _) = field_pos(layout, pos, index::FILE_PATH, 0);
    enc.put_pointer(at, path);
    let (at, _) = field_pos(layout, pos, index::FILE_OFFSET, 0);
    enc.put(at, &file.offset.to_le_bytes());
    let (at, _) = field_pos(layout, pos, index::FILE_LENGTH, 0);
    enc.put(at, &file.length.to_le_bytes());
    let time = encode_time(enc, &file.modification_time);
    let (at, _) = field_pos(layout, pos, index::FILE_TIME, 0);
    enc.put_pointer(at, time);
    pos
}

fn encode_deprecated_file_system_file(
    enc: &mut Encoder,
    file: &DeprecatedFileSystemFileData,
) -> usize {
    let layout = deprecated_file_layout();
    let pos = enc.start_struct(layout);
    let url = encode_url(enc, &file.filesystem_url);
    let (at, _) = field_pos(layout, pos, index::DEPRECATED_URL, 0);
    enc.put_pointer(at, url);
    let (at, _) = field_pos(layout, pos, index::DEPRECATED_OFFSET, 0);
    enc.put(at, &file.offset.to_le_bytes());
    let (at, _) = field_pos(layout, pos, index::DEPRECATED_LENGTH, 0);
    enc.put(at, &file.length.to_le_bytes());
    let time = encode_time(enc, &file.modification_time);
    let (at, _) = field_pos(layout, pos, index::DEPRECATED_TIME, 0);
    enc.put_pointer(at, time);
    pos
}

/// Writes an inline `Element` union at `at`.
fn encode_element(enc: &mut Encoder, at: usize, element: &ElementData) {
    let (tag, child) = match element {
        ElementData::BlobUuid(uuid) => {
            (ELEMENT_BLOB_UUID, encode_array_of_u8(enc, uuid.as_bytes()))
        }
        ElementData::Bytes(bytes) => (ELEMENT_BYTES, encode_array_of_u8(enc, bytes)),
        ElementData::File(file) => (ELEMENT_FILE, encode_file(enc, file)),
        ElementData::DeprecatedFileSystemFile(file) => (
            ELEMENT_DEPRECATED_FILE_SYSTEM_FILE,
            encode_deprecated_file_system_file(enc, file),
        ),
    };
    enc.put(at, &16u32.to_le_bytes());
    enc.put(at + 4, &tag.to_le_bytes());
    enc.put_pointer(at + 8, child);
}

fn encode_request_body(enc: &mut Encoder, body: &RequestBodyData) -> usize {
    let layout = request_body_layout();
    let pos = enc.start_struct(layout);
    let elements = enc.start_array(body.elements.len(), 16);
    for (i, element) in body.elements.iter().enumerate() {
        encode_element(enc, elements + HEADER_SIZE + 16 * i, element);
    }
    let (at, _) = field_pos(layout, pos, index::REQUEST_ELEMENTS, 0);
    enc.put_pointer(at, elements);
    let (at, _) = field_pos(layout, pos, index::REQUEST_IDENTIFIER, 0);
    enc.put(at, &body.identifier.to_le_bytes());
    let (at, bit) = field_pos(layout, pos, index::REQUEST_CONTAINS_SENSITIVE, 0);
    enc.put_bool(at, bit, body.contains_sensitive_info);
    pos
}

fn encode_http_body(enc: &mut Encoder, body: &HttpBodyData) -> usize {
    let layout = http_body_layout();
    let pos = enc.start_struct(layout);
    if let Some(content_type) = &body.http_content_type {
        let child = encode_string16(enc, content_type);
        set_nullable(enc, layout, pos, index::HTTP_CONTENT_TYPE, child);
    }
    if let Some(request_body) = &body.request_body {
        let child = encode_request_body(enc, request_body);
        set_nullable(enc, layout, pos, index::HTTP_REQUEST_BODY, child);
    }
    let (at, bit) = field_pos(layout, pos, index::HTTP_CONTAINS_PASSWORDS, 0);
    enc.put_bool(at, bit, body.contains_passwords);
    pos
}

/// Sets the flag and the pointer of a nullable field whose value is at `child`.
fn set_nullable(enc: &mut Encoder, layout: &Layout, pos: usize, decl: usize, child: usize) {
    let (flag, bit) = field_pos(layout, pos, decl, 0);
    enc.put_bool(flag, bit, true);
    let (value, _) = field_pos(layout, pos, decl, 1);
    enc.put_pointer(value, child);
}

fn encode_view_state(enc: &mut Encoder, state: &ViewStateData) -> usize {
    let layout = view_state_layout();
    let pos = enc.start_struct(layout);
    let visual = encode_point_f(enc, &state.visual_viewport_scroll_offset);
    let (at, _) = field_pos(layout, pos, index::VIEW_VISUAL_OFFSET, 0);
    enc.put_pointer(at, visual);
    let scroll = encode_point(enc, &state.scroll_offset);
    let (at, _) = field_pos(layout, pos, index::VIEW_SCROLL_OFFSET, 0);
    enc.put_pointer(at, scroll);
    let (at, _) = field_pos(layout, pos, index::VIEW_SCALE, 0);
    enc.put(at, &state.page_scale_factor.to_le_bytes());
    if let Some(selector) = &state.scroll_anchor_selector {
        let child = encode_string16(enc, selector);
        set_nullable(enc, layout, pos, index::VIEW_ANCHOR_SELECTOR, child);
    }
    if let Some(offset) = &state.scroll_anchor_offset {
        let child = encode_point_f(enc, offset);
        set_nullable(enc, layout, pos, index::VIEW_ANCHOR_OFFSET, child);
    }
    let (at, _) = field_pos(layout, pos, index::VIEW_SIMHASH, 0);
    enc.put(at, &state.scroll_anchor_simhash.to_le_bytes());
    pos
}

fn encode_optional_string16_array(enc: &mut Encoder, strings: &[Option<String16>]) -> usize {
    let pos = enc.start_array(strings.len(), 8);
    for (i, string) in strings.iter().enumerate() {
        if let Some(text) = string {
            let child = encode_string16(enc, text);
            enc.put_pointer(pos + HEADER_SIZE + 8 * i, child);
        }
    }
    pos
}

fn encode_frame_state(enc: &mut Encoder, state: &FrameStateData) -> usize {
    let layout = frame_state_layout();
    let pos = enc.start_struct(layout);
    let strings = [
        (index::FRAME_URL, &state.url_string),
        (index::FRAME_REFERRER, &state.referrer),
        (index::FRAME_TARGET, &state.target),
        (index::FRAME_STATE_OBJECT, &state.state_object),
    ];
    for (decl, value) in strings {
        if let Some(text) = value {
            let child = encode_string16(enc, text);
            set_nullable(enc, layout, pos, decl, child);
        }
    }
    let document_state = encode_optional_string16_array(enc, &state.document_state);
    let (at, _) = field_pos(layout, pos, index::FRAME_DOCUMENT_STATE, 0);
    enc.put_pointer(at, document_state);
    let (at, _) = field_pos(layout, pos, index::FRAME_SCROLL_RESTORATION, 0);
    enc.put(at, &state.scroll_restoration_type.0.to_le_bytes());
    if let Some(view) = &state.view_state {
        let child = encode_view_state(enc, view);
        set_nullable(enc, layout, pos, index::FRAME_VIEW_STATE, child);
    }
    let (at, _) = field_pos(layout, pos, index::FRAME_ITEM_SEQUENCE, 0);
    enc.put(at, &state.item_sequence_number.to_le_bytes());
    let (at, _) = field_pos(layout, pos, index::FRAME_DOCUMENT_SEQUENCE, 0);
    enc.put(at, &state.document_sequence_number.to_le_bytes());
    let (at, _) = field_pos(layout, pos, index::FRAME_REFERRER_POLICY, 0);
    enc.put(at, &(state.referrer_policy as i32).to_le_bytes());
    let http_body = encode_http_body(enc, &state.http_body);
    let (at, _) = field_pos(layout, pos, index::FRAME_HTTP_BODY, 0);
    enc.put_pointer(at, http_body);
    let children = enc.start_array(state.children.len(), 8);
    for (i, child) in state.children.iter().enumerate() {
        let frame = encode_frame_state(enc, child);
        enc.put_pointer(children + HEADER_SIZE + 8 * i, frame);
    }
    let (at, _) = field_pos(layout, pos, index::FRAME_CHILDREN, 0);
    enc.put_pointer(at, children);
    if let Some(origin) = &state.initiator_origin {
        let child = encode_array_of_u8(enc, origin.as_bytes());
        set_nullable(enc, layout, pos, index::FRAME_INITIATOR_ORIGIN, child);
    }
    let optional = [
        (index::FRAME_NAVIGATION_API_KEY, &state.navigation_api_key),
        (index::FRAME_NAVIGATION_API_ID, &state.navigation_api_id),
        (
            index::FRAME_NAVIGATION_API_STATE,
            &state.navigation_api_state,
        ),
        (
            index::FRAME_INITIATOR_BASE_URL,
            &state.initiator_base_url_string,
        ),
    ];
    for (decl, value) in optional {
        if let Some(text) = value {
            let child = encode_string16(enc, text);
            set_nullable(enc, layout, pos, decl, child);
        }
    }
    let (at, bit) = field_pos(layout, pos, index::FRAME_PROTECT_URL, 0);
    enc.put_bool(at, bit, state.protect_url_in_navigation_api);
    pos
}

fn encode_page_state(enc: &mut Encoder, page: &PageStateData) -> usize {
    let layout = page_state_layout();
    let pos = enc.start_struct(layout);
    let referenced = encode_optional_string16_array(enc, &page.referenced_files);
    let (at, _) = field_pos(layout, pos, index::PAGE_REFERENCED_FILES, 0);
    enc.put_pointer(at, referenced);
    let top = encode_frame_state(enc, &page.top);
    let (at, _) = field_pos(layout, pos, index::PAGE_TOP, 0);
    enc.put_pointer(at, top);
    pos
}

/// `mojom::PageState::Serialize`: the encoding of the page state, whose root
/// struct is at the start.
pub fn serialize(page: &PageStateData) -> Vec<u8> {
    let mut enc = Encoder::new();
    let root = encode_page_state(&mut enc, page);
    debug_assert_eq!(root, 0);
    enc.buf
}

// ----------------------------------------------------------------------------
// Decoding

/// Reads the values of a message, and refuses what is not a valid encoding.
struct Decoder<'a> {
    data: &'a [u8],
}

impl<'a> Decoder<'a> {
    fn bytes(&self, at: usize, len: usize) -> Option<&'a [u8]> {
        let end = at.checked_add(len)?;
        self.data.get(at..end)
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(at, 4)?.try_into().ok()?))
    }

    fn i32_at(&self, at: usize) -> Option<i32> {
        Some(i32::from_le_bytes(self.bytes(at, 4)?.try_into().ok()?))
    }

    fn u64_at(&self, at: usize) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(at, 8)?.try_into().ok()?))
    }

    fn i64_at(&self, at: usize) -> Option<i64> {
        Some(i64::from_le_bytes(self.bytes(at, 8)?.try_into().ok()?))
    }

    fn f32_at(&self, at: usize) -> Option<f32> {
        Some(f32::from_le_bytes(self.bytes(at, 4)?.try_into().ok()?))
    }

    fn f64_at(&self, at: usize) -> Option<f64> {
        Some(f64::from_le_bytes(self.bytes(at, 8)?.try_into().ok()?))
    }

    fn bool_at(&self, at: usize, bit: u8) -> Option<bool> {
        let byte = *self.data.get(at)?;
        Some(byte & (1 << bit) != 0)
    }

    /// The target of the pointer at `at`: `None` for a null pointer. A pointer
    /// must point into the message, at a multiple of 8.
    fn pointer_at(&self, at: usize) -> Option<Option<usize>> {
        let offset = self.u64_at(at)?;
        if offset == 0 {
            return Some(None);
        }
        let target = at.checked_add(usize::try_from(offset).ok()?)?;
        if target >= self.data.len() || !target.is_multiple_of(8) {
            return None;
        }
        Some(Some(target))
    }

    /// The pointer at `at`, which must not be null.
    fn required_pointer_at(&self, at: usize) -> Option<usize> {
        self.pointer_at(at)?
    }

    /// Checks the header of a struct at `pos` and returns its version. The struct
    /// must fit in the message and hold the fields of its version.
    fn struct_header(&self, pos: usize, layout: &Layout) -> Option<u32> {
        if !pos.is_multiple_of(8) {
            return None;
        }
        let num_bytes = self.u32_at(pos)? as usize;
        let version = self.u32_at(pos + 4)?;
        if num_bytes < HEADER_SIZE || !num_bytes.is_multiple_of(8) {
            return None;
        }
        let end = pos.checked_add(num_bytes)?;
        if end > self.data.len() {
            return None;
        }
        let known = version.min(layout.version);
        if num_bytes < HEADER_SIZE + layout.payload_size(known) {
            return None;
        }
        Some(version)
    }

    /// Checks the header of an array of `elem_size` elements at `pos` and returns
    /// its count. The count must match the size of the header, and the array must
    /// fit in the message.
    fn array_header(&self, pos: usize, elem_size: usize) -> Option<usize> {
        if !pos.is_multiple_of(8) {
            return None;
        }
        let num_bytes = self.u32_at(pos)? as usize;
        let count = self.u32_at(pos + 4)? as usize;
        if num_bytes != HEADER_SIZE.checked_add(count.checked_mul(elem_size)?)? {
            return None;
        }
        let end = pos.checked_add(num_bytes)?;
        if end > self.data.len() {
            return None;
        }
        Some(count)
    }

    fn decode_u16_array(&self, pos: usize) -> Option<String16> {
        let count = self.array_header(pos, 2)?;
        (0..count)
            .map(|i| {
                let bytes = self.bytes(pos + HEADER_SIZE + 2 * i, 2)?;
                Some(u16::from_le_bytes([bytes[0], bytes[1]]))
            })
            .collect()
    }

    fn decode_u8_array(&self, pos: usize) -> Option<Vec<u8>> {
        let count = self.array_header(pos, 1)?;
        Some(self.bytes(pos + HEADER_SIZE, count)?.to_vec())
    }

    /// An array of `string`: it must be UTF-8.
    fn decode_utf8_array(&self, pos: usize) -> Option<String> {
        String::from_utf8(self.decode_u8_array(pos)?).ok()
    }

    fn decode_string16(&self, pos: usize) -> Option<String16> {
        let layout = string16_layout();
        self.struct_header(pos, layout)?;
        let (at, _) = field_pos(layout, pos, 0, 0);
        self.decode_u16_array(self.required_pointer_at(at)?)
    }

    fn decode_time(&self, pos: usize) -> Option<TimeData> {
        let layout = time_layout();
        self.struct_header(pos, layout)?;
        let (at, _) = field_pos(layout, pos, index::TIME_VALUE, 0);
        Some(TimeData {
            internal_value: self.i64_at(at)?,
        })
    }

    fn decode_point(&self, pos: usize) -> Option<PointData> {
        let layout = point_layout();
        self.struct_header(pos, layout)?;
        let (x, _) = field_pos(layout, pos, index::POINT_X, 0);
        let (y, _) = field_pos(layout, pos, index::POINT_Y, 0);
        Some(PointData {
            x: self.i32_at(x)?,
            y: self.i32_at(y)?,
        })
    }

    fn decode_point_f(&self, pos: usize) -> Option<PointFData> {
        let layout = pointf_layout();
        self.struct_header(pos, layout)?;
        let (x, _) = field_pos(layout, pos, index::POINT_X, 0);
        let (y, _) = field_pos(layout, pos, index::POINT_Y, 0);
        Some(PointFData {
            x: self.f32_at(x)?,
            y: self.f32_at(y)?,
        })
    }

    fn decode_url(&self, pos: usize) -> Option<UrlData> {
        let layout = url_layout();
        self.struct_header(pos, layout)?;
        let (at, _) = field_pos(layout, pos, index::URL_URL, 0);
        Some(UrlData {
            url: self.decode_utf8_array(self.required_pointer_at(at)?)?,
        })
    }

    fn decode_file(&self, pos: usize) -> Option<FileData> {
        let layout = file_layout();
        self.struct_header(pos, layout)?;
        let (path, _) = field_pos(layout, pos, index::FILE_PATH, 0);
        let (offset, _) = field_pos(layout, pos, index::FILE_OFFSET, 0);
        let (length, _) = field_pos(layout, pos, index::FILE_LENGTH, 0);
        let (time, _) = field_pos(layout, pos, index::FILE_TIME, 0);
        Some(FileData {
            path: self.decode_string16(self.required_pointer_at(path)?)?,
            offset: self.u64_at(offset)?,
            length: self.u64_at(length)?,
            modification_time: self.decode_time(self.required_pointer_at(time)?)?,
        })
    }

    fn decode_deprecated_file_system_file(
        &self,
        pos: usize,
    ) -> Option<DeprecatedFileSystemFileData> {
        let layout = deprecated_file_layout();
        self.struct_header(pos, layout)?;
        let (url, _) = field_pos(layout, pos, index::DEPRECATED_URL, 0);
        let (offset, _) = field_pos(layout, pos, index::DEPRECATED_OFFSET, 0);
        let (length, _) = field_pos(layout, pos, index::DEPRECATED_LENGTH, 0);
        let (time, _) = field_pos(layout, pos, index::DEPRECATED_TIME, 0);
        Some(DeprecatedFileSystemFileData {
            filesystem_url: self.decode_url(self.required_pointer_at(url)?)?,
            offset: self.u64_at(offset)?,
            length: self.u64_at(length)?,
            modification_time: self.decode_time(self.required_pointer_at(time)?)?,
        })
    }

    /// Reads the inline `Element` union at `at`.
    fn decode_element(&self, at: usize) -> Option<ElementData> {
        if self.u32_at(at)? != 16 {
            return None;
        }
        let tag = self.u32_at(at + 4)?;
        let child = self.required_pointer_at(at + 8)?;
        match tag {
            ELEMENT_BLOB_UUID => Some(ElementData::BlobUuid(self.decode_utf8_array(child)?)),
            ELEMENT_BYTES => Some(ElementData::Bytes(self.decode_u8_array(child)?)),
            ELEMENT_FILE => Some(ElementData::File(self.decode_file(child)?)),
            ELEMENT_DEPRECATED_FILE_SYSTEM_FILE => Some(ElementData::DeprecatedFileSystemFile(
                self.decode_deprecated_file_system_file(child)?,
            )),
            _ => None,
        }
    }

    fn decode_request_body(&self, pos: usize) -> Option<RequestBodyData> {
        let layout = request_body_layout();
        self.struct_header(pos, layout)?;
        let (elements, _) = field_pos(layout, pos, index::REQUEST_ELEMENTS, 0);
        let (identifier, _) = field_pos(layout, pos, index::REQUEST_IDENTIFIER, 0);
        let (sensitive, bit) = field_pos(layout, pos, index::REQUEST_CONTAINS_SENSITIVE, 0);
        let array = self.required_pointer_at(elements)?;
        let count = self.array_header(array, 16)?;
        let elements = (0..count)
            .map(|i| self.decode_element(array + HEADER_SIZE + 16 * i))
            .collect::<Option<Vec<_>>>()?;
        Some(RequestBodyData {
            elements,
            identifier: self.i64_at(identifier)?,
            contains_sensitive_info: self.bool_at(sensitive, bit)?,
        })
    }

    /// Reads a nullable field. A `false` flag with a pointer is refused.
    fn nullable_pointer(
        &self,
        layout: &Layout,
        pos: usize,
        decl: usize,
        min_version: u32,
        version: u32,
    ) -> Option<Option<usize>> {
        if min_version > version {
            return Some(None);
        }
        let (flag, bit) = field_pos(layout, pos, decl, 0);
        let (value, _) = field_pos(layout, pos, decl, 1);
        let target = self.pointer_at(value)?;
        if self.bool_at(flag, bit)? {
            Some(Some(target?))
        } else if target.is_some() {
            None
        } else {
            Some(None)
        }
    }

    fn decode_http_body(&self, pos: usize) -> Option<HttpBodyData> {
        let layout = http_body_layout();
        let version = self.struct_header(pos, layout)?;
        let content_type =
            self.nullable_pointer(layout, pos, index::HTTP_CONTENT_TYPE, 0, version)?;
        let request_body =
            self.nullable_pointer(layout, pos, index::HTTP_REQUEST_BODY, 0, version)?;
        let (passwords, bit) = field_pos(layout, pos, index::HTTP_CONTAINS_PASSWORDS, 0);
        Some(HttpBodyData {
            http_content_type: match content_type {
                Some(at) => Some(self.decode_string16(at)?),
                None => None,
            },
            request_body: match request_body {
                Some(at) => Some(self.decode_request_body(at)?),
                None => None,
            },
            contains_passwords: self.bool_at(passwords, bit)?,
        })
    }

    fn decode_view_state(&self, pos: usize) -> Option<ViewStateData> {
        let layout = view_state_layout();
        let version = self.struct_header(pos, layout)?;
        let (visual, _) = field_pos(layout, pos, index::VIEW_VISUAL_OFFSET, 0);
        let (scroll, _) = field_pos(layout, pos, index::VIEW_SCROLL_OFFSET, 0);
        let (scale, _) = field_pos(layout, pos, index::VIEW_SCALE, 0);
        let selector =
            self.nullable_pointer(layout, pos, index::VIEW_ANCHOR_SELECTOR, 1, version)?;
        let anchor = self.nullable_pointer(layout, pos, index::VIEW_ANCHOR_OFFSET, 1, version)?;
        let (simhash, _) = field_pos(layout, pos, index::VIEW_SIMHASH, 0);
        let simhash = if version >= 1 {
            self.u64_at(simhash)?
        } else {
            0
        };
        Some(ViewStateData {
            visual_viewport_scroll_offset: self
                .decode_point_f(self.required_pointer_at(visual)?)?,
            scroll_offset: self.decode_point(self.required_pointer_at(scroll)?)?,
            page_scale_factor: self.f64_at(scale)?,
            scroll_anchor_selector: match selector {
                Some(at) => Some(self.decode_string16(at)?),
                None => None,
            },
            scroll_anchor_offset: match anchor {
                Some(at) => Some(self.decode_point_f(at)?),
                None => None,
            },
            scroll_anchor_simhash: simhash,
        })
    }

    fn decode_optional_string16_array(&self, pos: usize) -> Option<Vec<Option<String16>>> {
        let count = self.array_header(pos, 8)?;
        (0..count)
            .map(|i| match self.pointer_at(pos + HEADER_SIZE + 8 * i)? {
                Some(at) => Some(Some(self.decode_string16(at)?)),
                None => Some(None),
            })
            .collect()
    }

    fn decode_frame_state(&self, pos: usize, depth: usize) -> Option<FrameStateData> {
        if depth > MAX_DEPTH {
            return None;
        }
        let layout = frame_state_layout();
        let version = self.struct_header(pos, layout)?;
        let mut strings = [None, None, None, None];
        let string_decls = [
            index::FRAME_URL,
            index::FRAME_REFERRER,
            index::FRAME_TARGET,
            index::FRAME_STATE_OBJECT,
        ];
        for (slot, decl) in strings.iter_mut().zip(string_decls) {
            let at = self.nullable_pointer(layout, pos, decl, 0, version)?;
            *slot = match at {
                Some(at) => Some(self.decode_string16(at)?),
                None => None,
            };
        }
        let [url_string, referrer, target, state_object] = strings;

        let (document_state, _) = field_pos(layout, pos, index::FRAME_DOCUMENT_STATE, 0);
        let document_state =
            self.decode_optional_string16_array(self.required_pointer_at(document_state)?)?;

        let (restoration, _) = field_pos(layout, pos, index::FRAME_SCROLL_RESTORATION, 0);
        let view_state = self.nullable_pointer(layout, pos, index::FRAME_VIEW_STATE, 0, version)?;
        let (item, _) = field_pos(layout, pos, index::FRAME_ITEM_SEQUENCE, 0);
        let (document, _) = field_pos(layout, pos, index::FRAME_DOCUMENT_SEQUENCE, 0);
        let (policy, _) = field_pos(layout, pos, index::FRAME_REFERRER_POLICY, 0);
        let referrer_policy = ReferrerPolicy::from_i32(self.i32_at(policy)?)?;
        let (http_body, _) = field_pos(layout, pos, index::FRAME_HTTP_BODY, 0);
        let (children, _) = field_pos(layout, pos, index::FRAME_CHILDREN, 0);

        let child_array = self.required_pointer_at(children)?;
        let child_count = self.array_header(child_array, 8)?;
        let children = (0..child_count)
            .map(|i| {
                let at = self.required_pointer_at(child_array + HEADER_SIZE + 8 * i)?;
                self.decode_frame_state(at, depth + 1)
            })
            .collect::<Option<Vec<_>>>()?;

        let origin =
            self.nullable_pointer(layout, pos, index::FRAME_INITIATOR_ORIGIN, 2, version)?;
        let key =
            self.nullable_pointer(layout, pos, index::FRAME_NAVIGATION_API_KEY, 3, version)?;
        let api_id =
            self.nullable_pointer(layout, pos, index::FRAME_NAVIGATION_API_ID, 3, version)?;
        let api_state =
            self.nullable_pointer(layout, pos, index::FRAME_NAVIGATION_API_STATE, 4, version)?;
        let base_url =
            self.nullable_pointer(layout, pos, index::FRAME_INITIATOR_BASE_URL, 6, version)?;
        let (protect, protect_bit) = field_pos(layout, pos, index::FRAME_PROTECT_URL, 0);
        let protect_url = if version >= 5 {
            self.bool_at(protect, protect_bit)?
        } else {
            false
        };

        let optional_string16 = |at: Option<usize>| -> Option<Option<String16>> {
            match at {
                Some(at) => Some(Some(self.decode_string16(at)?)),
                None => Some(None),
            }
        };

        Some(FrameStateData {
            url_string,
            referrer,
            target,
            state_object,
            document_state,
            scroll_restoration_type: ScrollRestorationType(self.i32_at(restoration)?),
            view_state: match view_state {
                Some(at) => Some(self.decode_view_state(at)?),
                None => None,
            },
            item_sequence_number: self.i64_at(item)?,
            document_sequence_number: self.i64_at(document)?,
            referrer_policy,
            http_body: self.decode_http_body(self.required_pointer_at(http_body)?)?,
            children,
            initiator_origin: match origin {
                Some(at) => Some(self.decode_utf8_array(at)?),
                None => None,
            },
            navigation_api_key: optional_string16(key)?,
            navigation_api_id: optional_string16(api_id)?,
            navigation_api_state: optional_string16(api_state)?,
            protect_url_in_navigation_api: protect_url,
            initiator_base_url_string: optional_string16(base_url)?,
        })
    }
}

/// `mojom::PageState::Deserialize`. The message starts with the root struct.
pub fn deserialize(data: &[u8]) -> Option<PageStateData> {
    let decoder = Decoder { data };
    let layout = page_state_layout();
    // The root struct is followed by the objects that it points to, so the
    // message may be longer than the root.
    decoder.struct_header(0, layout)?;
    let (referenced, _) = field_pos(layout, 0, index::PAGE_REFERENCED_FILES, 0);
    let (top, _) = field_pos(layout, 0, index::PAGE_TOP, 0);
    Some(PageStateData {
        referenced_files: decoder
            .decode_optional_string16_array(decoder.required_pointer_at(referenced)?)?,
        top: decoder.decode_frame_state(decoder.required_pointer_at(top)?, 1)?,
    })
}
