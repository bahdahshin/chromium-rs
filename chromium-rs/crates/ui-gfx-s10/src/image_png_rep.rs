// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image_png_rep.h` and `.cc`: the PNG bytes of one scale.
//!
//! The class is ported in `ui-gfx-s1`, in its `image` module, together with
//! the `Image` that uses it. This module gives it the C++ name. `ImagePNGRep()`
//! is [`ImagePngRep::default`], `ImagePNGRep(data, scale)` is
//! [`ImagePngRep::new`], and `Size()` is [`ImagePngRep::size`]. For no data,
//! `size` gives `(0, 0)`.

pub use ui_gfx_s1::image::ImagePngRep;

/// `gfx::ImagePNGRep`, with the C++ spelling of the name.
pub type ImagePNGRep = ImagePngRep;
