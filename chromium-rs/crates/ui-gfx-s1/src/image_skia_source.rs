// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/image/image_skia_source.h` and `.cc`. These files are not in this
//! slice; `ImageSkia` needs them, so they are ported here.

use super::image_skia_rep::ImageSkiaRep;

/// Makes the representations of an `ImageSkia` on demand. `ImageSkia` keeps what
/// the source returns, so the source need not cache.
pub trait ImageSkiaSource {
    /// Returns the rep for `scale`. A null rep means there is none at this scale.
    fn get_image_for_scale(&mut self, scale: f32) -> ImageSkiaRep;

    /// True when the source can make a rep at any scale. `ImageSkia` then asks
    /// for the requested scale and does not fall back to a supported one.
    fn has_representation_at_all_scales(&self) -> bool {
        false
    }
}
