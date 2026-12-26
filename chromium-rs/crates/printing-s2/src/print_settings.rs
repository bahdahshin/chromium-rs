// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/print_settings.h` and `printing/print_settings.cc`.
//!
//! The build flags `USE_CUPS`, `USE_CUPS_IPP` and
//! `ENABLE_OOP_PRINTING_NO_OOP_BASIC_PRINT_DIALOG` are not in the source tree.
//! This port takes them as on for Linux and ChromeOS, so the code that is
//! guarded by them is here.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI32, Ordering};

use chromium_base::value::{Dict, Value};
use chromium_mojom::printing::mojom::print::{
    ColorModel, DuplexMode, IppClientInfo, MarginType, PrintScalingType, Quality,
};
use printing_s1::cups_printer_status_reason_ash::CupsPrinterStatusReason;
use printing_s1::page_range::PageRanges;
use printing_s1::page_setup::{PageMargins, PageSetup};
use printing_s1::print_job_constants::K_SETTING_HEADER_FOOTER_INTERSTICE;
use printing_s1::print_job_constants_cups::{
    K_AUTO, K_BLACK, K_CMY, K_CMYK, K_CMY_K, K_COLOR, K_CUPS_BROTHER_MONO_COLOR,
    K_CUPS_BROTHER_PRINT_QUALITY, K_CUPS_CANON_CNIJ_GRAY_SCALE, K_CUPS_CANON_CN_COLOR_MODE,
    K_CUPS_COLOR_MODE, K_CUPS_COLOR_MODEL, K_CUPS_EPSON_INK, K_CUPS_HP_PJL_COLOR_AS_GRAY,
    K_CUPS_KONICA_MINOLTA_SELECT_COLOR, K_CUPS_OKI_CONTROL, K_CUPS_PRINTOUT_MODE,
    K_CUPS_PROCESS_COLOR_MODEL, K_CUPS_SHARP_ARC_MODE, K_CUPS_XEROX_XRX_COLOR,
    K_CUPS_XEROX_XR_OUTPUT_COLOR, K_EPSON_COLOR, K_EPSON_MONO, K_FULL_COLOR, K_GRAY, K_GRAYSCALE,
    K_GREYSCALE, K_HP_PJL_COLOR_AS_GRAY_NO, K_HP_PJL_COLOR_AS_GRAY_YES, K_KCMY, K_MONO,
    K_MONOCHROME, K_NORMAL, K_NORMAL_GRAY, K_ONE, K_PRINT_AS_COLOR, K_PRINT_AS_GRAYSCALE, K_RGB,
    K_RGB16, K_RGBA, K_SHARP_CMBW, K_SHARP_CM_COLOR, K_XEROX_AUTOMATIC, K_XEROX_BW, K_ZERO,
};
use printing_s1::units::{convert_unit, K_MICRONS_PER_INCH, K_POINTS_PER_INCH};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::Rect;

/// `kMacSystemPrintDialogData...` are Apple only and are not here.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PRINTER: &str = "printer_name";
/// Used by `PrintDialogGtk`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PRINT_SETTINGS: &str = "print_settings";
/// Used by `PrintDialogGtk`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PAGE_SETUP: &str = "page_setup";
/// Used by `PrintDialogLinuxPortal`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PRINT_SETTINGS_BIN: &str = "print_settings_bin";
/// Used by `PrintDialogLinuxPortal`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PAGE_SETUP_BIN: &str = "page_setup_bin";
/// Used by `PrintDialogLinuxPortal`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PRINT_TOKEN: &str = "print_token";
/// Used by `PrintDialogLinuxPortal`.
pub const K_LINUX_SYSTEM_PRINT_DIALOG_DATA_PARENT_HANDLE: &str = "parent_handle";

/// `print-color-mode` value of CUPS for colour, from `cups/ipp.h`. The CUPS
/// header is not in the source tree, so this value is not compared with it.
pub const CUPS_PRINT_COLOR_MODE_COLOR: &str = "color";
/// `print-color-mode` value of CUPS for black and white, from `cups/ipp.h`. The
/// CUPS header is not in the source tree, so this value is not compared with
/// it.
pub const CUPS_PRINT_COLOR_MODE_MONOCHROME: &str = "monochrome";

/// `PrintSettings::AdvancedSettings`, a map from names to values.
pub type AdvancedSettings = BTreeMap<String, Value>;

/// `PrintSettings::RequestedMedia`: media properties requested by the user.
/// The default instance represents the default media selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestedMedia {
    /// Size of the media, in microns.
    pub size_microns: Size,
    /// Platform specific id to map it back to the particular media.
    pub vendor_id: String,
}

impl RequestedMedia {
    /// `RequestedMedia::IsDefault`.
    pub fn is_default(&self) -> bool {
        self.size_microns.is_empty() && self.vendor_id.is_empty()
    }
}

