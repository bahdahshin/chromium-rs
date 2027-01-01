// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/public/mojom/bitmap_skbitmap_mojom_traits.{h,cc}`: converts between
//! the bitmaps of Skia and the mojom types `skia.mojom.BitmapN32`,
//! `BitmapWithArbitraryBpp`, `BitmapMappedFromTrustedProcess` and
//! `InlineBitmap`.
//!
//! The struct traits of C++ are functions here: `*_to_mojom` gives the mojom
//! value of a bitmap, and `*_from_mojom` reads a bitmap and returns `None` when
//! the C++ `Read` would return false.
//!
//! The traits of `skia/public/mojom/image_info_mojom_traits.{h,cc}` that these
//! bitmaps use are here too: the enum traits, `ImageInfo` and
//! `BitmapN32ImageInfo`.
//!
//! The pixels of a [`sk::Bitmap`] are a `Vec<u8>` of the size that
//! `computeByteSize()` gives. `BigBuffer` is a `Vec<u8>`, so the mapped bitmap
//! takes its pixels without a copy, and the other reads copy them.
//!
//! The Skia types are those of `third_party_api::skia`. `SkColorSpace::MakeRGB`
//! is not in that crate, so the color space is kept as its transfer function
//! and its matrix, which is what the read returns.

use chromium_mojom::skia::public::mojom::bitmap::{
    BitmapMappedFromTrustedProcess, BitmapN32, BitmapWithArbitraryBpp, InlineBitmap,
};
use chromium_mojom::skia::public::mojom::image_info::{
    AlphaType as MojomAlphaType, BitmapN32ImageInfo, ColorType as MojomColorType, ImageInfo,
};
use third_party_api::skia as sk;

/// The largest width and height that are read: `kMaxWidth` and `kMaxHeight`.
const MAX_WIDTH: i32 = 64 * 1024;
const MAX_HEIGHT: i32 = 64 * 1024;

/// `EnumTraits<skia::mojom::AlphaType, SkAlphaType>::ToMojom`.
///
/// # Panics
///
/// Panics for `kUnknown_SkAlphaType`, which is never sent, as in the C++
/// `NOTREACHED()`.
pub fn alpha_type_to_mojom(alpha_type: sk::AlphaType) -> MojomAlphaType {
    match alpha_type {
        sk::AlphaType::Opaque => MojomAlphaType::ALPHA_TYPE_OPAQUE,
        sk::AlphaType::Premul => MojomAlphaType::PREMUL,
        sk::AlphaType::Unpremul => MojomAlphaType::UNPREMUL,
        sk::AlphaType::Unknown => panic!("an unknown alpha type is not sent"),
    }
}

/// `EnumTraits<skia::mojom::AlphaType, SkAlphaType>::FromMojom`: `None` for
/// `UNKNOWN`.
pub fn alpha_type_from_mojom(alpha_type: MojomAlphaType) -> Option<sk::AlphaType> {
    match alpha_type {
        MojomAlphaType::ALPHA_TYPE_OPAQUE => Some(sk::AlphaType::Opaque),
        MojomAlphaType::PREMUL => Some(sk::AlphaType::Premul),
        MojomAlphaType::UNPREMUL => Some(sk::AlphaType::Unpremul),
        MojomAlphaType::UNKNOWN => None,
    }
}

/// `EnumTraits<skia::mojom::ColorType, SkColorType>::ToMojom`.
///
/// # Panics
///
/// Panics for the color types that are not sent, as in the C++ `NOTREACHED()`.
pub fn color_type_to_mojom(color_type: sk::ColorType) -> MojomColorType {
    match color_type {
        sk::ColorType::Alpha_8 => MojomColorType::ALPHA_8,
        sk::ColorType::RGB_565 => MojomColorType::RGB_565,
        sk::ColorType::ARGB_4444 => MojomColorType::ARGB_4444,
        sk::ColorType::RGBA_8888 => MojomColorType::RGBA_8888,
        sk::ColorType::BGRA_8888 => MojomColorType::BGRA_8888,
        sk::ColorType::Gray_8 => MojomColorType::GRAY_8,
        _ => panic!("this color type is not sent"),
    }
}

/// `EnumTraits<skia::mojom::ColorType, SkColorType>::FromMojom`: `None` for
/// `UNKNOWN` and `DEPRECATED_INDEX_8`.
pub fn color_type_from_mojom(color_type: MojomColorType) -> Option<sk::ColorType> {
    match color_type {
        MojomColorType::ALPHA_8 => Some(sk::ColorType::Alpha_8),
        MojomColorType::RGB_565 => Some(sk::ColorType::RGB_565),
        MojomColorType::ARGB_4444 => Some(sk::ColorType::ARGB_4444),
        MojomColorType::RGBA_8888 => Some(sk::ColorType::RGBA_8888),
        MojomColorType::BGRA_8888 => Some(sk::ColorType::BGRA_8888),
        MojomColorType::GRAY_8 => Some(sk::ColorType::Gray_8),
        MojomColorType::DEPRECATED_INDEX_8 | MojomColorType::UNKNOWN => None,
    }
}

