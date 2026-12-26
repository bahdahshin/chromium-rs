// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shared_image/copy_image_plane.h` and `.cc`: copies
//! one plane of an image, row by row, between two buffers with different row
//! strides.
//!
//! The C++ calls `libyuv::CopyPlane`. That is a row copy with a flip for a
//! negative height, and it is written here, since it has no other logic. The
//! C++ pointer overloads are slices here, so the bounds that the C++ leaves to
//! the caller are checked.

/// `ComputeBytesToCopy`: the number of bytes that the plane spans in the
/// buffer, which is the stride times the rows before the last one, plus the
/// width of the last row.
///
/// # Panics
///
/// Panics when the count does not fit in 32 bits, which the C++ CHECKs.
fn compute_bytes_to_copy(stride_bytes: i32, row_width_bytes: i32, height: i32) -> usize {
    // A negative height flips the image, and the absolute value is used.
    let rows = height.unsigned_abs();
    assert!(rows >= 1, "the height must not be zero");
    let rows_before_last = i64::from(rows) - 1;
    let total = i64::from(stride_bytes) * rows_before_last + i64::from(row_width_bytes);
    // The C++ computes the count as an `int`, and its checked arithmetic fails
    // when the count does not fit.
    let total = i32::try_from(total).expect("the plane does not fit in 32 bits");
    usize::try_from(total).expect("the plane does not fit in the buffer")
}

/// `libyuv::CopyPlane`: copies `height` rows of `width` bytes. The source rows
/// are `src_stride` bytes apart, and so are the destination rows. A negative
/// height copies the source rows in reverse order, and the destination is
/// written in order.
fn copy_plane(
    src: &[u8],
    src_stride: usize,
    dst: &mut [u8],
    dst_stride: usize,
    width: usize,
    height: i32,
) {
    let rows = height.unsigned_abs() as usize;
    for row in 0..rows {
        let src_row = if height < 0 { rows - 1 - row } else { row };
        let src_start = src_row * src_stride;
        let dst_start = row * dst_stride;
        dst[dst_start..dst_start + width].copy_from_slice(&src[src_start..src_start + width]);
    }
}

/// `CopyImagePlane(src_data, src_stride_bytes, dst_data, dst_stride_bytes,
/// row_width_bytes, height)`, for buffers without a size.
///
/// The buffers are slices here, so the rows must fit in them.
///
/// # Panics
///
/// Panics when a stride is less than the row width, or when a row is outside a
/// buffer.
pub fn copy_image_plane(
    src_data: &[u8],
    src_stride_bytes: i32,
    dst_data: &mut [u8],
    dst_stride_bytes: i32,
    row_width_bytes: i32,
    height: i32,
) {
    assert!(
        src_stride_bytes >= row_width_bytes,
        "the source stride is too small"
    );
    assert!(
        dst_stride_bytes >= row_width_bytes,
        "the destination stride is too small"
    );
    if row_width_bytes <= 0 || height == 0 {
        return;
    }
    // The strides are at least the row width, which is positive here.
    let src_stride = src_stride_bytes as usize;
    let dst_stride = dst_stride_bytes as usize;
    let width = row_width_bytes as usize;
    let src_needed = compute_bytes_to_copy(src_stride_bytes, row_width_bytes, height);
    let dst_needed = compute_bytes_to_copy(dst_stride_bytes, row_width_bytes, height);
    assert!(
        src_data.len() >= src_needed,
        "the source is too small for the plane"
    );
    assert!(
        dst_data.len() >= dst_needed,
        "the destination is too small for the plane"
    );
    copy_plane(src_data, src_stride, dst_data, dst_stride, width, height);
}