/// `color_mode` as a `ColorModel`. An invalid `color_mode` gives
/// `ColorModel::kUnknownColorModel`. (`ColorModeToColorModel`)
pub fn color_mode_to_color_model(color_mode: i32) -> ColorModel {
    if color_mode < ColorModel::kUnknownColorModel as i32
        || color_mode > ColorModel::kMaxValue as i32
    {
        return ColorModel::kUnknownColorModel;
    }
    ColorModel::from_i32(color_mode).unwrap_or(ColorModel::kUnknownColorModel)
}

/// Whether `color_model` is colour (`Some(true)`) or black and white
/// (`Some(false)`). `ColorModel::kUnknownColorModel` gives `None`.
///
/// The C++ `NOTREACHED()` for `kUnknownColorModel` is a `debug_assert!` here:
/// a debug build panics, and a release build returns `None`.
pub fn is_color_model_selected(color_model: ColorModel) -> Option<bool> {
    debug_assert!(
        color_model != ColorModel::kUnknownColorModel,
        "IsColorModelSelected called with kUnknownColorModel"
    );
    match color_model {
        ColorModel::kColor
        | ColorModel::kCMYK
        | ColorModel::kCMY
        | ColorModel::kKCMY
        | ColorModel::kCMYPlusK
        | ColorModel::kRGB
        | ColorModel::kRGB16
        | ColorModel::kRGBA
        | ColorModel::kColorModeColor
        | ColorModel::kHPColorColor
        | ColorModel::kHpPjlColorAsGrayNo
        | ColorModel::kPrintoutModeNormal
        | ColorModel::kProcessColorModelCMYK
        | ColorModel::kProcessColorModelRGB
        | ColorModel::kBrotherCUPSColor
        | ColorModel::kBrotherBRScript3Color
        | ColorModel::kCanonCNColorModeColor
        | ColorModel::kCanonCNIJGrayScaleZero
        | ColorModel::kEpsonInkColor
        | ColorModel::kKonicaMinoltaSelectColorColor
        | ColorModel::kOkiOKControlColor
        | ColorModel::kSharpARCModeCMColor
        | ColorModel::kXeroxXRXColorAutomatic
        | ColorModel::kXeroxXROutputColorPrintAsColor => Some(true),
        ColorModel::kGray
        | ColorModel::kBlack
        | ColorModel::kGrayscale
        | ColorModel::kColorModeMonochrome
        | ColorModel::kHPColorBlack
        | ColorModel::kHpPjlColorAsGrayYes
        | ColorModel::kPrintoutModeNormalGray
        | ColorModel::kProcessColorModelGreyscale
        | ColorModel::kBrotherCUPSMono
        | ColorModel::kBrotherBRScript3Black
        | ColorModel::kCanonCNColorModeMono
        | ColorModel::kCanonCNIJGrayScaleOne
        | ColorModel::kEpsonInkMono
        | ColorModel::kKonicaMinoltaSelectColorGrayscale
        | ColorModel::kOkiOKControlGray
        | ColorModel::kSharpARCModeCMBW
        | ColorModel::kXeroxXRXColorBW
        | ColorModel::kXeroxXROutputColorPrintAsGrayscale => Some(false),
        ColorModel::kUnknownColorModel => None,
    }
}

