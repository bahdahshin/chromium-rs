// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of `ui/webui/resources/cr_components/app_management`,
//! `services/viz/public/cpp`, `services/network/public/cpp` and `pdf`.
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared it with
//! the C++ yet.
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
//! - `pdf/pdfium/pdfium_searchify_font.{h,cc}`: [`pdfium_searchify_font`].
//! - `services/viz/public/cpp/gpu/command_buffer_metrics.{h,cc}`: [`command_buffer_metrics`].
//! - `services/viz/public/cpp/compositing/frame_interval_inputs_mojom_traits.{h,cc}`:
//!   [`frame_interval_inputs_mojom_traits`].
//! - `services/network/public/cpp/no_vary_search_header_parser.{h,cc}`:
//!   [`no_vary_search_header_parser`].
//!
//! ## Not ported
//!
//! - `ui/webui/resources/cr_components/app_management/app_management_mojom_traits.{h,cc}`.
//!   The wire types of `app_management.mojom` (`AppType`, `PermissionDataView`,
//!   `RunOnOsLoginDataView` and the other generated types) are not in
//!   `chromium-mojom`, so the traits cannot be written against them. The
//!   `apps::` types these traits convert are in `components-services-s2` and
//!   `components-services-s3`.
//!
//! ## Tests not ported
//!
//! - `ui/webui/resources/cr_components/app_management/app_management_mojom_traits_unittest.cc`:
//!   the six `AppManagementMojomTraitsTest` round trips (`RoundTripAppType`,
//!   `RoundTripPermissions`, `RoundTripInstallReason`, `RoundTripInstallSource`,
//!   `RoundTripWindowMode`, `RoundTripRunOnOsLogin`). They need the wire types
//!   described above.
//!
//! - `services/viz/public/cpp/compositing/mojom_traits_unittest.cc`,
//!   `CompositingStructTraitsTest.FrameIntervalInputs`: the test sends the
//!   frame interval inputs through the Mojo message serialization of the
//!   fixture, which this crate has no equivalent of. The conversions it checks
//!   are in [`frame_interval_inputs_mojom_traits`], which has round-trip tests.
//!
//! All other C++ tests of the covered files are ported: the four
//! `PageOrientationTest` tests in [`page_orientation`] and the
//! `NoVarySearchHeaderParserTest` test in [`no_vary_search_header_parser`].
//! `paint_aggregator`, `command_buffer_metrics`, `pdf_ink_ids`,
//! `document_metadata` and `frame_interval_inputs_mojom_traits` have no C++ unit
//! tests in the source tree; the tests in those modules are written from the C++
//! code.
//!
//! ## Differences from the C++
//!
//! - The process-wide UMA histograms of `command_buffer_metrics` and the feature
//!   list and histograms of `no_vary_search_header_parser` are passed in as
//!   [`chromium_base::metrics::Histograms`] and [`chromium_base::feature::FeatureList`].
//! - `mojo` traits become free functions (`*_to_mojom`, `*_read`) that return
//!   `Result<_, DeserializationError>` where C++ returns `base::expected`.
//!   The Rust wire types are already typed, so reading an enum or a time cannot
//!   fail here. A negative frame interval or speed is rejected, as in C++.
//! - `base::i18n::LanguageTag` is a large class in no slice. [`document_metadata`]
//!   keeps the BCP 47 text of the tag.
//! - `ax::mojom::Role` is not in any crate. [`pdf_accessibility_constants_helper`]
//!   has an `AxRole` enum with the roles that the tags map to. Their numeric
//!   values are not compared.
//! - `PdfTagType`, `PdfVersion`, `FormType`, `ContextType` and the ink ID types
//!   are Rust enums and newtypes with the C++ names in Rust style. Their numeric
//!   values are kept where C++ gives them.
//! - The `PaintAggregator` methods take `&mut self` where C++ takes a non-const
//!   `this`, and the ink ID strong aliases are newtypes with `value()`.
//! - `GetNoVarySearchConsoleMessage` takes the GURL spec as bytes and converts it
//!   to text: the spec of a GURL is ASCII.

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
