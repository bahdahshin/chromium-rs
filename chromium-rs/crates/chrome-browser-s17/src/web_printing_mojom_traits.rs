// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts the values of the Web Printing API between the blink mojom types
//! and the printing types (`mojo::EnumTraits` and `mojo::StructTraits` of
//! `chrome/browser/printing/web_api/web_printing_mojom_traits`).
//!
//! The blink mojom types are not in the tree, so they are declared here with
//! the variants that the C++ uses. Their numeric values are not needed.
//! Where the C++ is `NOTREACHED()`, the Rust function panics in the same way.

use chromium_base::value::Value;
use chromium_mojom::printing::mojom::print::{ColorModel, DuplexMode, Quality};
use printing_s1::printer_status::{IppPstate, Reason};
use printing_s2::print_settings::PrintSettings;
use ui_gfx_s1::geometry::Size;

/// `blink::mojom::WebPrintingSides`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrintingSides {
    OneSided,
    TwoSidedLongEdge,
    TwoSidedShortEdge,
}

/// `blink::mojom::WebPrintQuality`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrintQuality {
    Draft,
    Normal,
    High,
}

/// `blink::mojom::WebPrintingMultipleDocumentHandling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrintingMultipleDocumentHandling {
    SeparateDocumentsCollatedCopies,
    SeparateDocumentsUncollatedCopies,
}

/// `blink::mojom::WebPrintingOrientationRequested`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrintingOrientationRequested {
    Portrait,
    Landscape,
}

/// `blink::mojom::WebPrintColorMode`. It says whether to print in color, and
/// is not a color model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrintColorMode {
    Color,
    Monochrome,
}

/// `blink::mojom::WebPrinterState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrinterState {
    Idle,
    /// Never made by [`ipp_pstate_to_web_printer_state`]: as in the C++, a
    /// printer that is processing is reported as idle.
    Processing,
    Stopped,
}

/// `blink::mojom::WebPrinterStateReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPrinterStateReason {
    None,
    Other,
    ConnectingToDevice,
    CoverOpen,
    DeveloperEmpty,
    DeveloperLow,
    DoorOpen,
    FuserOverTemp,
    FuserUnderTemp,
    InputTrayMissing,
    InterlockOpen,
    InterpreterResourceUnavailable,
    MarkerSupplyEmpty,
    MarkerSupplyLow,
    MarkerWasteAlmostFull,
    MarkerWasteFull,
    MediaEmpty,
    MediaJam,
    MediaLow,
    MediaNeeded,
    MovingToPaused,
    OpcLifeOver,
    OpcNearEol,
    OutputAreaAlmostFull,
    OutputAreaFull,
    OutputTrayMissing,
    Paused,
    Shutdown,
    SpoolAreaFull,
    StoppedPartly,
    Stopping,
    TimedOut,
    TonerEmpty,
    TonerLow,
    CupsPkiExpired,
}

/// `blink::mojom::WebPrintingMediaCollectionRequested`: the media size.
/// `media_size` is `None` when the mojom field is null, which is invalid.
#[derive(Clone, Debug, PartialEq)]
pub struct WebPrintingMediaCollectionRequested {
    pub media_size: Option<Size>,
}

/// `blink::mojom::WebPrintJobTemplateAttributes`, as the mojom data view gives
/// it. The optional fields are the nullable ones of the mojom struct.
#[derive(Clone, Debug, PartialEq)]
pub struct WebPrintJobTemplateAttributes {
    pub job_name: String,
    pub copies: u32,
    pub media_source: Option<String>,
    pub media_col: Option<WebPrintingMediaCollectionRequested>,
    pub sides: Option<WebPrintingSides>,
    pub orientation_requested: Option<WebPrintingOrientationRequested>,
    pub multiple_document_handling: Option<WebPrintingMultipleDocumentHandling>,
    pub printer_resolution: Option<Size>,
    pub print_color_mode: Option<WebPrintColorMode>,
    pub print_quality: Option<WebPrintQuality>,
}

/// `EnumTraits<WebPrintingSides, DuplexMode>::ToMojom`.
///
/// # Panics
///
/// Panics on `kUnknownDuplexMode`, which the C++ treats as `NOTREACHED()`.
pub fn duplex_mode_to_web_printing_sides(input: DuplexMode) -> WebPrintingSides {
    match input {
        DuplexMode::kSimplex => WebPrintingSides::OneSided,
        DuplexMode::kLongEdge => WebPrintingSides::TwoSidedLongEdge,
        DuplexMode::kShortEdge => WebPrintingSides::TwoSidedShortEdge,
        DuplexMode::kUnknownDuplexMode => panic!("NOTREACHED: unknown duplex mode"),
    }
}

