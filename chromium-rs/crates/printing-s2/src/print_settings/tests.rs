// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;
use chromium_mojom::printing::mojom::print::MarginType as Margin;

#[test]
fn unittest_color_mode_to_color_model() {
    for mode in ColorModel::ALL {
        assert_eq!(color_mode_to_color_model(*mode as i32), *mode);
    }
    // Check edge cases.
    assert_eq!(
        color_mode_to_color_model(ColorModel::kUnknownColorModel as i32 - 1),
        ColorModel::kUnknownColorModel
    );
    assert_eq!(
        color_mode_to_color_model(ColorModel::kMaxValue as i32 + 1),
        ColorModel::kUnknownColorModel
    );
}

#[test]
fn unittest_is_color_model_selected() {
    for model in ColorModel::ALL {
        if *model == ColorModel::kUnknownColorModel {
            continue;
        }
        assert!(is_color_model_selected(*model).is_some());
    }
}

/// `IsColorModelSelectedEdges`: a debug build stops at NOTREACHED.
#[test]
#[cfg(debug_assertions)]
#[should_panic]
fn unittest_is_color_model_selected_edges() {
    is_color_model_selected(ColorModel::kUnknownColorModel);
}

/// `IsColorModelSelectedEdges`: a release build returns no value.
#[test]
#[cfg(not(debug_assertions))]
fn unittest_is_color_model_selected_edges() {
    assert_eq!(
        is_color_model_selected(ColorModel::kUnknownColorModel),
        None
    );
}

#[test]
fn unittest_get_color_model_for_model() {
    for model in ColorModel::ALL {
        let (name, value) = get_color_model_for_model(*model);
        assert!(!name.is_empty());
        assert!(!value.is_empty());
    }
}

#[test]
fn unittest_get_ipp_color_model_for_model() {
    for model in ColorModel::ALL {
        assert!(!get_ipp_color_model_for_model(*model).is_empty());
    }
}

#[test]
fn unittest_set_printer_printable_area() {
    struct TestCase {
        dpi: i32,
        margins: PageMargins,
        expected_margin_type: MarginType,
    }
    let physical_size_device_units = Size::new(600, 800);
    let printable_area_device_units = Rect::from_xywh(50, 50, 500, 700);
    let cases = [
        TestCase {
            dpi: 300,
            margins: PageMargins::default(),
            expected_margin_type: Margin::kDefaultMargins,
        },
        TestCase {
            dpi: 250,
            margins: PageMargins::new(0, 0, 10000, 10000, 5000, 5000),
            expected_margin_type: Margin::kCustomMargins,
        },
        TestCase {
            dpi: 426,
            margins: PageMargins::new(0, 0, 20000, 20000, 25400, 25400),
            expected_margin_type: Margin::kCustomMargins,
        },
        TestCase {
            dpi: 300,
            margins: PageMargins::new(0, 0, 10000, 20000, 5000, 15000),
            expected_margin_type: Margin::kCustomMargins,
        },
        TestCase {
            dpi: 300,
            margins: PageMargins::new(0, 0, 10000, 10000, 5000, 5000),
            expected_margin_type: Margin::kPrecomputedMarginsForBackend,
        },
    ];

    for case in &cases {
        let mut settings = PrintSettings::new();
        settings.set_dpi(case.dpi);

        if case.expected_margin_type == Margin::kCustomMargins {
            settings.set_custom_margins(case.margins);
        }
        if case.expected_margin_type == Margin::kPrecomputedMarginsForBackend {
            settings.set_custom_margins_for_backend(case.margins);
        }

        settings.set_printer_printable_area(
            physical_size_device_units,
            printable_area_device_units,
            false,
        );

        assert_eq!(case.expected_margin_type, settings.margin_type());
        let requested = settings.requested_custom_margins_in_microns();
        assert_eq!(case.margins.top, requested.top);
        assert_eq!(case.margins.bottom, requested.bottom);
        assert_eq!(case.margins.left, requested.left);
        assert_eq!(case.margins.right, requested.right);

        let page_setup = settings.page_setup_device_units();
        match case.expected_margin_type {
            Margin::kDefaultMargins => {
                assert_eq!(
                    PageMargins::new(50, 50, 118, 118, 118, 118),
                    page_setup.effective_margins()
                );
            }
            Margin::kCustomMargins => {
                let device_units_per_inch = settings.device_units_per_inch();
                let expected = PageMargins {
                    header: 0,
                    footer: 0,
                    top: convert_unit(
                        case.margins.top as f32,
                        K_MICRONS_PER_INCH,
                        device_units_per_inch,
                    ),
                    bottom: convert_unit(
                        case.margins.bottom as f32,
                        K_MICRONS_PER_INCH,
                        device_units_per_inch,
                    ),
                    left: convert_unit(
                        case.margins.left as f32,
                        K_MICRONS_PER_INCH,
                        device_units_per_inch,
                    ),
                    right: convert_unit(
                        case.margins.right as f32,
                        K_MICRONS_PER_INCH,
                        device_units_per_inch,
                    ),
                };
                assert_eq!(expected, page_setup.effective_margins());
            }
            Margin::kPrecomputedMarginsForBackend => {
                assert!(page_setup.effective_margins().is_empty());
                assert!(page_setup.requested_margins().is_empty());
            }
            _ => panic!("unexpected margin type"),
        }
    }
}

#[test]
fn unittest_set_custom_margins_for_backend() {
    let mut settings = PrintSettings::new();
    settings.set_custom_margins(PageMargins::new(0, 0, 10000, 10000, 5000, 5000));
    assert_eq!(settings.margin_type(), Margin::kCustomMargins);
}

#[test]
fn unittest_set_precomputed_margins_for_backend() {
    let mut settings = PrintSettings::new();
    settings.set_custom_margins_for_backend(PageMargins::new(0, 0, 10000, 10000, 5000, 5000));
    assert_eq!(
        settings.margin_type(),
        Margin::kPrecomputedMarginsForBackend
    );
}
