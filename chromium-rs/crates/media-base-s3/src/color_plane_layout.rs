// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/color_plane_layout.h` and `color_plane_layout.cc`.

use std::fmt;

/// `media::ColorPlaneLayout`: the stride, offset and size of one plane of a
/// frame, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorPlaneLayout {
    pub stride: usize,
    pub offset: usize,
    pub size: usize,
}

impl ColorPlaneLayout {
    /// `ColorPlaneLayout(size_t stride, size_t offset, size_t size)`.
    pub fn new(stride: usize, offset: usize, size: usize) -> Self {
        Self {
            stride,
            offset,
            size,
        }
    }
}

/// `operator<<`: prints `(stride, offset, size)`.
impl fmt::Display for ColorPlaneLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.stride, self.offset, self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_prints_stride_offset_and_size() {
        let plane = ColorPlaneLayout::new(384, 0, 69120);
        assert_eq!(plane.to_string(), "(384, 0, 69120)");
        assert_eq!(ColorPlaneLayout::default().to_string(), "(0, 0, 0)");
    }
}