/// `EnumTraits<WebPrintingSides, DuplexMode>::FromMojom`.
pub fn web_printing_sides_to_duplex_mode(input: WebPrintingSides) -> DuplexMode {
    match input {
        WebPrintingSides::OneSided => DuplexMode::kSimplex,
        WebPrintingSides::TwoSidedLongEdge => DuplexMode::kLongEdge,
        WebPrintingSides::TwoSidedShortEdge => DuplexMode::kShortEdge,
    }
}

/// `EnumTraits<WebPrintQuality, Quality>::ToMojom`. An unknown quality is
/// normal.
///
/// # Panics
///
/// Panics on a value that the C++ does not list, which it treats as `NOTREACHED()`.
pub fn quality_to_web_print_quality(input: Quality) -> WebPrintQuality {
    match input {
        Quality::kDraft => WebPrintQuality::Draft,
        Quality::kNormal => WebPrintQuality::Normal,
        Quality::kHigh => WebPrintQuality::High,
        Quality::kUnknownQuality => WebPrintQuality::Normal,
    }
}

/// `EnumTraits<WebPrintQuality, Quality>::FromMojom`.
pub fn web_print_quality_to_quality(input: WebPrintQuality) -> Quality {
    match input {
        WebPrintQuality::Draft => Quality::kDraft,
        WebPrintQuality::Normal => Quality::kNormal,
        WebPrintQuality::High => Quality::kHigh,
    }
}

/// `EnumTraits<WebPrinterState, ipp_pstate_t>::ToMojom`. Processing counts as
/// idle. The printer state comes from CUPS, so a value the C++ does not list
/// gives `None` here, where the C++ is `NOTREACHED()`.
pub fn ipp_pstate_to_web_printer_state(
    printer_state: printing_s1::printer_status::IppPstate,
) -> Option<WebPrinterState> {
    match printer_state {
        3 => Some(WebPrinterState::Idle),
        4 => Some(WebPrinterState::Idle),
        5 => Some(WebPrinterState::Stopped),
        _ => None,
    }
}

/// `EnumTraits<WebPrinterStateReason, PrinterReason::Reason>::ToMojom`.
pub fn printer_reason_to_web_printer_state_reason(reason: Reason) -> WebPrinterStateReason {
    match reason {
        Reason::None => WebPrinterStateReason::None,
        Reason::UnknownReason => WebPrinterStateReason::Other,
        Reason::ConnectingToDevice => WebPrinterStateReason::ConnectingToDevice,
        Reason::CoverOpen => WebPrinterStateReason::CoverOpen,
        Reason::DeveloperEmpty => WebPrinterStateReason::DeveloperEmpty,
        Reason::DeveloperLow => WebPrinterStateReason::DeveloperLow,
        Reason::DoorOpen => WebPrinterStateReason::DoorOpen,
        Reason::FuserOverTemp => WebPrinterStateReason::FuserOverTemp,
        Reason::FuserUnderTemp => WebPrinterStateReason::FuserUnderTemp,
        Reason::InputTrayMissing => WebPrinterStateReason::InputTrayMissing,
        Reason::InterlockOpen => WebPrinterStateReason::InterlockOpen,
        Reason::InterpreterResourceUnavailable => {
            WebPrinterStateReason::InterpreterResourceUnavailable
        }
        Reason::MarkerSupplyEmpty => WebPrinterStateReason::MarkerSupplyEmpty,
        Reason::MarkerSupplyLow => WebPrinterStateReason::MarkerSupplyLow,
        Reason::MarkerWasteAlmostFull => WebPrinterStateReason::MarkerWasteAlmostFull,
        Reason::MarkerWasteFull => WebPrinterStateReason::MarkerWasteFull,
        Reason::MediaEmpty => WebPrinterStateReason::MediaEmpty,
        Reason::MediaJam => WebPrinterStateReason::MediaJam,
        Reason::MediaLow => WebPrinterStateReason::MediaLow,
        Reason::MediaNeeded => WebPrinterStateReason::MediaNeeded,
        Reason::MovingToPaused => WebPrinterStateReason::MovingToPaused,
        Reason::OpcLifeOver => WebPrinterStateReason::OpcLifeOver,
        Reason::OpcNearEol => WebPrinterStateReason::OpcNearEol,
        Reason::OutputAreaAlmostFull => WebPrinterStateReason::OutputAreaAlmostFull,
        Reason::OutputAreaFull => WebPrinterStateReason::OutputAreaFull,
        Reason::OutputTrayMissing => WebPrinterStateReason::OutputTrayMissing,
        Reason::Paused => WebPrinterStateReason::Paused,
        Reason::Shutdown => WebPrinterStateReason::Shutdown,
        Reason::SpoolAreaFull => WebPrinterStateReason::SpoolAreaFull,
        Reason::StoppedPartly => WebPrinterStateReason::StoppedPartly,
        Reason::Stopping => WebPrinterStateReason::Stopping,
        Reason::TimedOut => WebPrinterStateReason::TimedOut,
        Reason::TonerEmpty => WebPrinterStateReason::TonerEmpty,
        Reason::TonerLow => WebPrinterStateReason::TonerLow,
        Reason::CupsPkiExpired => WebPrinterStateReason::CupsPkiExpired,
    }
}