/// The colour setting name and value for `color_model`, as CUPS option names
/// and values. The C++ writes them into two out-parameters; here they are
/// returned as `(name, value)`. (`GetColorModelForModel`)
pub fn get_color_model_for_model(color_model: ColorModel) -> (&'static str, &'static str) {
    use ColorModel as M;
    let model = K_CUPS_COLOR_MODEL;
    match color_model {
        M::kUnknownColorModel => (model, K_GRAYSCALE),
        M::kGray => (model, K_GRAY),
        M::kColor => (model, K_COLOR),
        M::kCMYK => (model, K_CMYK),
        M::kCMY => (model, K_CMY),
        M::kKCMY => (model, K_KCMY),
        M::kCMYPlusK => (model, K_CMY_K),
        M::kBlack => (model, K_BLACK),
        M::kGrayscale => (model, K_GRAYSCALE),
        M::kRGB => (model, K_RGB),
        M::kRGB16 => (model, K_RGB16),
        M::kRGBA => (model, K_RGBA),
        M::kColorModeColor => (K_CUPS_COLOR_MODE, K_COLOR),
        M::kColorModeMonochrome => (K_CUPS_COLOR_MODE, K_MONOCHROME),
        M::kHPColorColor => (K_COLOR, K_COLOR),
        M::kHPColorBlack => (K_COLOR, K_BLACK),
        M::kHpPjlColorAsGrayNo => (K_CUPS_HP_PJL_COLOR_AS_GRAY, K_HP_PJL_COLOR_AS_GRAY_NO),
        M::kHpPjlColorAsGrayYes => (K_CUPS_HP_PJL_COLOR_AS_GRAY, K_HP_PJL_COLOR_AS_GRAY_YES),
        M::kPrintoutModeNormal => (K_CUPS_PRINTOUT_MODE, K_NORMAL),
        M::kPrintoutModeNormalGray => (K_CUPS_PRINTOUT_MODE, K_NORMAL_GRAY),
        M::kProcessColorModelCMYK => (K_CUPS_PROCESS_COLOR_MODEL, K_CMYK),
        M::kProcessColorModelGreyscale => (K_CUPS_PROCESS_COLOR_MODEL, K_GREYSCALE),
        M::kProcessColorModelRGB => (K_CUPS_PROCESS_COLOR_MODEL, K_RGB),
        M::kBrotherCUPSColor => (K_CUPS_BROTHER_MONO_COLOR, K_FULL_COLOR),
        M::kBrotherCUPSMono => (K_CUPS_BROTHER_MONO_COLOR, K_MONO),
        M::kBrotherBRScript3Color => (K_CUPS_BROTHER_PRINT_QUALITY, K_COLOR),
        M::kBrotherBRScript3Black => (K_CUPS_BROTHER_PRINT_QUALITY, K_BLACK),
        M::kCanonCNColorModeColor => (K_CUPS_CANON_CN_COLOR_MODE, K_COLOR),
        M::kCanonCNColorModeMono => (K_CUPS_CANON_CN_COLOR_MODE, K_MONO),
        M::kCanonCNIJGrayScaleOne => (K_CUPS_CANON_CNIJ_GRAY_SCALE, K_ONE),
        M::kCanonCNIJGrayScaleZero => (K_CUPS_CANON_CNIJ_GRAY_SCALE, K_ZERO),
        M::kEpsonInkColor => (K_CUPS_EPSON_INK, K_EPSON_COLOR),
        M::kEpsonInkMono => (K_CUPS_EPSON_INK, K_EPSON_MONO),
        M::kKonicaMinoltaSelectColorColor => (K_CUPS_KONICA_MINOLTA_SELECT_COLOR, K_COLOR),
        M::kKonicaMinoltaSelectColorGrayscale => (K_CUPS_KONICA_MINOLTA_SELECT_COLOR, K_GRAYSCALE),
        M::kOkiOKControlColor => (K_CUPS_OKI_CONTROL, K_AUTO),
        M::kOkiOKControlGray => (K_CUPS_OKI_CONTROL, K_GRAY),
        M::kSharpARCModeCMColor => (K_CUPS_SHARP_ARC_MODE, K_SHARP_CM_COLOR),
        M::kSharpARCModeCMBW => (K_CUPS_SHARP_ARC_MODE, K_SHARP_CMBW),
        M::kXeroxXRXColorAutomatic => (K_CUPS_XEROX_XRX_COLOR, K_XEROX_AUTOMATIC),
        M::kXeroxXRXColorBW => (K_CUPS_XEROX_XRX_COLOR, K_XEROX_BW),
        M::kXeroxXROutputColorPrintAsColor => (K_CUPS_XEROX_XR_OUTPUT_COLOR, K_PRINT_AS_COLOR),
        M::kXeroxXROutputColorPrintAsGrayscale => {
            (K_CUPS_XEROX_XR_OUTPUT_COLOR, K_PRINT_AS_GRAYSCALE)
        }
    }
}

/// The CUPS `print-color-mode` value for `color_model`. (`GetIppColorModelForModel`)
pub fn get_ipp_color_model_for_model(color_model: ColorModel) -> &'static str {
    // Accept `kUnknownColorModel` for consistency with GetColorModelForModel().
    if color_model == ColorModel::kUnknownColorModel {
        return CUPS_PRINT_COLOR_MODE_MONOCHROME;
    }
    // Only kUnknownColorModel gives no value, and it was handled above.
    if is_color_model_selected(color_model) == Some(true) {
        CUPS_PRINT_COLOR_MODE_COLOR
    } else {
        CUPS_PRINT_COLOR_MODE_MONOCHROME
    }
}

/// The counter for `PrintSettings::new_cookie`. It wraps around, as the
/// `base::AtomicSequenceNumber` counter does for an `int`.
static COOKIE_SEQ: AtomicI32 = AtomicI32::new(0);

