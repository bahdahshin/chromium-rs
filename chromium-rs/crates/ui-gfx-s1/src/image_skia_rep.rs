// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image_skia_rep_default.h` and `.cc`. These files are not in this
//! slice; `ImageSkia` needs them, so they are ported here.
//!
//! An `ImageSkiaRep` is one bitmap and the scale it is meant for. The C++ also has
//! a second kind, backed by a `cc::PaintRecord`, which is not ported because `cc`
//! is not. Every rep here is a bitmap.

use std::rc::Rc;

use third_party_api::skia::{self, Bitmap, Color, ImageInfo};

use crate::geometry::size::scale_to_ceiled_size_uniform;
use crate::geometry::Size;
use crate::services::image_resizer;

/// `kPlaceholderColor`: `SK_ColorRED`.
const PLACEHOLDER_COLOR: Color = skia::color_set_argb(0xff, 0xff, 0x00, 0x00);

/// `SkMulDiv255Round`: `a * b / 255`, rounded.
fn mul_div_255_round(a: u8, b: u8) -> u8 {
    let prod = u32::from(a) * u32::from(b) + 128;
    ((prod + (prod >> 8)) >> 8) as u8
}

/// `eraseColor` on an N32 bitmap: fills every pixel with `color`, premultiplied.
/// Rows are filled through their `width` only, so padding is left alone. Does
/// nothing for other colour types, which this crate never makes.
pub(crate) fn erase_n32(bitmap: &mut Bitmap, color: Color) {
    if bitmap.info().color_type != skia::N32 {
        return;
    }
    let alpha = skia::color_get_a(color);
    // N32 is BGRA: blue, green, red, alpha in memory.
    let pixel = [
        mul_div_255_round(skia::color_get_b(color), alpha),
        mul_div_255_round(skia::color_get_g(color), alpha),
        mul_div_255_round(skia::color_get_r(color), alpha),
        alpha,
    ];
    let row_bytes = bitmap.row_bytes();
    let (Ok(width), Ok(height)) = (
        usize::try_from(bitmap.width()).map(|w| w * pixel.len()),
        usize::try_from(bitmap.height()),
    ) else {
        return;
    };
    let pixels = bitmap.pixels_mut();
    for y in 0..height {
        let start = y * row_bytes;
        if let Some(row) = pixels.get_mut(start..start + width) {
            for chunk in row.chunks_exact_mut(pixel.len()) {
                chunk.copy_from_slice(&pixel);
            }
        }
    }
}

/// An image at one scale. A null rep has no pixels. An unscaled rep has scale
/// 0.0, which means the image is not scaled, and reports a scale of 1.0.
///
/// Cloning shares the pixels, as the C++ copy shares its `SkBitmap` pixels.
#[derive(Clone, Debug)]
pub struct ImageSkiaRep {
    pixel_size: Size,
    scale: f32,
    bitmap: Rc<Bitmap>,
}

impl Default for ImageSkiaRep {
    /// A null rep, which is unscaled.
    fn default() -> Self {
        Self {
            pixel_size: Size::default(),
            scale: 0.0,
            bitmap: Rc::new(Bitmap::default()),
        }
    }
}

impl ImageSkiaRep {
    /// A rep of `size` in DIP at `scale`, filled with the placeholder colour. For
    /// tests and for sources that have nothing better. A scale of 0.0 gives an
    /// unscaled rep of `size` pixels. Sizes that cannot be allocated give a null
    /// rep.
    pub fn placeholder(size: Size, scale: f32) -> Self {
        // The C++ uses `this->scale()`, which is 1.0 for an unscaled rep.
        let pixel_scale = if scale == 0.0 { 1.0 } else { scale };
        let width = (size.width() as f32 * pixel_scale) as i32;
        let height = (size.height() as f32 * pixel_scale) as i32;
        let mut bitmap = Bitmap::new(ImageInfo::n32_premul(width, height)).unwrap_or_default();
        erase_n32(&mut bitmap, PLACEHOLDER_COLOR);
        Self::from_unchecked(bitmap, scale)
    }

    /// A rep that holds `bitmap`, for display at `scale`. The C++ CHECKs that the
    /// bitmap is N32, and this returns `None` instead. An empty bitmap gives a
    /// null rep.
    pub fn from_bitmap(bitmap: Bitmap, scale: f32) -> Option<Self> {
        (bitmap.info().color_type == skia::N32).then(|| Self::from_unchecked(bitmap, scale))
    }

    /// Stores `bitmap` as it is. The caller has checked the colour type.
    fn from_unchecked(bitmap: Bitmap, scale: f32) -> Self {
        Self {
            pixel_size: Size::new(bitmap.width(), bitmap.height()),
            scale,
            bitmap: Rc::new(bitmap),
        }
    }

    /// The same pixels at scale `scale()`. Turns an unscaled rep into one at 1.0.
    pub(crate) fn with_scale_one(&self) -> Self {
        Self {
            scale: self.scale(),
            ..self.clone()
        }
    }

    /// Width in pixels.
    pub fn pixel_width(&self) -> i32 {
        self.pixel_size.width()
    }

    /// Height in pixels.
    pub fn pixel_height(&self) -> i32 {
        self.pixel_size.height()
    }

    /// Size in pixels.
    pub fn pixel_size(&self) -> Size {
        self.pixel_size
    }

    /// Width in DIP: the pixel width divided by the scale, rounded toward zero.
    pub fn get_width(&self) -> i32 {
        (self.pixel_width() as f32 / self.scale()) as i32
    }

    /// Height in DIP: the pixel height divided by the scale, rounded toward zero.
    pub fn get_height(&self) -> i32 {
        (self.pixel_height() as f32 / self.scale()) as i32
    }

    /// The scale the rep is for. 1.0 for an unscaled rep.
    pub fn scale(&self) -> f32 {
        if self.unscaled() {
            1.0
        } else {
            self.scale
        }
    }

    /// True if the image is not scaled, so it fits any scale.
    pub fn unscaled(&self) -> bool {
        self.scale == 0.0
    }

    /// True if there are no pixels.
    pub fn is_null(&self) -> bool {
        self.bitmap.is_null()
    }

    /// The pixels.
    pub fn get_bitmap(&self) -> &Bitmap {
        &self.bitmap
    }

    /// The pixels, shared with this rep.
    pub(crate) fn shared_bitmap(&self) -> Rc<Bitmap> {
        Rc::clone(&self.bitmap)
    }
}

/// `ImageSkiaRep` at `scale`, resampled from `rep` with the installed resizer.
/// Returns `rep` itself if it is null or already at `target_scale`. A null rep
/// results if there is no resizer or the resize fails.
pub(crate) fn scale_image_skia_rep(rep: &ImageSkiaRep, target_scale: f32) -> ImageSkiaRep {
    if rep.is_null() || rep.scale() == target_scale {
        return rep.clone();
    }
    let scaled_size = scale_to_ceiled_size_uniform(rep.pixel_size(), target_scale / rep.scale());
    let resized = image_resizer().and_then(|resizer| {
        resizer.resize_lanczos3(rep.get_bitmap(), scaled_size.width(), scaled_size.height())
    });
    resized
        .and_then(|bitmap| ImageSkiaRep::from_bitmap(bitmap, target_scale))
        .unwrap_or_default()
}
