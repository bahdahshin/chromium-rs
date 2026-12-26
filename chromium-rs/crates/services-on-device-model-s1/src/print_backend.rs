// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/print_backend.h` and `.cc`, for ChromeOS and Linux.
//!
//! The Windows-only methods (`GetPrinterCapsAndDefaults` and
//! `GetPaperPrintableArea`) are not ported. The platform backend that
//! `CreateInstanceImpl` builds is supplied by the caller to `create_instance`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use chromium_mojom::printing::mojom::print::{
    ColorModel, DuplexMode, PrintScalingType, ResultCode,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `printing::PrinterBasicInfoOptions`.
pub type PrinterBasicInfoOptions = BTreeMap<String, String>;

/// `printing::PrinterBasicInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrinterBasicInfo {
    /// The name of the printer as the OS understands it.
    pub printer_name: String,
    /// The name of the printer as shown in Print Preview.
    pub display_name: String,
    pub printer_description: String,
    pub options: PrinterBasicInfoOptions,
}

impl PrinterBasicInfo {
    pub fn new(
        printer_name: &str,
        display_name: &str,
        printer_description: &str,
        options: PrinterBasicInfoOptions,
    ) -> Self {
        Self {
            printer_name: printer_name.to_owned(),
            display_name: display_name.to_owned(),
            printer_description: printer_description.to_owned(),
            options,
        }
    }
}

/// `printing::PrinterList`.
pub type PrinterList = Vec<PrinterBasicInfo>;

/// `printing::AdvancedCapabilityValue`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdvancedCapabilityValue {
    /// The IPP identifier of the value.
    pub name: String,
    /// The localized name of the value.
    pub display_name: String,
}

impl AdvancedCapabilityValue {
    pub fn new(name: &str, display_name: &str) -> Self {
        Self {
            name: name.to_owned(),
            display_name: display_name.to_owned(),
        }
    }
}

/// `printing::AdvancedCapability::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdvancedCapabilityType {
    #[default]
    Boolean,
    Float,
    Integer,
    String,
}

/// `printing::AdvancedCapability`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdvancedCapability {
    /// The IPP identifier of the attribute.
    pub name: String,
    /// The localized name of the attribute.
    pub display_name: String,
    /// The attribute type.
    pub type_: AdvancedCapabilityType,
    /// The default value.
    pub default_value: String,
    /// The values of an enumerated attribute.
    pub values: Vec<AdvancedCapabilityValue>,
}

impl AdvancedCapability {
    pub fn new(name: &str, type_: AdvancedCapabilityType) -> Self {
        Self {
            name: name.to_owned(),
            type_,
            ..Self::default()
        }
    }

    pub fn with_values(
        name: &str,
        display_name: &str,
        type_: AdvancedCapabilityType,
        default_value: &str,
        values: Vec<AdvancedCapabilityValue>,
    ) -> Self {
        Self {
            name: name.to_owned(),
            display_name: display_name.to_owned(),
            type_,
            default_value: default_value.to_owned(),
            values,
        }
    }
}

/// `printing::AdvancedCapabilities`.
pub type AdvancedCapabilities = Vec<AdvancedCapability>;

/// `printing::PaperMargins`. The default is all margins zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaperMargins {
    /// Defines the margins from their edges.
    pub top_margin_um: i32,
    pub right_margin_um: i32,
    pub bottom_margin_um: i32,
    pub left_margin_um: i32,
}

impl PaperMargins {
    pub fn new(
        top_margin_um: i32,
        right_margin_um: i32,
        bottom_margin_um: i32,
        left_margin_um: i32,
    ) -> Self {
        Self {
            top_margin_um,
            right_margin_um,
            bottom_margin_um,
            left_margin_um,
        }
    }
}

/// `printing::PrinterSemanticCapsAndDefaults::Paper`.
#[derive(Clone, Debug, Default)]
pub struct Paper {
    display_name: String,
    vendor_id: String,
    size_um: Size,
    // Origin (x,y) is at the bottom-left.
    printable_area_um: Rect,
    // Zero means the height is not variable. A larger value means the height
    // can be anywhere in the range from `size_um` to this value.
    max_height_um: i32,
    // True if this paper size can be used borderless as well as bordered.
    has_borderless_variant: bool,
    // `None` when it was not possible to determine the margins.
    supported_margins_um: Option<PaperMargins>,
}

