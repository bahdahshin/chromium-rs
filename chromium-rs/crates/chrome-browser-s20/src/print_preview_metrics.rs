// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ui/webui/print_preview/print_preview_metrics.{h,cc}`: the
//! UMA histograms and user actions of print preview.
//!
//! The histograms go to a `chromium_base::metrics::Histograms`, and the user
//! actions to a `UserActionRecorder`. Both are passed in, instead of being
//! global as in C++.

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use chromium_mojom::printing::mojom::print::{ColorModel, PrinterType};
use printing_s1::print_job_constants::{
    ScalingType, K_SETTING_COLLATE, K_SETTING_COLOR, K_SETTING_COPIES, K_SETTING_DPI_DEFAULT,
    K_SETTING_DPI_HORIZONTAL, K_SETTING_DPI_VERTICAL, K_SETTING_DUPLEX_MODE,
    K_SETTING_HEADER_FOOTER_ENABLED, K_SETTING_LANDSCAPE, K_SETTING_MARGINS_TYPE,
    K_SETTING_MEDIA_SIZE, K_SETTING_MEDIA_SIZE_IS_DEFAULT, K_SETTING_PAGES_PER_SHEET,
    K_SETTING_PAGE_RANGE, K_SETTING_PIN_VALUE, K_SETTING_RASTERIZE_PDF, K_SETTING_SCALING_TYPE,
    K_SETTING_SHOULD_PRINT_BACKGROUNDS, K_SETTING_SHOULD_PRINT_SELECTION_ONLY,
};
use printing_s2::print_settings::{color_mode_to_color_model, is_color_model_selected};

/// `printing::PrintDocumentTypeBuckets`. The values are stored in histograms,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintDocumentTypeBuckets {
    HtmlDocument = 0,
    PdfDocument = 1,
}

impl PrintDocumentTypeBuckets {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PdfDocument;
}

/// `printing::PrintSettingsBuckets`. The values are stored in histograms, so
/// they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintSettingsBuckets {
    Landscape = 0,
    Portrait = 1,
    Color = 2,
    BlackAndWhite = 3,
    Collate = 4,
    Simplex = 5,
    Duplex = 6,
    Total = 7,
    HeadersAndFooters = 8,
    CssBackground = 9,
    SelectionOnly = 10,
    // 11 is no longer used.
    PageRange = 12,
    DefaultMedia = 13,
    NonDefaultMedia = 14,
    Copies = 15,
    NonDefaultMargins = 16,
    // 17 is no longer used.
    Scaling = 18,
    PrintAsImage = 19,
    PagesPerSheet = 20,
    FitToPage = 21,
    DefaultDpi = 22,
    NonDefaultDpi = 23,
    Pin = 24,
    FitToPaper = 25,
    NonSquarePixels = 26,
    ActualSize = 27,
}

impl PrintSettingsBuckets {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ActualSize;
}

/// `printing::UserActionBuckets`. The values are stored in histograms, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserActionBuckets {
    PrintToPrinter = 0,
    PrintToPdf = 1,
    Cancel = 2,
    FallbackToAdvancedSettingsDialog = 3,
    PreviewFailed = 4,
    PreviewStarted = 5,
    // 6 is no longer used.
    InitiatorClosed = 7,
    // 8 and 9 are no longer used.
    PrintWithExtension = 10,
    OpenInMacPreview = 11,
    // 12 is no longer used.
    PrintToGoogleDriveCros = 13,
}

impl UserActionBuckets {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PrintToGoogleDriveCros;
}

/// `base::RecordAction`: records a user action by name.
pub trait UserActionRecorder {
    fn record_action(&self, action: &str);
}

/// Records the number of local printers.
pub fn report_number_of_printers(histograms: &Histograms, number: usize) {
    // The C++ macro records the count as a size_t.
    histograms.record(
        "PrintPreview.NumberOfPrinters",
        i64::try_from(number).unwrap_or(i64::MAX),
    );
}

