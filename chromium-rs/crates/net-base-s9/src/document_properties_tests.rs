// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `document_properties`, the port of `pdf/ui/document_properties_unittest.cc`.
//!
//! The locales of the tests are `en_US`, `en_CA` and `de_DE`. The fake services
//! give their separators and their measurement system, and the English strings
//! that the expected values show.

use ui_gfx_s1::geometry::size::Size;
use ui_webui_s1::document_metadata::PdfVersion;

use crate::document_properties::{
    format_page_size, format_pdf_version, DocumentPropertiesServices, PdfPropertiesString,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestLocale {
    EnUs,
    EnCa,
    DeDe,
}

/// The services of a test locale.
struct FakeServices {
    locale: TestLocale,
}

impl FakeServices {
    fn new(locale: TestLocale) -> Self {
        Self { locale }
    }

    /// The group and the decimal separators of the locale.
    fn separators(&self) -> (char, char) {
        match self.locale {
            TestLocale::DeDe => ('.', ','),
            TestLocale::EnUs | TestLocale::EnCa => (',', '.'),
        }
    }
}

impl DocumentPropertiesServices for FakeServices {
    fn default_locale_measures_in_us_units(&self) -> bool {
        self.locale == TestLocale::EnUs
    }

    fn format_double(&self, value: f64, fractional_digits: usize) -> String {
        let (group, decimal) = self.separators();
        let sign = if value < 0.0 { "-" } else { "" };
        let text = format!("{:.*}", fractional_digits, value.abs());
        let (int_part, frac_part) = match text.split_once('.') {
            Some((int_part, frac_part)) => (int_part.to_string(), Some(frac_part.to_string())),
            None => (text.clone(), None),
        };
        let digits = int_part.len();
        let mut out = String::from(sign);
        for (index, digit) in int_part.chars().enumerate() {
            if index > 0 && (digits - index) % 3 == 0 {
                out.push(group);
            }
            out.push(digit);
        }
        if let Some(frac_part) = frac_part {
            out.push(decimal);
            out.push_str(&frac_part);
        }
        out
    }

    fn get_string(&self, id: PdfPropertiesString) -> String {
        match id {
            PdfPropertiesString::PageSizeVariable => "Varies",
            PdfPropertiesString::PageSizePortrait => "portrait",
            PdfPropertiesString::PageSizeLandscape => "landscape",
            PdfPropertiesString::PageSizeSquare => "square",
            PdfPropertiesString::PageSizeValueInch | PdfPropertiesString::PageSizeValueMm => {
                panic!("this string takes arguments")
            }
        }
        .to_string()
    }

    fn get_string_f(&self, id: PdfPropertiesString, args: &[String]) -> String {
        let pattern = match id {
            PdfPropertiesString::PageSizeValueInch => "$1 × $2 in ($3)",
            PdfPropertiesString::PageSizeValueMm => "$1 × $2 mm ($3)",
            _ => panic!("this string takes no arguments"),
        };
        // `ReplaceStringPlaceholders`: `$1` to `$3` are the three arguments.
        let mut out = pattern.to_string();
        for (index, arg) in args.iter().enumerate() {
            out = out.replace(&format!("${}", index + 1), arg);
        }
        out
    }
}

#[test]
fn no_uniform_size() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!("Varies", format_page_size(&services, None));
}

#[test]
fn empty_size() {
    let services = FakeServices::new(TestLocale::EnCa);
    assert_eq!(
        "0 × 0 mm (square)",
        format_page_size(&services, Some(Size::new(0, 0)))
    );
}

#[test]
fn portrait() {
    let services = FakeServices::new(TestLocale::EnCa);
    assert_eq!(
        "35 × 71 mm (portrait)",
        format_page_size(&services, Some(Size::new(100, 200)))
    );
}

#[test]
fn landscape() {
    let services = FakeServices::new(TestLocale::EnCa);
    assert_eq!(
        "71 × 35 mm (landscape)",
        format_page_size(&services, Some(Size::new(200, 100)))
    );
}

#[test]
fn square() {
    let services = FakeServices::new(TestLocale::EnCa);
    assert_eq!(
        "35 × 35 mm (square)",
        format_page_size(&services, Some(Size::new(100, 100)))
    );
}

#[test]
fn large() {
    let services = FakeServices::new(TestLocale::EnCa);
    assert_eq!(
        "25,400 × 25,400 mm (square)",
        format_page_size(&services, Some(Size::new(72000, 72000)))
    );
}

#[test]
fn millimeters_period_separator_large() {
    let services = FakeServices::new(TestLocale::DeDe);
    assert_eq!(
        "25.400 × 25.400 mm (square)",
        format_page_size(&services, Some(Size::new(72000, 72000)))
    );
}

#[test]
fn inches_empty_size() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!(
        "0.00 × 0.00 in (square)",
        format_page_size(&services, Some(Size::new(0, 0)))
    );
}

#[test]
fn inches_portrait() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!(
        "1.39 × 2.78 in (portrait)",
        format_page_size(&services, Some(Size::new(100, 200)))
    );
}

#[test]
fn inches_landscape() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!(
        "2.78 × 1.39 in (landscape)",
        format_page_size(&services, Some(Size::new(200, 100)))
    );
}

#[test]
fn inches_square() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!(
        "1.39 × 1.39 in (square)",
        format_page_size(&services, Some(Size::new(100, 100)))
    );
}

#[test]
fn inches_large() {
    let services = FakeServices::new(TestLocale::EnUs);
    assert_eq!(
        "1,000.00 × 1,000.00 in (square)",
        format_page_size(&services, Some(Size::new(72000, 72000)))
    );
}

#[test]
fn format_pdf_version_valid() {
    assert_eq!("1.7", format_pdf_version(PdfVersion::k1_7));
    assert_eq!("2.0", format_pdf_version(PdfVersion::k2_0));
}

#[test]
fn format_pdf_version_invalid() {
    assert!(format_pdf_version(PdfVersion::Unknown).is_empty());
    assert!(format_pdf_version(PdfVersion::k1_8).is_empty());
}
