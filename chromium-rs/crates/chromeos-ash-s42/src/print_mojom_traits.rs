// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/mojom/print_mojom_traits.{h,cc}`.
//!
//! The `arc::mojom` print types of `print_common.mojom` are mirrored in
//! [`mojom`]. The `printing::` and `gfx::` types are the Rust types of their
//! crates. The C++ getters of `StructTraits` are functions here. Serialization
//! itself is not in this crate.

use chromium_mojom::printing::backend::mojom::print_backend::{
    Paper, PrinterSemanticCapsAndDefaults,
};
use chromium_mojom::printing::mojom::print::{ColorModel, DuplexMode};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use printing_s1::page_range::PageRange;
use printing_s1::units::K_MICRONS_PER_MIL;
use ui_gfx_s1::geometry::size::{scale_to_rounded_size_uniform, Size};

/// The mirrored `arc::mojom` print types of `print_common.mojom`.
pub mod mojom {
    /// `arc::mojom::PrintPageRange`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PrintPageRange {
        /// First page inclusive.
        pub start: i32,
        /// Last page inclusive.
        pub end: i32,
    }

    /// `arc::mojom::PrintMediaSize`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct PrintMediaSize {
        /// Id unique among media sizes.
        pub id: String,
        /// Localized label.
        pub label: String,
        pub width_mils: i32,
        pub height_mils: i32,
    }

    /// `arc::mojom::PrintResolution`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct PrintResolution {
        /// Id unique among resolutions.
        pub id: String,
        /// Localized label.
        pub label: String,
        pub horizontal_dpi: i32,
        pub vertical_dpi: i32,
    }

    /// `arc::mojom::PrintMargins`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PrintMargins {
        pub left_mils: i32,
        pub top_mils: i32,
        pub right_mils: i32,
        pub bottom_mils: i32,
    }

    /// `arc::mojom::PrintColorMode`: an `[Extensible]` enum whose values are
    /// combined as bits in `PrinterCapabilities::color_modes`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PrintColorMode(pub u32);

    impl PrintColorMode {
        pub const MONOCHROME: Self = Self(1);
        pub const COLOR: Self = Self(2);
    }

    /// `arc::mojom::PrintDuplexMode`: an `[Extensible]` enum whose values are
    /// combined as bits in `PrinterCapabilities::duplex_modes`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PrintDuplexMode(pub u32);

    impl PrintDuplexMode {
        pub const NONE: Self = Self(1);
        pub const LONG_EDGE: Self = Self(2);
        pub const SHORT_EDGE: Self = Self(4);
    }

    /// `arc::mojom::PrintAttributes`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct PrintAttributes {
        pub media_size: Option<PrintMediaSize>,
        pub resolution: Option<PrintResolution>,
        pub min_margins: Option<PrintMargins>,
        pub color_mode: PrintColorMode,
        pub duplex_mode: PrintDuplexMode,
    }
}

use mojom::{PrintColorMode, PrintDuplexMode};

/// `StructTraits<PrintPageRangeDataView, printing::PageRange>::start`, `end`
/// and `Read`: `from` and `to` of the range, converted to `int32` in the mojom.
pub fn page_range_to_mojom(range: &PageRange) -> mojom::PrintPageRange {
    mojom::PrintPageRange {
        start: range.from as i32,
        end: range.to as i32,
    }
}

/// `StructTraits<PrintPageRangeDataView, printing::PageRange>::Read`.
pub fn page_range_from_mojom(data: &mojom::PrintPageRange) -> PageRange {
    PageRange {
        from: data.start as u32,
        to: data.end as u32,
    }
}

