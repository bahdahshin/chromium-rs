// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface of `webrtc::DesktopFrame` that the codec ports call.
//!
//! webrtc is not ported. A frame is any type that implements [`DesktopFrame`],
//! and the tests use a small frame that owns its pixels.

use chromium_mojom::remoting::host::mojom::webrtc_types::{DesktopSize, DesktopVector};

use crate::desktop_region::DesktopRegion;

/// `webrtc::FourCC`. The values are the `FOURCC(a, b, c, d)` of webrtc, which
/// name the bytes in memory from the lowest address up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FourCc(pub u32);

/// `webrtc::FOURCC_ARGB`: pixels in memory are blue, green, red, alpha.
pub const FOURCC_ARGB: FourCc = FourCc(u32::from_le_bytes(*b"BGRA"));

/// `webrtc::FOURCC_ABGR`: pixels in memory are red, green, blue, alpha.
pub const FOURCC_ABGR: FourCc = FourCc(u32::from_le_bytes(*b"RGBA"));

/// `webrtc::DesktopFrame::kBytesPerPixel`.
pub const BYTES_PER_PIXEL: i32 = 4;

/// The byte offset of the pixel at `pos` in a buffer with rows of `stride`
/// bytes, or `None` for a negative or overflowing position.
pub fn pixel_byte_offset(stride: i32, pos: DesktopVector) -> Option<usize> {
    let row = usize::try_from(pos.y).ok()?;
    let column = usize::try_from(pos.x).ok()?;
    let stride = usize::try_from(stride).ok()?;
    let column_bytes = column.checked_mul(BYTES_PER_PIXEL as usize)?;
    row.checked_mul(stride)?.checked_add(column_bytes)
}

/// The methods of `webrtc::DesktopFrame` that the codec ports use.
pub trait DesktopFrame {
    /// `size()`.
    fn size(&self) -> DesktopSize;

    /// `stride()`: the number of bytes from one row to the next.
    fn stride(&self) -> i32;

    /// `pixel_format()`.
    fn pixel_format(&self) -> FourCc;

    /// `updated_region()`: the region of the frame that changed since the last
    /// frame.
    fn updated_region(&self) -> &DesktopRegion;

    /// `data()`: the pixel buffer, or `None` when the frame has no buffer
    /// (the C++ pointer is null).
    fn data(&self) -> Option<&[u8]>;

    /// The pixel buffer, mutably, or `None` when there is none.
    fn data_mut(&mut self) -> Option<&mut [u8]>;

    /// `GetFrameDataAtPos()`: the bytes from the pixel at `pos` to the end of
    /// the buffer. An empty slice when there is no buffer or `pos` is outside
    /// it.
    fn frame_data_at_pos(&self, pos: DesktopVector) -> &[u8] {
        let stride = self.stride();
        match (self.data(), pixel_byte_offset(stride, pos)) {
            (Some(data), Some(offset)) => data.get(offset..).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// `GetFrameDataAtPos()` on a mutable frame. An empty slice when there is
    /// no buffer or `pos` is outside it.
    fn frame_data_at_pos_mut(&mut self, pos: DesktopVector) -> &mut [u8] {
        let stride = self.stride();
        let offset = pixel_byte_offset(stride, pos);
        match (self.data_mut(), offset) {
            (Some(data), Some(offset)) => data.get_mut(offset..).unwrap_or(&mut []),
            _ => &mut [],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_values_match_webrtc_byte_order() {
        assert_eq!(FOURCC_ARGB.0.to_le_bytes(), *b"BGRA");
        assert_eq!(FOURCC_ABGR.0.to_le_bytes(), *b"RGBA");
    }

    #[test]
    fn negative_positions_have_no_offset() {
        assert_eq!(pixel_byte_offset(16, DesktopVector { x: -1, y: 0 }), None);
        assert_eq!(pixel_byte_offset(16, DesktopVector { x: 0, y: -1 }), None);
        assert_eq!(
            pixel_byte_offset(16, DesktopVector { x: 2, y: 3 }),
            Some(56)
        );
    }
}