/// The transfer function of a color space, in the order of the mojom array:
/// g, a, b, c, d, e, f.
fn transfer_to_mojom(color_space: &sk::ColorSpace) -> [f32; 7] {
    let t = color_space.transfer;
    [t.g, t.a, t.b, t.c, t.d, t.e, t.f]
}

/// The matrix to XYZ D50 of a color space, row by row.
fn matrix_to_mojom(color_space: &sk::ColorSpace) -> [f32; 9] {
    let rows = color_space.to_xyz_d50.0;
    [
        rows[0][0], rows[0][1], rows[0][2], rows[1][0], rows[1][1], rows[1][2], rows[2][0],
        rows[2][1], rows[2][2],
    ]
}

/// The `SkImageInfo` of `MakeSkImageInfo`. The color space exists only when
/// both the transfer function and the matrix are given.
fn make_sk_image_info(
    color_type: sk::ColorType,
    alpha_type: sk::AlphaType,
    width: u32,
    height: u32,
    color_transfer_function: Option<[f32; 7]>,
    color_to_xyz_matrix: Option<[f32; 9]>,
) -> Option<sk::ImageInfo> {
    // The wire type is uint32, and the Skia type is int: a value that does not
    // fit is invalid.
    let width = i32::try_from(width).ok()?;
    let height = i32::try_from(height).ok()?;
    let color_space = match (color_transfer_function, color_to_xyz_matrix) {
        (Some(t), Some(m)) => Some(sk::ColorSpace {
            transfer: sk::TransferFunction {
                g: t[0],
                a: t[1],
                b: t[2],
                c: t[3],
                d: t[4],
                e: t[5],
                f: t[6],
            },
            to_xyz_d50: sk::Matrix3x3([[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]]),
        }),
        _ => None,
    };
    Some(sk::ImageInfo {
        width,
        height,
        color_type,
        alpha_type,
        color_space,
    })
}

/// `ImageInfo` to `SkImageInfo`: `StructTraits<ImageInfoDataView>::Read`.
pub fn image_info_from_mojom(data: &ImageInfo) -> Option<sk::ImageInfo> {
    let color_type = color_type_from_mojom(data.color_type)?;
    let alpha_type = alpha_type_from_mojom(data.alpha_type)?;
    make_sk_image_info(
        color_type,
        alpha_type,
        data.width,
        data.height,
        data.color_transfer_function,
        data.color_to_xyz_matrix,
    )
}

/// `SkImageInfo` to `ImageInfo`: the `ImageInfoDataView` traits.
///
/// # Panics
///
/// Panics when the width or the height is negative, as in the C++ `CHECK`.
pub fn image_info_to_mojom(info: &sk::ImageInfo) -> ImageInfo {
    let (color_transfer_function, color_to_xyz_matrix) = match &info.color_space {
        Some(space) => (Some(transfer_to_mojom(space)), Some(matrix_to_mojom(space))),
        None => (None, None),
    };
    ImageInfo {
        color_type: color_type_to_mojom(info.color_type),
        alpha_type: alpha_type_to_mojom(info.alpha_type),
        width: u32::try_from(info.width).expect("negative width is invalid"),
        height: u32::try_from(info.height).expect("negative height is invalid"),
        color_transfer_function,
        color_to_xyz_matrix,
    }
}

/// `BitmapN32ImageInfo` to `SkImageInfo`: `Read` of the `BitmapN32ImageInfo`
/// traits, where the color type is N32.
pub fn bitmap_n32_image_info_from_mojom(data: &BitmapN32ImageInfo) -> Option<sk::ImageInfo> {
    let alpha_type = alpha_type_from_mojom(data.alpha_type)?;
    make_sk_image_info(
        sk::N32,
        alpha_type,
        data.width,
        data.height,
        data.color_transfer_function,
        data.color_to_xyz_matrix,
    )
}

/// `SkImageInfo` to `BitmapN32ImageInfo`.
///
/// # Panics
///
/// Panics when the color type is not N32, as in the C++ `CHECK_EQ`, and when
/// the width or the height is negative.
pub fn bitmap_n32_image_info_to_mojom(info: &sk::ImageInfo) -> BitmapN32ImageInfo {
    assert_eq!(
        info.color_type,
        sk::N32,
        "BitmapN32ImageInfo only allows N32"
    );
    let full = image_info_to_mojom(info);
    BitmapN32ImageInfo {
        alpha_type: full.alpha_type,
        width: full.width,
        height: full.height,
        color_transfer_function: full.color_transfer_function,
        color_to_xyz_matrix: full.color_to_xyz_matrix,
    }
}

