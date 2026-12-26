// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/util.h` and `.cc`.
//!
//! `webrtc::DesktopSize` and `webrtc::DesktopRect` are the plain structs of
//! `chromium-mojom`, and the methods that the C++ code calls are written here
//! as small functions. A `DesktopRect` stores its `right` and `bottom` edges
//! as the C++ `right()` and `bottom()` accessors return them.

use chromium_mojom::remoting::host::mojom::webrtc_types::{DesktopRect, DesktopSize};
use gpu_command_buffer_s6::cpu_utils::get_simd_memory_alignment;

/// Returns `webrtc::DesktopSize::is_empty()`: a width or height that is not
/// positive.
pub fn desktop_size_is_empty(size: &DesktopSize) -> bool {
    size.width <= 0 || size.height <= 0
}

/// Returns `webrtc::DesktopRect::MakeLTRB`.
pub fn desktop_rect_make_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> DesktopRect {
    DesktopRect {
        left,
        top,
        right,
        bottom,
    }
}

/// Returns `webrtc::DesktopRect::IntersectWith` as a new rect. The result is
/// the empty rect `(0, 0, 0, 0)` when the two rects do not overlap.
fn desktop_rect_intersection(a: &DesktopRect, b: &DesktopRect) -> DesktopRect {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    if left < right && top < bottom {
        desktop_rect_make_ltrb(left, top, right, bottom)
    } else {
        DesktopRect::default()
    }
}

/// Clears the lowest bit: `RoundToTwosMultiple`.
pub fn round_to_twos_multiple(x: i32) -> i32 {
    x & !1
}

/// Returns the largest size with the aspect ratio of `size` that fits in
/// `max_size`, or an empty size if either input is empty.
pub fn scale_size_to_fit(size: &DesktopSize, max_size: &DesktopSize) -> DesktopSize {
    if desktop_size_is_empty(size) || desktop_size_is_empty(max_size) {
        return DesktopSize::default();
    }

    let width = i64::from(size.width);
    let height = i64::from(size.height);
    let max_width = i64::from(max_size.width);
    let max_height = i64::from(max_size.height);

    if width <= max_width && height <= max_height {
        return size.clone();
    }

    // Compare the scale factors (max_width / width) and (max_height / height)
    // by cross-multiplication, so that no floating-point rounding is needed.
    if max_width * height <= max_height * width {
        let scaled_height = std::cmp::max(1, (height * max_width + width / 2) / width);
        return DesktopSize {
            width: max_width as i32,
            height: scaled_height as i32,
        };
    }

    let scaled_width = std::cmp::max(1, (width * max_height + height / 2) / height);
    DesktopSize {
        width: scaled_width as i32,
        height: max_height as i32,
    }
}

/// Expands `rect` to whole 2-pixel blocks: each edge is rounded with
/// `round_to_twos_multiple`, and the right and bottom edges are taken one
/// pixel past the rect, as the C++ code does.
pub fn align_rect(rect: &DesktopRect) -> DesktopRect {
    let x = round_to_twos_multiple(rect.left);
    let y = round_to_twos_multiple(rect.top);
    let right = round_to_twos_multiple(rect.right.wrapping_add(1));
    let bottom = round_to_twos_multiple(rect.bottom.wrapping_add(1));
    desktop_rect_make_ltrb(x, y, right, bottom)
}

/// Widens `rect` on the left and right so that its edges are multiples of the
/// SIMD memory alignment, and clips the right edge to `max_right`.
pub fn get_row_aligned_rect(rect: &DesktopRect, max_right: i32) -> DesktopRect {
    let align = get_simd_memory_alignment();
    let align_mask = !(align - 1);
    let new_left = rect.left & align_mask;
    let new_right = std::cmp::min(rect.right.wrapping_add(align - 1) & align_mask, max_right);
    desktop_rect_make_ltrb(new_left, rect.top, new_right, rect.bottom)
}

/// Replaces each `\n` with `\r\n`.
pub fn replace_lf_by_crlf(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 * input.len());
    for &ch in input {
        if ch == b'\n' {
            out.push(b'\r');
        }
        out.push(ch);
    }
    out
}

/// Replaces each `\r\n` with `\n`. A `\r` that is not followed by `\n` is kept.
pub fn replace_crlf_by_lf(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let pair = input.get(i..i + 2);
        if pair == Some(b"\r\n".as_slice()) {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(input.get(i).copied().unwrap_or(0));
            i += 1;
        }
    }
    out
}

