// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of printing/backend/mojom/print_backend_mojom_traits_unittest.cc.
//!
//! `mojo::test::SerializeAndDeserialize` is replaced by `round_trip_*`, which
//! converts the domain value to the mojom value with `write` and back with
//! `read`. The sample values come from
//! printing/backend/print_backend_test_constants.{h,cc}, which is not part of
//! this slice, so the values are copied here as functions.

use chromium_mojom::printing::mojom::print::{ColorModel, DuplexMode, PrintScalingType};
use services_on_device_model_s1::print_backend::{
    AdvancedCapability, AdvancedCapabilityType, AdvancedCapabilityValue, MediaType, Paper,
    PaperMargins, PrinterBasicInfo, PrinterSemanticCapsAndDefaults,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{
    AdvancedCapabilityTraits, PaperTraits, PrinterBasicInfoTraits,
    PrinterSemanticCapsAndDefaultsTraits,
};

fn round_trip_basic_info(input: &PrinterBasicInfo) -> Option<PrinterBasicInfo> {
    PrinterBasicInfoTraits::read(&PrinterBasicInfoTraits::write(input))
}

fn round_trip_paper(input: &Paper) -> Option<Paper> {
    PaperTraits::read(&PaperTraits::write(input))
}

fn round_trip_advanced_capability(input: &AdvancedCapability) -> Option<AdvancedCapability> {
    Some(AdvancedCapabilityTraits::read(
        &AdvancedCapabilityTraits::write(input),
    ))
}

fn round_trip_caps(
    input: &PrinterSemanticCapsAndDefaults,
) -> Option<PrinterSemanticCapsAndDefaults> {
    PrinterSemanticCapsAndDefaultsTraits::read(&PrinterSemanticCapsAndDefaultsTraits::write(input))
}

/// Checks that `a` and `b` contain the same elements, ignoring order. This is
/// the equivalent of `UnorderedElementsAreArray`.
fn assert_same_elements<T: PartialEq + std::fmt::Debug>(a: &[T], b: &[T]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for item in a {
        assert!(b.contains(item), "{item:?} missing from {b:?}");
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::from_xywh(x, y, width, height)
}

fn size(width: i32, height: i32) -> Size {
    Size::new(width, height)
}

fn printer_basic_info_1() -> PrinterBasicInfo {
    PrinterBasicInfo {
        printer_name: "test printer name 1".into(),
        display_name: "test display name 1".into(),
        printer_description: "This is printer #1 for unit testing.".into(),
        options: [
            ("opt1".to_owned(), "123".to_owned()),
            ("opt2".to_owned(), "456".to_owned()),
        ]
        .into_iter()
        .collect(),
    }
}

fn printer_basic_info_2() -> PrinterBasicInfo {
    PrinterBasicInfo {
        printer_name: "test printer name 2".into(),
        display_name: "test display name 2".into(),
        printer_description: "This is printer #2 for unit testing.".into(),
        options: Default::default(),
    }
}

fn printer_basic_info_3() -> PrinterBasicInfo {
    PrinterBasicInfo {
        printer_name: "test printer name 2".into(),
        display_name: "test display name 2".into(),
        printer_description: String::new(),
        options: Default::default(),
    }
}

fn paper_a3() -> Paper {
    Paper::with_printable_area("A3", "67", size(7016, 9921), rect(0, 0, 7016, 9921))
}

fn paper_a4() -> Paper {
    Paper::from_fields(
        "A4",
        "12",
        size(4961, 7016),
        rect(100, 200, 500, 800),
        0,
        true,
        Some(PaperMargins::new(100, 100, 200, 200)),
    )
}

fn paper_letter() -> Paper {
    Paper::with_printable_area("Letter", "45", size(5100, 6600), rect(0, 0, 5100, 6600))
}

fn paper_ledger() -> Paper {
    Paper::with_printable_area("Ledger", "89", size(6600, 10200), rect(0, 0, 6600, 10200))
}

fn paper_custom() -> Paper {
    Paper::with_max_height(
        "Custom",
        "",
        size(2540, 5080),
        rect(0, 0, 2540, 5080),
        20000,
    )
}

fn media_type_plain() -> MediaType {
    MediaType {
        display_name: "Plain Paper".into(),
        vendor_id: "stationery".into(),
    }
}

fn media_type_photo() -> MediaType {
    MediaType {
        display_name: "Photo Paper".into(),
        vendor_id: "photographic".into(),
    }
}

fn advanced_capability_1() -> AdvancedCapability {
    AdvancedCapability {
        name: "advanced_cap_bool".into(),
        display_name: "Advanced Capability #1 (bool)".into(),
        type_: AdvancedCapabilityType::Boolean,
        default_value: "true".into(),
        values: Vec::new(),
    }
}

fn advanced_capability_2() -> AdvancedCapability {
    AdvancedCapability {
        name: "advanced_cap_double".into(),
        display_name: "Advanced Capability #2 (double)".into(),
        type_: AdvancedCapabilityType::Float,
        default_value: "3.14159".into(),
        values: vec![
            AdvancedCapabilityValue::new("adv_cap_val_1", "Advanced Capability #1"),
            AdvancedCapabilityValue::new("adv_cap_val_2", "Advanced Capability #2"),
            AdvancedCapabilityValue::new("adv_cap_val_3", "Advanced Capability #3"),
        ],
    }
}

fn advanced_capabilities() -> Vec<AdvancedCapability> {
    vec![advanced_capability_1(), advanced_capability_2()]
}

fn print_scaling_types() -> Vec<PrintScalingType> {
    vec![
        PrintScalingType::kAuto,
        PrintScalingType::kAutoFit,
        PrintScalingType::kFill,
        PrintScalingType::kFit,
        PrintScalingType::kNone,
        PrintScalingType::kUnknownPrintScalingType,
    ]
}

const PRINT_SCALING_TYPE_DEFAULT: PrintScalingType = PrintScalingType::kFit;

/// `OptionalSampleCapabilities`. Only the ChromeOS fields are used.
#[derive(Default)]
struct SampleCapabilities {
    pin_supported: bool,
    advanced_capabilities: Vec<AdvancedCapability>,
    print_scaling_types: Vec<PrintScalingType>,
    print_scaling_type_default: Option<PrintScalingType>,
}

/// `SampleWithScaleAndPinAndAdvancedCapabilities()`.
fn sample_with_scale_and_pin_and_advanced_capabilities() -> SampleCapabilities {
    SampleCapabilities {
        pin_supported: true,
        advanced_capabilities: advanced_capabilities(),
        print_scaling_types: print_scaling_types(),
        print_scaling_type_default: Some(PRINT_SCALING_TYPE_DEFAULT),
    }
}

/// `GenerateSamplePrinterSemanticCapsAndDefaults()`.
fn generate_sample_caps(sample: SampleCapabilities) -> PrinterSemanticCapsAndDefaults {
    PrinterSemanticCapsAndDefaults {
        collate_capable: true,
        collate_default: true,
        copies_max: 123,
        duplex_modes: vec![
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ],
        duplex_default: DuplexMode::kSimplex,
        color_changeable: true,
        color_default: true,
        color_model: ColorModel::kRGB,
        bw_model: ColorModel::kGrayscale,
        papers: vec![paper_a4(), paper_letter()],
        user_defined_papers: vec![paper_a3(), paper_ledger(), paper_custom()],
        default_paper: paper_letter(),
        media_types: vec![media_type_plain(), media_type_photo()],
        default_media_type: media_type_plain(),
        dpis: vec![size(600, 600), size(1200, 1200), size(1200, 600)],
        default_dpi: size(600, 600),
        pin_supported: sample.pin_supported,
        advanced_capabilities: sample.advanced_capabilities,
        print_scaling_types: sample.print_scaling_types,
        print_scaling_type_default: sample
            .print_scaling_type_default
            .unwrap_or(PrintScalingType::kUnknownPrintScalingType),
    }
}

#[test]
fn printer_basic_info() {
    let list = [
        printer_basic_info_1(),
        printer_basic_info_2(),
        printer_basic_info_3(),
    ];
    for info in &list {
        let output = round_trip_basic_info(info).expect("valid printer info");
        assert_eq!(*info, output);
    }
}

#[test]
fn printer_basic_info_empty_names() {
    let empty_printer_name = PrinterBasicInfo {
        printer_name: String::new(),
        display_name: "test display name".into(),
        printer_description: String::new(),
        options: Default::default(),
    };
    let empty_display_name = PrinterBasicInfo {
        printer_name: "test printer name".into(),
        display_name: String::new(),
        printer_description: String::new(),
        options: Default::default(),
    };
    assert!(round_trip_basic_info(&empty_printer_name).is_none());
    assert!(round_trip_basic_info(&empty_display_name).is_none());
}

#[test]
fn paper() {
    let mut test_papers = vec![paper_a4(), paper_letter()];
    test_papers.push(paper_custom());
    for paper in &test_papers {
        let output = round_trip_paper(paper).expect("valid paper");
        assert_eq!(*paper, output);
    }
}

#[test]
fn paper_ctors() {
    // All constructors should be able to generate valid papers.
    let non_empty_size = size(100, 200);
    let non_empty_printable_area = Rect::from_size(non_empty_size);

    let input = Paper::default();
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::new("display_name", "vendor_id", non_empty_size);
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::with_printable_area(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
    );
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::with_max_height(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
        200,
    );
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
        200,
        true,
        None,
    );
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
        200,
        true,
        Some(PaperMargins::new(100, 200, 300, 400)),
    );
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
        200,
        true,
        None,
    );
    assert!(round_trip_paper(&input).is_some());
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        non_empty_size,
        non_empty_printable_area,
        200,
        true,
        Some(PaperMargins::new(100, -200, 300, 400)),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_empty() {
    // Empty papers should be valid.
    let input = Paper::default();
    let output = round_trip_paper(&input).expect("empty paper is valid");
    assert_eq!(input, output);
}