/// `CreateSkBitmapForPixelData`: a bitmap of `info` with a copy of
/// `pixel_data`. `None` when the size is too large, or when the data is not
/// exactly the size of the pixels.
fn create_sk_bitmap_for_pixel_data(info: sk::ImageInfo, pixel_data: &[u8]) -> Option<sk::Bitmap> {
    // Ensure width and height are reasonable.
    if info.width > MAX_WIDTH || info.height > MAX_HEIGHT {
        return None;
    }

    // The bitmap is allocated with rows that have no padding.
    let mut bitmap = sk::Bitmap::new(info)?;

    // If the image is empty, succeed after setting the image info.
    if info.width == 0 || info.height == 0 {
        return Some(bitmap);
    }

    // If these do not match, the number of bytes sent does not match what the
    // rest of the mojom said there should be.
    if pixel_data.len() != bitmap.pixels().len() {
        return None;
    }

    // A copy, so that the bitmap is stable when the sender changes its data.
    bitmap.pixels_mut().copy_from_slice(pixel_data);
    Some(bitmap)
}

/// `BitmapN32`: `StructTraits<BitmapN32DataView>::Read`.
pub fn bitmap_n32_from_mojom(data: &BitmapN32) -> Option<sk::Bitmap> {
    let info = bitmap_n32_image_info_from_mojom(&data.image_info)?;
    create_sk_bitmap_for_pixel_data(info, &data.pixel_data)
}

/// `BitmapN32` of a bitmap: `pixel_data` requires that the rows have no padding.
///
/// # Panics
///
/// Panics when the rows have padding, as in the C++ `CHECK_EQ`, and under the
/// panics of [`bitmap_n32_image_info_to_mojom`].
pub fn bitmap_n32_to_mojom(bitmap: &sk::Bitmap) -> BitmapN32 {
    BitmapN32 {
        image_info: bitmap_n32_image_info_to_mojom(bitmap.info()),
        pixel_data: pixel_data_of(bitmap),
    }
}

/// The pixels of a bitmap, after the `CHECK_EQ(rowBytes, minRowBytes)`.
///
/// # Panics
///
/// Panics when the rows have padding.
fn pixel_data_of(bitmap: &sk::Bitmap) -> Vec<u8> {
    assert_eq!(
        Some(bitmap.row_bytes()),
        bitmap.info().min_row_bytes(),
        "the rows of a bitmap that is sent have no padding"
    );
    bitmap.pixels().to_vec()
}

/// `BitmapWithArbitraryBpp`: `StructTraits<BitmapWithArbitraryBppDataView>::Read`.
pub fn bitmap_with_arbitrary_bpp_from_mojom(data: &BitmapWithArbitraryBpp) -> Option<sk::Bitmap> {
    let info = image_info_from_mojom(&data.image_info)?;
    create_sk_bitmap_for_pixel_data(info, &data.pixel_data)
}

/// `BitmapWithArbitraryBpp` of a bitmap. `UNUSED_row_bytes` is 0.
///
/// # Panics
///
/// As [`pixel_data_of`] and [`image_info_to_mojom`].
pub fn bitmap_with_arbitrary_bpp_to_mojom(bitmap: &sk::Bitmap) -> BitmapWithArbitraryBpp {
    BitmapWithArbitraryBpp {
        image_info: image_info_to_mojom(bitmap.info()),
        UNUSED_row_bytes: 0,
        pixel_data: pixel_data_of(bitmap),
    }
}

/// `BitmapMappedFromTrustedProcess`: `StructTraits<...>::Read`.
///
/// The pixels are not copied: the bitmap takes them as they are.
pub fn bitmap_mapped_from_trusted_process_from_mojom(
    data: BitmapMappedFromTrustedProcess,
) -> Option<sk::Bitmap> {
    let info = image_info_from_mojom(&data.image_info)?;

    // Ensure width and height are reasonable.
    if info.width > MAX_WIDTH || info.height > MAX_HEIGHT {
        return None;
    }

    // If the image is empty, succeed after setting the image info.
    if info.width == 0 || info.height == 0 {
        return sk::Bitmap::new(info);
    }

    // The rows are tightly packed, so the size is the one of the rows.
    let min_row_bytes = info.min_row_bytes()?;
    // If these do not match, the number of bytes sent does not match what the
    // rest of the mojom said there should be.
    if info.byte_size(min_row_bytes)? != data.pixel_data.len() {
        return None;
    }
    sk::Bitmap::from_pixels(info, min_row_bytes, data.pixel_data)
}

/// `BitmapMappedFromTrustedProcess` of a bitmap. `UNUSED_row_bytes` is 0.
///
/// # Panics
///
/// As [`pixel_data_of`] and [`image_info_to_mojom`].
pub fn bitmap_mapped_from_trusted_process_to_mojom(
    bitmap: &sk::Bitmap,
) -> BitmapMappedFromTrustedProcess {
    BitmapMappedFromTrustedProcess {
        image_info: image_info_to_mojom(bitmap.info()),
        UNUSED_row_bytes: 0,
        pixel_data: pixel_data_of(bitmap),
    }
}