/// `PrintSettings`: the settings of one print job.
///
/// The fields that the C++ compiles only for ChromeOS are always present here.
/// `==` compares them as the ChromeOS build does.
#[derive(Debug)]
pub struct PrintSettings {
    /// Multi-page printing. Each `PageRange` describes a from-to page combination.
    ranges: PageRanges,
    /// Whether the user only wants to print the current selection.
    selection_only: bool,
    /// What kind of margins should be applied to the printable area.
    margin_type: MarginType,
    /// Strings to be printed as headers and footers, as UTF-16 code units.
    title: Vec<u16>,
    url: Vec<u16>,
    /// Whether the user wants headers and footers to be displayed.
    display_header_footer: bool,
    /// Whether the user wants to print CSS backgrounds.
    should_print_backgrounds: bool,
    /// Whether the user wants to print with collate.
    collate: bool,
    /// Colour model type for the printer to use.
    color: ColorModel,
    /// Number of copies the user wants to print.
    copies: i32,
    /// Duplex type the user wants to use.
    duplex_mode: DuplexMode,
    /// Printer device name as opened by the OS, as UTF-16 code units.
    device_name: Vec<u16>,
    /// Platform-specific print settings captured from a system print dialog.
    system_print_dialog_data: Dict,
    /// Media requested by the user.
    requested_media: RequestedMedia,
    /// Page setup in device units.
    page_setup_device_units: PageSetup,
    /// Whether the user has requested borderless (zero margin) printing.
    borderless: bool,
    /// Media type requested by the user.
    media_type: String,
    /// Printer's device effective dots per inch in both axes.
    dpi: Size,
    /// Scale factor.
    scale_factor: f64,
    /// True if PDF should be printed as a raster PDF.
    rasterize_pdf: bool,
    /// The DPI which overrides the calculated value used when rasterizing a PDF.
    /// A non-positive value indicates no override.
    rasterize_pdf_dpi: i32,
    /// Whether the orientation is landscape.
    landscape: bool,
    is_modifiable: bool,
    /// If margin type is custom, this is what was requested.
    requested_custom_margins_in_microns: PageMargins,
    /// Number of pages per sheet.
    pages_per_sheet: i32,
    /// Advanced settings.
    advanced_settings: AdvancedSettings,
    /// Whether to send user info.
    send_user_info: bool,
    /// Username if it is required by the printer.
    username: String,
    /// PIN code entered by the user.
    pin_value: String,
    /// Value of the `client-info` that will be sent to the printer.
    client_infos: Vec<IppClientInfo>,
    /// True if the user selects to print to a different printer than the
    /// original destination shown when Print Preview opens.
    printer_manually_selected: bool,
    /// The printer status reason shown for the selected printer at the time
    /// print is requested.
    printer_status_reason: Option<CupsPrinterStatusReason>,
    /// Print scaling type.
    print_scaling: PrintScalingType,
    /// Print quality for the printer to use.
    quality: Quality,
}

impl PrintSettings {
    /// `PrintSettings::PrintSettings()`: the settings after `clear()`.
    pub fn new() -> Self {
        let mut settings = Self {
            ranges: PageRanges::new(),
            selection_only: false,
            margin_type: MarginType::kDefaultMargins,
            title: Vec::new(),
            url: Vec::new(),
            display_header_footer: false,
            should_print_backgrounds: false,
            collate: false,
            color: ColorModel::kUnknownColorModel,
            copies: 0,
            duplex_mode: DuplexMode::kUnknownDuplexMode,
            device_name: Vec::new(),
            system_print_dialog_data: Dict::new(),
            requested_media: RequestedMedia::default(),
            page_setup_device_units: PageSetup::default(),
            borderless: false,
            media_type: String::new(),
            dpi: Size::default(),
            scale_factor: 1.0,
            rasterize_pdf: false,
            rasterize_pdf_dpi: 0,
            landscape: false,
            is_modifiable: true,
            requested_custom_margins_in_microns: PageMargins::default(),
            pages_per_sheet: 1,
            advanced_settings: AdvancedSettings::new(),
            send_user_info: false,
            username: String::new(),
            pin_value: String::new(),
            client_infos: Vec::new(),
            printer_manually_selected: false,
            printer_status_reason: None,
            print_scaling: PrintScalingType::kUnknownPrintScalingType,
            quality: Quality::kUnknownQuality,
        };
        settings.clear();
        settings
    }

    /// `Clear`: reinitializes the settings to the default values. The
    /// requested custom margins, the manual-selection flag, the status reason,
    /// the print scaling and the quality are not reset, as in the C++.
    pub fn clear(&mut self) {
        self.ranges.clear();
        self.selection_only = false;
        self.margin_type = MarginType::kDefaultMargins;
        self.title.clear();
        self.url.clear();
        self.display_header_footer = false;
        self.should_print_backgrounds = false;
        self.collate = false;
        self.color = ColorModel::kUnknownColorModel;
        self.copies = 0;
        self.duplex_mode = DuplexMode::kUnknownDuplexMode;
        self.device_name.clear();
        self.requested_media = RequestedMedia::default();
        self.page_setup_device_units.clear();
        self.borderless = false;
        self.media_type.clear();
        self.dpi = Size::default();
        self.scale_factor = 1.0;
        self.rasterize_pdf = false;
        self.rasterize_pdf_dpi = 0;
        self.landscape = false;
        self.is_modifiable = true;
        self.pages_per_sheet = 1;
        self.advanced_settings.clear();
        self.send_user_info = false;
        self.username.clear();
        self.pin_value.clear();
        self.client_infos.clear();
        self.system_print_dialog_data.clear();
    }

