// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/scanning/mojom/scanning_mojom_traits.h` and `.cc`.
//!
//! The traits convert the lorgnette protocol types to and from the mojom types
//! of `ash/webui/scanning/mojom/scanning.mojom`. Neither set of types is in a
//! crate. The `mojom` module has the types of `scanning.mojom` that this file
//! uses, with the values of that file. The `lorgnette` module has the types of
//! `lorgnette_service.proto`, which is not in the source tree. The proto enums
//! have no numbers here: the conversions match them by name, and the C++ tests
//! do the same.
//!
//! The C++ `NOTREACHED()` after a switch is a panic here, as it ends the
//! process in C++.

/// The types of `lorgnette_service.proto` that the traits use.
pub mod lorgnette {
    /// `lorgnette::ColorMode`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ColorMode {
        ModeLineart,
        ModeGrayscale,
        ModeColor,
        ModeUnspecified,
    }

    /// `lorgnette::SourceType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SourceType {
        SourcePlaten,
        SourceAdfSimplex,
        SourceAdfDuplex,
        SourceDefault,
        SourceUnspecified,
    }

    /// `lorgnette::ImageFormat`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ImageFormat {
        ImageFormatPng,
        ImageFormatJpeg,
    }

    /// `lorgnette::ScanFailureMode`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ScanFailureMode {
        NoFailure,
        Unknown,
        DeviceBusy,
        AdfJammed,
        AdfEmpty,
        FlatbedOpen,
        IoError,
    }

    /// `lorgnette::ScannableArea`: the size in millimetres.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ScannableArea {
        pub width: f64,
        pub height: f64,
    }

    /// `lorgnette::DocumentSource`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct DocumentSource {
        pub source_type: SourceType,
        pub name: String,
        pub area: ScannableArea,
        pub color_modes: Vec<ColorMode>,
        pub resolutions: Vec<u32>,
    }

    /// `lorgnette::ScannerCapabilities`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ScannerCapabilities {
        pub sources: Vec<DocumentSource>,
    }

    /// `lorgnette::ScanRegion`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ScanRegion {
        pub top_left_x: f64,
        pub top_left_y: f64,
        pub bottom_right_x: f64,
        pub bottom_right_y: f64,
    }

    /// `lorgnette::ScanSettings`. `scan_region` is `None` when it is not set.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ScanSettings {
        pub color_mode: Option<ColorMode>,
        pub image_format: Option<ImageFormat>,
        pub source_name: String,
        pub resolution: u32,
        pub scan_region: Option<ScanRegion>,
    }
}

/// The types of `ash/webui/scanning/mojom/scanning.mojom` that the traits use.
pub mod mojom {
    /// `ColorMode`. The values are 0 to 2.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ColorMode {
        BlackAndWhite = 0,
        Grayscale = 1,
        Color = 2,
    }

    /// `FileType`. The values are 0 to 2.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum FileType {
        Jpg = 0,
        Pdf = 1,
        Png = 2,
    }

    /// `SourceType`. The values are 0 to 4.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SourceType {
        Unknown = 0,
        Flatbed = 1,
        AdfSimplex = 2,
        AdfDuplex = 3,
        Default = 4,
    }

    /// `PageSize`. The values are 0 to 5, and `Max` is 6.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum PageSize {
        IsoA3 = 0,
        IsoA4 = 1,
        IsoB4 = 2,
        Legal = 3,
        NaLetter = 4,
        Tabloid = 5,
        Max = 6,
    }

    /// `ScanResult`. The values are 0 to 6, in this order.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ScanResult {
        Success,
        UnknownError,
        DeviceBusy,
        AdfJammed,
        AdfEmpty,
        FlatbedOpen,
        IoError,
    }

    /// `ScanSource`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ScanSource {
        pub source_type: SourceType,
        pub name: String,
        pub page_sizes: Vec<PageSize>,
        pub color_modes: Vec<ColorMode>,
        pub resolutions: Vec<u32>,
    }

    /// `ScannerCapabilities`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ScannerCapabilities {
        pub sources: Vec<ScanSource>,
    }

    /// `ScanSettings`. Its `scan_to_path` is not used by the traits.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ScanSettings {
        pub source_name: String,
        pub file_type: FileType,
        pub color_mode: ColorMode,
        pub page_size: PageSize,
        pub resolution_dpi: u32,
    }
}

