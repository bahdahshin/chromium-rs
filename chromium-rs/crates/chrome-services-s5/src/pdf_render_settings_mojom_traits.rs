// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/printing/public/mojom/pdf_render_settings_mojom_traits.h`
//! and `.cc`.
//!
//! `EnumTraits<PdfRenderSettings_Mode, PdfRenderSettings::Mode>` and
//! `StructTraits<PdfRenderSettingsDataView, PdfRenderSettings>`. The C++ traits
//! are called by the generated serializer. Here the mojom struct is a plain
//! Rust struct, so `to_mojom` and `read` are the two directions. The getters are
//! kept as functions with the C++ names.
//!
//! The Windows-only modes are not in this port (see `printing-s1`), so the
//! `#if BUILDFLAG(IS_WIN)` cases do not exist here. On Linux the C++ switches
//! have the single case `NORMAL`, and the Rust matches are exhaustive.

use chromium_mojom::chrome::services::printing::public::mojom::pdf_render_settings::{
    PdfRenderSettings as MojomPdfRenderSettings, PdfRenderSettings_Mode as MojomMode,
};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::{
    Point as MojomPoint, Rect as MojomRect, Size as MojomSize,
};
use printing_s1::pdf_render_settings::{Mode, PdfRenderSettings};
use ui_gfx_s1::geometry::{Point, Size};
use ui_gfx_s2::geometry::Rect;

/// `EnumTraits<printing::mojom::PdfRenderSettings_Mode,
/// printing::PdfRenderSettings::Mode>`.
pub struct PdfRenderSettingsModeTraits;

impl PdfRenderSettingsModeTraits {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(mode: Mode) -> MojomMode {
        match mode {
            Mode::Normal => MojomMode::NORMAL,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: MojomMode) -> Mode {
        match input {
            MojomMode::NORMAL => Mode::Normal,
        }
    }
}

/// `StructTraits<PdfRenderSettingsDataView, PdfRenderSettings>`.
pub struct PdfRenderSettingsTraits;

impl PdfRenderSettingsTraits {
    /// `StructTraits::area`. The `gfx::Rect` as the mojom `Rect`.
    pub fn area(settings: &PdfRenderSettings) -> MojomRect {
        rect_to_mojom(&settings.area)
    }

    /// `StructTraits::offsets`. The `gfx::Point` as the mojom `Point`.
    pub fn offsets(settings: &PdfRenderSettings) -> MojomPoint {
        point_to_mojom(&settings.offsets)
    }

    /// `StructTraits::dpi`. The `gfx::Size` as the mojom `Size`.
    pub fn dpi(settings: &PdfRenderSettings) -> MojomSize {
        size_to_mojom(&settings.dpi)
    }

    /// `StructTraits::autorotate`.
    pub fn autorotate(settings: &PdfRenderSettings) -> bool {
        settings.autorotate
    }

    /// `StructTraits::use_color`.
    pub fn use_color(settings: &PdfRenderSettings) -> bool {
        settings.use_color
    }

    /// `StructTraits::mode`.
    pub fn mode(settings: &PdfRenderSettings) -> Mode {
        settings.mode
    }

    /// The whole struct, as the generated serializer builds it from the
    /// getters above.
    pub fn to_mojom(settings: &PdfRenderSettings) -> MojomPdfRenderSettings {
        MojomPdfRenderSettings {
            area: Self::area(settings),
            offsets: Self::offsets(settings),
            dpi: Self::dpi(settings),
            autorotate: Self::autorotate(settings),
            use_color: Self::use_color(settings),
            mode: PdfRenderSettingsModeTraits::to_mojom(Self::mode(settings)),
        }
    }