fn to_gfx_size(size: &MojomSize) -> Size {
    Size::new(size.width, size.height)
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>::horizontal_dpi`.
pub fn resolution_horizontal_dpi(size: Size) -> u32 {
    size.width() as u32
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>::vertical_dpi`. As in the
/// C++ code, this returns the width.
pub fn resolution_vertical_dpi(size: Size) -> u32 {
    size.width() as u32
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>::id`: `"%dx%d"`.
pub fn resolution_id(size: Size) -> String {
    format!("{}x{}", size.width(), size.height())
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>::label`: the same as the id.
pub fn resolution_label(size: Size) -> String {
    resolution_id(size)
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>` as a mojom value.
pub fn resolution_to_mojom(size: Size) -> mojom::PrintResolution {
    mojom::PrintResolution {
        id: resolution_id(size),
        label: resolution_label(size),
        horizontal_dpi: resolution_horizontal_dpi(size) as i32,
        vertical_dpi: resolution_vertical_dpi(size) as i32,
    }
}

/// `StructTraits<PrintResolutionDataView, gfx::Size>::Read`.
pub fn resolution_from_mojom(data: &mojom::PrintResolution) -> Size {
    Size::new(data.horizontal_dpi, data.vertical_dpi)
}

/// `StructTraits<PrinterCapabilitiesDataView, printing::PrinterSemanticCapsAndDefaults>::Read`.
/// The C++ marks it NOTREACHED: the capabilities are never read from a message.
///
/// # Panics
///
/// Always.
pub fn printer_capabilities_read_not_reached() -> ! {
    panic!("NOTREACHED: the printer capabilities are never read from a message");
}

/// `ToMediaSize`: the paper's size in mils, rounded.
fn to_media_size(paper: &Paper) -> mojom::PrintMediaSize {
    let size_mil =
        scale_to_rounded_size_uniform(to_gfx_size(&paper.size_um), 1.0f32 / K_MICRONS_PER_MIL);
    mojom::PrintMediaSize {
        id: paper.vendor_id.clone(),
        label: paper.display_name.clone(),
        width_mils: size_mil.width(),
        height_mils: size_mil.height(),
    }
}

/// `ToArcDuplexMode`.
///
/// # Panics
///
/// Panics for a duplex mode that is neither long edge, short edge nor simplex.
fn to_arc_duplex_mode(mode: DuplexMode) -> PrintDuplexMode {
    match mode {
        DuplexMode::kLongEdge => PrintDuplexMode::LONG_EDGE,
        DuplexMode::kShortEdge => PrintDuplexMode::SHORT_EDGE,
        DuplexMode::kSimplex => PrintDuplexMode::NONE,
        _ => panic!("unhandled duplex mode: {mode:?}"),
    }
}

/// `PrinterCapabilitiesDataView::media_sizes`.
pub fn media_sizes(caps: &PrinterSemanticCapsAndDefaults) -> Vec<mojom::PrintMediaSize> {
    caps.papers.iter().map(to_media_size).collect()
}

/// `PrinterCapabilitiesDataView::resolutions`: the `dpis`, as mojom resolutions.
pub fn resolutions(caps: &PrinterSemanticCapsAndDefaults) -> Vec<mojom::PrintResolution> {
    caps.dpis
        .iter()
        .map(|dpi| resolution_to_mojom(to_gfx_size(dpi)))
        .collect()
}

/// `PrinterCapabilitiesDataView::min_margins`: no margins.
pub fn min_margins(_caps: &PrinterSemanticCapsAndDefaults) -> mojom::PrintMargins {
    mojom::PrintMargins {
        left_mils: 0,
        top_mils: 0,
        right_mils: 0,
        bottom_mils: 0,
    }
}

/// `PrinterCapabilitiesDataView::color_modes`.
pub fn color_modes(caps: &PrinterSemanticCapsAndDefaults) -> PrintColorMode {
    let mut color_modes = PrintColorMode(0);
    if caps.bw_model != ColorModel::kUnknownColorModel {
        color_modes = PrintColorMode(color_modes.0 | PrintColorMode::MONOCHROME.0);
    }
    if caps.color_model != ColorModel::kUnknownColorModel {
        color_modes = PrintColorMode(color_modes.0 | PrintColorMode::COLOR.0);
    }
    color_modes
}

/// `PrinterCapabilitiesDataView::duplex_modes`.
///
/// # Panics
///
/// Panics for a duplex mode that `to_arc_duplex_mode` does not handle.
pub fn duplex_modes(caps: &PrinterSemanticCapsAndDefaults) -> PrintDuplexMode {
    let mut duplex_modes = 0u32;
    for mode in &caps.duplex_modes {
        duplex_modes |= to_arc_duplex_mode(*mode).0;
    }
    PrintDuplexMode(duplex_modes)
}

/// `PrinterCapabilitiesDataView::defaults`.
///
/// # Panics
///
/// Panics when `duplex_default` is not handled by `to_arc_duplex_mode`.
pub fn defaults(caps: &PrinterSemanticCapsAndDefaults) -> mojom::PrintAttributes {
    let default_duplex_mode = to_arc_duplex_mode(caps.duplex_default);
    mojom::PrintAttributes {
        media_size: Some(to_media_size(&caps.default_paper)),
        resolution: Some(resolution_to_mojom(to_gfx_size(&caps.default_dpi))),
        min_margins: Some(min_margins(caps)),
        color_mode: if caps.color_default {
            PrintColorMode::COLOR
        } else {
            PrintColorMode::MONOCHROME
        },
        duplex_mode: default_duplex_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_range_converts_both_ways() {
        let range = PageRange { from: 2, to: 5 };
        let mojom_range = page_range_to_mojom(&range);
        assert_eq!(mojom_range, mojom::PrintPageRange { start: 2, end: 5 });
        assert_eq!(page_range_from_mojom(&mojom_range), range);
    }

    #[test]
    fn resolution_id_and_dpi_use_the_width_for_both() {
        let size = Size::new(300, 600);
        assert_eq!(resolution_id(size), "300x600");
        assert_eq!(resolution_horizontal_dpi(size), 300);
        assert_eq!(resolution_vertical_dpi(size), 300);
        assert_eq!(
            resolution_from_mojom(&resolution_to_mojom(size)),
            Size::new(300, 300)
        );
    }

    #[test]
    fn duplex_mode_values_match_the_mojom_enum() {
        assert_eq!(
            to_arc_duplex_mode(DuplexMode::kSimplex),
            PrintDuplexMode::NONE
        );
        assert_eq!(
            to_arc_duplex_mode(DuplexMode::kLongEdge),
            PrintDuplexMode::LONG_EDGE
        );
        assert_eq!(
            to_arc_duplex_mode(DuplexMode::kShortEdge),
            PrintDuplexMode::SHORT_EDGE
        );
    }
}