impl Paper {
    /// `Paper(display_name, vendor_id, size_um)`.
    pub fn new(display_name: &str, vendor_id: &str, size_um: Size) -> Self {
        Self::with_printable_area(display_name, vendor_id, size_um, Rect::from_size(size_um))
    }

    /// `Paper(display_name, vendor_id, size_um, printable_area_um)`.
    pub fn with_printable_area(
        display_name: &str,
        vendor_id: &str,
        size_um: Size,
        printable_area_um: Rect,
    ) -> Self {
        Self::with_max_height(display_name, vendor_id, size_um, printable_area_um, 0)
    }

    /// `Paper(display_name, vendor_id, size_um, printable_area_um, max_height_um)`.
    pub fn with_max_height(
        display_name: &str,
        vendor_id: &str,
        size_um: Size,
        printable_area_um: Rect,
        max_height_um: i32,
    ) -> Self {
        Self::from_fields(
            display_name,
            vendor_id,
            size_um,
            printable_area_um,
            max_height_um,
            false,
            None,
        )
    }

    /// The full constructor, with the borderless variant and the supported
    /// margins.
    #[allow(clippy::too_many_arguments)]
    pub fn from_fields(
        display_name: &str,
        vendor_id: &str,
        size_um: Size,
        printable_area_um: Rect,
        max_height_um: i32,
        has_borderless_variant: bool,
        supported_margins_um: Option<PaperMargins>,
    ) -> Self {
        Self {
            display_name: display_name.to_owned(),
            vendor_id: vendor_id.to_owned(),
            size_um,
            printable_area_um,
            max_height_um,
            has_borderless_variant,
            supported_margins_um,
        }
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn vendor_id(&self) -> &str {
        &self.vendor_id
    }

    pub fn size_um(&self) -> Size {
        self.size_um
    }

    pub fn printable_area_um(&self) -> Rect {
        self.printable_area_um
    }

    pub fn max_height_um(&self) -> i32 {
        self.max_height_um
    }

    pub fn has_borderless_variant(&self) -> bool {
        self.has_borderless_variant
    }

    pub fn set_display_name(&mut self, display_name: &str) {
        self.display_name = display_name.to_owned();
    }

    pub fn set_vendor_id(&mut self, vendor_id: &str) {
        self.vendor_id = vendor_id.to_owned();
    }

    pub fn set_has_borderless_variant(&mut self, has_borderless_variant: bool) {
        self.has_borderless_variant = has_borderless_variant;
    }

    pub fn set_printable_area_to_paper_size(&mut self) {
        self.printable_area_um = Rect::from_size(self.size_um);
    }

    /// The margins the printer supports, if they could be determined.
    pub fn supported_margins_um(&self) -> &Option<PaperMargins> {
        &self.supported_margins_um
    }

    /// Whether this paper has a height range, and so a custom size.
    pub fn supports_custom_size(&self) -> bool {
        self.max_height_um > 0
    }

    /// Whether `other_um` is this paper's size, or this paper supports custom
    /// sizes and `other_um` is within its range.
    pub fn is_size_within_bounds(&self, other_um: Size) -> bool {
        if other_um == self.size_um {
            return true;
        }
        if !self.supports_custom_size() {
            return false;
        }
        self.size_um.width() == other_um.width()
            && self.size_um.height() <= other_um.height()
            && other_um.height() <= self.max_height_um
    }
}

impl PartialEq for Paper {
    /// `Paper::operator==`. The supported margins compare as the default margins
    /// when they are not known.
    fn eq(&self, other: &Self) -> bool {
        self.display_name == other.display_name
            && self.vendor_id == other.vendor_id
            && self.size_um == other.size_um
            && self.printable_area_um == other.printable_area_um
            && self.max_height_um == other.max_height_um
            && self.has_borderless_variant == other.has_borderless_variant
            && self.supported_margins_um.unwrap_or_default()
                == other.supported_margins_um.unwrap_or_default()
    }
}

/// `printing::PrinterSemanticCapsAndDefaults::MediaType`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaType {
    pub display_name: String,
    pub vendor_id: String,
}