    /// `PrintSettings::operator=`. It copies the fields that the C++ copies. The
    /// requested custom margins, the manual-selection flag, the status reason,
    /// the print scaling and the quality are not copied. The advanced settings
    /// that are already in `self` keep their values; the others are added.
    pub fn assign_from(&mut self, settings: &PrintSettings) {
        self.ranges = settings.ranges.clone();
        self.selection_only = settings.selection_only;
        self.margin_type = settings.margin_type;
        self.title = settings.title.clone();
        self.url = settings.url.clone();
        self.display_header_footer = settings.display_header_footer;
        self.should_print_backgrounds = settings.should_print_backgrounds;
        self.collate = settings.collate;
        self.color = settings.color;
        self.copies = settings.copies;
        self.duplex_mode = settings.duplex_mode;
        self.device_name = settings.device_name.clone();
        self.requested_media = settings.requested_media.clone();
        self.page_setup_device_units = settings.page_setup_device_units;
        self.borderless = settings.borderless;
        self.media_type = settings.media_type.clone();
        self.dpi = settings.dpi;
        self.scale_factor = settings.scale_factor;
        self.rasterize_pdf = settings.rasterize_pdf;
        self.rasterize_pdf_dpi = settings.rasterize_pdf_dpi;
        self.landscape = settings.landscape;
        self.is_modifiable = settings.is_modifiable;
        self.pages_per_sheet = settings.pages_per_sheet;
        for (name, value) in &settings.advanced_settings {
            self.advanced_settings
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
        self.send_user_info = settings.send_user_info;
        self.username = settings.username.clone();
        self.pin_value = settings.pin_value.clone();
        self.client_infos = settings.client_infos.clone();
        self.system_print_dialog_data = settings.system_print_dialog_data.clone();
    }

    /// `SetCustomMargins`: sets the margins and the `kCustomMargins` type.
    pub fn set_custom_margins(&mut self, requested_margins_in_microns: PageMargins) {
        self.requested_custom_margins_in_microns = requested_margins_in_microns;
        self.margin_type = MarginType::kCustomMargins;
    }

    /// `SetCustomMarginsForBackend`: sets the margins and the
    /// `kPrecomputedMarginsForBackend` type.
    pub fn set_custom_margins_for_backend(&mut self, requested_margins_in_microns: PageMargins) {
        self.requested_custom_margins_in_microns = requested_margins_in_microns;
        self.margin_type = MarginType::kPrecomputedMarginsForBackend;
    }

    /// `requested_custom_margins_in_microns`.
    pub fn requested_custom_margins_in_microns(&self) -> &PageMargins {
        &self.requested_custom_margins_in_microns
    }

    /// `set_margin_type`.
    ///
    /// # Panics
    ///
    /// Panics if `margin_type` is `kPrecomputedMarginsForBackend`, as the C++
    /// `CHECK_NE` does.
    pub fn set_margin_type(&mut self, margin_type: MarginType) {
        assert_ne!(
            margin_type,
            MarginType::kPrecomputedMarginsForBackend,
            "set_margin_type called with kPrecomputedMarginsForBackend"
        );
        self.margin_type = margin_type;
    }

    /// `margin_type`.
    pub fn margin_type(&self) -> MarginType {
        self.margin_type
    }

    /// `SetOrientation`: updates the orientation and flips the page if needed.
    pub fn set_orientation(&mut self, landscape: bool) {
        if self.landscape != landscape {
            self.landscape = landscape;
            self.page_setup_device_units.flip_orientation();
        }
    }

    /// `landscape`.
    pub fn landscape(&self) -> bool {
        self.landscape
    }

    /// `set_requested_media`.
    pub fn set_requested_media(&mut self, media: &RequestedMedia) {
        self.requested_media = media.clone();
    }

    /// `requested_media`.
    pub fn requested_media(&self) -> &RequestedMedia {
        &self.requested_media
    }

    /// `SetPrinterPrintableArea`. The inputs are in device units. Some
    /// platforms already provide a flipped area: pass `landscape_needs_flip`
    /// false on those. This method assumes the correct DPI is already set.
    pub fn set_printer_printable_area(
        &mut self,
        physical_size_device_units: Size,
        printable_area_device_units: Rect,
        landscape_needs_flip: bool,
    ) {
        let units_per_inch = self.device_units_per_inch();
        let mut header_footer_text_height = 0;
        if self.display_header_footer {
            // Hard-code text_height = 0.5cm = ~1/5 of inch.
            header_footer_text_height = convert_unit(
                K_SETTING_HEADER_FOOTER_INTERSTICE,
                K_POINTS_PER_INCH,
                units_per_inch,
            );
        }

        let mut margins = PageMargins::default();
        let mut small_paper_size = false;
        match self.margin_type {
            MarginType::kDefaultMargins => {
                // Default margins 1.0cm = ~2/5 of an inch, unless a page
                // dimension is less than 2.54 cm = ~1 inch, in which case set
                // the margins in that dimension to 0.
                const K_CM_IN_MICRONS: f32 = 10000.0;
                let margin_printer_units =
                    convert_unit(K_CM_IN_MICRONS, K_MICRONS_PER_INCH, units_per_inch);
                let min_size_printer_units = units_per_inch;
                margins.header = header_footer_text_height;
                margins.footer = header_footer_text_height;
                if physical_size_device_units.height() > min_size_printer_units {
                    margins.top = margin_printer_units;
                    margins.bottom = margin_printer_units;
                } else {
                    margins.top = 0;
                    margins.bottom = 0;
                    small_paper_size = true;
                }
                if physical_size_device_units.width() > min_size_printer_units {
                    margins.left = margin_printer_units;
                    margins.right = margin_printer_units;
                } else {
                    margins.left = 0;
                    margins.right = 0;
                    small_paper_size = true;
                }
            }
            MarginType::kNoMargins | MarginType::kPrintableAreaMargins => {
                margins = PageMargins::default();
            }
            MarginType::kPrecomputedMarginsForBackend => {
                // Do not set up page setup device units for custom margins for
                // the backend, which does not use `page_setup_device_units`
                // either. See `MarginType` in print.mojom.
                return;
            }
            MarginType::kCustomMargins => {
                let requested = self.requested_custom_margins_in_microns;
                margins.header = 0;
                margins.footer = 0;
                margins.top =
                    convert_unit(requested.top as f32, K_MICRONS_PER_INCH, units_per_inch);
                margins.bottom =
                    convert_unit(requested.bottom as f32, K_MICRONS_PER_INCH, units_per_inch);
                margins.left =
                    convert_unit(requested.left as f32, K_MICRONS_PER_INCH, units_per_inch);
                margins.right =
                    convert_unit(requested.right as f32, K_MICRONS_PER_INCH, units_per_inch);
            }
        }

        if (self.margin_type == MarginType::kDefaultMargins
            || self.margin_type == MarginType::kPrintableAreaMargins)
            && !small_paper_size
        {
            self.page_setup_device_units.set_requested_margins(margins);
        } else {
            self.page_setup_device_units
                .force_requested_margins(margins);
        }
        self.page_setup_device_units.init(
            physical_size_device_units,
            printable_area_device_units,
            header_footer_text_height,
        );
        if self.landscape && landscape_needs_flip {
            self.page_setup_device_units.flip_orientation();
        }
    }

    /// `page_setup_device_units`.
    pub fn page_setup_device_units(&self) -> &PageSetup {
        &self.page_setup_device_units
    }

    /// `set_page_setup_device_units`, which is for mojom validation only.
    pub fn set_page_setup_device_units(&mut self, page_setup_device_units: &PageSetup) {
        self.page_setup_device_units = *page_setup_device_units;
    }

    /// `set_device_name`. The name is UTF-16 code units.
    pub fn set_device_name(&mut self, device_name: &[u16]) {
        self.device_name = device_name.to_vec();
    }

    /// `device_name`.
    pub fn device_name(&self) -> &[u16] {
        &self.device_name
    }

    /// `set_borderless`.
    pub fn set_borderless(&mut self, borderless: bool) {
        self.borderless = borderless;
    }

    /// `borderless`.
    pub fn borderless(&self) -> bool {
        self.borderless
    }

    /// `set_media_type`.
    pub fn set_media_type(&mut self, media_type: &str) {
        self.media_type = media_type.to_string();
    }

    /// `media_type`.
    pub fn media_type(&self) -> &str {
        &self.media_type
    }

    /// `set_dpi`: the same DPI in both axes.
    pub fn set_dpi(&mut self, dpi: i32) {
        self.dpi = Size::new(dpi, dpi);
    }

    /// `set_dpi_xy`.
    pub fn set_dpi_xy(&mut self, dpi_horizontal: i32, dpi_vertical: i32) {
        self.dpi = Size::new(dpi_horizontal, dpi_vertical);
    }

    /// `dpi`: the larger of the two DPI values.
    pub fn dpi(&self) -> i32 {
        self.dpi.width().max(self.dpi.height())
    }

    /// `dpi_horizontal`.
    pub fn dpi_horizontal(&self) -> i32 {
        self.dpi.width()
    }

    /// `dpi_vertical`.
    pub fn dpi_vertical(&self) -> i32 {
        self.dpi.height()
    }

    /// `dpi_size`.
    pub fn dpi_size(&self) -> &Size {
        &self.dpi
    }

    /// `set_scale_factor`.
    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor;
    }