use lorgnette::ScanRegion;
use mojom::PageSize;

/// The page sizes in millimetres: `kIsoA3PageSize` and the others.
#[derive(Clone, Copy)]
struct PageSizeMm {
    width: f64,
    height: f64,
}

/// A margin of 1 mm, `kMargin`.
const MARGIN: f64 = 1.0;

const ISO_A3: PageSizeMm = PageSizeMm {
    width: 297.0,
    height: 420.0,
};
const ISO_A4: PageSizeMm = PageSizeMm {
    width: 210.0,
    height: 297.0,
};
const ISO_B4: PageSizeMm = PageSizeMm {
    width: 257.0,
    height: 364.0,
};
const LEGAL: PageSizeMm = PageSizeMm {
    width: 215.9,
    height: 355.6,
};
const NA_LETTER: PageSizeMm = PageSizeMm {
    width: 215.9,
    height: 279.4,
};
const TABLOID: PageSizeMm = PageSizeMm {
    width: 279.4,
    height: 431.8,
};

/// The size of a page of `page_size`, or `None` for `Max`.
fn page_size_mm(page_size: PageSize) -> Option<PageSizeMm> {
    match page_size {
        PageSize::IsoA3 => Some(ISO_A3),
        PageSize::IsoA4 => Some(ISO_A4),
        PageSize::IsoB4 => Some(ISO_B4),
        PageSize::Legal => Some(LEGAL),
        PageSize::NaLetter => Some(NA_LETTER),
        PageSize::Tabloid => Some(TABLOID),
        PageSize::Max => None,
    }
}

/// `AreaSupportsPageSize`.
fn area_supports_page_size(area: &lorgnette::ScannableArea, page_size: PageSizeMm) -> bool {
    area.width + MARGIN >= page_size.width && area.height + MARGIN >= page_size.height
}

/// `GetSupportedPageSizes`: `Max` first, then the sizes that fit the area.
pub fn get_supported_page_sizes(area: &lorgnette::ScannableArea) -> Vec<PageSize> {
    let mut page_sizes = vec![PageSize::Max];
    let candidates = [
        (PageSize::IsoA3, ISO_A3),
        (PageSize::IsoA4, ISO_A4),
        (PageSize::IsoB4, ISO_B4),
        (PageSize::Legal, LEGAL),
        (PageSize::NaLetter, NA_LETTER),
        (PageSize::Tabloid, TABLOID),
    ];
    for (page_size, size) in candidates {
        if area_supports_page_size(area, size) {
            page_sizes.push(page_size);
        }
    }
    page_sizes
}

/// `SetScanRegion`: sets the region of `settings_out` to the page size. Nothing
/// is set for `Max`.
pub fn set_scan_region(page_size: PageSize, settings_out: &mut lorgnette::ScanSettings) {
    let Some(size) = page_size_mm(page_size) else {
        return;
    };
    settings_out.scan_region = Some(ScanRegion {
        bottom_right_x: size.width,
        bottom_right_y: size.height,
        ..ScanRegion::default()
    });
}

/// `EnumTraits<ColorMode, lorgnette::ColorMode>`.
pub fn color_mode_to_mojom(input: lorgnette::ColorMode) -> mojom::ColorMode {
    match input {
        lorgnette::ColorMode::ModeLineart => mojom::ColorMode::BlackAndWhite,
        lorgnette::ColorMode::ModeGrayscale => mojom::ColorMode::Grayscale,
        lorgnette::ColorMode::ModeColor => mojom::ColorMode::Color,
        lorgnette::ColorMode::ModeUnspecified => {
            panic!("the unspecified color mode has no mojom value")
        }
    }
}