/// `PrintColorModeToColorModel`: the color model of a color mode.
pub fn print_color_mode_to_color_model(print_color_mode: WebPrintColorMode) -> ColorModel {
    match print_color_mode {
        WebPrintColorMode::Color => ColorModel::kColorModeColor,
        WebPrintColorMode::Monochrome => ColorModel::kColorModeMonochrome,
    }
}

/// `InferRequestedMedia`: stores the media source and the requested media of
/// the template. Returns `false` when the media collection has no size.
///
/// The size is in hundredths of millimeters (PWG units), and the printing
/// code works in microns. A product that overflows is a failure here, since
/// the C++ multiplication overflows, which is undefined.
fn infer_requested_media(
    data: &WebPrintJobTemplateAttributes,
    settings: &mut PrintSettings,
) -> bool {
    if let Some(media_source) = &data.media_source {
        settings
            .advanced_settings_mut()
            .entry(K_IPP_MEDIA_SOURCE.to_owned())
            .or_insert_with(|| Value::String(media_source.clone()));
    }
    let Some(media_col) = &data.media_col else {
        // media-col is an optional field.
        return true;
    };
    let Some(media_size) = media_col.media_size else {
        return false;
    };
    let (Some(width), Some(height)) = (
        media_size.width().checked_mul(K_MICRONS_PER_PWG_UNIT),
        media_size.height().checked_mul(K_MICRONS_PER_PWG_UNIT),
    ) else {
        return false;
    };
    settings.set_requested_media(&printing_s2::print_settings::RequestedMedia {
        size_microns: Size::new(width, height),
        ..Default::default()
    });
    true
}

/// `printing::kIppMediaSource` from `printing/backend/cups_ipp_constants.cc`.
const K_IPP_MEDIA_SOURCE: &str = "media-source";

/// `kMicronsPerPwgUnit`: `kMicronsPerMm / 100`.
const K_MICRONS_PER_PWG_UNIT: i32 = printing_s1::units::K_MICRONS_PER_MM / 100;

/// `StructTraits<WebPrintJobTemplateAttributesDataView, unique_ptr<PrintSettings>>::IsNull`.
pub fn is_null(ptr: &Option<Box<PrintSettings>>) -> bool {
    ptr.is_none()
}

/// `SetToNull`.
pub fn set_to_null(output: &mut Option<Box<PrintSettings>>) {
    *output = None;
}

/// `EnumTraits<WebPrinterState, ipp_pstate_t>::FromMojom`: one-way typemap.
///
/// # Panics
///
/// Always, as `NOTREACHED()` does in the C++.
pub fn web_printer_state_from_mojom(_input: WebPrinterState) -> IppPstate {
    panic!("NOTREACHED: the web printer state is a one-way typemap")
}

/// `EnumTraits<WebPrinterStateReason, PrinterReason::Reason>::FromMojom`:
/// one-way typemap.
///
/// # Panics
///
/// Always, as `NOTREACHED()` does in the C++.
pub fn web_printer_state_reason_from_mojom(_input: WebPrinterStateReason) -> Reason {
    panic!("NOTREACHED: the web printer state reason is a one-way typemap")
}

