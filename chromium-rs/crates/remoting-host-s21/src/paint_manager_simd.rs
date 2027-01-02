// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/paint_manager_simd.h` and `pdf/paint_manager_simd.cc`.
//!
//! The C++ file compiles the blend loops for several SIMD targets with
//! Highway and picks one at run time. Each pixel is independent, and every
//! target computes the same per-pixel arithmetic as the scalar code, so this
//! port has one loop per blend. The Highway targets and their dispatch are not
//! ported.
//!
//! The C++ takes pointers and reads `n_pixels * 4` bytes from each. Here the
//! buffers are slices, and each must hold at least `n_pixels * 4` bytes.
//!
//! ## Panics
//!
//! Each function panics if a buffer is shorter than `n_pixels * 4` bytes, or if
//! `n_pixels * 4` overflows. The C++ scalar code checks the span sizes with
//! `CHECK_EQ` in the same way.

/// Blends BGRA pixels over a white background. The input is not premultiplied.
/// The output pixels are opaque.
///
/// `NonPremulBlend` in the C++.
///
/// # Panics
///
/// See the module documentation.
pub fn non_premul_blend(src: &[u8], dest: &mut [u8], n_pixels: usize) {
    let len = pixel_bytes(n_pixels);
    assert!(src.len() >= len && dest.len() >= len);
    non_premul_blend_pixels(&src[..len], &mut dest[..len]);
}

/// Blends BGRA pixels over a white background. The input is premultiplied.
/// The output pixels are opaque.
///
/// `PremulBlend` in the C++.
///
/// # Panics
///
/// See the module documentation.
pub fn premul_blend(src: &[u8], dest: &mut [u8], n_pixels: usize) {
    let len = pixel_bytes(n_pixels);
    assert!(src.len() >= len && dest.len() >= len);
    premul_blend_pixels(&src[..len], &mut dest[..len]);
}

/// The number of bytes of `n_pixels` BGRA pixels.
fn pixel_bytes(n_pixels: usize) -> usize {
    n_pixels
        .checked_mul(4)
        .expect("pixel byte count overflows usize")
}

/// `NonPremulBlendScalar` and `NonPremulBlendImpl`: one pixel at a time. The
/// two slices have the same length, a multiple of four.
fn non_premul_blend_pixels(src: &[u8], dest: &mut [u8]) {
    assert_eq!(src.len(), dest.len());
    assert_eq!(src.len() % 4, 0);
    for (s, d) in src.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
        let alpha = s[3];
        let blend = |value: u8| -> u8 {
            let q = u16::from(255 - value) * u16::from(alpha) + 127;
            (255 - ((q + (q >> 8)) >> 8)) as u8
        };
        d[0] = blend(s[0]);
        d[1] = blend(s[1]);
        d[2] = blend(s[2]);
        // The resulting buffer is opaque.
        d[3] = 255;
    }
}

