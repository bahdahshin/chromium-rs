// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/printing/public/mojom/pdf_to_pwg_raster_converter_mojom_traits.h`
//! and `.cc`.
//!
//! `EnumTraits<PwgRasterSettings_TransformType, PwgRasterTransformType>`,
//! `EnumTraits<PwgRasterSettings_DuplexMode, mojom::DuplexMode>` and
//! `StructTraits<PwgRasterSettingsDataView, PwgRasterSettings>`. As in
//! [`crate::pdf_render_settings_mojom_traits`], `to_mojom` and `read` replace the
//! generated serializer's calls to the traits.

use chromium_mojom::chrome::services::printing::public::mojom::pdf_to_pwg_raster_converter::{
    PwgRasterSettings as MojomPwgRasterSettings, PwgRasterSettings_DuplexMode as MojomDuplexMode,
    PwgRasterSettings_TransformType as MojomTransformType,
};
use chromium_mojom::printing::mojom::print::DuplexMode;
use printing_s1::pwg_raster_settings::{PwgRasterSettings, PwgRasterTransformType};

/// `EnumTraits<PwgRasterSettings_TransformType, PwgRasterTransformType>`.
pub struct PwgRasterTransformTypeTraits;

impl PwgRasterTransformTypeTraits {
    /// `EnumTraits::ToMojom`.
    pub fn to_mojom(transform_type: PwgRasterTransformType) -> MojomTransformType {
        match transform_type {
            PwgRasterTransformType::TransformNormal => MojomTransformType::TRANSFORM_NORMAL,
            PwgRasterTransformType::TransformRotate180 => MojomTransformType::TRANSFORM_ROTATE_180,
            PwgRasterTransformType::TransformFlipHorizontal => {
                MojomTransformType::TRANSFORM_FLIP_HORIZONTAL
            }
            PwgRasterTransformType::TransformFlipVertical => {
                MojomTransformType::TRANSFORM_FLIP_VERTICAL
            }
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: MojomTransformType) -> PwgRasterTransformType {
        match input {
            MojomTransformType::TRANSFORM_NORMAL => PwgRasterTransformType::TransformNormal,
            MojomTransformType::TRANSFORM_ROTATE_180 => PwgRasterTransformType::TransformRotate180,
            MojomTransformType::TRANSFORM_FLIP_HORIZONTAL => {
                PwgRasterTransformType::TransformFlipHorizontal
            }
            MojomTransformType::TRANSFORM_FLIP_VERTICAL => {
                PwgRasterTransformType::TransformFlipVertical
            }
        }
    }
}

/// `EnumTraits<PwgRasterSettings_DuplexMode, printing::mojom::DuplexMode>`.
pub struct PwgRasterDuplexModeTraits;

impl PwgRasterDuplexModeTraits {
    /// `EnumTraits::ToMojom`. `kUnknownDuplexMode` has no case in the C++
    /// switch, so it reaches `NOTREACHED()`, which ends the process.
    ///
    /// # Panics
    ///
    /// Panics on `kUnknownDuplexMode`, as the C++ `NOTREACHED()` does.
    pub fn to_mojom(duplex_mode: DuplexMode) -> MojomDuplexMode {
        match duplex_mode {
            DuplexMode::kSimplex => MojomDuplexMode::SIMPLEX,
            DuplexMode::kLongEdge => MojomDuplexMode::LONG_EDGE,
            DuplexMode::kShortEdge => MojomDuplexMode::SHORT_EDGE,
            DuplexMode::kUnknownDuplexMode => {
                unreachable!("NOTREACHED: Unknown duplex mode {}", duplex_mode as i32)
            }
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(input: MojomDuplexMode) -> DuplexMode {
        match input {
            MojomDuplexMode::SIMPLEX => DuplexMode::kSimplex,
            MojomDuplexMode::LONG_EDGE => DuplexMode::kLongEdge,
            MojomDuplexMode::SHORT_EDGE => DuplexMode::kShortEdge,
        }
    }
}

/// `StructTraits<PwgRasterSettingsDataView, PwgRasterSettings>`.
pub struct PwgRasterSettingsTraits;

impl PwgRasterSettingsTraits {
    /// `StructTraits::rotate_all_pages`.
    pub fn rotate_all_pages(settings: &PwgRasterSettings) -> bool {
        settings.rotate_all_pages
    }

    /// `StructTraits::reverse_page_order`.
    pub fn reverse_page_order(settings: &PwgRasterSettings) -> bool {
        settings.reverse_page_order
    }

    /// `StructTraits::use_color`.
    pub fn use_color(settings: &PwgRasterSettings) -> bool {
        settings.use_color
    }

    /// `StructTraits::odd_page_transform`.
    pub fn odd_page_transform(settings: &PwgRasterSettings) -> PwgRasterTransformType {
        settings.odd_page_transform
    }

    /// `StructTraits::duplex_mode`.
    pub fn duplex_mode(settings: &PwgRasterSettings) -> DuplexMode {
        settings.duplex_mode
    }

    /// The whole struct, as the generated serializer builds it from the
    /// getters above.
    ///
    /// # Panics
    ///
    /// Panics where [`PwgRasterDuplexModeTraits::to_mojom`] does.
    pub fn to_mojom(settings: &PwgRasterSettings) -> MojomPwgRasterSettings {
        MojomPwgRasterSettings {
            duplex_mode: PwgRasterDuplexModeTraits::to_mojom(Self::duplex_mode(settings)),
            odd_page_transform: PwgRasterTransformTypeTraits::to_mojom(Self::odd_page_transform(
                settings,
            )),
            rotate_all_pages: Self::rotate_all_pages(settings),
            reverse_page_order: Self::reverse_page_order(settings),
            use_color: Self::use_color(settings),
        }
    }

    /// `StructTraits::Read`. The enums of the mojom side are closed, so every
    /// value that reaches here converts, and the result is always `Some`. The
    /// `Option` is kept so that callers use the same shape as the other reads.
    pub fn read(data: &MojomPwgRasterSettings) -> Option<PwgRasterSettings> {
        Some(PwgRasterSettings {
            duplex_mode: PwgRasterDuplexModeTraits::from_mojom(data.duplex_mode),
            odd_page_transform: PwgRasterTransformTypeTraits::from_mojom(data.odd_page_transform),
            rotate_all_pages: data.rotate_all_pages,
            reverse_page_order: data.reverse_page_order,
            use_color: data.use_color,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_type_round_trips() {
        for transform in [
            PwgRasterTransformType::TransformNormal,
            PwgRasterTransformType::TransformRotate180,
            PwgRasterTransformType::TransformFlipHorizontal,
            PwgRasterTransformType::TransformFlipVertical,
        ] {
            let mojom = PwgRasterTransformTypeTraits::to_mojom(transform);
            assert_eq!(PwgRasterTransformTypeTraits::from_mojom(mojom), transform);
        }
    }

    #[test]
    fn duplex_mode_round_trips() {
        for duplex in [
            DuplexMode::kSimplex,
            DuplexMode::kLongEdge,
            DuplexMode::kShortEdge,
        ] {
            let mojom = PwgRasterDuplexModeTraits::to_mojom(duplex);
            assert_eq!(PwgRasterDuplexModeTraits::from_mojom(mojom), duplex);
        }
    }

    #[test]
    #[should_panic(expected = "Unknown duplex mode")]
    fn unknown_duplex_mode_is_not_reachable() {
        let _ = PwgRasterDuplexModeTraits::to_mojom(DuplexMode::kUnknownDuplexMode);
    }

    #[test]
    fn struct_round_trips() {
        let settings = PwgRasterSettings {
            duplex_mode: DuplexMode::kLongEdge,
            odd_page_transform: PwgRasterTransformType::TransformFlipVertical,
            rotate_all_pages: true,
            reverse_page_order: true,
            use_color: false,
        };
        let mojom = PwgRasterSettingsTraits::to_mojom(&settings);
        assert_eq!(PwgRasterSettingsTraits::read(&mojom), Some(settings));
    }
}