/// Returns whether `b` lies inside `a`: the intersection of the two is `b`.
pub fn does_rect_contain(a: &DesktopRect, b: &DesktopRect) -> bool {
    desktop_rect_intersection(a, b) == *b
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_s6::cpu_utils::ScopedSimdMemoryAlignmentForTesting;

    fn size(width: i32, height: i32) -> DesktopSize {
        DesktopSize { width, height }
    }

    fn k_full_hd_landscape() -> DesktopSize {
        size(1920, 1080)
    }
    fn k_4k_landscape() -> DesktopSize {
        size(3840, 2160)
    }
    fn k_4k_portrait() -> DesktopSize {
        size(2160, 3840)
    }
    fn k_5k_portrait() -> DesktopSize {
        size(2880, 5120)
    }
    fn k_uhd_plus_16_by_10() -> DesktopSize {
        size(3840, 2400)
    }

    #[test]
    fn replace_lf_by_crlf_basic() {
        assert_eq!(replace_lf_by_crlf(b"ab"), b"ab");
        assert_eq!(replace_lf_by_crlf(b"\nab"), b"\r\nab");
        assert_eq!(replace_lf_by_crlf(b"\nab\n"), b"\r\nab\r\n");
        assert_eq!(replace_lf_by_crlf(b"\nab\ncd"), b"\r\nab\r\ncd");
        assert_eq!(replace_lf_by_crlf(b"\nab\ncd\n"), b"\r\nab\r\ncd\r\n");
        assert_eq!(
            replace_lf_by_crlf(b"\n\nab\n\ncd\n\n"),
            b"\r\n\r\nab\r\n\r\ncd\r\n\r\n"
        );
    }

    #[test]
    fn replace_lf_by_crlf_speed() {
        const LINE_SIZE: usize = 128;
        let mut line = vec![b'a'; LINE_SIZE];
        if let Some(last) = line.last_mut() {
            *last = b'\n';
        }
        // Make a 10M string.
        const LINE_NUM: usize = 10 * 1024 * 1024 / LINE_SIZE;
        let mut buffer = Vec::with_capacity(LINE_NUM * LINE_SIZE);
        for _ in 0..LINE_NUM {
            buffer.extend_from_slice(&line);
        }

        let buffer = replace_lf_by_crlf(&buffer);

        assert_eq!(buffer.len(), (LINE_SIZE + 1) * LINE_NUM);
        let mut view = buffer.as_slice();
        for _ in 0..LINE_NUM {
            let (content, rest) = view.split_at(LINE_SIZE - 1);
            assert!(content.iter().all(|&c| c == b'a'));
            assert_eq!(rest.first(), Some(&b'\r'));
            assert_eq!(rest.get(1), Some(&b'\n'));
            view = rest.get(2..).unwrap_or_default();
        }
    }

    #[test]
    fn replace_crlf_by_lf_basic() {
        assert_eq!(replace_crlf_by_lf(b"ab"), b"ab");
        assert_eq!(replace_crlf_by_lf(b"\r\nab"), b"\nab");
        assert_eq!(replace_crlf_by_lf(b"\r\nab\r\n"), b"\nab\n");
        assert_eq!(replace_crlf_by_lf(b"\r\nab\r\ncd"), b"\nab\ncd");
        assert_eq!(replace_crlf_by_lf(b"\r\nab\r\ncd\n"), b"\nab\ncd\n");
        assert_eq!(
            replace_crlf_by_lf(b"\r\n\r\nab\r\n\r\ncd\r\n\r\n"),
            b"\n\nab\n\ncd\n\n"
        );
        assert_eq!(replace_crlf_by_lf(b"\rab\rcd\r"), b"\rab\rcd\r");
    }

    #[test]
    fn replace_crlf_by_lf_speed() {
        const LINE_SIZE: usize = 128;
        let mut line = vec![b'a'; LINE_SIZE];
        line[LINE_SIZE - 2] = b'\r';
        line[LINE_SIZE - 1] = b'\n';
        // Make a 10M string.
        const LINE_NUM: usize = 10 * 1024 * 1024 / LINE_SIZE;
        let mut buffer = Vec::with_capacity(LINE_NUM * LINE_SIZE);
        for _ in 0..LINE_NUM {
            buffer.extend_from_slice(&line);
        }

        let buffer = replace_crlf_by_lf(&buffer);

        assert_eq!(buffer.len(), (LINE_SIZE - 1) * LINE_NUM);
        let mut view = buffer.as_slice();
        for _ in 0..LINE_NUM {
            let (content, rest) = view.split_at(LINE_SIZE - 2);
            assert!(content.iter().all(|&c| c == b'a'));
            assert_eq!(rest.first(), Some(&b'\n'));
            view = rest.get(1..).unwrap_or_default();
        }
    }

    #[test]
    fn scale_size_to_fit_empty_inputs() {
        assert!(desktop_size_is_empty(&scale_size_to_fit(
            &DesktopSize::default(),
            &k_4k_landscape()
        )));
        assert!(desktop_size_is_empty(&scale_size_to_fit(
            &k_full_hd_landscape(),
            &DesktopSize::default()
        )));
        assert!(desktop_size_is_empty(&scale_size_to_fit(
            &size(-100, 100),
            &k_4k_landscape()
        )));
    }

    #[test]
    fn scale_size_to_fit_already_fits() {
        assert_eq!(
            scale_size_to_fit(&k_full_hd_landscape(), &k_4k_landscape()),
            k_full_hd_landscape()
        );
        assert_eq!(
            scale_size_to_fit(&k_4k_landscape(), &k_4k_landscape()),
            k_4k_landscape()
        );
        assert_eq!(
            scale_size_to_fit(&k_4k_portrait(), &k_4k_portrait()),
            k_4k_portrait()
        );
    }

    #[test]
    fn scale_size_to_fit_scales_down_proportionally() {
        // Width-limited (5120x2744 -> 3840x2058).
        assert_eq!(
            scale_size_to_fit(&size(5120, 2744), &k_4k_landscape()),
            size(3840, 2058)
        );
        // Width-limited with rounding (6016x3258 -> 3840x2080).
        assert_eq!(
            scale_size_to_fit(&size(6016, 3258), &k_4k_landscape()),
            size(3840, 2080)
        );
        // Height-limited 16:10 (3840x2400 -> 3456x2160).
        assert_eq!(
            scale_size_to_fit(&k_uhd_plus_16_by_10(), &k_4k_landscape()),
            size(3456, 2160)
        );
        // Portrait 5K (2880x5120 -> 2160x3840).
        assert_eq!(
            scale_size_to_fit(&k_5k_portrait(), &k_4k_portrait()),
            k_4k_portrait()
        );
        // Square exceeding short side (3000x3000 -> 2160x2160).
        assert_eq!(
            scale_size_to_fit(&size(3000, 3000), &k_4k_landscape()),
            size(2160, 2160)
        );
    }

    #[test]
    fn scale_size_to_fit_extreme_aspect_ratio_and_large_values() {
        // Never scales a non-empty dimension down to 0.
        assert_eq!(
            scale_size_to_fit(&size(100000, 1), &k_4k_landscape()),
            size(3840, 1)
        );
        assert_eq!(
            scale_size_to_fit(&size(1, 100000), &k_4k_portrait()),
            size(1, 3840)
        );

        // Handles INT32_MAX without 64-bit integer overflow.
        let max_int = i32::MAX;
        assert_eq!(
            scale_size_to_fit(&size(max_int, max_int), &k_4k_landscape()),
            size(2160, 2160)
        );
    }

    #[test]
    fn get_simd_memory_alignment_test() {
        let host_align = get_simd_memory_alignment();
        assert!(
            host_align == 16 || host_align == 32 || host_align == 64,
            "Unexpected SIMD alignment: {host_align}"
        );

        {
            let _align_64 = ScopedSimdMemoryAlignmentForTesting::new(64);
            assert_eq!(get_simd_memory_alignment(), 64);
            {
                let _align_16 = ScopedSimdMemoryAlignmentForTesting::new(16);
                assert_eq!(get_simd_memory_alignment(), 16);
            }
            assert_eq!(get_simd_memory_alignment(), 64);
        }
        assert_eq!(get_simd_memory_alignment(), host_align);
    }

    #[test]
    fn get_row_aligned_rect_aligns_and_clips_across_simd_widths() {
        for align in [16, 32, 64] {
            let _scoped = ScopedSimdMemoryAlignmentForTesting::new(align);

            // Interior rect widens X-bounds to [0, align) while preserving top/bottom.
            assert_eq!(
                get_row_aligned_rect(&desktop_rect_make_ltrb(5, 3, 15, 11), 1920),
                desktop_rect_make_ltrb(0, 3, align, 11)
            );

            // Rect straddling `align` widens across two SIMD blocks [0, align * 2).
            assert_eq!(
                get_row_aligned_rect(&desktop_rect_make_ltrb(align - 1, 0, align + 1, 8), 1920),
                desktop_rect_make_ltrb(0, 0, align * 2, 8)
            );

            // Already-aligned rect is unchanged.
            assert_eq!(
                get_row_aligned_rect(&desktop_rect_make_ltrb(align, 2, align * 3, 10), 1920),
                desktop_rect_make_ltrb(align, 2, align * 3, 10)
            );

            // Right edge clips to `max_right` when the frame width is not a
            // multiple of `align` (e.g., portrait 1080 width where 1080 % 64 == 56).
            let expected_left = 1070 & !(align - 1);
            assert_eq!(
                get_row_aligned_rect(&desktop_rect_make_ltrb(1070, 4, 1078, 12), 1080),
                desktop_rect_make_ltrb(expected_left, 4, 1080, 12)
            );
        }
    }

    #[test]
    fn align_rect_rounds_edges_to_even_values() {
        assert_eq!(
            align_rect(&desktop_rect_make_ltrb(3, 5, 8, 10)),
            desktop_rect_make_ltrb(2, 4, 8, 10)
        );
        assert_eq!(round_to_twos_multiple(7), 6);
        assert_eq!(round_to_twos_multiple(-3), -4);
    }

    #[test]
    fn does_rect_contain_checks_intersection() {
        let outer = desktop_rect_make_ltrb(0, 0, 100, 100);
        assert!(does_rect_contain(
            &outer,
            &desktop_rect_make_ltrb(10, 10, 20, 20)
        ));
        assert!(!does_rect_contain(
            &outer,
            &desktop_rect_make_ltrb(90, 90, 110, 110)
        ));
    }
}
