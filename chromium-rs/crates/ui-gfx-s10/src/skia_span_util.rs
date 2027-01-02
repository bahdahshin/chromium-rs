// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/skia_span_util.h` and `.cc`: byte views of Skia pixel memory and of
//! `SkData`, and the two `SkData` constructors.
//!
//! An `SkPixmap` is not a type of `third-party-api`. Its functions take the
//! image info, the row bytes and the pixel memory, which are what the C++
//! pixmap holds. `SkData` is not in `third-party-api` either: it is a trait
//! with the two operations that the C++ code uses.

use std::rc::Rc;

use third_party_api::skia::ImageInfo;

/// `SkPixmapToSpan`: the bytes of the pixels of a pixmap with `info` and
/// `row_bytes`. The span has `ImageInfo::byte_size` bytes, which do not include
/// the padding after the last row. An empty slice is given when the size does
/// not fit in `usize`, and when `pixels` is shorter than the size.
pub fn sk_pixmap_to_span<'a>(info: &ImageInfo, row_bytes: usize, pixels: &'a [u8]) -> &'a [u8] {
    let Some(size) = info.byte_size(row_bytes) else {
        return &[];
    };
    pixels.get(..size).unwrap_or(&[])
}

/// `SkPixmapToWritableSpan`: the same as [`sk_pixmap_to_span`], for writing.
pub fn sk_pixmap_to_writable_span<'a>(
    info: &ImageInfo,
    row_bytes: usize,
    pixels: &'a mut [u8],
) -> &'a mut [u8] {
    let Some(size) = info.byte_size(row_bytes) else {
        return &mut [];
    };
    pixels.get_mut(..size).unwrap_or(&mut [])
}

/// The bytes of an `SkData`.
pub trait SkDataBytes {
    /// The bytes that the data holds.
    fn bytes(&self) -> &[u8];
}

impl SkDataBytes for [u8] {
    fn bytes(&self) -> &[u8] {
        self
    }
}

impl SkDataBytes for Vec<u8> {
    fn bytes(&self) -> &[u8] {
        self
    }
}

/// `SkDataToSpan(const SkData*)`: the bytes of the data, or an empty slice for
/// no data. `sk_sp<const SkData>` is the same, with `Option<&D>` for the
/// pointer.
pub fn sk_data_to_span<D: SkDataBytes + ?Sized>(data: Option<&D>) -> &[u8] {
    data.map_or(&[], |data| data.bytes())
}

/// The two `SkData` constructors that `skia_span_util` wraps. `SkData` is
/// not in `third-party-api`, so the caller supplies the type.
pub trait SkDataFactory {
    /// The `SkData` type. It is reference counted in C++.
    type Data;

    /// `SkData::MakeWithCopy(data, size)`: the data holds a copy of `bytes`.
    fn make_with_copy(&self, bytes: &[u8]) -> Self::Data;

    /// `SkData::MakeWithoutCopy(data, size)`: the data uses the memory of
    /// `bytes` without copying it. The buffer is shared, so the data keeps it
    /// alive.
    fn make_without_copy(&self, bytes: Rc<[u8]>) -> Self::Data;
}

/// `MakeSkDataFromSpanWithCopy(data)`.
pub fn make_sk_data_from_span_with_copy<F: SkDataFactory>(factory: &F, data: &[u8]) -> F::Data {
    factory.make_with_copy(data)
}

/// `MakeSkDataFromSpanWithoutCopy(data)`. The span is a shared buffer, which
/// the data keeps alive.
pub fn make_sk_data_from_span_without_copy<F: SkDataFactory>(
    factory: &F,
    data: Rc<[u8]>,
) -> F::Data {
    factory.make_without_copy(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::ColorType;

    fn info(width: i32, height: i32) -> ImageInfo {
        ImageInfo::n32_premul(width, height)
    }

    #[test]
    fn pixmap_span_excludes_the_padding_after_the_last_row() {
        // Four bytes a pixel: 2 pixels a row is 8 bytes, with 4 bytes of
        // padding after each row. The last row has no padding.
        let pixels: Vec<u8> = (0..32).collect();
        let span = sk_pixmap_to_span(&info(2, 3), 12, &pixels);
        assert_eq!(span.len(), 2 * 12 + 8);
        assert_eq!(span[0], 0);
        assert_eq!(span[span.len() - 1], 31);
    }

    #[test]
    fn pixmap_span_is_empty_for_zero_height_and_for_short_memory() {
        let pixels = vec![0u8; 4];
        assert!(sk_pixmap_to_span(&info(1, 0), 4, &pixels).is_empty());
        assert!(sk_pixmap_to_span(&info(2, 2), 8, &pixels).is_empty());
    }

    #[test]
    fn pixmap_span_is_empty_when_the_size_overflows() {
        let pixels = vec![0u8; 4];
        assert!(sk_pixmap_to_span(&info(1, 2), usize::MAX, &pixels).is_empty());
    }

    #[test]
    fn writable_pixmap_span_writes_the_pixels() {
        let mut pixels = vec![0u8; 12];
        let span = sk_pixmap_to_writable_span(&info(1, 3), 4, &mut pixels);
        assert_eq!(span.len(), 2 * 4 + 4);
        span[0] = 7;
        span[span.len() - 1] = 9;
        assert_eq!(pixels[0], 7);
        assert_eq!(pixels[11], 9);
    }

    #[test]
    fn color_type_is_used_for_the_row_size() {
        let info = ImageInfo {
            width: 3,
            height: 1,
            color_type: ColorType::Alpha_8,
            alpha_type: third_party_api::skia::AlphaType::Premul,
            color_space: None,
        };
        let pixels = vec![1u8; 3];
        assert_eq!(sk_pixmap_to_span(&info, 3, &pixels), &[1, 1, 1]);
    }

    #[test]
    fn data_to_span_gives_the_bytes_or_nothing() {
        let data: Vec<u8> = vec![4, 5, 6];
        assert_eq!(sk_data_to_span(Some(&data)), &[4, 5, 6]);
        assert!(sk_data_to_span::<Vec<u8>>(None).is_empty());
        let slice: &[u8] = &[8];
        assert_eq!(sk_data_to_span(Some(slice)), &[8]);
    }

    /// Records which constructor was used, and gives the data back as bytes.
    struct FakeFactory;

    impl SkDataFactory for FakeFactory {
        type Data = (bool, Vec<u8>);

        fn make_with_copy(&self, bytes: &[u8]) -> Self::Data {
            (true, bytes.to_vec())
        }

        fn make_without_copy(&self, bytes: Rc<[u8]>) -> Self::Data {
            (false, bytes.to_vec())
        }
    }

    #[test]
    fn make_with_copy_and_without_copy_use_their_constructors() {
        let copied = make_sk_data_from_span_with_copy(&FakeFactory, &[1, 2]);
        assert_eq!(copied, (true, vec![1, 2]));
        let shared = make_sk_data_from_span_without_copy(&FakeFactory, Rc::from(&[3u8, 4][..]));
        assert_eq!(shared, (false, vec![3, 4]));
    }
}
