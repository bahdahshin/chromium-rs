// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/chromeos/gpu_buffer_layout.{h,cc}`.
//!
//! The layout of a GPU buffer: its format, size, planes and modifier. The
//! logging of the invalid parameters (VLOGF) is not ported.

use std::fmt;

use media_base_s11::fourcc::Fourcc;
use media_base_s3::color_plane_layout::ColorPlaneLayout;
use ui_gfx_s1::geometry::size::Size;

/// The layout of a GPU buffer. See the module documentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuBufferLayout {
    fourcc: Fourcc,
    size: Size,
    planes: Vec<ColorPlaneLayout>,
    modifier: u64,
}

impl GpuBufferLayout {
    /// Creates a layout, or returns `None` if `size` is empty or there are no
    /// planes.
    pub fn create(
        fourcc: Fourcc,
        size: Size,
        planes: Vec<ColorPlaneLayout>,
        modifier: u64,
    ) -> Option<Self> {
        if size.is_empty() || planes.is_empty() {
            return None;
        }
        Some(Self {
            fourcc,
            size,
            planes,
            modifier,
        })
    }

    /// Returns the format.
    pub fn fourcc(&self) -> &Fourcc {
        &self.fourcc
    }

    /// Returns the size.
    pub fn size(&self) -> &Size {
        &self.size
    }

    /// Returns the planes.
    pub fn planes(&self) -> &[ColorPlaneLayout] {
        &self.planes
    }

    /// Returns the modifier.
    pub fn modifier(&self) -> u64 {
        self.modifier
    }
}

/// Formats the items of `items` as `[a, b, c]`, as `VectorToString` does.
fn vector_to_string<T: fmt::Display>(items: &[T]) -> String {
    let parts: Vec<String> = items.iter().map(ToString::to_string).collect();
    format!("[{}]", parts.join(", "))
}

impl fmt::Display for GpuBufferLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GpuBufferLayout(fourcc: {}, size: {}, planes (stride, offset, size): {}, modifier: {:x})",
            self.fourcc,
            self.size,
            vector_to_string(&self.planes),
            self.modifier
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_rejects_empty_size_and_no_planes() {
        let fourcc = Fourcc::from_uint32(0x3231_564e).expect("NV12 is a known format");
        let plane = ColorPlaneLayout::new(16, 0, 64);
        assert!(GpuBufferLayout::create(fourcc, Size::new(0, 16), vec![plane], 0).is_none());
        assert!(GpuBufferLayout::create(fourcc, Size::new(16, 16), Vec::new(), 0).is_none());
    }

    #[test]
    fn create_keeps_the_values() {
        let fourcc = Fourcc::from_uint32(0x3231_564e).expect("NV12 is a known format");
        let plane = ColorPlaneLayout::new(16, 0, 64);
        let layout = GpuBufferLayout::create(fourcc, Size::new(16, 16), vec![plane], 7)
            .expect("valid parameters");
        assert_eq!(
            &Fourcc::from_uint32(0x3231_564e).expect("NV12"),
            layout.fourcc()
        );
        assert_eq!(&Size::new(16, 16), layout.size());
        assert_eq!(&[plane][..], layout.planes());
        assert_eq!(7, layout.modifier());
    }
}