/// `EnumTraits<ColorMode, lorgnette::ColorMode>::FromMojom`.
pub fn color_mode_from_mojom(input: mojom::ColorMode) -> lorgnette::ColorMode {
    match input {
        mojom::ColorMode::BlackAndWhite => lorgnette::ColorMode::ModeLineart,
        mojom::ColorMode::Grayscale => lorgnette::ColorMode::ModeGrayscale,
        mojom::ColorMode::Color => lorgnette::ColorMode::ModeColor,
    }
}

/// `EnumTraits<SourceType, lorgnette::SourceType>::ToMojom`.
pub fn source_type_to_mojom(input: lorgnette::SourceType) -> mojom::SourceType {
    match input {
        lorgnette::SourceType::SourcePlaten => mojom::SourceType::Flatbed,
        lorgnette::SourceType::SourceAdfSimplex => mojom::SourceType::AdfSimplex,
        lorgnette::SourceType::SourceAdfDuplex => mojom::SourceType::AdfDuplex,
        lorgnette::SourceType::SourceDefault => mojom::SourceType::Default,
        lorgnette::SourceType::SourceUnspecified => mojom::SourceType::Unknown,
    }
}

/// `EnumTraits<SourceType, lorgnette::SourceType>::FromMojom`.
pub fn source_type_from_mojom(input: mojom::SourceType) -> lorgnette::SourceType {
    match input {
        mojom::SourceType::Flatbed => lorgnette::SourceType::SourcePlaten,
        mojom::SourceType::AdfSimplex => lorgnette::SourceType::SourceAdfSimplex,
        mojom::SourceType::AdfDuplex => lorgnette::SourceType::SourceAdfDuplex,
        mojom::SourceType::Default => lorgnette::SourceType::SourceDefault,
        mojom::SourceType::Unknown => lorgnette::SourceType::SourceUnspecified,
    }
}

/// `EnumTraits<FileType, lorgnette::ImageFormat>::ToMojom`. There is no PDF
/// image format in lorgnette.
pub fn file_type_to_mojom(input: lorgnette::ImageFormat) -> mojom::FileType {
    match input {
        lorgnette::ImageFormat::ImageFormatPng => mojom::FileType::Png,
        lorgnette::ImageFormat::ImageFormatJpeg => mojom::FileType::Jpg,
    }
}

/// `EnumTraits<FileType, lorgnette::ImageFormat>::FromMojom`. PDF images ask
/// lorgnette for JPEG data, which is then converted to PDF.
pub fn file_type_from_mojom(input: mojom::FileType) -> lorgnette::ImageFormat {
    match input {
        mojom::FileType::Png => lorgnette::ImageFormat::ImageFormatPng,
        mojom::FileType::Pdf | mojom::FileType::Jpg => lorgnette::ImageFormat::ImageFormatJpeg,
    }
}

/// `EnumTraits<ScanResult, lorgnette::ScanFailureMode>::ToMojom`.
pub fn scan_result_to_mojom(input: lorgnette::ScanFailureMode) -> mojom::ScanResult {
    match input {
        lorgnette::ScanFailureMode::NoFailure => mojom::ScanResult::Success,
        lorgnette::ScanFailureMode::Unknown => mojom::ScanResult::UnknownError,
        lorgnette::ScanFailureMode::DeviceBusy => mojom::ScanResult::DeviceBusy,
        lorgnette::ScanFailureMode::AdfJammed => mojom::ScanResult::AdfJammed,
        lorgnette::ScanFailureMode::AdfEmpty => mojom::ScanResult::AdfEmpty,
        lorgnette::ScanFailureMode::FlatbedOpen => mojom::ScanResult::FlatbedOpen,
        lorgnette::ScanFailureMode::IoError => mojom::ScanResult::IoError,
    }
}

