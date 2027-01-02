// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `ui/webui/resources/cr_components/app_management`,
//! `services/viz/public/cpp`, `services/network/public/cpp` and `pdf`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `pdf/document_metadata.{h,cc}`: [`document_metadata`].
//! - `pdf/page_orientation.{h,cc}`: [`page_orientation`].
//! - `pdf/paint_ready_rect.{h,cc}`: [`paint_ready_rect`].
//! - `pdf/paint_aggregator.{h,cc}`: [`paint_aggregator`].
//! - `pdf/pdf_accessibility_constants.h`: [`pdf_accessibility_constants`].
//! - `pdf/pdf_accessibility_constants_helper.{h,cc}`: [`pdf_accessibility_constants_helper`].
//! - `pdf/pdf_ink_ids.{h,cc}`: [`pdf_ink_ids`].
//! - `ui/webui/resources/cr_components/app_management/app_management_mojom_traits.{h,cc}`:
//!   [`app_management_mojom_traits`], with the wire types in [`app_management_mojom`].
//! - `pdf/pdfium/pdfium_searchify_font.{h,cc}`: [`pdfium_searchify_font`].
//! - `services/viz/public/cpp/gpu/command_buffer_metrics.{h,cc}`: [`command_buffer_metrics`].
//! - `services/viz/public/cpp/compositing/frame_interval_inputs_mojom_traits.{h,cc}`:
//!   [`frame_interval_inputs_mojom_traits`].
//! - `services/network/public/cpp/no_vary_search_header_parser.{h,cc}`:
//!   [`no_vary_search_header_parser`].
//!
//! ## Not ported
//!
//! - `base::i18n::LanguageTag` (`base/i18n/language_tag.h`) is not ported. It needs
//!   the BCP 47 parser of `base/i18n/internal`, about 2,000 lines that no crate
//!   has. `DocumentMetadata` is generic over the tag type `L` of its
//!   `language_tag` field, so the real class is passed in as `L`. The default
//!   [`document_metadata::LanguageTag`] keeps the text of the tag only and does
//!   not validate it. So `pdf/document_metadata.h` is not complete until that
//!   class exists.
//!
//! The C++ `mojo` traits of the `app_management` page are ported against the
//! wire types of `app_management.mojom` in [`app_management_mojom`], which this
//! crate writes itself.
//!
//! ## Tests not ported
//!
//! The six `AppManagementMojomTraitsTest` round trips of
//! `ui/webui/resources/cr_components/app_management/app_management_mojom_traits_unittest.cc`
//! are ported in [`app_management_mojom_traits`]. They serialize each value
//! with the `*_to_mojom` functions and read it back with the `*_read` and
//! `*_from_mojom` functions, as the C++ test does through the mojo message, and
//! use the C++ inputs and expected values. The Rust round trip does not pass
//! through a Mojo message encoding.
//!
//! The two `CompositingStructTraitsTest` tests of
//! `services/viz/public/cpp/compositing/mojom_traits_unittest.cc` that check the
//! frame interval inputs, `FrameIntervalInputs` and
//! `ContentFrameIntervalInfoRejectsNegativeInterval`, are ported in
//! [`frame_interval_inputs_mojom_traits`] with the C++ inputs and expected values.
//! They pass the `wire` structs to the `*_read` and `*_to_mojom` functions, not
//! through a Mojo message encoding. The tests of the fixture's other types are
//! not in this crate.
//!
//! All other C++ tests of the covered files are ported: the four
//! `PageOrientationTest` tests in [`page_orientation`] and the
//! `NoVarySearchHeaderParserTest` test in [`no_vary_search_header_parser`].
//! The slice has no C++ unit test for `paint_aggregator`, `paint_ready_rect`,
//! `command_buffer_metrics`, `pdf_ink_ids`, `document_metadata`,
//! `pdf_accessibility_constants_helper` or `pdfium_searchify_font`. The tests in
//! those modules are written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The process-wide UMA histograms of `command_buffer_metrics` and the feature
//!   list and histograms of `no_vary_search_header_parser` are passed in as
//!   [`chromium_base::metrics::Histograms`] and [`chromium_base::feature::FeatureList`].
//! - `mojo` traits become free functions (`*_to_mojom`, `*_read`). Where the C++
//!   returns `base::expected`, the Rust function returns
//!   `Result<_, DeserializationError>`; in [`frame_interval_inputs_mojom_traits`]
//!   a negative frame interval or speed is rejected, as in C++. The
//!   `app_management` functions return the value directly: their wire types are
//!   already typed, so reading an enum, a union or a struct cannot fail here.
//! - `DocumentMetadata` takes the tag type as a parameter `L` with the default
//!   [`document_metadata::LanguageTag`], which holds the text of the tag only. See
//!   [Not ported](#not-ported).
//! - `ax::mojom::Role` is the generated `chromium_mojom::ui::accessibility::ax_enums::Role`,
//!   which [`pdf_accessibility_constants_helper`] returns.
//! - `PdfTagType`, `PdfVersion`, `FormType`, `ContextType` and the ink ID types
//!   are Rust enums and newtypes with the C++ names in Rust style. Their numeric
//!   values are kept where C++ gives them.
//! - The `PaintAggregator` methods take `&mut self` where C++ takes a non-const
//!   `this`, and the ink ID strong aliases are newtypes with `value()`.
//! - `get_no_vary_search_console_message` takes a `&GURL` and converts its spec
//!   bytes to text: the spec of a GURL is ASCII.

pub mod app_management_mojom;
pub mod app_management_mojom_traits;
pub mod command_buffer_metrics;
pub mod document_metadata;
pub mod frame_interval_inputs_mojom_traits;
pub mod no_vary_search_header_parser;
pub mod page_orientation;
pub mod paint_aggregator;
pub mod paint_ready_rect;
pub mod pdf_accessibility_constants;
pub mod pdf_accessibility_constants_helper;
pub mod pdf_ink_ids;
pub mod pdfium_searchify_font;

/// `mojo::DeserializationError`: a mojom message that cannot be read is
/// rejected as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeserializationError;