#[test]
fn paper_invalid_custom_size() {
    // The min height is larger than the max height, so it should be invalid.
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(0, 0, 4000, 7000),
        6000,
        true,
        None,
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_empty_printable_area() {
    // The printable area is empty, but the other fields are not, so it should
    // be invalid.
    let input = Paper::with_printable_area(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(0, 100, 0, 0),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_printable_area_larger_than_size() {
    // The printable area is larger than the size, so it should be invalid.
    let input = Paper::with_printable_area(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(0, 100, 4100, 7200),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_printable_area_larger_than_custom_size() {
    // The printable area is larger than the custom size, so it should be
    // invalid.
    let input = Paper::with_max_height(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(0, 100, 4100, 7200),
        8000,
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_printable_area_out_of_bounds() {
    // The printable area is out of bounds of the size, so it should be invalid.
    let input = Paper::with_printable_area(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(4050, 6950, 100, 100),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn paper_negative_printable_area() {
    // The printable area has negative x and y values, so it should be invalid.
    let input = Paper::with_printable_area(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(-10, -10, 2800, 6000),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn valid_margins() {
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(10, 10, 3500, 6000),
        0,
        false,
        Some(PaperMargins::new(100, 300, 400, 50)),
    );
    assert!(round_trip_paper(&input).is_some());
}

#[test]
fn invalid_margins() {
    // The printable area is valid, but the margins are invalid, so it should be
    // invalid. The margins are invalid because content width and the top margins
    // are negative.
    let input = Paper::from_fields(
        "display_name",
        "vendor_id",
        size(4000, 7000),
        rect(10, 10, 3500, 6000),
        0,
        false,
        Some(PaperMargins::new(-10, 10, 10, 10)),
    );
    assert!(round_trip_paper(&input).is_none());
}

#[test]
fn advanced_capability() {
    for advanced_capability in advanced_capabilities() {
        let output = round_trip_advanced_capability(&advanced_capability)
            .expect("advanced capability is valid");
        assert_eq!(advanced_capability, output);
    }
}

#[test]
fn printer_semantic_caps_and_defaults_print_scaling_types() {
    // Normal scenario: valid types and default value.
    {
        let input = generate_sample_caps(sample_with_scale_and_pin_and_advanced_capabilities());
        let output = round_trip_caps(&input).expect("valid caps");
        assert_same_elements(&output.print_scaling_types, &print_scaling_types());
        assert_eq!(
            PRINT_SCALING_TYPE_DEFAULT,
            output.print_scaling_type_default
        );
    }
    // Empty print_scaling_types (should be valid).
    {
        let mut input = generate_sample_caps(sample_with_scale_and_pin_and_advanced_capabilities());
        input.print_scaling_types.clear();
        let output = round_trip_caps(&input).expect("valid caps");
        assert!(output.print_scaling_types.is_empty());
        assert_eq!(
            PRINT_SCALING_TYPE_DEFAULT,
            output.print_scaling_type_default
        );
    }
    // Unknown default type (should be valid).
    {
        let mut input = generate_sample_caps(sample_with_scale_and_pin_and_advanced_capabilities());
        input.print_scaling_type_default = PrintScalingType::kUnknownPrintScalingType;
        let output = round_trip_caps(&input).expect("valid caps");
        assert_same_elements(&output.print_scaling_types, &print_scaling_types());
        assert_eq!(
            PrintScalingType::kUnknownPrintScalingType,
            output.print_scaling_type_default
        );
    }
}

#[test]
fn printer_semantic_caps_and_defaults_print_scaling_types_duplicate() {
    // Duplicates in print_scaling_types (should be invalid).
    let mut input = generate_sample_caps(sample_with_scale_and_pin_and_advanced_capabilities());
    input.print_scaling_types = vec![
        PrintScalingType::kAuto,
        PrintScalingType::kFit,
        PrintScalingType::kAuto, // Duplicate
        PrintScalingType::kNone,
    ];
    assert!(round_trip_caps(&input).is_none());
}

#[test]
fn printer_semantic_caps_and_defaults() {
    let input = generate_sample_caps(sample_with_scale_and_pin_and_advanced_capabilities());
    let output = round_trip_caps(&input).expect("valid caps");
    assert!(output.collate_capable);
    assert!(output.collate_default);
    assert_eq!(123, output.copies_max);
    assert_eq!(input.duplex_modes, output.duplex_modes);
    assert_eq!(DuplexMode::kSimplex, output.duplex_default);
    assert!(output.color_changeable);
    assert!(output.color_default);
    assert_eq!(ColorModel::kRGB, output.color_model);
    assert_eq!(ColorModel::kGrayscale, output.bw_model);
    assert_eq!(input.papers, output.papers);
    assert_eq!(input.user_defined_papers, output.user_defined_papers);
    assert!(paper_letter() == output.default_paper);
    assert_eq!(input.dpis, output.dpis);
    assert_eq!(input.default_dpi, output.default_dpi);
    assert_eq!(input.media_types, output.media_types);
    assert_eq!(input.default_media_type, output.default_media_type);
    assert!(output.pin_supported);
    assert_eq!(advanced_capabilities(), output.advanced_capabilities);
    assert_same_elements(&output.print_scaling_types, &print_scaling_types());
    assert_eq!(
        PRINT_SCALING_TYPE_DEFAULT,
        output.print_scaling_type_default
    );
}

#[test]
fn printer_semantic_caps_and_defaults_copies_max() {
    let mut input = generate_sample_caps(SampleCapabilities::default());
    // Override sample with no copies.
    input.copies_max = 0;
    assert!(round_trip_caps(&input).is_none());
}

#[test]
fn printer_semantic_caps_and_defaults_allowable_empty_arrays() {
    let mut input = generate_sample_caps(SampleCapabilities::default());
    // Override sample with arrays which are allowed to be empty:
    // `duplex_modes`, `user_defined_papers`, `dpis`, `advanced_capabilities`.
    input.duplex_modes = Vec::new();
    input.user_defined_papers = Vec::new();
    input.dpis = Vec::new();
    input.advanced_capabilities = Vec::new();
    let output = round_trip_caps(&input).expect("valid caps");
    assert!(output.duplex_modes.is_empty());
    assert!(output.user_defined_papers.is_empty());
    assert!(output.dpis.is_empty());
    assert!(output.advanced_capabilities.is_empty());
}

#[test]
fn printer_semantic_caps_and_defaults_empty_papers() {
    let mut input = generate_sample_caps(SampleCapabilities::default());
    // Override sample with empty `papers`. This is known to be possible, seen
    // with Epson PX660 series driver.
    input.papers.clear();
    let output = round_trip_caps(&input).expect("valid caps");
    assert!(output.papers.is_empty());
}

#[test]
fn printer_semantic_caps_and_defaults_empty_media_types() {
    let mut input = generate_sample_caps(SampleCapabilities::default());
    // Override sample with empty `media_types`.
    input.media_types.clear();
    let output = round_trip_caps(&input).expect("valid caps");
    assert!(output.media_types.is_empty());
}

#[test]
fn printer_semantic_caps_and_defaults_no_duplicates_in_arrays() {
    let mut input = generate_sample_caps(SampleCapabilities::default());
    // Override sample with arrays containing duplicates, which is not allowed.
    input.duplex_modes = vec![
        DuplexMode::kLongEdge,
        DuplexMode::kSimplex,
        DuplexMode::kSimplex,
    ];
    assert!(round_trip_caps(&input).is_none());

    let mut input = generate_sample_caps(SampleCapabilities::default());
    input.user_defined_papers = vec![paper_letter(), paper_letter()];
    assert!(round_trip_caps(&input).is_none());

    // Use an advanced capability with same name but different other fields.
    let mut advanced_capability_1_prime = advanced_capability_1();
    advanced_capability_1_prime.type_ = AdvancedCapabilityType::Integer;
    advanced_capability_1_prime.default_value = "42".into();
    let mut input = generate_sample_caps(SampleCapabilities::default());
    input.advanced_capabilities = vec![advanced_capability_1(), advanced_capability_1_prime];
    assert!(round_trip_caps(&input).is_none());
}

#[test]
fn printer_semantic_caps_and_defaults_allowed_duplicates_in_arrays() {
    // Override sample with arrays containing duplicates where it is allowed.
    // Duplicate DPIs are known to be possible, seen with the Kyocera KX driver.
    let duplicate_dpis = vec![size(600, 600), size(600, 600), size(1200, 1200)];
    let mut input = generate_sample_caps(SampleCapabilities::default());
    input.dpis = duplicate_dpis.clone();
    let output = round_trip_caps(&input).expect("valid caps");
    assert_eq!(duplicate_dpis, output.dpis);

    // Duplicate papers are known to be possible, seen with the Konica Minolta
    // 4750 Series PS driver. Use a paper with same name but different size.
    let paper_a4_prime = Paper::from_fields(
        paper_a4().display_name(),
        paper_a4().vendor_id(),
        paper_letter().size_um(),
        paper_a4().printable_area_um(),
        0,
        false,
        None,
    );
    let mut input = generate_sample_caps(SampleCapabilities::default());
    let duplicate_papers = vec![paper_a4(), paper_letter(), paper_ledger(), paper_a4_prime];
    input.papers = duplicate_papers.clone();
    let output = round_trip_caps(&input).expect("valid caps");
    assert_eq!(duplicate_papers, output.papers);
}