/// `EnumTraits<ScanResult, lorgnette::ScanFailureMode>::FromMojom`.
pub fn scan_result_from_mojom(input: mojom::ScanResult) -> lorgnette::ScanFailureMode {
    match input {
        mojom::ScanResult::Success => lorgnette::ScanFailureMode::NoFailure,
        mojom::ScanResult::UnknownError => lorgnette::ScanFailureMode::Unknown,
        mojom::ScanResult::DeviceBusy => lorgnette::ScanFailureMode::DeviceBusy,
        mojom::ScanResult::AdfJammed => lorgnette::ScanFailureMode::AdfJammed,
        mojom::ScanResult::AdfEmpty => lorgnette::ScanFailureMode::AdfEmpty,
        mojom::ScanResult::FlatbedOpen => lorgnette::ScanFailureMode::FlatbedOpen,
        mojom::ScanResult::IoError => lorgnette::ScanFailureMode::IoError,
    }
}

/// `StructTraits<ScannerCapabilitiesPtr, lorgnette::ScannerCapabilities>::ToMojom`.
pub fn scanner_capabilities_to_mojom(
    lorgnette_caps: &lorgnette::ScannerCapabilities,
) -> mojom::ScannerCapabilities {
    let sources = lorgnette_caps
        .sources
        .iter()
        .map(|source| mojom::ScanSource {
            source_type: source_type_to_mojom(source.source_type),
            name: source.name.clone(),
            page_sizes: get_supported_page_sizes(&source.area),
            color_modes: source
                .color_modes
                .iter()
                .map(|mode| color_mode_to_mojom(*mode))
                .collect(),
            resolutions: source.resolutions.clone(),
        })
        .collect();
    mojom::ScannerCapabilities { sources }
}

