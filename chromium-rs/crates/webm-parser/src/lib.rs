// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for WebM (Matroska/EBML) element headers and list elements.
//!
//! Ported from Chromium's media/formats/webm/ files:
//!
//! - `webm_parser.{h,cc}`: element header parsing (`parse_element_header`)
//!   and the incremental list parser (`WebMListParser`) with the
//!   `WebMParserClient` trait.
//! - `webm_constants.{h,cc}`: element IDs and constants (`constants`).
//! - `webm_info_parser.{h,cc}`: `WebMInfoParser`.
//! - `webm_colour_parser.{h,cc}`: `WebMColourParser` (raw values only).
//! - `webm_projection_parser.{h,cc}`: `WebMProjectionParser`.
//!
//! The matching C++ unit tests are ported to `tests/`.
//!
//! # Differences from the C++
//!
//! - Logging (`DVLOG`, `MEDIA_LOG`, `LOG`) is not ported. Failures are
//!   reported only through return values.
//! - Return values: `int` results with `-1`, `0` and `>0` meanings become
//!   `Result<usize, ParseError>`. `Ok(n)` is the number of bytes consumed. If
//!   fewer bytes than were passed are consumed and the list is not complete,
//!   more data is needed. A header that is still incomplete is also reported
//!   by `Ok` with the bytes consumed so far.
//! - `WebMParserClient::OnListStart` returns `bool` instead of a child client
//!   pointer. Child clients are found through `list_client`, which is called
//!   on every dispatch. The clients in this crate return the same child every
//!   time.
//! - `WebMListParser::new` returns `None` for an element ID that has no list
//!   table. The C++ code only has a `DCHECK` for this.
//! - When the root `OnListStart` fails, the C++ code leaves the state at
//!   INSIDE_LIST. A later `Parse` then reads an empty stack, which is
//!   undefined behaviour. This port moves to the failed state instead.
//! - Element IDs are `u32`. Element sizes are `Option<u64>`, where `None` means
//!   unknown size. The C++ code uses `int64_t` with `kWebMUnknownSize`.
//! - All size arithmetic is checked. An overflow is reported as a parse error.
//!   A known size fits in 56 bits, so valid input does not reach the limit.
//! - `WebMListParser` borrows its client (`&mut dyn WebMParserClient`) for its
//!   lifetime. The C++ code keeps a raw pointer.
//! - Integer constants keep the C++ widths: element IDs are `u32`, `int` is
//!   `i64`, `uint8_t` is `u8`, and `kWebMReservedId` and `kWebMUnknownSize`
//!   are `u32` and `u64`.
//! - `OnUInt` takes an `i64`, as in C++. The value is checked to fit in `i64`.
//! - `OnString` receives the bytes up to the first NUL. They are not checked
//!   to be UTF-8, as in C++.
//! - The `WebMParseElementHeader` output parameters become the return value
//!   `Result<Option<ElementHeader>, ParseError>`.
//! - Kept C++ quirk: when a list of unknown size is closed by a sibling ID,
//!   the ID is not looked up again in the enclosing list's table. A complete
//!   element that follows is rejected in the same call, but a call that stops
//!   before its body is accepted and the next call parses it. The result
//!   therefore depends on how the input is split. See the test
//!   `known_size_element_after_unknown_size_cluster_keeps_cpp_order`.
//! - `WebMParserClient::list_client` returning `None` means the list's
//!   children go to the client that owns the list, as with `return this` in
//!   C++. Returning `false` from `on_list_start` rejects the list, as with
//!   `nullptr` in C++. A client that accepts a list but then routes its
//!   children to the wrong place has no check for this.
//! - `WebMInfoParser`: `base::Time` becomes `SystemTime`. Unset values are
//!   `None` instead of -1. The C++ quirk that a duration of exactly -1.0 is
//!   treated as unset is kept when a second Duration is read. `duration()`
//!   returns `Some(-1.0)` for that value, which is the number C++ reports.
//! - `WebMInfoParser`: a DateUTC that `SystemTime` cannot represent is a parse
//!   error. The C++ `OnBinary` accepts any 8-byte date. On 64-bit Linux the
//!   range of `SystemTime` is far larger than the range of the input, so this
//!   only happens on platforms with a smaller `SystemTime` range.
//! - `WebMColourParser`: only the element values are kept (`ColourValues`
//!   and `ColorVolumeMetadata`). Not ported: `WebMColorMetadata`, which
//!   builds `VideoColorSpace` and `gfx::HDRMetadata`, the mkvmuxer range
//!   mapping, and the skhdr conversion. The `ColorVolumeMetadata` fields are
//!   `Option<f64>` because the C++ default values are not known here.
//! - `WebMProjectionParser`: the `MediaLog` argument is dropped. Only the
//!   `VideoRotation`, `VideoTransformation` (rotation and mirror, plus
//!   `from_angle`) and `VideoProjectionType` subset is ported. Not ported:
//!   the FFmpeg display matrix, matrix conversion, `add`, and `ToString`.
//!   The CHECKs on the pose range are dropped because `on_float` already
//!   enforces the range.
//! - `WebMVideoClient` (webm_video_client.cc) is not ported. The projection
//!   tests call the projection parser's client methods directly.
//! - The `ClusterBuilder` test helper is not ported. The parser tests build
//!   cluster bytes by hand with the same element sequence.
//! - The `kWebMCodec*` strings from webm_constants.cc are ported as `&str`.
//! - No C++ test uses a large media file, so no test data is copied.

pub mod colour_parser;
pub mod constants;
mod element_table;
pub mod info_parser;
pub mod parser;
pub mod projection_parser;

pub use colour_parser::{
    ColorVolumeMetadata, ColourValues, WebMColorVolumeMetadataParser, WebMColourParser,
};
pub use info_parser::WebMInfoParser;
pub use parser::{
    parse_element_header, ElementHeader, ParseError, WebMListParser, WebMParserClient,
};
pub use projection_parser::{
    VideoProjectionType, VideoRotation, VideoTransformation, WebMProjectionParser,
};