/// `printing::PrinterSemanticCapsAndDefaults`.
#[derive(Clone, Debug)]
pub struct PrinterSemanticCapsAndDefaults {
    pub collate_capable: bool,
    pub collate_default: bool,
    /// If `copies_max` is greater than 1, copies are supported. If it is 1,
    /// copies are not supported. It is never less than 1.
    pub copies_max: i32,
    pub duplex_modes: Vec<DuplexMode>,
    pub duplex_default: DuplexMode,
    pub color_changeable: bool,
    pub color_default: bool,
    pub color_model: ColorModel,
    pub bw_model: ColorModel,
    pub papers: Papers,
    pub user_defined_papers: Papers,
    pub default_paper: Paper,
    pub media_types: MediaTypes,
    pub default_media_type: MediaType,
    pub dpis: Vec<Size>,
    pub default_dpi: Size,
    pub pin_supported: bool,
    pub advanced_capabilities: AdvancedCapabilities,
    pub print_scaling_types: Vec<PrintScalingType>,
    pub print_scaling_type_default: PrintScalingType,
}

/// `printing::PrinterSemanticCapsAndDefaults::Papers`.
pub type Papers = Vec<Paper>;

/// `printing::PrinterSemanticCapsAndDefaults::MediaTypes`.
pub type MediaTypes = Vec<MediaType>;

impl Default for PrinterSemanticCapsAndDefaults {
    fn default() -> Self {
        Self {
            collate_capable: false,
            collate_default: false,
            copies_max: 1,
            duplex_modes: Vec::new(),
            duplex_default: DuplexMode::kUnknownDuplexMode,
            color_changeable: false,
            color_default: false,
            color_model: ColorModel::kUnknownColorModel,
            bw_model: ColorModel::kUnknownColorModel,
            papers: Vec::new(),
            user_defined_papers: Vec::new(),
            default_paper: Paper::default(),
            media_types: Vec::new(),
            default_media_type: MediaType::default(),
            dpis: Vec::new(),
            default_dpi: Size::default(),
            pin_supported: false,
            advanced_capabilities: Vec::new(),
            print_scaling_types: Vec::new(),
            print_scaling_type_default: PrintScalingType::kUnknownPrintScalingType,
        }
    }
}

impl PartialEq for PrinterSemanticCapsAndDefaults {
    /// `operator==` of the caps. It compares the fields listed in the C++ and not
    /// the media types, the default media type or the scaling types.
    fn eq(&self, other: &Self) -> bool {
        self.collate_capable == other.collate_capable
            && self.collate_default == other.collate_default
            && self.copies_max == other.copies_max
            && self.duplex_modes == other.duplex_modes
            && self.duplex_default == other.duplex_default
            && self.color_changeable == other.color_changeable
            && self.color_default == other.color_default
            && self.color_model == other.color_model
            && self.bw_model == other.bw_model
            && self.papers == other.papers
            && self.user_defined_papers == other.user_defined_papers
            && self.default_paper == other.default_paper
            && self.dpis == other.dpis
            && self.default_dpi == other.default_dpi
            && self.pin_supported == other.pin_supported
            && self.advanced_capabilities == other.advanced_capabilities
    }
}

/// `printing::PrinterCapsAndDefaults`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterCapsAndDefaults {
    pub printer_capabilities: String,
    pub caps_mime_type: String,
    pub printer_defaults: String,
    pub defaults_mime_type: String,
}

/// `printing::PrintBackend`: the platform's printers.
pub trait PrintBackend {
    /// Enumerates the installed local and network printers into `printer_list`,
    /// which should be empty. With no printers installed this still succeeds,
    /// and the list stays empty.
    fn enumerate_printers(&self, printer_list: &mut PrinterList) -> ResultCode;