/// `InlineBitmap`: `StructTraits<InlineBitmapDataView>::Read`.
pub fn inline_bitmap_from_mojom(data: &InlineBitmap) -> Option<sk::Bitmap> {
    let info = bitmap_n32_image_info_from_mojom(&data.image_info)?;
    create_sk_bitmap_for_pixel_data(info, &data.pixel_data)
}

/// `InlineBitmap` of a bitmap.
///
/// # Panics
///
/// As [`pixel_data_of`] and [`bitmap_n32_image_info_to_mojom`].
pub fn inline_bitmap_to_mojom(bitmap: &sk::Bitmap) -> InlineBitmap {
    InlineBitmap {
        image_info: bitmap_n32_image_info_to_mojom(bitmap.info()),
        pixel_data: pixel_data_of(bitmap),
    }
}

/// `StructTraits::IsNull` of every bitmap struct: `b.isNull()`.
pub fn bitmap_is_null(bitmap: &sk::Bitmap) -> bool {
    bitmap.is_null()
}

/// `StructTraits::SetToNull` of every bitmap struct: `b->reset()`. The default
/// bitmap is the null one.
pub fn bitmap_set_to_null(bitmap: &mut sk::Bitmap) {
    *bitmap = sk::Bitmap::default();
}

/// `StructTraits::image_info` of every bitmap struct: `b.info()`.
pub fn bitmap_image_info(bitmap: &sk::Bitmap) -> &sk::ImageInfo {
    bitmap.info()
}

