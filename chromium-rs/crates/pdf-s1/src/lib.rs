// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `pdf/` directory listed in
//! `PORTED.tsv`: the layout of pages, the metrics of a document, the ink text
//! of text annotations, the range set and chunk stream of the document
//! loader, and the geometry and shadow of the page drawing.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the listed files is left out. Functions that exist only on
//! Windows, Apple, Android or Fuchsia are not in the list. The pdf/mojom
//! types `InkTextRun`, `InkTypefaceRun` and `InkGlyphInfo` are defined in
//! `pdf_ink_text` because `chromium-mojom` does not have them. Their fields
//! are the same as in `pdf/mojom/pdf.mojom`.
//!
//! ## Tests not ported
//!
//! All tests of `document_layout_unittest.cc`, `draw_utils/coordinates_unittest.cc`,
//! `loader/chunk_stream_unittest.cc`, `loader/range_set_unittest.cc` and
//! `pdf_ink_text_unittest.cc` are ported with the same inputs and expected
//! values. The matchers of `pdf_ink_text_unittest.cc` are the `assert_info`
//! helper in `pdf_ink_text/tests.rs`. None of the tests is left out.
//!
//! ## Differences from the C++
//!
//! - UTF-16 text (`std::u16string`) is `Vec<u16>`. UTF-8 text is `String`.
//! - Where C++ uses `CHECK` on the input of a message, the Rust function
//!   returns `None` or `Result` so that the caller decides. This covers
//!   `InkTextLine::blink_text_info_to_pdf_text_lines` and
//!   `Options::from_value`. `Options::from_value` leaves the options unchanged
//!   when it fails. Out-of-range enum values are rejected.
//! - `page_rect` and `page_bounds_rect` return `Option<Rect>` for a page
//!   index that is out of range.
//! - Integer arithmetic saturates where C++ would overflow.
//! - `RangeSet` is a `BTreeMap` keyed by range start. Overloads are split
//!   into `*_range` and `*_set` methods, and `contains_point` handles the
//!   point overload. A method that takes the same set as `self` clones
//!   the argument first. `first()` and `last()` return `Option`.
//! - `ChunkStream` is generic over the chunk size `N`, and the chunks are
//!   `Box<[u8; N]>`.
//! - The histogram recorder is passed into `MetricsHandler::new` instead of
//!   using a global. The document metadata is `ui_webui_s1::DocumentMetadata`.
//! - Pixels are written in native byte order by `draw_shadow`.
//! - `InkTextBoxAttributes::text` is a `String`, while the text of the ink
//!   runs is `Vec<u16>`.
//! - `TextDirection` comes from `chromium-mojom`, which stands in for
//!   `base::i18n::TextDirection`.

pub mod document_layout;
pub mod draw_utils;
pub mod loader;
pub mod metrics_handler;
pub mod pdf_ink_text;