/// The getters of `StructTraits<WebPrintJobTemplateAttributesDataView, ...>`.
/// They are one-way: the C++ never reads a `PrintSettings` back into the mojom
/// struct, so each getter is `NOTREACHED()`.
///
/// # Panics
///
/// Always.
pub mod one_way_getters {
    use super::*;

    /// `job_name`.
    pub fn job_name(_ptr: &Option<Box<PrintSettings>>) -> &str {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `copies`.
    pub fn copies(_ptr: &Option<Box<PrintSettings>>) -> u32 {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `media_col`.
    pub fn media_col(
        _ptr: &Option<Box<PrintSettings>>,
    ) -> &Option<WebPrintingMediaCollectionRequested> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `media_source`.
    pub fn media_source(_ptr: &Option<Box<PrintSettings>>) -> &Option<String> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `multiple_document_handling`.
    pub fn multiple_document_handling(
        _ptr: &Option<Box<PrintSettings>>,
    ) -> &Option<WebPrintingMultipleDocumentHandling> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `orientation_requested`.
    pub fn orientation_requested(
        _ptr: &Option<Box<PrintSettings>>,
    ) -> &Option<WebPrintingOrientationRequested> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `printer_resolution`.
    pub fn printer_resolution(_ptr: &Option<Box<PrintSettings>>) -> &Option<Size> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `print_color_mode`.
    pub fn print_color_mode(_ptr: &Option<Box<PrintSettings>>) -> &Option<WebPrintColorMode> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `print_quality`.
    pub fn print_quality(_ptr: &Option<Box<PrintSettings>>) -> &Option<WebPrintQuality> {
        panic!("NOTREACHED: one-way typemap")
    }

    /// `sides`.
    pub fn sides(_ptr: &Option<Box<PrintSettings>>) -> &Option<WebPrintingSides> {
        panic!("NOTREACHED: one-way typemap")
    }
}

/// `StructTraits<...>::Read`: builds the print settings of a job template.
/// Returns `None` when a field is invalid, as the C++ returns `false` and
/// rejects the message.
pub fn read_web_print_job_template_attributes(
    data: &WebPrintJobTemplateAttributes,
) -> Option<Box<PrintSettings>> {
    let mut settings = Box::new(PrintSettings::new());
    settings.set_copies(data.copies as i32);
    settings.set_title(&data.job_name.encode_utf16().collect::<Vec<u16>>());
    if let Some(sides) = data.sides {
        settings.set_duplex_mode(web_printing_sides_to_duplex_mode(sides));
    }
    if let Some(orientation) = data.orientation_requested {
        match orientation {
            WebPrintingOrientationRequested::Portrait => settings.set_orientation(false),
            WebPrintingOrientationRequested::Landscape => settings.set_orientation(true),
        }
    }
    if !infer_requested_media(data, &mut settings) {
        return None;
    }
    if let Some(handling) = data.multiple_document_handling {
        match handling {
            WebPrintingMultipleDocumentHandling::SeparateDocumentsCollatedCopies => {
                settings.set_collate(true);
            }
            WebPrintingMultipleDocumentHandling::SeparateDocumentsUncollatedCopies => {
                settings.set_collate(false);
            }
        }
    }
    if let Some(resolution) = data.printer_resolution {
        settings.set_dpi_xy(resolution.width(), resolution.height());
    }
    if let Some(color_mode) = data.print_color_mode {
        settings.set_color(print_color_mode_to_color_model(color_mode));
    }
    if let Some(quality) = data.print_quality {
        settings.set_quality(web_print_quality_to_quality(quality));
    }
    Some(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn one_way_getter_is_not_reachable() {
        let _ = one_way_getters::copies(&None);
    }

    fn template() -> WebPrintJobTemplateAttributes {
        WebPrintJobTemplateAttributes {
            job_name: "report".to_owned(),
            copies: 2,
            media_source: None,
            media_col: None,
            sides: None,
            orientation_requested: None,
            multiple_document_handling: None,
            printer_resolution: None,
            print_color_mode: None,
            print_quality: None,
        }
    }

    #[test]
    fn sides_convert_both_ways() {
        assert_eq!(
            duplex_mode_to_web_printing_sides(DuplexMode::kLongEdge),
            WebPrintingSides::TwoSidedLongEdge
        );
        assert_eq!(
            web_printing_sides_to_duplex_mode(WebPrintingSides::TwoSidedShortEdge),
            DuplexMode::kShortEdge
        );
        assert_eq!(
            web_printing_sides_to_duplex_mode(WebPrintingSides::OneSided),
            DuplexMode::kSimplex
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn unknown_duplex_mode_is_not_reachable() {
        let _ = duplex_mode_to_web_printing_sides(DuplexMode::kUnknownDuplexMode);
    }

    #[test]
    fn unknown_quality_is_normal() {
        assert_eq!(
            quality_to_web_print_quality(Quality::kUnknownQuality),
            WebPrintQuality::Normal
        );
        assert_eq!(
            quality_to_web_print_quality(Quality::kHigh),
            WebPrintQuality::High
        );
        assert_eq!(
            web_print_quality_to_quality(WebPrintQuality::Draft),
            Quality::kDraft
        );
    }

    #[test]
    fn printer_states_from_ipp() {
        assert_eq!(
            ipp_pstate_to_web_printer_state(3),
            Some(WebPrinterState::Idle)
        );
        assert_eq!(
            ipp_pstate_to_web_printer_state(4),
            Some(WebPrinterState::Idle)
        );
        assert_eq!(
            ipp_pstate_to_web_printer_state(5),
            Some(WebPrinterState::Stopped)
        );
        assert_eq!(ipp_pstate_to_web_printer_state(9), None);
    }

    #[test]
    fn reasons_map_unknown_to_other() {
        assert_eq!(
            printer_reason_to_web_printer_state_reason(Reason::UnknownReason),
            WebPrinterStateReason::Other
        );
        assert_eq!(
            printer_reason_to_web_printer_state_reason(Reason::CupsPkiExpired),
            WebPrinterStateReason::CupsPkiExpired
        );
    }

    #[test]
    fn color_mode_selects_the_color_model() {
        assert_eq!(
            print_color_mode_to_color_model(WebPrintColorMode::Color),
            ColorModel::kColorModeColor
        );
        assert_eq!(
            print_color_mode_to_color_model(WebPrintColorMode::Monochrome),
            ColorModel::kColorModeMonochrome
        );
    }

    #[test]
    fn null_settings_are_detected_and_cleared() {
        let mut ptr = Some(Box::new(PrintSettings::new()));
        assert!(!is_null(&ptr));
        set_to_null(&mut ptr);
        assert!(is_null(&ptr));
    }

    #[test]
    fn read_copies_the_title_and_copies() {
        let settings = read_web_print_job_template_attributes(&template()).expect("valid");
        assert_eq!(settings.copies(), 2);
        assert_eq!(
            settings.title(),
            "report".encode_utf16().collect::<Vec<u16>>().as_slice()
        );
    }

    #[test]
    fn read_converts_media_size_from_pwg_units_to_microns() {
        let mut data = template();
        data.media_col = Some(WebPrintingMediaCollectionRequested {
            media_size: Some(Size::new(21_000, 29_700)),
        });
        data.media_source = Some("main".to_owned());
        let settings = read_web_print_job_template_attributes(&data).expect("valid");
        assert_eq!(
            settings.requested_media().size_microns,
            Size::new(210_000, 297_000)
        );
        assert_eq!(
            settings.advanced_settings().get(K_IPP_MEDIA_SOURCE),
            Some(&Value::String("main".to_owned()))
        );
    }

    #[test]
    fn media_collection_without_size_is_rejected() {
        let mut data = template();
        data.media_col = Some(WebPrintingMediaCollectionRequested { media_size: None });
        assert!(read_web_print_job_template_attributes(&data).is_none());
    }

    #[test]
    fn media_size_overflow_is_rejected() {
        let mut data = template();
        data.media_col = Some(WebPrintingMediaCollectionRequested {
            media_size: Some(Size::new(i32::MAX, 1)),
        });
        assert!(read_web_print_job_template_attributes(&data).is_none());
    }

    #[test]
    fn media_source_is_not_overwritten() {
        let mut settings = PrintSettings::new();
        settings.advanced_settings_mut().insert(
            K_IPP_MEDIA_SOURCE.to_owned(),
            Value::String("first".to_owned()),
        );
        let mut data = template();
        data.media_source = Some("second".to_owned());
        assert!(infer_requested_media(&data, &mut settings));
        assert_eq!(
            settings.advanced_settings().get(K_IPP_MEDIA_SOURCE),
            Some(&Value::String("first".to_owned()))
        );
    }
}