/// `StructTraits::UNUSED_row_bytes` of the two bitmap structs that have it. The
/// C++ always returns 0, and the field is not read.
pub fn bitmap_unused_row_bytes(_bitmap: &sk::Bitmap) -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n32_info(width: i32, height: i32) -> sk::ImageInfo {
        sk::ImageInfo::n32_premul(width, height)
    }

    fn n32_mojom_info(width: u32, height: u32) -> BitmapN32ImageInfo {
        BitmapN32ImageInfo {
            alpha_type: MojomAlphaType::PREMUL,
            width,
            height,
            color_transfer_function: None,
            color_to_xyz_matrix: None,
        }
    }

    #[test]
    fn n32_round_trip_keeps_pixels() {
        // A 2x2 bitmap: 8 bytes per row, 8 bytes for the last row too.
        let mut bitmap = sk::Bitmap::new(n32_info(2, 2)).expect("bitmap");
        for (index, byte) in bitmap.pixels_mut().iter_mut().enumerate() {
            *byte = u8::try_from(index).expect("byte");
        }
        let mojom = bitmap_n32_to_mojom(&bitmap);
        assert_eq!(mojom.pixel_data.len(), 16);
        assert_eq!(mojom.image_info.width, 2);
        assert_eq!(mojom.image_info.height, 2);
        assert_eq!(mojom.image_info.alpha_type, MojomAlphaType::PREMUL);

        let read = bitmap_n32_from_mojom(&mojom).expect("read");
        assert_eq!(read.info(), bitmap.info());
        assert_eq!(read.pixels(), bitmap.pixels());
    }

    #[test]
    fn n32_pixel_data_of_wrong_size_is_rejected() {
        let mojom = BitmapN32 {
            image_info: n32_mojom_info(2, 2),
            pixel_data: vec![0; 15],
        };
        assert!(bitmap_n32_from_mojom(&mojom).is_none());
    }

    #[test]
    fn empty_image_takes_no_pixels() {
        let mojom = InlineBitmap {
            image_info: n32_mojom_info(0, 5),
            pixel_data: Vec::new(),
        };
        let read = inline_bitmap_from_mojom(&mojom).expect("read");
        assert_eq!(read.width(), 0);
        assert!(read.pixels().is_empty());
    }

    #[test]
    fn too_wide_image_is_rejected() {
        let mojom = InlineBitmap {
            image_info: n32_mojom_info(64 * 1024 + 1, 1),
            pixel_data: Vec::new(),
        };
        assert!(inline_bitmap_from_mojom(&mojom).is_none());
    }

    #[test]
    fn width_that_does_not_fit_an_int_is_rejected() {
        let mojom = InlineBitmap {
            image_info: n32_mojom_info(u32::MAX, 1),
            pixel_data: Vec::new(),
        };
        assert!(inline_bitmap_from_mojom(&mojom).is_none());
    }

    #[test]
    fn unknown_alpha_and_deprecated_color_types_are_rejected() {
        let mut info = n32_mojom_info(1, 1);
        info.alpha_type = MojomAlphaType::UNKNOWN;
        assert!(bitmap_n32_image_info_from_mojom(&info).is_none());

        let image = ImageInfo {
            color_type: MojomColorType::DEPRECATED_INDEX_8,
            alpha_type: MojomAlphaType::PREMUL,
            width: 1,
            height: 1,
            color_transfer_function: None,
            color_to_xyz_matrix: None,
        };
        assert!(image_info_from_mojom(&image).is_none());
    }

    #[test]
    fn color_space_needs_both_transfer_function_and_matrix() {
        let transfer = Some([2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let matrix = Some([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let with_both = make_sk_image_info(
            sk::ColorType::Gray_8,
            sk::AlphaType::Opaque,
            1,
            1,
            transfer,
            matrix,
        )
        .expect("info");
        assert!(with_both.color_space.is_some());
        let with_one = make_sk_image_info(
            sk::ColorType::Gray_8,
            sk::AlphaType::Opaque,
            1,
            1,
            transfer,
            None,
        )
        .expect("info");
        assert!(with_one.color_space.is_none());
    }

    #[test]
    fn color_space_round_trips() {
        let info = make_sk_image_info(
            sk::ColorType::RGBA_8888,
            sk::AlphaType::Unpremul,
            1,
            1,
            Some([2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]),
        )
        .expect("info");
        let mojom = image_info_to_mojom(&info);
        assert_eq!(
            mojom.color_transfer_function,
            Some([2.2, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        );
        assert_eq!(
            mojom.color_to_xyz_matrix,
            Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0])
        );
        assert_eq!(image_info_from_mojom(&mojom), Some(info));
    }

    #[test]
    fn mapped_bitmap_takes_pixels_without_copy_and_checks_size() {
        let mojom = BitmapMappedFromTrustedProcess {
            image_info: ImageInfo {
                color_type: MojomColorType::BGRA_8888,
                alpha_type: MojomAlphaType::PREMUL,
                width: 1,
                height: 2,
                color_transfer_function: None,
                color_to_xyz_matrix: None,
            },
            UNUSED_row_bytes: 0,
            pixel_data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        let read = bitmap_mapped_from_trusted_process_from_mojom(mojom.clone()).expect("read");
        assert_eq!(read.pixels(), &[1, 2, 3, 4, 5, 6, 7, 8]);

        let mut short = mojom;
        short.pixel_data.pop();
        assert!(bitmap_mapped_from_trusted_process_from_mojom(short).is_none());
    }

    #[test]
    fn arbitrary_bpp_bitmap_round_trips() {
        let info = sk::ImageInfo {
            width: 2,
            height: 1,
            color_type: sk::ColorType::Gray_8,
            alpha_type: sk::AlphaType::Opaque,
            color_space: None,
        };
        let bitmap = sk::Bitmap::from_pixels(info, 2, vec![9, 8]).expect("bitmap");
        let mojom = bitmap_with_arbitrary_bpp_to_mojom(&bitmap);
        assert_eq!(mojom.image_info.color_type, MojomColorType::GRAY_8);
        assert_eq!(mojom.UNUSED_row_bytes, 0);
        let read = bitmap_with_arbitrary_bpp_from_mojom(&mojom).expect("read");
        assert_eq!(read.pixels(), &[9, 8]);
    }

    /// `SK_ColorYELLOW` of an opaque N32 premultiplied pixel, in BGRA order.
    const YELLOW_BGRA: [u8; 4] = [0x00, 0xFF, 0xFF, 0xFF];

    /// The color space that the tests use. The named Skia gamuts and transfer
    /// functions are not in the source tree, so the values are these.
    fn test_color_space() -> sk::ColorSpace {
        sk::ColorSpace {
            transfer: sk::TransferFunction {
                g: 2.2,
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 0.0,
                e: 0.0,
                f: 0.0,
            },
            to_xyz_d50: sk::Matrix3x3([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]),
        }
    }

    /// `eraseColor(SK_ColorYELLOW)`.
    fn erase_yellow(bitmap: &mut sk::Bitmap) {
        for pixel in bitmap.pixels_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&YELLOW_BGRA);
        }
    }

    /// `erase(SK_ColorTRANSPARENT, SkIRect::MakeXYWH(0, 1, 2, 3))` after the
    /// yellow fill: columns 0 and 1 of rows 1 to 3 are cleared.
    fn erase_transparent_corner(bitmap: &mut sk::Bitmap) {
        let row_bytes = bitmap.row_bytes();
        for y in 1..4 {
            for x in 0..2 {
                let offset = y * row_bytes + x * 4;
                bitmap.pixels_mut()[offset..offset + 4].copy_from_slice(&[0; 4]);
            }
        }
    }

    /// The bitmap of the `Bitmap` test: a 10 by 5 N32 premultiplied bitmap.
    fn bitmap_of_the_round_trip_test() -> sk::Bitmap {
        let info = sk::ImageInfo {
            width: 10,
            height: 5,
            color_type: sk::N32,
            alpha_type: sk::AlphaType::Premul,
            color_space: Some(test_color_space()),
        };
        let mut bitmap = sk::Bitmap::new(info).expect("bitmap");
        erase_yellow(&mut bitmap);
        erase_transparent_corner(&mut bitmap);
        bitmap
    }

    fn assert_same_bitmap(output: &sk::Bitmap, input: &sk::Bitmap) {
        assert_eq!(input.info(), output.info());
        assert_eq!(input.row_bytes(), output.row_bytes());
        assert_eq!(input.pixels(), output.pixels());
    }

    /// `ConstructBitmapN32`: the mojom value, without the checks of the traits.
    fn mojom_bitmap_n32(width: u32, height: u32, pixel_data: Vec<u8>) -> BitmapN32 {
        BitmapN32 {
            image_info: n32_mojom_info(width, height),
            pixel_data,
        }
    }

    fn mojom_bitmap_with_arbitrary_bpp(
        width: u32,
        height: u32,
        unused_row_bytes: u64,
        pixel_data: Vec<u8>,
    ) -> BitmapWithArbitraryBpp {
        BitmapWithArbitraryBpp {
            image_info: n32_mojom_image_info(width, height),
            UNUSED_row_bytes: unused_row_bytes,
            pixel_data,
        }
    }

    fn mojom_bitmap_mapped(
        width: u32,
        height: u32,
        unused_row_bytes: u64,
        pixel_data: Vec<u8>,
    ) -> BitmapMappedFromTrustedProcess {
        BitmapMappedFromTrustedProcess {
            image_info: n32_mojom_image_info(width, height),
            UNUSED_row_bytes: unused_row_bytes,
            pixel_data,
        }
    }

    fn mojom_inline_bitmap(width: u32, height: u32, pixel_data: Vec<u8>) -> InlineBitmap {
        InlineBitmap {
            image_info: n32_mojom_info(width, height),
            pixel_data,
        }
    }

    fn n32_mojom_image_info(width: u32, height: u32) -> ImageInfo {
        ImageInfo {
            color_type: MojomColorType::BGRA_8888,
            alpha_type: MojomAlphaType::PREMUL,
            width,
            height,
            color_transfer_function: None,
            color_to_xyz_matrix: None,
        }
    }

    /// `StructTraitsTest.ImageInfo`, with a custom color space in place of the
    /// named one of the C++ test, and the case without a color space.
    #[test]
    fn image_info_round_trips() {
        let input = sk::ImageInfo {
            width: 34,
            height: 56,
            color_type: sk::ColorType::Gray_8,
            alpha_type: sk::AlphaType::Unpremul,
            color_space: Some(test_color_space()),
        };
        let output = image_info_from_mojom(&image_info_to_mojom(&input)).expect("read");
        assert_eq!(input, output);

        let input = sk::ImageInfo {
            width: 54,
            height: 43,
            color_type: sk::ColorType::RGBA_8888,
            alpha_type: sk::AlphaType::Premul,
            color_space: None,
        };
        let output = image_info_from_mojom(&image_info_to_mojom(&input)).expect("read");
        assert!(output.color_space.is_none());
        assert_eq!(input, output);
    }

    /// `StructTraitsTest.ImageInfoCustomColorSpace`.
    #[test]
    fn image_info_custom_color_space() {
        let input = sk::ImageInfo {
            width: 12,
            height: 34,
            color_type: sk::ColorType::RGBA_8888,
            alpha_type: sk::AlphaType::Unpremul,
            color_space: Some(sk::ColorSpace {
                transfer: sk::TransferFunction {
                    g: 0.1,
                    a: 0.2,
                    b: 0.3,
                    c: 0.4,
                    d: 0.5,
                    e: 0.6,
                    f: 0.7,
                },
                to_xyz_d50: sk::Matrix3x3([[0.1, 0.2, 0.3], [0.4, 0.5, 0.6], [0.7, 0.8, 0.9]]),
            }),
        };
        let output = image_info_from_mojom(&image_info_to_mojom(&input)).expect("read");
        assert!(output.color_space.is_some());
        assert_eq!(input, output);
    }

    /// `StructTraitsTest.ImageInfoOverflowSizeWithoutStructTrait`: a width
    /// that does not fit an `int` is rejected on the receiving side.
    #[test]
    fn image_info_overflow_size_is_rejected_when_read() {
        let mojom = ImageInfo {
            color_type: MojomColorType::GRAY_8,
            alpha_type: MojomAlphaType::UNPREMUL,
            width: u32::MAX,
            height: u32::MAX,
            color_transfer_function: None,
            color_to_xyz_matrix: None,
        };
        assert!(image_info_from_mojom(&mojom).is_none());
    }

    /// `StructTraitsTest.ImageInfoOverflowSizeWithStructTrait`: a negative size
    /// crashes when it is sent.
    #[test]
    #[should_panic(expected = "negative width is invalid")]
    fn image_info_overflow_size_is_rejected_when_sent() {
        let input = sk::ImageInfo {
            width: -1,
            height: -1,
            color_type: sk::ColorType::Gray_8,
            alpha_type: sk::AlphaType::Unpremul,
            color_space: Some(test_color_space()),
        };
        image_info_to_mojom(&input);
    }

    /// `StructTraitsTest.Bitmap`: each of the four bitmap types keeps the
    /// info, the row bytes and the pixels.
    #[test]
    fn bitmap_round_trips_through_all_four_types() {
        let input = bitmap_of_the_round_trip_test();

        let output = bitmap_n32_from_mojom(&bitmap_n32_to_mojom(&input)).expect("read");
        assert_same_bitmap(&output, &input);

        let output =
            bitmap_with_arbitrary_bpp_from_mojom(&bitmap_with_arbitrary_bpp_to_mojom(&input))
                .expect("read");
        assert_same_bitmap(&output, &input);

        let output = bitmap_mapped_from_trusted_process_from_mojom(
            bitmap_mapped_from_trusted_process_to_mojom(&input),
        )
        .expect("read");
        assert_same_bitmap(&output, &input);

        let output = inline_bitmap_from_mojom(&inline_bitmap_to_mojom(&input)).expect("read");
        assert_same_bitmap(&output, &input);
    }

    /// `StructTraitsTest.BitmapNull`. The C++ test sends a null `SkBitmap` as
    /// a null pointer, which the Rust mojom types do not have. The test checks
    /// `IsNull` and `SetToNull` instead.
    #[test]
    fn bitmap_null_is_null_and_resets_to_the_default_info() {
        let input = sk::Bitmap::default();
        assert!(bitmap_is_null(&input));

        let mut output = bitmap_of_the_round_trip_test();
        assert!(!bitmap_is_null(&output));
        bitmap_set_to_null(&mut output);
        assert!(bitmap_is_null(&output));
        assert_eq!(output.info().alpha_type, sk::AlphaType::Unknown);
        assert_eq!(output.info().color_type, sk::ColorType::Unknown);
        assert_eq!(output.row_bytes(), 0);
    }

    /// `StructTraitsTest.InlineBitmapSerializeToString`. The wire encoding is
    /// not in this crate: the test runs the conversion on the N32 bitmap.
    #[test]
    fn inline_bitmap_serialize_to_string() {
        let mut input = sk::Bitmap::new(sk::ImageInfo::n32_premul(10, 5)).expect("bitmap");
        erase_yellow(&mut input);
        let output = inline_bitmap_from_mojom(&inline_bitmap_to_mojom(&input)).expect("read");
        assert_same_bitmap(&output, &input);
    }

    /// `StructTraitsTest.VerifyMojomConstruction`.
    #[test]
    fn manually_constructed_mojom_values_are_read() {
        let pixels = vec![1, 2, 3, 4];
        assert!(bitmap_n32_from_mojom(&mojom_bitmap_n32(1, 1, pixels.clone())).is_some());
        assert!(
            bitmap_with_arbitrary_bpp_from_mojom(&mojom_bitmap_with_arbitrary_bpp(
                1,
                1,
                0,
                pixels.clone()
            ))
            .is_some()
        );
        assert!(
            bitmap_mapped_from_trusted_process_from_mojom(mojom_bitmap_mapped(
                1,
                1,
                0,
                pixels.clone()
            ))
            .is_some()
        );
        assert!(inline_bitmap_from_mojom(&mojom_inline_bitmap(1, 1, pixels)).is_some());
    }

    /// `StructTraitsTest.BitmapTooWideToSerialize` and
    /// `BitmapTooTallToSerialize`: a bitmap over 64 * 1024 in one size is not
    /// read by any of the four types.
    #[test]
    fn bitmap_too_large_is_not_read() {
        let check = |width: i32, height: i32| {
            let info = sk::ImageInfo {
                width,
                height,
                color_type: sk::N32,
                alpha_type: sk::AlphaType::Unpremul,
                color_space: None,
            };
            let mut input = sk::Bitmap::new(info).expect("bitmap");
            erase_yellow(&mut input);
            assert!(bitmap_n32_from_mojom(&bitmap_n32_to_mojom(&input)).is_none());
            assert!(
                bitmap_with_arbitrary_bpp_from_mojom(&bitmap_with_arbitrary_bpp_to_mojom(&input))
                    .is_none()
            );
            assert!(bitmap_mapped_from_trusted_process_from_mojom(
                bitmap_mapped_from_trusted_process_to_mojom(&input)
            )
            .is_none());
            assert!(inline_bitmap_from_mojom(&inline_bitmap_to_mojom(&input)).is_none());
        };
        check(64 * 1024 + 1, 1);
        check(1, 64 * 1024 + 1);
    }

    /// A 8 by 5 premultiplied N32 bitmap whose rows have 4 bytes of padding.
    fn bitmap_with_padded_rows() -> sk::Bitmap {
        let info = sk::ImageInfo {
            width: 8,
            height: 5,
            color_type: sk::N32,
            alpha_type: sk::AlphaType::Premul,
            color_space: None,
        };
        let row_bytes = info.min_row_bytes().expect("row bytes") + 4;
        let size = info.byte_size(row_bytes).expect("size");
        sk::Bitmap::from_pixels(info, row_bytes, vec![0; size]).expect("bitmap")
    }

    /// `BitmapSerializeInvalidRowBytes_*`: rows with padding are not sent.
    #[test]
    #[should_panic(expected = "no padding")]
    fn bitmap_serialize_invalid_row_bytes_bitmap_n32() {
        bitmap_n32_to_mojom(&bitmap_with_padded_rows());
    }

    #[test]
    #[should_panic(expected = "no padding")]
    fn bitmap_serialize_invalid_row_bytes_bitmap_with_arbitrary_bpp() {
        bitmap_with_arbitrary_bpp_to_mojom(&bitmap_with_padded_rows());
    }

    #[test]
    #[should_panic(expected = "no padding")]
    fn bitmap_serialize_invalid_row_bytes_bitmap_mapped_from_trusted_process() {
        bitmap_mapped_from_trusted_process_to_mojom(&bitmap_with_padded_rows());
    }

    #[test]
    #[should_panic(expected = "no padding")]
    fn bitmap_serialize_invalid_row_bytes_inline_bitmap() {
        inline_bitmap_to_mojom(&bitmap_with_padded_rows());
    }

    /// An A8 bitmap of 10 by 5 pixels.
    fn a8_bitmap() -> sk::Bitmap {
        let info = sk::ImageInfo {
            width: 10,
            height: 5,
            color_type: sk::ColorType::Alpha_8,
            alpha_type: sk::AlphaType::Premul,
            color_space: None,
        };
        sk::Bitmap::new(info).expect("bitmap")
    }

    /// `BitmapSerializeInvalidColorType_BitmapN32` and `_InlineBitmap`: only
    /// N32 bitmaps are sent as those types.
    #[test]
    #[should_panic(expected = "BitmapN32ImageInfo only allows N32")]
    fn bitmap_serialize_invalid_color_type_bitmap_n32() {
        bitmap_n32_to_mojom(&a8_bitmap());
    }

    #[test]
    #[should_panic(expected = "BitmapN32ImageInfo only allows N32")]
    fn bitmap_serialize_invalid_color_type_inline_bitmap() {
        inline_bitmap_to_mojom(&a8_bitmap());
    }

    /// The arbitrary format types accept any color type.
    #[test]
    fn bitmap_serialize_any_color_type_with_arbitrary_bpp() {
        let bitmap = a8_bitmap();
        let mojom = bitmap_with_arbitrary_bpp_to_mojom(&bitmap);
        assert_eq!(mojom.image_info.color_type, MojomColorType::ALPHA_8);
        let mojom = bitmap_mapped_from_trusted_process_to_mojom(&bitmap);
        assert_eq!(mojom.image_info.color_type, MojomColorType::ALPHA_8);
    }

    /// `StructTraitsTest.BitmapDeserializeIgnoresRowBytes`: the row bytes of
    /// the mojom value are not used, and the minimum row bytes are taken.
    #[test]
    fn bitmap_deserialize_ignores_row_bytes() {
        let output = bitmap_with_arbitrary_bpp_from_mojom(&mojom_bitmap_with_arbitrary_bpp(
            1,
            1,
            8,
            vec![1, 2, 3, 4],
        ))
        .expect("read");
        assert_eq!(4, output.row_bytes());

        let output = bitmap_mapped_from_trusted_process_from_mojom(mojom_bitmap_mapped(
            1,
            1,
            8,
            vec![1, 2, 3, 4],
        ))
        .expect("read");
        assert_eq!(4, output.row_bytes());
    }

    /// `InlineBitmapDeserializeTooFewBytes`: the info claims 8 bytes, and the
    /// pixels have 4. No type is read.
    #[test]
    fn inline_bitmap_deserialize_too_few_bytes() {
        let pixels = vec![1, 2, 3, 4];
        assert!(bitmap_n32_from_mojom(&mojom_bitmap_n32(2, 1, pixels.clone())).is_none());
        assert!(
            bitmap_with_arbitrary_bpp_from_mojom(&mojom_bitmap_with_arbitrary_bpp(
                2,
                1,
                0,
                pixels.clone()
            ))
            .is_none()
        );
        assert!(
            bitmap_mapped_from_trusted_process_from_mojom(mojom_bitmap_mapped(
                2,
                1,
                0,
                pixels.clone()
            ))
            .is_none()
        );
        assert!(inline_bitmap_from_mojom(&mojom_inline_bitmap(2, 1, pixels)).is_none());
    }

    /// `InlineBitmapDeserializeTooManyBytes`: the info claims 4 bytes, and the
    /// pixels have 8. No type is read.
    #[test]
    fn inline_bitmap_deserialize_too_many_bytes() {
        let pixels = vec![1, 2, 3, 4, 5, 6, 7, 8];
        assert!(bitmap_n32_from_mojom(&mojom_bitmap_n32(1, 1, pixels.clone())).is_none());
        assert!(
            bitmap_with_arbitrary_bpp_from_mojom(&mojom_bitmap_with_arbitrary_bpp(
                1,
                1,
                0,
                pixels.clone()
            ))
            .is_none()
        );
        assert!(
            bitmap_mapped_from_trusted_process_from_mojom(mojom_bitmap_mapped(
                1,
                1,
                0,
                pixels.clone()
            ))
            .is_none()
        );
        assert!(inline_bitmap_from_mojom(&mojom_inline_bitmap(1, 1, pixels)).is_none());
    }
}
