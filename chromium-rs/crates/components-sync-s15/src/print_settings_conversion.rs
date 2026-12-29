// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/print_settings_conversion.h` and
//! `printing/print_settings_conversion.cc`.
//!
//! The job settings are a `Dict` (`base::DictValue`). Where the C++ reads a
//! value with `.value()` or calls a CHECK on it, this port returns `None`
//! instead. See the crate documentation.

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::printing::mojom::print::{ColorModel, DuplexMode, MarginType};
use net_http_s10::print_settings_conversion_chromeos::{
    convert_client_info_to_job_setting, convert_job_setting_to_client_info,
};
use printing_s1::cups_printer_status_reason_ash::CupsPrinterStatusReason;
use printing_s1::page_range::{PageRange, PageRanges};
use printing_s1::page_setup::PageMargins;
use printing_s1::print_job_constants::{
    K_SETTINGS_IMAGEABLE_AREA_BOTTOM_MICRONS, K_SETTINGS_IMAGEABLE_AREA_LEFT_MICRONS,
    K_SETTINGS_IMAGEABLE_AREA_RIGHT_MICRONS, K_SETTINGS_IMAGEABLE_AREA_TOP_MICRONS,
    K_SETTING_ADVANCED_SETTINGS, K_SETTING_BORDERLESS, K_SETTING_COLLATE, K_SETTING_COLOR,
    K_SETTING_COPIES, K_SETTING_DEVICE_NAME, K_SETTING_DPI_HORIZONTAL, K_SETTING_DPI_VERTICAL,
    K_SETTING_DUPLEX_MODE, K_SETTING_HEADER_FOOTER_ENABLED, K_SETTING_HEADER_FOOTER_TITLE,
    K_SETTING_HEADER_FOOTER_URL, K_SETTING_IPP_CLIENT_INFO, K_SETTING_LANDSCAPE,
    K_SETTING_MARGINS_CUSTOM, K_SETTING_MARGINS_TYPE, K_SETTING_MARGIN_BOTTOM,
    K_SETTING_MARGIN_LEFT, K_SETTING_MARGIN_RIGHT, K_SETTING_MARGIN_TOP, K_SETTING_MEDIA_SIZE,
    K_SETTING_MEDIA_SIZE_HEIGHT_MICRONS, K_SETTING_MEDIA_SIZE_VENDOR_ID,
    K_SETTING_MEDIA_SIZE_WIDTH_MICRONS, K_SETTING_MEDIA_TYPE, K_SETTING_PAGES_PER_SHEET,
    K_SETTING_PAGE_RANGE, K_SETTING_PAGE_RANGE_FROM, K_SETTING_PAGE_RANGE_TO, K_SETTING_PIN_VALUE,
    K_SETTING_PREVIEW_MODIFIABLE, K_SETTING_PRINTER_MANUALLY_SELECTED,
    K_SETTING_PRINTER_STATUS_REASON, K_SETTING_RASTERIZE_PDF, K_SETTING_RASTERIZE_PDF_DPI,
    K_SETTING_SCALE_FACTOR, K_SETTING_SEND_USER_INFO, K_SETTING_SHOULD_PRINT_BACKGROUNDS,
    K_SETTING_SHOULD_PRINT_SELECTION_ONLY, K_SETTING_USERNAME,
};
use printing_s1::units::{convert_unit, K_MICRONS_PER_INCH, K_POINTS_PER_INCH};
use printing_s2::print_settings::{PrintSettings, RequestedMedia};
use ui_gfx_s1::geometry::size::scale_to_rounded_size_uniform;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::scale_to_rounded_rect_uniform;
use ui_gfx_s2::geometry::Rect;

use crate::dict::DictExt;

/// The keys of the size dictionaries in the debug output.
const K_WIDTH: &str = "width";
const K_HEIGHT: &str = "height";