/// `StructTraits<lorgnette::ScanSettings, ScanSettingsPtr>::ToMojom`: the
/// lorgnette settings of the mojom settings.
pub fn scan_settings_from_mojom(mojo_settings: &mojom::ScanSettings) -> lorgnette::ScanSettings {
    let mut lorgnette_settings = lorgnette::ScanSettings {
        color_mode: Some(color_mode_from_mojom(mojo_settings.color_mode)),
        image_format: Some(file_type_from_mojom(mojo_settings.file_type)),
        source_name: mojo_settings.source_name.clone(),
        resolution: mojo_settings.resolution_dpi,
        scan_region: None,
    };
    set_scan_region(mojo_settings.page_size, &mut lorgnette_settings);
    lorgnette_settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorgnette::{ColorMode as LColor, ImageFormat, ScanFailureMode, SourceType as LSource};

    const DOCUMENT_SOURCE_NAME: &str = "Test Name";
    const SCAN_AREA_WIDTH_MM: f64 = 500.0;
    const SCAN_AREA_HEIGHT_MM: f64 = 750.0;
    const FIRST_RESOLUTION: u32 = 75;
    const SECOND_RESOLUTION: u32 = 300;

    fn lorgnette_caps(source_type: LSource, color_mode: LColor) -> lorgnette::ScannerCapabilities {
        lorgnette::ScannerCapabilities {
            sources: vec![lorgnette::DocumentSource {
                source_type,
                name: DOCUMENT_SOURCE_NAME.to_owned(),
                area: lorgnette::ScannableArea {
                    width: SCAN_AREA_WIDTH_MM,
                    height: SCAN_AREA_HEIGHT_MM,
                },
                color_modes: vec![color_mode],
                resolutions: vec![FIRST_RESOLUTION, SECOND_RESOLUTION],
            }],
        }
    }

    fn mojom_settings(
        color_mode: mojom::ColorMode,
        page_size: PageSize,
        file_type: mojom::FileType,
    ) -> mojom::ScanSettings {
        mojom::ScanSettings {
            source_name: DOCUMENT_SOURCE_NAME.to_owned(),
            file_type,
            color_mode,
            page_size,
            resolution_dpi: FIRST_RESOLUTION,
        }
    }

    #[test]
    fn scanner_capabilities_convert_to_mojom() {
        let cases = [
            (
                LSource::SourcePlaten,
                LColor::ModeLineart,
                mojom::SourceType::Flatbed,
                mojom::ColorMode::BlackAndWhite,
            ),
            (
                LSource::SourceAdfSimplex,
                LColor::ModeGrayscale,
                mojom::SourceType::AdfSimplex,
                mojom::ColorMode::Grayscale,
            ),
            (
                LSource::SourceAdfDuplex,
                LColor::ModeColor,
                mojom::SourceType::AdfDuplex,
                mojom::ColorMode::Color,
            ),
            (
                LSource::SourceDefault,
                LColor::ModeColor,
                mojom::SourceType::Default,
                mojom::ColorMode::Color,
            ),
        ];
        for (source_type, color_mode, mojom_source, mojom_color) in cases {
            let caps = scanner_capabilities_to_mojom(&lorgnette_caps(source_type, color_mode));
            assert_eq!(caps.sources.len(), 1);
            let source = &caps.sources[0];
            assert_eq!(source.source_type, mojom_source);
            assert_eq!(source.name, DOCUMENT_SOURCE_NAME);
            assert_eq!(
                source.page_sizes,
                vec![
                    PageSize::Max,
                    PageSize::IsoA3,
                    PageSize::IsoA4,
                    PageSize::IsoB4,
                    PageSize::Legal,
                    PageSize::NaLetter,
                    PageSize::Tabloid,
                ]
            );
            assert_eq!(source.color_modes, vec![mojom_color]);
            assert_eq!(
                source.resolutions,
                vec![FIRST_RESOLUTION, SECOND_RESOLUTION]
            );
        }
    }

    #[test]
    fn small_area_supports_fewer_page_sizes() {
        // Letter fits with the margin, A4 does not fit the height.
        let area = lorgnette::ScannableArea {
            width: 216.0,
            height: 280.0,
        };
        assert_eq!(
            get_supported_page_sizes(&area),
            vec![PageSize::Max, PageSize::NaLetter]
        );
        let tiny = lorgnette::ScannableArea {
            width: 200.0,
            height: 290.0,
        };
        assert_eq!(get_supported_page_sizes(&tiny), vec![PageSize::Max]);
    }

    #[test]
    fn a_margin_of_one_millimetre_counts() {
        let area = lorgnette::ScannableArea {
            width: 209.0,
            height: 296.0,
        };
        assert!(get_supported_page_sizes(&area).contains(&PageSize::IsoA4));
    }

    #[test]
    fn scan_settings_convert_from_mojom() {
        let cases = [
            (
                mojom::ColorMode::BlackAndWhite,
                LColor::ModeLineart,
                mojom::FileType::Png,
                ImageFormat::ImageFormatPng,
                PageSize::IsoA4,
                210.0,
                297.0,
            ),
            (
                mojom::ColorMode::Grayscale,
                LColor::ModeGrayscale,
                mojom::FileType::Jpg,
                ImageFormat::ImageFormatJpeg,
                PageSize::NaLetter,
                215.9,
                279.4,
            ),
            (
                mojom::ColorMode::Color,
                LColor::ModeColor,
                mojom::FileType::Pdf,
                ImageFormat::ImageFormatJpeg,
                PageSize::Max,
                0.0,
                0.0,
            ),
        ];
        for (color, lorgnette_color, file_type, format, page_size, x, y) in cases {
            let settings = scan_settings_from_mojom(&mojom_settings(color, page_size, file_type));
            assert_eq!(settings.source_name, DOCUMENT_SOURCE_NAME);
            assert_eq!(settings.color_mode, Some(lorgnette_color));
            assert_eq!(settings.image_format, Some(format));
            assert_eq!(settings.resolution, FIRST_RESOLUTION);
            match page_size {
                PageSize::Max => assert_eq!(settings.scan_region, None),
                _ => {
                    let region = settings.scan_region.expect("region is set");
                    assert_eq!(region.top_left_x, 0.0);
                    assert_eq!(region.top_left_y, 0.0);
                    assert_eq!(region.bottom_right_x, x);
                    assert_eq!(region.bottom_right_y, y);
                }
            }
        }
    }

    #[test]
    fn color_mode_mapping_is_complete_and_round_trips() {
        let table = [
            (mojom::ColorMode::BlackAndWhite, LColor::ModeLineart),
            (mojom::ColorMode::Grayscale, LColor::ModeGrayscale),
            (mojom::ColorMode::Color, LColor::ModeColor),
        ];
        assert_eq!(table.len() - 1, mojom::ColorMode::Color as usize);
        for (mojom_value, lorgnette_value) in table {
            assert_eq!(color_mode_to_mojom(lorgnette_value), mojom_value);
            assert_eq!(color_mode_from_mojom(mojom_value), lorgnette_value);
        }
    }

    #[test]
    fn source_type_mapping_is_complete_and_round_trips() {
        let table = [
            (mojom::SourceType::Unknown, LSource::SourceUnspecified),
            (mojom::SourceType::Flatbed, LSource::SourcePlaten),
            (mojom::SourceType::AdfSimplex, LSource::SourceAdfSimplex),
            (mojom::SourceType::AdfDuplex, LSource::SourceAdfDuplex),
            (mojom::SourceType::Default, LSource::SourceDefault),
        ];
        assert_eq!(table.len() - 1, mojom::SourceType::Default as usize);
        for (mojom_value, lorgnette_value) in table {
            assert_eq!(source_type_to_mojom(lorgnette_value), mojom_value);
            assert_eq!(source_type_from_mojom(mojom_value), lorgnette_value);
        }
    }

    #[test]
    fn file_type_mapping_is_sparse() {
        assert_eq!(
            file_type_to_mojom(ImageFormat::ImageFormatPng),
            mojom::FileType::Png
        );
        assert_eq!(
            file_type_to_mojom(ImageFormat::ImageFormatJpeg),
            mojom::FileType::Jpg
        );
        assert_eq!(
            file_type_from_mojom(mojom::FileType::Png),
            ImageFormat::ImageFormatPng
        );
        assert_eq!(
            file_type_from_mojom(mojom::FileType::Jpg),
            ImageFormat::ImageFormatJpeg
        );
        assert_eq!(
            file_type_from_mojom(mojom::FileType::Pdf),
            ImageFormat::ImageFormatJpeg
        );
    }

    #[test]
    fn scan_result_mapping_is_complete_and_round_trips() {
        let table = [
            (mojom::ScanResult::Success, ScanFailureMode::NoFailure),
            (mojom::ScanResult::UnknownError, ScanFailureMode::Unknown),
            (mojom::ScanResult::DeviceBusy, ScanFailureMode::DeviceBusy),
            (mojom::ScanResult::AdfJammed, ScanFailureMode::AdfJammed),
            (mojom::ScanResult::AdfEmpty, ScanFailureMode::AdfEmpty),
            (mojom::ScanResult::FlatbedOpen, ScanFailureMode::FlatbedOpen),
            (mojom::ScanResult::IoError, ScanFailureMode::IoError),
        ];
        assert_eq!(table.len() - 1, mojom::ScanResult::IoError as usize);
        for (mojom_value, lorgnette_value) in table {
            assert_eq!(scan_result_to_mojom(lorgnette_value), mojom_value);
            assert_eq!(scan_result_from_mojom(mojom_value), lorgnette_value);
        }
    }

    #[test]
    #[should_panic(expected = "unspecified color mode")]
    fn unspecified_color_mode_cannot_be_sent() {
        color_mode_to_mojom(LColor::ModeUnspecified);
    }
}