/// Records the document type of a print job.
pub fn report_print_document_type_histograms(
    histograms: &Histograms,
    doctype: PrintDocumentTypeBuckets,
) {
    histograms.record("PrintPreview.PrintDocumentType", doctype as i64);
}

fn report_print_setting_histogram(histograms: &Histograms, setting: PrintSettingsBuckets) {
    histograms.record("PrintPreview.PrintSettings", setting as i64);
}

fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key).and_then(Value::as_int)
}

/// Tracks the popularity of print settings and reports them.
///
/// `print_settings` holds the settings of the print ticket, and
/// `preview_settings` those of the most recent preview request. The settings
/// that the printer applies come from the print ticket, and the others from the
/// preview. `is_chromeos` selects the ChromeOS part, which has the PIN setting.
///
/// # Panics
///
/// Panics if the color model of a color setting is not selected, which C++
/// reports as an exception.
pub fn report_print_settings_stats(
    histograms: &Histograms,
    print_settings: &Dict,
    preview_settings: &Dict,
    is_pdf: bool,
    is_chromeos: bool,
) {
    report_print_setting_histogram(histograms, PrintSettingsBuckets::Total);

    if let Some(page_range_array) = preview_settings
        .get(K_SETTING_PAGE_RANGE)
        .and_then(Value::as_list)
    {
        if !page_range_array.is_empty() {
            report_print_setting_histogram(histograms, PrintSettingsBuckets::PageRange);
        }
    }

    if let Some(media_size_value) = preview_settings
        .get(K_SETTING_MEDIA_SIZE)
        .and_then(Value::as_dict)
    {
        if !media_size_value.is_empty() {
            if find_bool(media_size_value, K_SETTING_MEDIA_SIZE_IS_DEFAULT).unwrap_or(false) {
                report_print_setting_histogram(histograms, PrintSettingsBuckets::DefaultMedia);
            } else {
                report_print_setting_histogram(histograms, PrintSettingsBuckets::NonDefaultMedia);
            }
        }
    }

    if let Some(landscape) = find_bool(preview_settings, K_SETTING_LANDSCAPE) {
        report_print_setting_histogram(
            histograms,
            if landscape {
                PrintSettingsBuckets::Landscape
            } else {
                PrintSettingsBuckets::Portrait
            },
        );
    }

    if find_int(print_settings, K_SETTING_COPIES).unwrap_or(1) > 1 {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::Copies);
    }

    if find_int(preview_settings, K_SETTING_PAGES_PER_SHEET).unwrap_or(1) != 1 {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::PagesPerSheet);
    }

    if find_bool(print_settings, K_SETTING_COLLATE).unwrap_or(false) {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::Collate);
    }

    if let Some(duplex_mode) = find_int(print_settings, K_SETTING_DUPLEX_MODE) {
        report_print_setting_histogram(
            histograms,
            if duplex_mode != 0 {
                PrintSettingsBuckets::Duplex
            } else {
                PrintSettingsBuckets::Simplex
            },
        );
    }

    if let Some(color_mode) = find_int(print_settings, K_SETTING_COLOR) {
        let color_model = color_mode_to_color_model(color_mode);
        if color_model != ColorModel::kUnknownColorModel {
            let Some(is_color) = is_color_model_selected(color_model) else {
                panic!("the color model of a color setting is not selected");
            };
            report_print_setting_histogram(
                histograms,
                if is_color {
                    PrintSettingsBuckets::Color
                } else {
                    PrintSettingsBuckets::BlackAndWhite
                },
            );
        }
    }

    if find_int(preview_settings, K_SETTING_MARGINS_TYPE).unwrap_or(0) != 0 {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::NonDefaultMargins);
    }

    if find_bool(preview_settings, K_SETTING_HEADER_FOOTER_ENABLED).unwrap_or(false) {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::HeadersAndFooters);
    }

    if find_bool(preview_settings, K_SETTING_SHOULD_PRINT_BACKGROUNDS).unwrap_or(false) {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::CssBackground);
    }

    if find_bool(preview_settings, K_SETTING_SHOULD_PRINT_SELECTION_ONLY).unwrap_or(false) {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::SelectionOnly);
    }

    if find_bool(preview_settings, K_SETTING_RASTERIZE_PDF).unwrap_or(false) {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::PrintAsImage);
    }

    let scaling_type =
        find_int(preview_settings, K_SETTING_SCALING_TYPE).unwrap_or(ScalingType::Default as i32);
    if scaling_type == ScalingType::Custom as i32 {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::Scaling);
    }

    if is_pdf {
        if scaling_type == ScalingType::FitToPage as i32 {
            report_print_setting_histogram(histograms, PrintSettingsBuckets::FitToPage);
        } else if scaling_type == ScalingType::FitToPaper as i32 {
            report_print_setting_histogram(histograms, PrintSettingsBuckets::FitToPaper);
        } else if scaling_type == ScalingType::ActualSize as i32 {
            report_print_setting_histogram(histograms, PrintSettingsBuckets::ActualSize);
        }
    }

    let dpi_horizontal = find_int(print_settings, K_SETTING_DPI_HORIZONTAL).unwrap_or(0);
    let dpi_vertical = find_int(print_settings, K_SETTING_DPI_VERTICAL).unwrap_or(0);
    if dpi_horizontal > 0 && dpi_vertical > 0 {
        if let Some(is_default) = find_bool(print_settings, K_SETTING_DPI_DEFAULT) {
            report_print_setting_histogram(
                histograms,
                if is_default {
                    PrintSettingsBuckets::DefaultDpi
                } else {
                    PrintSettingsBuckets::NonDefaultDpi
                },
            );
        }
        if dpi_horizontal != dpi_vertical {
            report_print_setting_histogram(histograms, PrintSettingsBuckets::NonSquarePixels);
        }
    }

    // The PIN setting is ChromeOS only. The port reports it only there.
    if is_chromeos
        && matches!(
            print_settings.get(K_SETTING_PIN_VALUE),
            Some(Value::String(_))
        )
    {
        report_print_setting_histogram(histograms, PrintSettingsBuckets::Pin);
    }
}