/// `PremulBlendScalar` and `PremulBlendImpl`: one pixel at a time. The two
/// slices have the same length, a multiple of four. The sums wrap at 255, as
/// the C++ stores them in `uint8_t`.
fn premul_blend_pixels(src: &[u8], dest: &mut [u8]) {
    assert_eq!(src.len(), dest.len());
    assert_eq!(src.len() % 4, 0);
    for (s, d) in src.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
        let inv_alpha = 255 - s[3];
        d[0] = s[0].wrapping_add(inv_alpha);
        d[1] = s[1].wrapping_add(inv_alpha);
        d[2] = s[2].wrapping_add(inv_alpha);
        // The resulting buffer is opaque.
        d[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference for `NonPremulBlend` of `paint_manager_simd_unittest.cc`.
    fn reference_non_premul_blend(src: &[u8], dest: &mut [u8]) {
        let n_pixels = dest.len() / 4;
        for col in 0..n_pixels {
            let s = &src[col * 4..col * 4 + 4];
            let d = &mut dest[col * 4..col * 4 + 4];
            let alpha = i32::from(s[3]);
            let blend = |value: u8| -> u8 {
                let mut prod = (i32::from(value) - 255) * alpha + 128;
                prod = (prod + (prod >> 8)) >> 8;
                (255 + prod) as u8
            };
            d[0] = blend(s[0]);
            d[1] = blend(s[1]);
            d[2] = blend(s[2]);
            d[3] = 255;
        }
    }

    /// The reference for `PremulBlend` of `paint_manager_simd_unittest.cc`.
    fn reference_premul_blend(src: &[u8], dest: &mut [u8]) {
        let n_pixels = dest.len() / 4;
        for col in 0..n_pixels {
            let s = &src[col * 4..col * 4 + 4];
            let d = &mut dest[col * 4..col * 4 + 4];
            let inv_alpha = 255 - s[3];
            d[0] = s[0].wrapping_add(inv_alpha);
            d[1] = s[1].wrapping_add(inv_alpha);
            d[2] = s[2].wrapping_add(inv_alpha);
            d[3] = 255;
        }
    }

    /// A buffer of 256 pixels with a fixed pseudo-random content. The alpha of
    /// pixel `i` is `i`, so that the whole domain of alpha is covered. The test
    /// uses `base::RandBytes` in C++; a fixed generator gives the same kind of
    /// input on every run.
    fn generate_test_buffer() -> Vec<u8> {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut buffer = vec![0u8; 256 * 4];
        for byte in buffer.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 32) as u8;
        }
        for i in 0..256 {
            buffer[i * 4 + 3] = i as u8;
        }
        buffer
    }

    /// Clamps the colour components to alpha, which is valid premultiplied
    /// input.
    fn clamp_to_alpha(src: &mut [u8]) {
        for pixel in src.chunks_exact_mut(4) {
            let a = pixel[3];
            pixel[0] = pixel[0].min(a);
            pixel[1] = pixel[1].min(a);
            pixel[2] = pixel[2].min(a);
        }
    }

    #[test]
    fn non_premul_blend_is_correct() {
        let src = generate_test_buffer();
        for n_pixels in 1..=src.len() / 4 {
            let mut actual = vec![0u8; n_pixels * 4];
            let mut expected = vec![0u8; n_pixels * 4];
            non_premul_blend(&src, &mut actual, n_pixels);
            reference_non_premul_blend(&src[..n_pixels * 4], &mut expected);
            assert_eq!(actual, expected, "Failed for n_pixels = {n_pixels}");
        }
    }

    #[test]
    fn premul_blend_is_correct() {
        let mut src = generate_test_buffer();
        clamp_to_alpha(&mut src);
        for n_pixels in 1..=src.len() / 4 {
            let mut actual = vec![0u8; n_pixels * 4];
            let mut expected = vec![0u8; n_pixels * 4];
            premul_blend(&src, &mut actual, n_pixels);
            reference_premul_blend(&src[..n_pixels * 4], &mut expected);
            assert_eq!(actual, expected, "Failed for n_pixels = {n_pixels}");
        }
    }

    #[test]
    fn non_premul_blend_bounds_property() {
        let src = generate_test_buffer();
        let n_pixels = src.len() / 4;
        let mut dest = vec![0u8; n_pixels * 4];
        non_premul_blend(&src, &mut dest, n_pixels);
        for i in 0..n_pixels {
            assert!(dest[i * 4] >= src[i * 4]);
            assert!(dest[i * 4 + 1] >= src[i * 4 + 1]);
            assert!(dest[i * 4 + 2] >= src[i * 4 + 2]);
            assert_eq!(dest[i * 4 + 3], 255);
        }
    }

    #[test]
    fn premul_blend_valid_input_property() {
        let mut src = generate_test_buffer();
        clamp_to_alpha(&mut src);
        let n_pixels = src.len() / 4;
        let mut dest = vec![0u8; n_pixels * 4];
        premul_blend(&src, &mut dest, n_pixels);
        for i in 0..n_pixels {
            assert!(dest[i * 4] >= src[i * 4]);
            assert!(dest[i * 4 + 1] >= src[i * 4 + 1]);
            assert!(dest[i * 4 + 2] >= src[i * 4 + 2]);
            assert_eq!(dest[i * 4 + 3], 255);
        }
    }

    /// Checks that opaque source pixels keep their colour. Each blend function
    /// is passed in, as the C++ template does.
    fn verify_blend_opaque_property(blend: fn(&[u8], &mut [u8], usize)) {
        let mut src = generate_test_buffer();
        let n_pixels = src.len() / 4;
        for i in 0..n_pixels {
            src[i * 4 + 3] = 255;
        }
        let mut dest = vec![0u8; n_pixels * 4];
        blend(&src, &mut dest, n_pixels);
        for i in 0..n_pixels {
            assert_eq!(dest[i * 4], src[i * 4]);
            assert_eq!(dest[i * 4 + 1], src[i * 4 + 1]);
            assert_eq!(dest[i * 4 + 2], src[i * 4 + 2]);
            assert_eq!(dest[i * 4 + 3], 255);
        }
    }

    #[test]
    fn non_premul_blend_opaque_property() {
        verify_blend_opaque_property(non_premul_blend);
    }

    #[test]
    fn premul_blend_opaque_property() {
        verify_blend_opaque_property(premul_blend);
    }

    /// Checks that transparent source pixels render as white. Premultiplied
    /// input also has zero colour, as the C++ template does.
    fn verify_blend_transparent_property(blend: fn(&[u8], &mut [u8], usize), is_premul: bool) {
        let mut src = generate_test_buffer();
        let n_pixels = src.len() / 4;
        for i in 0..n_pixels {
            src[i * 4 + 3] = 0;
            if is_premul {
                src[i * 4] = 0;
                src[i * 4 + 1] = 0;
                src[i * 4 + 2] = 0;
            }
        }
        let mut dest = vec![0u8; n_pixels * 4];
        blend(&src, &mut dest, n_pixels);
        for i in 0..n_pixels {
            assert_eq!(dest[i * 4], 255);
            assert_eq!(dest[i * 4 + 1], 255);
            assert_eq!(dest[i * 4 + 2], 255);
            assert_eq!(dest[i * 4 + 3], 255);
        }
    }

    #[test]
    fn non_premul_blend_transparent_property() {
        verify_blend_transparent_property(non_premul_blend, false);
    }

    #[test]
    fn premul_blend_transparent_property() {
        verify_blend_transparent_property(premul_blend, true);
    }

    /// Checks that the output is always opaque.
    fn verify_blend_output_opaque_property(blend: fn(&[u8], &mut [u8], usize)) {
        let src = generate_test_buffer();
        let n_pixels = src.len() / 4;
        let mut dest = vec![0u8; n_pixels * 4];
        blend(&src, &mut dest, n_pixels);
        for i in 0..n_pixels {
            assert_eq!(dest[i * 4 + 3], 255);
        }
    }

    #[test]
    fn non_premul_blend_output_opaque_property() {
        verify_blend_output_opaque_property(non_premul_blend);
    }

    #[test]
    fn premul_blend_output_opaque_property() {
        verify_blend_output_opaque_property(premul_blend);
    }
}