    /// `scale_factor`.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// `set_rasterize_pdf`.
    pub fn set_rasterize_pdf(&mut self, rasterize_pdf: bool) {
        self.rasterize_pdf = rasterize_pdf;
    }

    /// `rasterize_pdf`.
    pub fn rasterize_pdf(&self) -> bool {
        self.rasterize_pdf
    }

    /// `set_rasterize_pdf_dpi`.
    pub fn set_rasterize_pdf_dpi(&mut self, dpi: i32) {
        self.rasterize_pdf_dpi = dpi;
    }

    /// `rasterize_pdf_dpi`.
    pub fn rasterize_pdf_dpi(&self) -> i32 {
        self.rasterize_pdf_dpi
    }

    /// `device_units_per_inch`. The macOS value is not ported.
    pub fn device_units_per_inch(&self) -> i32 {
        self.dpi()
    }

    /// `device_units_per_inch_size`. The macOS value is not ported.
    pub fn device_units_per_inch_size(&self) -> &Size {
        self.dpi_size()
    }

    /// `set_ranges`.
    pub fn set_ranges(&mut self, ranges: &PageRanges) {
        self.ranges = ranges.clone();
    }

    /// `ranges`.
    pub fn ranges(&self) -> &PageRanges {
        &self.ranges
    }

