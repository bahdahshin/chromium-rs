// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of printing/backend/mojom/print_backend_mojom_traits.{h,cc}.
//!
//! The C++ `StructTraits` and `EnumTraits` specializations describe how the
//! domain types of `printing/backend/print_backend.h` map to and from the
//! `printing.mojom` data views. Here the mojom types are plain Rust structs
//! and enums, so each C++ specialization becomes a zero-sized struct with a
//! `write` function (the C++ getters followed by the generated serializer,
//! which copies every field) and a `read` function (the C++ `Read`, which
//! returns `None` where the C++ returns `false`).
//!
//! The ChromeOS-only fields and checks are ported unconditionally, because the
//! mojom structs always carry those fields in Rust.

use chromium_mojom::printing::backend::mojom::print_backend as mojom;
use chromium_mojom::printing::mojom::print::{DuplexMode, PrintScalingType};
use chromium_mojom::ui::gfx::geometry::mojom::geometry as mojom_geometry;
use services_on_device_model_s1::print_backend::{
    AdvancedCapability, AdvancedCapabilityType, AdvancedCapabilityValue, MediaType, Paper,
    PaperMargins, PrinterBasicInfo, PrinterSemanticCapsAndDefaults,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

fn size_to_mojom(size: Size) -> mojom_geometry::Size {
    mojom_geometry::Size {
        width: size.width(),
        height: size.height(),
    }
}

fn size_from_mojom(size: &mojom_geometry::Size) -> Size {
    Size::new(size.width, size.height)
}

fn rect_to_mojom(rect: Rect) -> mojom_geometry::Rect {
    mojom_geometry::Rect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn rect_from_mojom(rect: &mojom_geometry::Rect) -> Rect {
    Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

/// Returns true if two items of `items` satisfy `same_key`.
///
/// The C++ code inserts every item into a `std::set` ordered by a `Less`
/// functor and reports a duplicate when an insertion fails. Two items fail to
/// insert exactly when they are equivalent under that ordering, so this
/// function takes the equivalence relation directly.
fn has_duplicate_items<K>(items: &[K], same_key: impl Fn(&K, &K) -> bool) -> bool {
    items.iter().enumerate().any(|(index, item)| {
        items
            .iter()
            .take(index)
            .any(|earlier| same_key(earlier, item))
    })
}

/// Duplicate-detection key for papers: the display name and the vendor ID.
fn same_paper_key(lhs: &Paper, rhs: &Paper) -> bool {
    lhs.display_name() == rhs.display_name() && lhs.vendor_id() == rhs.vendor_id()
}

/// Duplicate-detection key for advanced capabilities: the name and the
/// display name. Only used on ChromeOS in C++, and ported unconditionally here.
fn same_advanced_capability_key(lhs: &AdvancedCapability, rhs: &AdvancedCapability) -> bool {
    lhs.name == rhs.name && lhs.display_name == rhs.display_name
}

/// `StructTraits<mojom::PrinterBasicInfoDataView, PrinterBasicInfo>`.
pub struct PrinterBasicInfoTraits;

impl PrinterBasicInfoTraits {
    /// The getters `printer_name`, `display_name`, `printer_description` and
    /// `options`, together with the generated serializer.
    pub fn write(info: &PrinterBasicInfo) -> mojom::PrinterBasicInfo {
        mojom::PrinterBasicInfo {
            printer_name: info.printer_name.clone(),
            display_name: info.display_name.clone(),
            printer_description: info.printer_description.clone(),
            options: info.options.clone(),
        }
    }

    /// `StructTraits::Read`. The printer name and the display name must not be
    /// empty.
    pub fn read(data: &mojom::PrinterBasicInfo) -> Option<PrinterBasicInfo> {
        // The printer name uniquely identifies the printer with the operating
        // system among multiple possible destinations.
        if data.printer_name.is_empty() {
            return None;
        }
        // The display name uniquely identifies the printer in user dialogs.
        if data.display_name.is_empty() {
            return None;
        }
        Some(PrinterBasicInfo {
            printer_name: data.printer_name.clone(),
            display_name: data.display_name.clone(),
            printer_description: data.printer_description.clone(),
            options: data.options.clone(),
        })
    }
}

/// `StructTraits<mojom::PaperMarginsDataView, PaperMargins>`.
pub struct PaperMarginsTraits;

impl PaperMarginsTraits {
    /// The getters `top_margin_um`, `right_margin_um`, `bottom_margin_um` and
    /// `left_margin_um`, together with the generated serializer.
    pub fn write(margins: &PaperMargins) -> mojom::PaperMargins {
        mojom::PaperMargins {
            top_margin_um: margins.top_margin_um,
            right_margin_um: margins.right_margin_um,
            bottom_margin_um: margins.bottom_margin_um,
            left_margin_um: margins.left_margin_um,
        }
    }

    /// `StructTraits::Read`. Negative margins are rejected.
    pub fn read(data: &mojom::PaperMargins) -> Option<PaperMargins> {
        if data.top_margin_um < 0
            || data.right_margin_um < 0
            || data.bottom_margin_um < 0
            || data.left_margin_um < 0
        {
            return None;
        }
        Some(PaperMargins {
            top_margin_um: data.top_margin_um,
            right_margin_um: data.right_margin_um,
            bottom_margin_um: data.bottom_margin_um,
            left_margin_um: data.left_margin_um,
        })
    }
}

/// `StructTraits<mojom::PaperDataView, PrinterSemanticCapsAndDefaults::Paper>`.
pub struct PaperTraits;

impl PaperTraits {
    /// The getters of `Paper`, together with the generated serializer.
    pub fn write(paper: &Paper) -> mojom::Paper {
        mojom::Paper {
            display_name: paper.display_name().to_owned(),
            vendor_id: paper.vendor_id().to_owned(),
            size_um: size_to_mojom(paper.size_um()),
            printable_area_um: rect_to_mojom(paper.printable_area_um()),
            max_height_um: paper.max_height_um(),
            has_borderless_variant: paper.has_borderless_variant(),
            supported_margins_um: paper
                .supported_margins_um()
                .as_ref()
                .map(PaperMarginsTraits::write),
        }
    }

    /// `StructTraits::Read`.
    pub fn read(data: &mojom::Paper) -> Option<Paper> {
        let supported_margins_um = match &data.supported_margins_um {
            Some(margins) => Some(PaperMarginsTraits::read(margins)?),
            None => None,
        };
        let size_um = size_from_mojom(&data.size_um);
        let printable_area_um = rect_from_mojom(&data.printable_area_um);
        let max_height_um = data.max_height_um;

        // Empty papers are allowed, since `PrinterSemanticCapsAndDefaults` can
        // have an empty default paper.
        if data.display_name.is_empty()
            && data.vendor_id.is_empty()
            && size_um.is_empty()
            && printable_area_um.is_empty()
            && max_height_um == 0
        {
            return Some(Paper::default());
        }

        // If `max_height_um` is specified, it must be at least the size.
        if max_height_um > 0 && max_height_um < size_um.height() {
            return None;
        }
        // The printable area must not be empty and must lie within the paper
        // size. `max_height_um` is not checked here, because the printable
        // area is always relative to `size_um`.
        if printable_area_um.is_empty() {
            return None;
        }
        if !Rect::from_size(size_um).contains_rect(&printable_area_um) {
            return None;
        }
        Some(Paper::from_fields(
            &data.display_name,
            &data.vendor_id,
            size_um,
            printable_area_um,
            max_height_um,
            data.has_borderless_variant,
            supported_margins_um,
        ))
    }
}

/// `StructTraits<mojom::MediaTypeDataView, PrinterSemanticCapsAndDefaults::MediaType>`.
pub struct MediaTypeTraits;

impl MediaTypeTraits {
    /// The getters `display_name` and `vendor_id`, together with the generated
    /// serializer.
    pub fn write(media_type: &MediaType) -> mojom::MediaType {
        mojom::MediaType {
            display_name: media_type.display_name.clone(),
            vendor_id: media_type.vendor_id.clone(),
        }
    }

    /// `StructTraits::Read`.
    pub fn read(data: &mojom::MediaType) -> MediaType {
        MediaType {
            display_name: data.display_name.clone(),
            vendor_id: data.vendor_id.clone(),
        }
    }
}

/// `EnumTraits<mojom::AdvancedCapabilityType, AdvancedCapability::Type>`.
pub struct AdvancedCapabilityTypeTraits;

impl AdvancedCapabilityTypeTraits {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(input: AdvancedCapabilityType) -> mojom::AdvancedCapabilityType {
        match input {
            AdvancedCapabilityType::Boolean => mojom::AdvancedCapabilityType::kBoolean,
            AdvancedCapabilityType::Float => mojom::AdvancedCapabilityType::kFloat,
            AdvancedCapabilityType::Integer => mojom::AdvancedCapabilityType::kInteger,
            AdvancedCapabilityType::String => mojom::AdvancedCapabilityType::kString,
        }
    }

    /// `EnumTraits::FromMojom`. Every mojom value has a domain value, so this
    /// cannot fail.
    pub fn from_mojom(input: mojom::AdvancedCapabilityType) -> AdvancedCapabilityType {
        match input {
            mojom::AdvancedCapabilityType::kBoolean => AdvancedCapabilityType::Boolean,
            mojom::AdvancedCapabilityType::kFloat => AdvancedCapabilityType::Float,
            mojom::AdvancedCapabilityType::kInteger => AdvancedCapabilityType::Integer,
            mojom::AdvancedCapabilityType::kString => AdvancedCapabilityType::String,
        }
    }
}

/// `StructTraits<mojom::AdvancedCapabilityValueDataView, AdvancedCapabilityValue>`.
pub struct AdvancedCapabilityValueTraits;

impl AdvancedCapabilityValueTraits {
    /// The getters `name` and `display_name`, together with the generated
    /// serializer.
    pub fn write(value: &AdvancedCapabilityValue) -> mojom::AdvancedCapabilityValue {
        mojom::AdvancedCapabilityValue {
            name: value.name.clone(),
            display_name: value.display_name.clone(),
        }
    }

    /// `StructTraits::Read`.
    pub fn read(data: &mojom::AdvancedCapabilityValue) -> AdvancedCapabilityValue {
        AdvancedCapabilityValue {
            name: data.name.clone(),
            display_name: data.display_name.clone(),
        }
    }
}

/// `StructTraits<mojom::AdvancedCapabilityDataView, AdvancedCapability>`.
pub struct AdvancedCapabilityTraits;

impl AdvancedCapabilityTraits {
    /// The getters of `AdvancedCapability`, together with the generated
    /// serializer.
    pub fn write(capability: &AdvancedCapability) -> mojom::AdvancedCapability {
        mojom::AdvancedCapability {
            name: capability.name.clone(),
            display_name: capability.display_name.clone(),
            r#type: AdvancedCapabilityTypeTraits::to_mojom(capability.type_),
            default_value: capability.default_value.clone(),
            values: capability
                .values
                .iter()
                .map(AdvancedCapabilityValueTraits::write)
                .collect(),
        }
    }

    /// `StructTraits::Read`.
    pub fn read(data: &mojom::AdvancedCapability) -> AdvancedCapability {
        AdvancedCapability {
            name: data.name.clone(),
            display_name: data.display_name.clone(),
            type_: AdvancedCapabilityTypeTraits::from_mojom(data.r#type),
            default_value: data.default_value.clone(),
            values: data
                .values
                .iter()
                .map(AdvancedCapabilityValueTraits::read)
                .collect(),
        }
    }
}

/// `StructTraits<mojom::PrinterSemanticCapsAndDefaultsDataView, PrinterSemanticCapsAndDefaults>`.
pub struct PrinterSemanticCapsAndDefaultsTraits;

impl PrinterSemanticCapsAndDefaultsTraits {
    /// The getters of `PrinterSemanticCapsAndDefaults`, together with the
    /// generated serializer.
    pub fn write(caps: &PrinterSemanticCapsAndDefaults) -> mojom::PrinterSemanticCapsAndDefaults {
        mojom::PrinterSemanticCapsAndDefaults {
            collate_capable: caps.collate_capable,
            collate_default: caps.collate_default,
            copies_max: caps.copies_max,
            duplex_modes: caps.duplex_modes.clone(),
            duplex_default: caps.duplex_default,
            color_changeable: caps.color_changeable,
            color_default: caps.color_default,
            color_model: caps.color_model,
            bw_model: caps.bw_model,
            papers: caps.papers.iter().map(PaperTraits::write).collect(),
            user_defined_papers: caps
                .user_defined_papers
                .iter()
                .map(PaperTraits::write)
                .collect(),
            default_paper: PaperTraits::write(&caps.default_paper),
            // The domain type always has media types, so they are always sent.
            media_types: Some(
                caps.media_types
                    .iter()
                    .map(MediaTypeTraits::write)
                    .collect(),
            ),
            default_media_type: Some(MediaTypeTraits::write(&caps.default_media_type)),
            dpis: caps.dpis.iter().map(|dpi| size_to_mojom(*dpi)).collect(),
            default_dpi: size_to_mojom(caps.default_dpi),
            pin_supported: caps.pin_supported,
            advanced_capabilities: caps
                .advanced_capabilities
                .iter()
                .map(AdvancedCapabilityTraits::write)
                .collect(),
            print_scaling_types: caps.print_scaling_types.clone(),
            print_scaling_type_default: caps.print_scaling_type_default,
        }
    }

    /// `StructTraits::Read`. Checks that copies are at least one, and that the
    /// duplex modes, user-defined papers, advanced capabilities and print
    /// scaling types contain no duplicates. The DPIs and the papers may
    /// contain duplicates, and `papers` may be empty.
    pub fn read(
        data: &mojom::PrinterSemanticCapsAndDefaults,
    ) -> Option<PrinterSemanticCapsAndDefaults> {
        let mut out = PrinterSemanticCapsAndDefaults {
            collate_capable: data.collate_capable,
            collate_default: data.collate_default,
            copies_max: data.copies_max,
            duplex_modes: data.duplex_modes.clone(),
            duplex_default: data.duplex_default,
            color_changeable: data.color_changeable,
            color_default: data.color_default,
            color_model: data.color_model,
            bw_model: data.bw_model,
            pin_supported: data.pin_supported,
            print_scaling_types: data.print_scaling_types.clone(),
            print_scaling_type_default: data.print_scaling_type_default,
            ..Default::default()
        };
        out.papers = data
            .papers
            .iter()
            .map(PaperTraits::read)
            .collect::<Option<Vec<Paper>>>()?;
        out.user_defined_papers = data
            .user_defined_papers
            .iter()
            .map(PaperTraits::read)
            .collect::<Option<Vec<Paper>>>()?;
        out.default_paper = PaperTraits::read(&data.default_paper)?;
        out.dpis = data.dpis.iter().map(size_from_mojom).collect();
        out.default_dpi = size_from_mojom(&data.default_dpi);
        out.advanced_capabilities = data
            .advanced_capabilities
            .iter()
            .map(AdvancedCapabilityTraits::read)
            .collect();

        // Media types are optional on the wire, and keep their default value
        // when they are absent.
        if let Some(media_types) = &data.media_types {
            out.media_types = media_types.iter().map(MediaTypeTraits::read).collect();
        }
        if let Some(default_media_type) = &data.default_media_type {
            out.default_media_type = MediaTypeTraits::read(default_media_type);
        }

        // Extra validity checks. There must be at least one copy.
        if out.copies_max < 1 {
            return None;
        }
        // Certain arrays must not contain duplicates.
        if has_duplicate_items(&out.duplex_modes, |a: &DuplexMode, b: &DuplexMode| a == b) {
            return None;
        }
        if has_duplicate_items(&out.user_defined_papers, same_paper_key) {
            return None;
        }
        if has_duplicate_items(&out.advanced_capabilities, same_advanced_capability_key) {
            return None;
        }
        if has_duplicate_items(
            &out.print_scaling_types,
            |a: &PrintScalingType, b: &PrintScalingType| a == b,
        ) {
            return None;
        }
        Some(out)
    }
}

#[cfg(test)]
#[path = "print_backend_mojom_traits_tests.rs"]
mod tests;
