// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/ui/document_properties.h` and `pdf/ui/document_properties.cc`.
//!
//! The page size and the PDF version of the document properties dialog. The
//! C++ code formats numbers with `base::FormatDouble` in the default ICU locale,
//! looks up localized strings with `l10n_util`, and asks ICU whether the locale
//! measures in inches. None of these is in a crate, so they are the calls of
//! [`DocumentPropertiesServices`]. The caller supplies them.
//!
//! The string ids are the `IDS_PDF_PROPERTIES_...` ids of
//! `components/strings/components_strings.grd`. Their numbers are given at build
//! time, so they are an enum here.
//!
//! Differences from the C++:
//!
//! - `std::u16string` results are `String`. The text is the same.
//! - `gfx::Size` is [`ui_gfx_s1::geometry::size::Size`].

use printing_s1::units::K_POINTS_PER_INCH;
use ui_gfx_s1::geometry::size::Size;
use ui_webui_s1::document_metadata::PdfVersion;

/// The localized strings of the page size, as the ids of the C++ code name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfPropertiesString {
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_VARIABLE`: the pages have different sizes.
    PageSizeVariable,
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_PORTRAIT`.
    PageSizePortrait,
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_LANDSCAPE`.
    PageSizeLandscape,
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_SQUARE`.
    PageSizeSquare,
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_VALUE_INCH`: `$1 × $2 in ($3)`.
    PageSizeValueInch,
    /// `IDS_PDF_PROPERTIES_PAGE_SIZE_VALUE_MM`: `$1 × $2 mm ($3)`.
    PageSizeValueMm,
}

/// The calls that the C++ code makes to the ICU, number formatting and `l10n_util`
/// libraries.
pub trait DocumentPropertiesServices {
    /// Whether the default ICU locale measures in US units, which is
    /// `ulocdata_getMeasurementSystem` giving `UMS_US`. An error counts as not US.
    fn default_locale_measures_in_us_units(&self) -> bool;

    /// `base::FormatDouble(value, fractional_digits)` in the default ICU locale.
    fn format_double(&self, value: f64, fractional_digits: usize) -> String;

    /// `l10n_util::GetStringUTF16(id)`.
    fn get_string(&self, id: PdfPropertiesString) -> String;

    /// `l10n_util::GetStringFUTF16(id, args...)`: the placeholders `$1`, `$2`, ...
    /// are replaced by `args`.
    fn get_string_f(&self, id: PdfPropertiesString, args: &[String]) -> String;
}

/// A length in points, in inches, as the C++ `float` arithmetic gives it.
fn convert_points_to_inches(length_points: i32) -> f32 {
    const INCHES_PER_POINT: f32 = 1.0 / K_POINTS_PER_INCH as f32;
    length_points as f32 * INCHES_PER_POINT
}

/// A length in points, in millimeters, as the C++ `float` arithmetic gives it.
fn convert_points_to_millimeters(length_points: i32) -> f32 {
    const MILLIMETERS_PER_INCH: f32 = 25.4;
    const MILLIMETERS_PER_POINT: f32 = MILLIMETERS_PER_INCH / K_POINTS_PER_INCH as f32;
    length_points as f32 * MILLIMETERS_PER_POINT
}

fn format_length_in_inches(
    services: &dyn DocumentPropertiesServices,
    length_points: i32,
) -> String {
    services.format_double(f64::from(convert_points_to_inches(length_points)), 2)
}

fn format_length_in_millimeters(
    services: &dyn DocumentPropertiesServices,
    length_points: i32,
) -> String {
    services.format_double(f64::from(convert_points_to_millimeters(length_points)), 0)
}

/// The orientation of a page: portrait, landscape or square.
fn get_orientation(services: &dyn DocumentPropertiesServices, size: Size) -> String {
    let id = if size.height() > size.width() {
        PdfPropertiesString::PageSizePortrait
    } else if size.height() < size.width() {
        PdfPropertiesString::PageSizeLandscape
    } else {
        PdfPropertiesString::PageSizeSquare
    };
    services.get_string(id)
}

/// Whether the page sizes are shown in inches.
fn show_inches(services: &dyn DocumentPropertiesServices) -> bool {
    services.default_locale_measures_in_us_units()
}

/// `FormatPageSize`: the size of the pages, or `Varies` when they differ.
///
/// `size_points` is the size in points, or `None` when the pages have different sizes.
pub fn format_page_size(
    services: &dyn DocumentPropertiesServices,
    size_points: Option<Size>,
) -> String {
    let Some(size) = size_points else {
        return services.get_string(PdfPropertiesString::PageSizeVariable);
    };

    if show_inches(services) {
        return services.get_string_f(
            PdfPropertiesString::PageSizeValueInch,
            &[
                format_length_in_inches(services, size.width()),
                format_length_in_inches(services, size.height()),
                get_orientation(services, size),
            ],
        );
    }

    services.get_string_f(
        PdfPropertiesString::PageSizeValueMm,
        &[
            format_length_in_millimeters(services, size.width()),
            format_length_in_millimeters(services, size.height()),
            get_orientation(services, size),
        ],
    )
}

/// `FormatPdfVersion`: the version as `1.7` or `2.0`. The empty string for an
/// unknown version, and for 1.8, which is not an actual version.
pub fn format_pdf_version(version: PdfVersion) -> String {
    match version {
        PdfVersion::k1_0 => "1.0",
        PdfVersion::k1_1 => "1.1",
        PdfVersion::k1_2 => "1.2",
        PdfVersion::k1_3 => "1.3",
        PdfVersion::k1_4 => "1.4",
        PdfVersion::k1_5 => "1.5",
        PdfVersion::k1_6 => "1.6",
        PdfVersion::k1_7 => "1.7",
        PdfVersion::k2_0 => "2.0",
        PdfVersion::Unknown | PdfVersion::k1_8 => "",
    }
    .to_string()
}