    /// `set_selection_only`.
    pub fn set_selection_only(&mut self, selection_only: bool) {
        self.selection_only = selection_only;
    }

    /// `selection_only`.
    pub fn selection_only(&self) -> bool {
        self.selection_only
    }

    /// `set_should_print_backgrounds`.
    pub fn set_should_print_backgrounds(&mut self, should_print_backgrounds: bool) {
        self.should_print_backgrounds = should_print_backgrounds;
    }

    /// `should_print_backgrounds`.
    pub fn should_print_backgrounds(&self) -> bool {
        self.should_print_backgrounds
    }

    /// `set_display_header_footer`.
    pub fn set_display_header_footer(&mut self, display_header_footer: bool) {
        self.display_header_footer = display_header_footer;
    }

    /// `display_header_footer`.
    pub fn display_header_footer(&self) -> bool {
        self.display_header_footer
    }

    /// `set_title`. The title is UTF-16 code units.
    pub fn set_title(&mut self, title: &[u16]) {
        self.title = title.to_vec();
    }

    /// `title`.
    pub fn title(&self) -> &[u16] {
        &self.title
    }

    /// `set_url`. The URL is UTF-16 code units.
    pub fn set_url(&mut self, url: &[u16]) {
        self.url = url.to_vec();
    }

    /// `url`.
    pub fn url(&self) -> &[u16] {
        &self.url
    }

    /// `set_collate`.
    pub fn set_collate(&mut self, collate: bool) {
        self.collate = collate;
    }

    /// `collate`.
    pub fn collate(&self) -> bool {
        self.collate
    }

    /// `set_color`.
    pub fn set_color(&mut self, color: ColorModel) {
        self.color = color;
    }

    /// `color`.
    pub fn color(&self) -> ColorModel {
        self.color
    }

    /// `set_copies`.
    pub fn set_copies(&mut self, copies: i32) {
        self.copies = copies;
    }

    /// `copies`.
    pub fn copies(&self) -> i32 {
        self.copies
    }

    /// `set_duplex_mode`.
    pub fn set_duplex_mode(&mut self, duplex_mode: DuplexMode) {
        self.duplex_mode = duplex_mode;
    }

    /// `duplex_mode`.
    pub fn duplex_mode(&self) -> DuplexMode {
        self.duplex_mode
    }

    /// `set_is_modifiable`.
    pub fn set_is_modifiable(&mut self, is_modifiable: bool) {
        self.is_modifiable = is_modifiable;
    }

    /// `is_modifiable`.
    pub fn is_modifiable(&self) -> bool {
        self.is_modifiable
    }

    /// `pages_per_sheet`.
    pub fn pages_per_sheet(&self) -> i32 {
        self.pages_per_sheet
    }

    /// `set_pages_per_sheet`.
    pub fn set_pages_per_sheet(&mut self, pages_per_sheet: i32) {
        self.pages_per_sheet = pages_per_sheet;
    }

    /// `advanced_settings`, the mutable overload.
    pub fn advanced_settings_mut(&mut self) -> &mut AdvancedSettings {
        &mut self.advanced_settings
    }

    /// `advanced_settings`, the const overload.
    pub fn advanced_settings(&self) -> &AdvancedSettings {
        &self.advanced_settings
    }