/// Records a user action, and the action in the `PrintPreview.UserAction`
/// histogram.
pub fn report_user_action_histogram(
    histograms: &Histograms,
    actions: &dyn UserActionRecorder,
    event: UserActionBuckets,
) {
    histograms.record("PrintPreview.UserAction", event as i64);

    let action = match event {
        UserActionBuckets::PrintToPrinter => "PrintPreview.PrintToPrinter",
        UserActionBuckets::PrintToPdf => "PrintPreview.PrintToPdf",
        UserActionBuckets::Cancel => "PrintPreview.Cancel",
        UserActionBuckets::FallbackToAdvancedSettingsDialog => "PrintPreview.SystemDialogOpened",
        UserActionBuckets::PreviewFailed => "PrintPreview.PreviewFailed",
        UserActionBuckets::PreviewStarted => "PrintPreview.PreviewStarted",
        UserActionBuckets::InitiatorClosed => "PrintPreview.InitiatorClosed",
        UserActionBuckets::PrintWithExtension => "PrintPreview.PrintWithExtension",
        UserActionBuckets::OpenInMacPreview => "PrintPreview.OpenInMacPreview",
        UserActionBuckets::PrintToGoogleDriveCros => "PrintPreview.PrintToGoogleDriveCros",
    };
    actions.record_action(action);
}

/// Records how long the list of printers of `printer_type` took, from
/// `start_time` until `now`. `now` is `TimeTicks::Now()` in C++.
pub fn record_get_printers_time_histogram(
    histograms: &Histograms,
    printer_type: PrinterType,
    start_time: TimeTicks,
    now: TimeTicks,
) {
    let printer_type_metric = match printer_type {
        PrinterType::kExtension => "Extension",
        PrinterType::kPdf => "PDF",
        PrinterType::kLocal => "Local",
    };
    let sample: TimeDelta = now - start_time;
    // The custom times histogram is in milliseconds.
    histograms.record(
        &format!("PrintPreview.GetPrintersTime.{printer_type_metric}"),
        sample.in_millis(),
    );
}