    /// Gets the default printer name. With no default printer this succeeds and
    /// `default_printer` is empty.
    fn get_default_printer_name(&self, default_printer: &mut String) -> ResultCode;

    /// Gets the basic info for a printer. It checks `printer_name` the same way
    /// as `is_valid_printer`.
    fn get_printer_basic_info(
        &self,
        printer_name: &str,
        printer_info: &mut PrinterBasicInfo,
    ) -> ResultCode;

    /// Gets the semantic capabilities and defaults of a printer. It checks
    /// `printer_name` the same way as `is_valid_printer`.
    fn get_printer_semantic_caps_and_defaults(
        &self,
        printer_name: &str,
        printer_info: &mut PrinterSemanticCapsAndDefaults,
    ) -> ResultCode;

    /// Gets the driver information for a printer. At most four elements are
    /// returned.
    fn get_printer_driver_info(&self, printer_name: &str) -> Vec<String>;

    /// Whether `printer_name` is a valid printer.
    fn is_valid_printer(&self, printer_name: &str) -> bool;
}

/// `scoped_refptr<PrintBackend>`: a shared print backend.
pub type SharedPrintBackend = Arc<dyn PrintBackend + Send + Sync>;

thread_local! {
    // `g_print_backend_for_test`. It is per thread, and the caller keeps the
    // backend alive, so only a weak reference is kept.
    static PRINT_BACKEND_FOR_TESTING: RefCell<Option<Weak<dyn PrintBackend + Send + Sync>>> =
        RefCell::new(None);
}

/// `PrintBackend::CreateInstance()`. It returns the test backend when one is
/// set, and otherwise `create_impl(locale)`, which builds the platform backend
/// (`CreateInstanceImpl`).
pub fn create_instance<L>(
    locale: Option<L>,
    create_impl: impl FnOnce(Option<L>) -> SharedPrintBackend,
) -> SharedPrintBackend {
    let test_backend =
        PRINT_BACKEND_FOR_TESTING.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade));
    match test_backend {
        Some(backend) => backend,
        None => create_impl(locale),
    }
}

/// `PrintBackend::SetPrintBackendForTesting()`. `None` clears the test backend.
pub fn set_print_backend_for_testing(backend: Option<&SharedPrintBackend>) {
    PRINT_BACKEND_FOR_TESTING.with(|slot| {
        *slot.borrow_mut() = backend.map(Arc::downgrade);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_supports_custom_size() {
        let paper = Paper::with_max_height(
            "FEED",
            "feed",
            Size::new(100, 200),
            Rect::new(100, 200),
            500,
        );
        assert!(paper.supports_custom_size());
    }

    #[test]
    fn paper_does_not_support_custom_size() {
        let paper = Paper::new("FEED", "feed", Size::new(100, 200));
        assert!(!paper.supports_custom_size());
    }

    #[test]
    fn paper_size_within_bounds_distinct_size() {
        let paper = Paper::new("FEED", "feed", Size::new(100, 200));
        // For paper that does not support custom sizes, the size has to match
        // exactly.
        assert!(paper.is_size_within_bounds(Size::new(100, 200)));
        assert!(!paper.is_size_within_bounds(Size::new(90, 200)));
        assert!(!paper.is_size_within_bounds(Size::new(100, 210)));
    }

    #[test]
    fn paper_size_within_bounds_custom_size() {
        let paper = Paper::with_max_height(
            "FEED",
            "feed",
            Size::new(100, 200),
            Rect::new(100, 200),
            500,
        );
        // For paper that supports custom sizes, the size has to match exactly or
        // fall within the custom size range.
        assert!(paper.is_size_within_bounds(Size::new(100, 200)));
        assert!(paper.is_size_within_bounds(Size::new(100, 300)));
        assert!(paper.is_size_within_bounds(Size::new(100, 500)));
        assert!(!paper.is_size_within_bounds(Size::new(101, 200)));
        assert!(!paper.is_size_within_bounds(Size::new(99, 200)));
        assert!(!paper.is_size_within_bounds(Size::new(100, 199)));
        assert!(!paper.is_size_within_bounds(Size::new(100, 501)));
    }
}
