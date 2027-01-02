// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image_png_rep.h` and `.cc`: the PNG bytes of one scale.
//!
//! The class is ported in `ui-gfx-s1`, in its `image` module, together with
//! the `Image` that uses it. This module gives it the C++ name. `ImagePNGRep()`
//! is [`ImagePngRep::default`], `ImagePNGRep(data, scale)` is
//! [`ImagePngRep::new`], and `Size()` is [`size`], which panics for no data as
//! the C++ `CHECK` does. [`ImagePngRep::size`] of `ui-gfx-s1` gives `(0, 0)`
//! for no data and is not used here.

use ui_gfx_s1::geometry::size::Size;

pub use ui_gfx_s1::image::ImagePngRep;

/// `gfx::ImagePNGRep`, with the C++ spelling of the name.
pub type ImagePNGRep = ImagePngRep;

/// `ImagePNGRep::Size()`: the width and height of the decoded PNG, or `(0, 0)`
/// when it does not decode.
///
/// # Panics
///
/// Panics when there is no data, as `CHECK(raw_data.get())` does.
pub fn size(rep: &ImagePngRep) -> Size {
    assert!(rep.raw_data.is_some(), "ImagePNGRep::Size() with no data");
    rep.size()
}