/// `GetCustomMarginsFromJobSettings`. Returns `None` where the C++ reads a
/// missing value with `.value()`, or where `marginsCustom` is missing.
fn get_custom_margins_from_job_settings(settings: &Dict) -> Option<PageMargins> {
    let custom_margins = settings.find_dict(K_SETTING_MARGINS_CUSTOM)?;
    let top = custom_margins.find_int(K_SETTING_MARGIN_TOP)?;
    let bottom = custom_margins.find_int(K_SETTING_MARGIN_BOTTOM)?;
    let left = custom_margins.find_int(K_SETTING_MARGIN_LEFT)?;
    let right = custom_margins.find_int(K_SETTING_MARGIN_RIGHT)?;
    Some(PageMargins::new(
        0,
        0,
        convert_unit(left as f32, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
        convert_unit(right as f32, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
        convert_unit(top as f32, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
        convert_unit(bottom as f32, K_POINTS_PER_INCH, K_MICRONS_PER_INCH),
    ))
}

/// `SetMarginsToJobSettings`.
fn set_margins_to_job_settings(json_path: &str, margins: &PageMargins, job_settings: &mut Dict) {
    let mut dict = Dict::new();
    dict.set(K_SETTING_MARGIN_TOP, margins.top);
    dict.set(K_SETTING_MARGIN_BOTTOM, margins.bottom);
    dict.set(K_SETTING_MARGIN_LEFT, margins.left);
    dict.set(K_SETTING_MARGIN_RIGHT, margins.right);
    job_settings.set(json_path, dict);
}

/// `SetSizeToJobSettings`.
fn set_size_to_job_settings(json_path: &str, size: Size, job_settings: &mut Dict) {
    let mut dict = Dict::new();
    dict.set(K_WIDTH, size.width());
    dict.set(K_HEIGHT, size.height());
    job_settings.set(json_path, dict);
}

/// `SetRectToJobSettings`.
fn set_rect_to_job_settings(json_path: &str, rect: Rect, job_settings: &mut Dict) {
    let mut dict = Dict::new();
    dict.set("x", rect.x());
    dict.set("y", rect.y());
    dict.set(K_WIDTH, rect.width());
    dict.set(K_HEIGHT, rect.height());
    job_settings.set(json_path, dict);
}

/// `SetPrintableAreaIfValid`. Does nothing when a key is missing, or when the
/// printable area is empty or lies outside the page.
fn set_printable_area_if_valid(
    settings: &mut PrintSettings,
    size_microns: Size,
    media_size: &Dict,
) {
    let (Some(left_microns), Some(bottom_microns), Some(right_microns), Some(top_microns)) = (
        media_size.find_int(K_SETTINGS_IMAGEABLE_AREA_LEFT_MICRONS),
        media_size.find_int(K_SETTINGS_IMAGEABLE_AREA_BOTTOM_MICRONS),
        media_size.find_int(K_SETTINGS_IMAGEABLE_AREA_RIGHT_MICRONS),
        media_size.find_int(K_SETTINGS_IMAGEABLE_AREA_TOP_MICRONS),
    ) else {
        return;
    };

    // Scale the page size and printable area to device units. Blink does not
    // support different dpi settings in the X and Y axis, so the scale is the
    // same for both.
    let scale = settings.device_units_per_inch() as f32 / K_MICRONS_PER_INCH as f32;
    let page_size = scale_to_rounded_size_uniform(size_microns, scale);
    // Flip the y-axis, since the imageable area origin is at the bottom-left,
    // and the origin of a Rect is at the top-left. The Rust subtractions wrap
    // when they overflow.
    let area_microns = Rect::from_xywh(
        left_microns,
        size_microns.height().wrapping_sub(top_microns),
        right_microns.wrapping_sub(left_microns),
        top_microns.wrapping_sub(bottom_microns),
    );
    let printable_area = scale_to_rounded_rect_uniform(&area_microns, scale);
    // Sanity check that the printable area makes sense.
    if printable_area.is_empty() || !Rect::from_size(page_size).contains_rect(&printable_area) {
        return;
    }
    settings.set_printer_printable_area(
        page_size,
        printable_area,
        /*landscape_needs_flip=*/ true,
    );
}

/// `GetPageRangesFromJobSettings`.
pub fn get_page_ranges_from_job_settings(job_settings: &Dict) -> PageRanges {
    let mut page_ranges = PageRanges::new();
    let Some(page_range_array) = job_settings.find_list(K_SETTING_PAGE_RANGE) else {
        return page_ranges;
    };

    for page_range in page_range_array {
        let Some(dict) = page_range.as_dict() else {
            continue;
        };
        let (Some(from), Some(to)) = (
            dict.find_int(K_SETTING_PAGE_RANGE_FROM),
            dict.find_int(K_SETTING_PAGE_RANGE_TO),
        ) else {
            continue;
        };

        // Page numbers are 1-based in the dictionary, and 0-based for the
        // printing context.
        page_ranges.push(PageRange {
            from: from.wrapping_sub(1) as u32,
            to: to.wrapping_sub(1) as u32,
        });
    }
    page_ranges
}

/// Converts a job setting number to the enum of the same value. A value that
/// is not listed gives `kUnknownColorModel`, which the C++ keeps as its number.
fn color_model_from_setting(color: i32) -> ColorModel {
    ColorModel::from_i32(color).unwrap_or(ColorModel::kUnknownColorModel)
}

/// Converts a job setting number to the enum of the same value. A value that
/// is not listed gives `kUnknownDuplexMode`, which the C++ keeps as its number.
fn duplex_mode_from_setting(duplex_mode: i32) -> DuplexMode {
    DuplexMode::from_i32(duplex_mode).unwrap_or(DuplexMode::kUnknownDuplexMode)
}

/// Converts a number to a `CupsPrinterStatusReason`. A value that is not
/// listed gives `UnknownReason`, which the C++ keeps as its number.
fn printer_status_reason_from_setting(reason: i32) -> CupsPrinterStatusReason {
    use CupsPrinterStatusReason::*;
    match reason {
        0 => UnknownReason,
        1 => DeviceError,
        2 => DoorOpen,
        3 => LowOnInk,
        4 => LowOnPaper,
        5 => NoError,
        6 => OutOfInk,
        7 => OutOfPaper,
        8 => OutputAreaAlmostFull,
        9 => OutputFull,
        10 => PaperJam,
        11 => Paused,
        12 => PrinterQueueFull,
        13 => PrinterUnreachable,
        14 => Stopped,
        15 => TrayMissing,
        16 => ExpiredCertificate,
        _ => UnknownReason,
    }
}

/// `PrintSettingsFromJobSettings`. Returns `None` where the C++ returns
/// `nullptr`, and also where a value that the C++ reads with `.value()` is
/// missing or invalid.
pub fn print_settings_from_job_settings(job_settings: &Dict) -> Option<PrintSettings> {
    let mut settings = PrintSettings::new();
    let display_header_footer = job_settings.find_bool(K_SETTING_HEADER_FOOTER_ENABLED)?;
    settings.set_display_header_footer(display_header_footer);
    if settings.display_header_footer() {
        let title = job_settings.find_str(K_SETTING_HEADER_FOOTER_TITLE)?;
        let url = job_settings.find_str(K_SETTING_HEADER_FOOTER_URL)?;
        settings.set_title(&utf8_to_utf16(title));
        settings.set_url(&utf8_to_utf16(url));
    }

    let backgrounds = job_settings.find_bool(K_SETTING_SHOULD_PRINT_BACKGROUNDS)?;
    let selection_only = job_settings.find_bool(K_SETTING_SHOULD_PRINT_SELECTION_ONLY)?;
    settings.set_should_print_backgrounds(backgrounds);
    settings.set_selection_only(selection_only);

    let collate = job_settings.find_bool(K_SETTING_COLLATE)?;
    let copies = job_settings.find_int(K_SETTING_COPIES)?;
    let color = job_settings.find_int(K_SETTING_COLOR)?;
    let duplex_mode = job_settings.find_int(K_SETTING_DUPLEX_MODE)?;
    let landscape = job_settings.find_bool(K_SETTING_LANDSCAPE)?;
    let device_name = job_settings.find_str(K_SETTING_DEVICE_NAME)?;
    let scale_factor = job_settings.find_int(K_SETTING_SCALE_FACTOR)?;
    let rasterize_pdf = job_settings.find_bool(K_SETTING_RASTERIZE_PDF)?;
    let pages_per_sheet = job_settings.find_int(K_SETTING_PAGES_PER_SHEET)?;
    settings.set_collate(collate);
    settings.set_copies(copies);
    settings.set_orientation(landscape);
    settings.set_device_name(&utf8_to_utf16(device_name));
    settings.set_duplex_mode(duplex_mode_from_setting(duplex_mode));
    settings.set_color(color_model_from_setting(color));
    settings.set_scale_factor(f64::from(scale_factor) / 100.0);
    settings.set_rasterize_pdf(rasterize_pdf);
    settings.set_pages_per_sheet(pages_per_sheet);

    let dpi_horizontal = job_settings.find_int(K_SETTING_DPI_HORIZONTAL)?;
    let dpi_vertical = job_settings.find_int(K_SETTING_DPI_VERTICAL)?;
    settings.set_dpi_xy(dpi_horizontal, dpi_vertical);

    if let Some(rasterize_pdf_dpi) = job_settings.find_int(K_SETTING_RASTERIZE_PDF_DPI) {
        settings.set_rasterize_pdf_dpi(rasterize_pdf_dpi);
    }

    // Set margin type before setting printable area. `set_printable_area_if_valid`
    // calls `PrintSettings::set_printer_printable_area`, which requires the
    // margin type to be set first.
    let margin_type_number = job_settings
        .find_int(K_SETTING_MARGINS_TYPE)
        .unwrap_or(MarginType::kDefaultMargins as i32);
    // The C++ keeps a number in the range kMinValue..kMaxValue, and uses
    // kDefaultMargins for any other number. Every number in that range is a
    // listed value, so `from_i32` gives the same result.
    let margin_type =
        MarginType::from_i32(margin_type_number).unwrap_or(MarginType::kDefaultMargins);
    settings.set_margin_type(margin_type);

    if margin_type == MarginType::kCustomMargins {
        settings.set_custom_margins(get_custom_margins_from_job_settings(job_settings)?);
    }

    let mut requested_media = RequestedMedia::default();
    if let Some(media_size_value) = job_settings.find_dict(K_SETTING_MEDIA_SIZE) {
        if let (Some(width_microns), Some(height_microns)) = (
            media_size_value.find_int(K_SETTING_MEDIA_SIZE_WIDTH_MICRONS),
            media_size_value.find_int(K_SETTING_MEDIA_SIZE_HEIGHT_MICRONS),
        ) {
            requested_media.size_microns = Size::new(width_microns, height_microns);
            set_printable_area_if_valid(
                &mut settings,
                requested_media.size_microns,
                media_size_value,
            );
        }

        if let Some(vendor_id) = media_size_value.find_str(K_SETTING_MEDIA_SIZE_VENDOR_ID) {
            if !vendor_id.is_empty() {
                requested_media.vendor_id = vendor_id.to_string();
            }
        }
    }
    settings.set_requested_media(&requested_media);

    if let Some(borderless) = job_settings.find_bool(K_SETTING_BORDERLESS) {
        settings.set_borderless(borderless);
    }

    if let Some(media_type) = job_settings.find_str(K_SETTING_MEDIA_TYPE) {
        if !media_type.is_empty() {
            settings.set_media_type(media_type);
        }
    }

    settings.set_ranges(&get_page_ranges_from_job_settings(job_settings));

    if let Some(is_modifiable) = job_settings.find_bool(K_SETTING_PREVIEW_MODIFIABLE) {
        settings.set_is_modifiable(is_modifiable);
    }

    // ChromeOS, and Linux with CUPS: the advanced settings that are not job
    // attributes.
    if let Some(advanced_settings) = job_settings.find_dict(K_SETTING_ADVANCED_SETTINGS) {
        for (name, value) in advanced_settings {
            if !matches!(
                name.as_str(),
                "printer-info" | "printer-make-and-model" | "system_driverinfo"
            ) {
                settings
                    .advanced_settings_mut()
                    .insert(name.clone(), value.clone());
            }
        }
    }

    // ChromeOS.
    let send_user_info = job_settings
        .find_bool(K_SETTING_SEND_USER_INFO)
        .unwrap_or(false);
    settings.set_send_user_info(send_user_info);
    if send_user_info {
        if let Some(username) = job_settings.find_str(K_SETTING_USERNAME) {
            settings.set_username(username);
        }
    }

    if let Some(pin_value) = job_settings.find_str(K_SETTING_PIN_VALUE) {
        settings.set_pin_value(pin_value);
    }

    if let Some(client_info_list) = job_settings.find_list(K_SETTING_IPP_CLIENT_INFO) {
        settings.set_client_infos(convert_job_setting_to_client_info(client_info_list)?);
    }

    settings.set_printer_manually_selected(
        job_settings
            .find_bool(K_SETTING_PRINTER_MANUALLY_SELECTED)
            .unwrap_or(false),
    );

    if let Some(reason) = job_settings.find_int(K_SETTING_PRINTER_STATUS_REASON) {
        settings.set_printer_status_reason(printer_status_reason_from_setting(reason));
    }

    Some(settings)
}

/// `PrintSettingsToJobSettingsDebug`.
pub fn print_settings_to_job_settings_debug(settings: &PrintSettings) -> Dict {
    let mut job_settings = Dict::new();
    job_settings.set(
        K_SETTING_HEADER_FOOTER_ENABLED,
        settings.display_header_footer(),
    );
    job_settings.set(
        K_SETTING_HEADER_FOOTER_TITLE,
        utf16_to_utf8(settings.title()),
    );
    job_settings.set(K_SETTING_HEADER_FOOTER_URL, utf16_to_utf8(settings.url()));
    job_settings.set(
        K_SETTING_SHOULD_PRINT_BACKGROUNDS,
        settings.should_print_backgrounds(),
    );
    job_settings.set(
        K_SETTING_SHOULD_PRINT_SELECTION_ONLY,
        settings.selection_only(),
    );
    job_settings.set(K_SETTING_MARGINS_TYPE, settings.margin_type() as i32);
    job_settings.set(K_SETTING_COLLATE, settings.collate());
    job_settings.set(K_SETTING_COPIES, settings.copies());
    job_settings.set(K_SETTING_COLOR, settings.color() as i32);
    job_settings.set(K_SETTING_DUPLEX_MODE, settings.duplex_mode() as i32);
    job_settings.set(K_SETTING_LANDSCAPE, settings.landscape());
    job_settings.set(K_SETTING_DEVICE_NAME, utf16_to_utf8(settings.device_name()));
    job_settings.set(K_SETTING_DPI_HORIZONTAL, settings.dpi_horizontal());
    job_settings.set(K_SETTING_DPI_VERTICAL, settings.dpi_vertical());
    // The C++ casts the rounded number to int, so a value outside the int
    // range is saturated here.
    job_settings.set(
        K_SETTING_SCALE_FACTOR,
        ((settings.scale_factor() * 100.0) + 0.5) as i32,
    );
    job_settings.set(K_SETTING_RASTERIZE_PDF, settings.rasterize_pdf());
    job_settings.set(K_SETTING_PAGES_PER_SHEET, settings.pages_per_sheet());

    if !settings.ranges().is_empty() {
        let ranges: List = settings
            .ranges()
            .iter()
            .map(|range| {
                let mut dict = Dict::new();
                dict.set(K_SETTING_PAGE_RANGE_FROM, range.from.wrapping_add(1) as i32);
                dict.set(K_SETTING_PAGE_RANGE_TO, range.to.wrapping_add(1) as i32);
                Value::Dict(dict)
            })
            .collect();
        job_settings.set(K_SETTING_PAGE_RANGE, ranges);
    }

    // Following values are not read from JSON by InitSettings, so they have no
    // common public constants. They are serialized in the "debug" section.
    let mut debug = Dict::new();
    debug.set("dpi", settings.dpi());
    debug.set("deviceUnitsPerInch", settings.device_units_per_inch());
    debug.set("support_alpha_blend", settings.should_print_backgrounds());
    debug.set(
        "media_vendor_id",
        settings.requested_media().vendor_id.clone(),
    );

    set_size_to_job_settings(
        "media_size",
        settings.requested_media().size_microns,
        &mut debug,
    );
    set_margins_to_job_settings(
        "requested_custom_margins_in_microns",
        settings.requested_custom_margins_in_microns(),
        &mut debug,
    );
    let page_setup = settings.page_setup_device_units();
    set_margins_to_job_settings(
        "effective_margins",
        &page_setup.effective_margins(),
        &mut debug,
    );
    set_size_to_job_settings("physical_size", page_setup.physical_size(), &mut debug);
    set_rect_to_job_settings("overlay_area", page_setup.overlay_area(), &mut debug);
    set_rect_to_job_settings("content_area", page_setup.content_area(), &mut debug);
    set_rect_to_job_settings("printable_area", page_setup.printable_area(), &mut debug);
    job_settings.set("debug", debug);

    // ChromeOS.
    job_settings.set(
        K_SETTING_IPP_CLIENT_INFO,
        convert_client_info_to_job_setting(settings.client_infos()),
    );

    job_settings
}

/// `base::UTF8ToUTF16`.
fn utf8_to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `base::UTF16ToUTF8`. An unpaired surrogate becomes U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;
    use chromium_mojom::printing::mojom::print::IppClientInfo_ClientType;
    use printing_s1::page_setup::PageMargins;

    /// `base::test::ParseJson`: Chromium extensions and trailing commas.
    fn parse_json(text: &str) -> Value {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::CHROMIUM_EXTENSIONS
        };
        Value::from_json_with(text, options).expect("the test JSON must parse")
    }

    /// `base::test::ParseJsonDict`.
    fn parse_json_dict(text: &str) -> Dict {
        parse_json(text)
            .as_dict()
            .cloned()
            .expect("the test JSON must be a dictionary")
    }

    const K_PRINTER_SETTINGS: &str = r#"{
  "headerFooterEnabled": true,
  "title": "Test Doc",
  "url": "http://localhost/",
  "shouldPrintBackgrounds": false,
  "shouldPrintSelectionOnly": false,
  "mediaSize": {
    "height_microns": 297000,
    "width_microns": 210000
  },
  "marginsType": 0,
  "pageRange": [{
    "from": 1,
    "to": 1
  }],
  "collate": false,
  "copies": 1,
  "color": 2,
  "duplex": 0,
  "landscape": false,
  "deviceName": "printer",
  "scaleFactor": 100,
  "rasterizePDF": false,
  "rasterizePdfDpi": 150,
  "pagesPerSheet": 1,
  "dpiHorizontal": 300,
  "dpiVertical": 300,
  "previewModifiable": true,
  "sendUserInfo": true,
  "username": "username@domain.net",
  "pinValue": "0000",
  "ipp-client-info": [
    {
      "ipp-client-name": "ChromeOS",
      "ipp-client-patches": "patch",
      "ipp-client-string-version": "str_version",
      "ipp-client-type": 4,
      "ipp-client-version": "version",
    },
    {
      "ipp-client-name": "chromebook-{DEVICE_ASSET_ID}",
      "ipp-client-string-version": "",
      "ipp-client-type": 6,
    }
  ],
}"#;

    const K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA: &str = r#"{
  "headerFooterEnabled": false,
  "title": "Test Doc",
  "url": "http://localhost/",
  "shouldPrintBackgrounds": false,
  "shouldPrintSelectionOnly": false,
  "mediaSize": {
    "height_microns": 297000,
    "imageable_area_bottom_microns": 1000,
    "imageable_area_left_microns": 0,
    "imageable_area_right_microns": 180000,
    "imageable_area_top_microns": 297000,
    "width_microns": 210000
  },
  "collate": false,
  "copies": 1,
  "color": 2,
  "duplex": 0,
  "landscape": false,
  "deviceName": "printer",
  "scaleFactor": 100,
  "rasterizePDF": false,
  "pagesPerSheet": 1,
  "dpiHorizontal": 300,
  "dpiVertical": 300,
}"#;

    const K_PRINTER_SETTINGS_WITH_NON_SQUARE_PIXELS: &str = r#"{
  "headerFooterEnabled": false,
  "title": "Test Doc",
  "url": "http://localhost/",
  "shouldPrintBackgrounds": false,
  "shouldPrintSelectionOnly": false,
  "mediaSize": {
    "height_microns": 297000,
    "imageable_area_bottom_microns": 1000,
    "imageable_area_left_microns": 0,
    "imageable_area_right_microns": 180000,
    "imageable_area_top_microns": 297000,
    "width_microns": 210000
  },
  "collate": false,
  "copies": 1,
  "color": 2,
  "duplex": 0,
  "landscape": false,
  "deviceName": "printer",
  "scaleFactor": 100,
  "rasterizePDF": false,
  "pagesPerSheet": 1,
  "dpiHorizontal": 800,
  "dpiVertical": 50,
}"#;

    const K_CUSTOM_MARGINS: &str = r#"{
  "marginBottom": 10,
  "marginLeft": 30,
  "marginRight": 20,
  "marginTop": 80
}"#;

    #[test]
    fn invalid_settings() {
        let dict = parse_json_dict("{}");
        assert!(dict.is_empty());
        assert!(print_settings_from_job_settings(&dict).is_none());
    }

    #[test]
    fn conversion() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS);
        let settings = print_settings_from_job_settings(&dict).expect("settings");

        assert!(settings.send_user_info());
        assert_eq!(settings.username(), "username@domain.net");
        assert_eq!(settings.pin_value(), "0000");
        let infos = settings.client_infos();
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].client_name, "ChromeOS");
        assert_eq!(
            infos[0].client_type,
            IppClientInfo_ClientType::kOperatingSystem
        );
        assert_eq!(infos[0].client_patches.as_deref(), Some("patch"));
        assert_eq!(infos[0].client_string_version, "str_version");
        assert_eq!(infos[0].client_version.as_deref(), Some("version"));
        assert_eq!(infos[1].client_name, "chromebook-{DEVICE_ASSET_ID}");
        assert_eq!(infos[1].client_type, IppClientInfo_ClientType::kOther);

        assert_eq!(settings.dpi_horizontal(), 300);
        assert_eq!(settings.dpi_vertical(), 300);

        dict.set("dpiVertical", 600);
        let settings = print_settings_from_job_settings(&dict).expect("settings");
        assert_eq!(settings.rasterize_pdf_dpi(), 150);
        assert_eq!(settings.dpi_horizontal(), 300);
        assert_eq!(settings.dpi_vertical(), 600);

        assert!(dict.remove_key("dpiVertical"));
        assert!(print_settings_from_job_settings(&dict).is_none());
    }

    #[test]
    fn with_valid_imageable_area() {
        // Linux and ChromeOS values. The macOS values are not ported.
        let expected_size = Size::new(2480, 3508);
        let expected_printable_area = Rect::from_xywh(0, 0, 2126, 3496);
        let expected_page_margins = PageMargins::new(0, 12, 118, 354, 118, 118);

        let dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA);
        let settings = print_settings_from_job_settings(&dict).expect("settings");

        assert_eq!(settings.dpi_horizontal(), 300);
        assert_eq!(settings.dpi_vertical(), 300);
        let page_setup = settings.page_setup_device_units();
        assert_eq!(page_setup.physical_size(), expected_size);
        assert_eq!(page_setup.printable_area(), expected_printable_area);
        assert_eq!(page_setup.effective_margins(), expected_page_margins);
    }

    #[test]
    fn with_valid_flipped_imageable_area() {
        let expected_size = Size::new(3508, 2480);
        let expected_printable_area = Rect::from_xywh(0, 354, 3496, 2126);
        let expected_page_margins = PageMargins::new(354, 0, 118, 118, 354, 118);

        let mut dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA);
        dict.set("landscape", true);
        let settings = print_settings_from_job_settings(&dict).expect("settings");

        let page_setup = settings.page_setup_device_units();
        assert_eq!(page_setup.physical_size(), expected_size);
        assert_eq!(page_setup.printable_area(), expected_printable_area);
        assert_eq!(page_setup.effective_margins(), expected_page_margins);
    }

    #[test]
    fn with_out_of_bounds_imageable_area() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA);
        let media_size = dict.find_dict_mut("mediaSize").expect("mediaSize");
        media_size.set("imageable_area_left_microns", -500);

        let settings = print_settings_from_job_settings(&dict).expect("settings");

        let page_setup = settings.page_setup_device_units();
        assert!(page_setup.physical_size().is_empty());
        assert!(page_setup.printable_area().is_empty());
        assert_eq!(
            page_setup.effective_margins(),
            PageMargins::new(0, 0, 0, 0, 0, 0)
        );
    }

    #[test]
    fn with_missing_imageable_area_value() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA);
        let media_size = dict.find_dict_mut("mediaSize").expect("mediaSize");
        assert!(media_size.remove_key("imageable_area_left_microns"));

        let settings = print_settings_from_job_settings(&dict).expect("settings");

        let page_setup = settings.page_setup_device_units();
        assert!(page_setup.physical_size().is_empty());
        assert!(page_setup.printable_area().is_empty());
        assert_eq!(
            page_setup.effective_margins(),
            PageMargins::new(0, 0, 0, 0, 0, 0)
        );
    }

    #[test]
    fn with_custom_margins_and_imageable_area() {
        // Linux and ChromeOS values. The macOS values are not ported.
        let expected_size = Size::new(2480, 3508);
        let expected_printable_area = Rect::from_xywh(0, 0, 2126, 3496);
        let expected_page_margins = PageMargins::new(0, 0, 125, 83, 333, 42);

        let mut dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_IMAGEABLE_AREA);
        dict.set("marginsType", MarginType::kCustomMargins as i32);
        dict.set("marginsCustom", parse_json(K_CUSTOM_MARGINS));

        let settings = print_settings_from_job_settings(&dict).expect("settings");

        let page_setup = settings.page_setup_device_units();
        assert_eq!(page_setup.physical_size(), expected_size);
        assert_eq!(page_setup.printable_area(), expected_printable_area);
        assert_eq!(page_setup.effective_margins(), expected_page_margins);
    }

    #[test]
    fn with_non_square_pixels() {
        // The physical size and the printable area are scaled by the larger
        // DPI value.
        let expected_size = Size::new(6614, 9354);
        let expected_printable_area = Rect::from_xywh(0, 0, 5669, 9323);

        let dict = parse_json_dict(K_PRINTER_SETTINGS_WITH_NON_SQUARE_PIXELS);
        let settings = print_settings_from_job_settings(&dict).expect("settings");

        assert_eq!(settings.dpi_horizontal(), 800);
        assert_eq!(settings.dpi_vertical(), 50);
        let page_setup = settings.page_setup_device_units();
        assert_eq!(page_setup.physical_size(), expected_size);
        assert_eq!(page_setup.printable_area(), expected_printable_area);
    }

    #[test]
    fn missing_device_name() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS);
        assert!(dict.remove_key("deviceName"));
        assert!(print_settings_from_job_settings(&dict).is_none());
    }

    #[test]
    fn dont_send_username() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS);
        dict.set(K_SETTING_SEND_USER_INFO, false);

        let settings = print_settings_from_job_settings(&dict).expect("settings");

        assert!(!settings.send_user_info());
        assert_eq!(settings.username(), "");
    }

    #[test]
    fn filter_non_job_settings() {
        let mut dict = parse_json_dict(K_PRINTER_SETTINGS);
        let mut advanced_attributes = Dict::new();
        advanced_attributes.set("printer-info", "yada");
        advanced_attributes.set("printer-make-and-model", "yada");
        advanced_attributes.set("system_driverinfo", "yada");
        advanced_attributes.set("Foo", "Bar");
        dict.set(K_SETTING_ADVANCED_SETTINGS, advanced_attributes);

        let settings = print_settings_from_job_settings(&dict).expect("settings");

        assert_eq!(settings.advanced_settings().len(), 1);
        assert_eq!(
            settings.advanced_settings().get("Foo"),
            Some(&Value::from("Bar"))
        );
    }
}