/// `CopyImagePlane(span src_data, src_stride_bytes, span dst_data,
/// dst_stride_bytes, row_width_bytes, height)`.
///
/// # Panics
///
/// Panics when a stride is less than the row width, or when a span is smaller
/// than the plane. The C++ CHECKs both.
pub fn copy_image_plane_span(
    src_data: &[u8],
    src_stride_bytes: i32,
    dst_data: &mut [u8],
    dst_stride_bytes: i32,
    row_width_bytes: i32,
    height: i32,
) {
    if row_width_bytes <= 0 || height == 0 {
        // No bytes are copied, so there is no validation either.
        return;
    }
    assert!(
        src_stride_bytes >= row_width_bytes,
        "the source stride is too small"
    );
    assert!(
        dst_stride_bytes >= row_width_bytes,
        "the destination stride is too small"
    );
    let src_needed = compute_bytes_to_copy(src_stride_bytes, row_width_bytes, height);
    let dst_needed = compute_bytes_to_copy(dst_stride_bytes, row_width_bytes, height);
    assert!(
        src_data.len() >= src_needed,
        "the source is too small for the plane"
    );
    assert!(
        dst_data.len() >= dst_needed,
        "the destination is too small for the plane"
    );
    copy_plane(
        src_data,
        src_stride_bytes as usize,
        dst_data,
        dst_stride_bytes as usize,
        row_width_bytes as usize,
        height,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_rows_with_padding() {
        // Two rows of three bytes, with a stride of four.
        let src = [1, 2, 3, 0, 4, 5, 6, 0];
        let mut dst = [9u8; 8];
        copy_image_plane_span(&src, 4, &mut dst, 4, 3, 2);
        assert_eq!(dst, [1, 2, 3, 9, 4, 5, 6, 9]);
    }

    #[test]
    fn negative_height_flips_the_source_rows() {
        let src = [1, 2, 3, 0, 4, 5, 6, 0];
        let mut dst = [9u8; 8];
        copy_image_plane_span(&src, 4, &mut dst, 4, 3, -2);
        assert_eq!(dst, [4, 5, 6, 9, 1, 2, 3, 9]);
    }

    #[test]
    fn zero_height_or_width_copies_nothing() {
        let src = [1u8; 4];
        let mut dst = [9u8; 4];
        copy_image_plane_span(&src, 2, &mut dst, 2, 2, 0);
        copy_image_plane_span(&src, 2, &mut dst, 2, 0, 2);
        assert_eq!(dst, [9, 9, 9, 9]);
    }

    #[test]
    fn plane_size_is_stride_times_rows_minus_one_plus_width() {
        assert_eq!(compute_bytes_to_copy(4, 3, 2), 7);
        assert_eq!(compute_bytes_to_copy(4, 3, -2), 7);
        assert_eq!(compute_bytes_to_copy(4, 3, 1), 3);
    }

    #[test]
    #[should_panic(expected = "source is too small")]
    fn span_source_must_hold_the_plane() {
        let src = [0u8; 6];
        let mut dst = [0u8; 8];
        copy_image_plane_span(&src, 4, &mut dst, 4, 3, 2);
    }

    #[test]
    #[should_panic(expected = "stride is too small")]
    fn stride_must_hold_a_row() {
        let src = [0u8; 8];
        let mut dst = [0u8; 8];
        copy_image_plane_span(&src, 2, &mut dst, 4, 3, 2);
    }

    #[test]
    fn raw_overload_copies_the_same_bytes() {
        let src = [1, 2, 3, 0, 4, 5, 6, 0];
        let mut dst = [9u8; 8];
        copy_image_plane(&src, 4, &mut dst, 4, 3, 2);
        assert_eq!(dst, [1, 2, 3, 9, 4, 5, 6, 9]);
    }

    #[test]
    #[should_panic(expected = "32 bits")]
    fn plane_count_must_fit_in_32_bits() {
        // 2^30 * 3 + 4 does not fit in the `int` of the C++ count.
        let src = [0u8; 8];
        let mut dst = [0u8; 8];
        copy_image_plane_span(&src, 1 << 30, &mut dst, 1 << 30, 4, 4);
    }
}