    /// `set_send_user_info`.
    pub fn set_send_user_info(&mut self, send_user_info: bool) {
        self.send_user_info = send_user_info;
    }

    /// `send_user_info`.
    pub fn send_user_info(&self) -> bool {
        self.send_user_info
    }

    /// `set_username`.
    pub fn set_username(&mut self, username: &str) {
        self.username = username.to_string();
    }

    /// `username`.
    pub fn username(&self) -> &str {
        &self.username
    }

    /// `set_pin_value`.
    pub fn set_pin_value(&mut self, pin_value: &str) {
        self.pin_value = pin_value.to_string();
    }

    /// `pin_value`.
    pub fn pin_value(&self) -> &str {
        &self.pin_value
    }

    /// `set_client_infos`.
    pub fn set_client_infos(&mut self, client_infos: Vec<IppClientInfo>) {
        self.client_infos = client_infos;
    }

    /// `client_infos`.
    pub fn client_infos(&self) -> &[IppClientInfo] {
        &self.client_infos
    }

    /// `set_printer_manually_selected`.
    pub fn set_printer_manually_selected(&mut self, printer_manually_selected: bool) {
        self.printer_manually_selected = printer_manually_selected;
    }

    /// `printer_manually_selected`.
    pub fn printer_manually_selected(&self) -> bool {
        self.printer_manually_selected
    }

    /// `set_printer_status_reason`.
    pub fn set_printer_status_reason(&mut self, printer_status_reason: CupsPrinterStatusReason) {
        self.printer_status_reason = Some(printer_status_reason);
    }

    /// `printer_status_reason`.
    pub fn printer_status_reason(&self) -> Option<CupsPrinterStatusReason> {
        self.printer_status_reason
    }

    /// `set_print_scaling`.
    pub fn set_print_scaling(&mut self, print_scaling: PrintScalingType) {
        self.print_scaling = print_scaling;
    }

    /// `print_scaling`.
    pub fn print_scaling(&self) -> PrintScalingType {
        self.print_scaling
    }

    /// `set_quality`.
    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
    }

    /// `quality`.
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// `set_system_print_dialog_data`.
    pub fn set_system_print_dialog_data(&mut self, data: Dict) {
        self.system_print_dialog_data = data;
    }

    /// `system_print_dialog_data`.
    pub fn system_print_dialog_data(&self) -> &Dict {
        &self.system_print_dialog_data
    }

    /// `PrintSettings::NewCookie`: a new cookie, which is never 0. The counter
    /// wraps around.
    pub fn new_cookie() -> i32 {
        // A cookie of 0 marks a document as unassigned, so count from 1.
        COOKIE_SEQ.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    /// `PrintSettings::NewInvalidCookie`.
    pub fn new_invalid_cookie() -> i32 {
        0
    }
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self::new()
    }
}

/// `PrintSettings(const PrintSettings&)`: the settings after `new()`, then
/// `assign_from`. The fields that `assign_from` does not copy keep the values
/// that `new()` gives them.
impl Clone for PrintSettings {
    fn clone(&self) -> Self {
        let mut settings = Self::new();
        settings.assign_from(self);
        settings
    }
}

/// `PrintSettings::operator==`. It does not compare the borderless flag, the
/// media type, the system print dialog data, the print scaling or the quality.
impl PartialEq for PrintSettings {
    fn eq(&self, other: &Self) -> bool {
        self.ranges == other.ranges
            && self.selection_only == other.selection_only
            && self.margin_type == other.margin_type
            && self.title == other.title
            && self.url == other.url
            && self.display_header_footer == other.display_header_footer
            && self.should_print_backgrounds == other.should_print_backgrounds
            && self.collate == other.collate
            && self.color == other.color
            && self.copies == other.copies
            && self.duplex_mode == other.duplex_mode
            && self.device_name == other.device_name
            && self.requested_media == other.requested_media
            && self.page_setup_device_units == other.page_setup_device_units
            && self.dpi == other.dpi
            && self.scale_factor == other.scale_factor
            && self.rasterize_pdf == other.rasterize_pdf
            && self.rasterize_pdf_dpi == other.rasterize_pdf_dpi
            && self.landscape == other.landscape
            && self.is_modifiable == other.is_modifiable
            && self.requested_custom_margins_in_microns == other.requested_custom_margins_in_microns
            && self.pages_per_sheet == other.pages_per_sheet
            && self.advanced_settings == other.advanced_settings
            && self.send_user_info == other.send_user_info
            && self.username == other.username
            && self.pin_value == other.pin_value
            && self.client_infos == other.client_infos
            && self.printer_manually_selected == other.printer_manually_selected
            && self.printer_status_reason == other.printer_status_reason
    }
}

#[cfg(test)]
mod tests;