    /// `StructTraits::Read`. Returns `None` where the C++ returns `false`: a
    /// rectangle or size with a negative width or height. The C++ `out`
    /// keeps its partly written values then; the Rust result is `None`.
    pub fn read(data: &MojomPdfRenderSettings) -> Option<PdfRenderSettings> {
        let area = rect_from_mojom(&data.area)?;
        let offsets = point_from_mojom(&data.offsets);
        let dpi = size_from_mojom(&data.dpi)?;
        Some(PdfRenderSettings {
            area,
            offsets,
            dpi,
            autorotate: data.autorotate,
            use_color: data.use_color,
            mode: PdfRenderSettingsModeTraits::from_mojom(data.mode),
        })
    }
}

/// `gfx::mojom::RectDataView` to `gfx::Rect`, as the geometry traits do it.
fn rect_from_mojom(rect: &MojomRect) -> Option<Rect> {
    if rect.width < 0 || rect.height < 0 {
        return None;
    }
    Some(Rect::from_xywh(rect.x, rect.y, rect.width, rect.height))
}

fn rect_to_mojom(rect: &Rect) -> MojomRect {
    MojomRect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

/// `gfx::mojom::PointDataView` to `gfx::Point`. Every value is accepted.
fn point_from_mojom(point: &MojomPoint) -> Point {
    Point::new(point.x, point.y)
}

fn point_to_mojom(point: &Point) -> MojomPoint {
    MojomPoint {
        x: point.x(),
        y: point.y(),
    }
}

/// `gfx::mojom::SizeDataView` to `gfx::Size`. A negative size is refused.
fn size_from_mojom(size: &MojomSize) -> Option<Size> {
    if size.width < 0 || size.height < 0 {
        return None;
    }
    Some(Size::new(size.width, size.height))
}

fn size_to_mojom(size: &Size) -> MojomSize {
    MojomSize {
        width: size.width(),
        height: size.height(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PdfRenderSettings {
        PdfRenderSettings {
            area: Rect::from_xywh(1, 2, 300, 400),
            offsets: Point::new(-5, 7),
            dpi: Size::new(600, 300),
            autorotate: true,
            use_color: false,
            mode: Mode::Normal,
        }
    }

    #[test]
    fn mode_round_trips() {
        let mojom = PdfRenderSettingsModeTraits::to_mojom(Mode::Normal);
        assert_eq!(mojom, MojomMode::NORMAL);
        assert_eq!(PdfRenderSettingsModeTraits::from_mojom(mojom), Mode::Normal);
    }

    #[test]
    fn getters_return_the_fields() {
        let settings = sample();
        assert_eq!(
            PdfRenderSettingsTraits::area(&settings),
            MojomRect {
                x: 1,
                y: 2,
                width: 300,
                height: 400
            }
        );
        assert_eq!(
            PdfRenderSettingsTraits::offsets(&settings),
            MojomPoint { x: -5, y: 7 }
        );
        assert_eq!(
            PdfRenderSettingsTraits::dpi(&settings),
            MojomSize {
                width: 600,
                height: 300
            }
        );
        assert!(PdfRenderSettingsTraits::autorotate(&settings));
        assert!(!PdfRenderSettingsTraits::use_color(&settings));
        assert_eq!(PdfRenderSettingsTraits::mode(&settings), Mode::Normal);
    }

    #[test]
    fn round_trips_through_the_mojom_struct() {
        let settings = sample();
        let mojom = PdfRenderSettingsTraits::to_mojom(&settings);
        assert_eq!(PdfRenderSettingsTraits::read(&mojom), Some(settings));
    }

    #[test]
    fn read_refuses_a_negative_area() {
        let mut mojom = PdfRenderSettingsTraits::to_mojom(&sample());
        mojom.area.width = -1;
        assert_eq!(PdfRenderSettingsTraits::read(&mojom), None);
    }

    #[test]
    fn read_refuses_a_negative_dpi() {
        let mut mojom = PdfRenderSettingsTraits::to_mojom(&sample());
        mojom.dpi.height = -1;
        assert_eq!(PdfRenderSettingsTraits::read(&mojom), None);
    }

    #[test]
    fn read_accepts_negative_offsets() {
        let mut mojom = PdfRenderSettingsTraits::to_mojom(&sample());
        mojom.offsets = MojomPoint { x: -100, y: -200 };
        let read = PdfRenderSettingsTraits::read(&mojom);
        assert_eq!(read.map(|s| s.offsets), Some(Point::new(-100, -200)));
    }
}
