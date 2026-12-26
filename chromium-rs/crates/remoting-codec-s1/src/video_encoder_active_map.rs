// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/video_encoder_active_map.h` and `.cc`.

use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;

use crate::desktop_region::DesktopRegion;

/// Dimension of a macro block. The active map has one entry per block. The
/// size is the same for VP8, VP9 and AV1.
const MACRO_BLOCK_SIZE: i32 = 16;

/// The map of macro blocks that an encoder must encode, with 1 for an active
/// block and 0 for an unchanged one.
#[derive(Debug, Default)]
pub struct VideoEncoderActiveMap {
    /// The active flags, one byte per block, in rows.
    active_map: Vec<u8>,
    /// The size of the map in blocks.
    active_map_size: DesktopSize,
    active_blocks: usize,
}

impl VideoEncoderActiveMap {
    /// `VideoEncoderActiveMap()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialize()`: sizes the map for an image of `size` and clears it.
    ///
    /// # Panics
    ///
    /// Panics if `size` is so negative that the map has a negative number of
    /// blocks.
    pub fn initialize(&mut self, size: &DesktopSize) {
        let width = (size.width + MACRO_BLOCK_SIZE - 1) / MACRO_BLOCK_SIZE;
        let height = (size.height + MACRO_BLOCK_SIZE - 1) / MACRO_BLOCK_SIZE;
        assert!(
            width >= 0 && height >= 0,
            "active map size must not be negative"
        );
        self.active_map_size = DesktopSize { width, height };
        let blocks = usize::try_from(i64::from(width) * i64::from(height)).unwrap_or(0);
        self.active_map = vec![0; blocks];
        self.clear();
    }

    /// `Clear()`: clears the map, without changing its size.
    pub fn clear(&mut self) {
        self.active_map.fill(0);
        self.active_blocks = 0;
    }

    /// `SetFull()`: marks every block as active.
    pub fn set_full(&mut self) {
        self.active_map.fill(1);
        self.active_blocks = self.active_map.len();
    }

    /// `Update()`: marks the blocks that `updated_region` touches as active.
    pub fn update(&mut self, updated_region: &DesktopRegion) {
        if self.active_map.is_empty() || self.active_blocks == self.active_map.len() {
            return;
        }
        let map_width = self.active_map_size.width;
        let map_height = self.active_map_size.height;
        for rect in updated_region.iter() {
            let left = (rect.left / MACRO_BLOCK_SIZE).clamp(0, map_width - 1);
            let right = ((rect.right - 1) / MACRO_BLOCK_SIZE).clamp(0, map_width - 1);
            let top = (rect.top / MACRO_BLOCK_SIZE).clamp(0, map_height - 1);
            let bottom = ((rect.bottom - 1) / MACRO_BLOCK_SIZE).clamp(0, map_height - 1);
            for y in top..=bottom {
                let row_offset = y as usize * map_width as usize;
                for x in left..=right {
                    let index = row_offset + x as usize;
                    if let Some(block) = self.active_map.get_mut(index) {
                        if *block == 0 {
                            *block = 1;
                            self.active_blocks += 1;
                        }
                    }
                }
            }
        }
    }

    /// `data()`: the active flags, mutably.
    pub fn data(&mut self) -> &mut [u8] {
        &mut self.active_map
    }

    /// `as_span()`: the active flags.
    pub fn as_span(&self) -> &[u8] {
        &self.active_map
    }

    /// `width()`: the width of the map in blocks.
    pub fn width(&self) -> u32 {
        self.active_map_size.width as u32
    }

    /// `height()`: the height of the map in blocks.
    pub fn height(&self) -> u32 {
        self.active_map_size.height as u32
    }

    /// `active_blocks()`: the number of active blocks.
    pub fn active_blocks(&self) -> usize {
        self.active_blocks
    }

    /// `total_blocks()`: the number of blocks in the map.
    pub fn total_blocks(&self) -> usize {
        self.active_map.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopRect;
    use remoting_base_s3::util::desktop_rect_make_ltrb;

    /// `MakeXYWH` of the C++ rect.
    fn rect_xywh(x: i32, y: i32, width: i32, height: i32) -> DesktopRect {
        desktop_rect_make_ltrb(x, y, x + width, y + height)
    }

    #[test]
    fn initializes_with_rounded_macroblock_dimensions() {
        let mut active_map = VideoEncoderActiveMap::new();
        // 1920 / 16 = 120, (1080 + 15) / 16 = 68.
        active_map.initialize(&DesktopSize {
            width: 1920,
            height: 1080,
        });
        assert_eq!(active_map.width(), 120);
        assert_eq!(active_map.height(), 68);
        assert_eq!(active_map.total_blocks(), 8160);
        assert_eq!(active_map.active_blocks(), 0);
    }

    #[test]
    fn tracks_unique_active_blocks_across_updates() {
        let mut active_map = VideoEncoderActiveMap::new();
        active_map.initialize(&DesktopSize {
            width: 64,
            height: 64,
        });
        assert_eq!(active_map.width(), 4);
        assert_eq!(active_map.height(), 4);
        assert_eq!(active_map.total_blocks(), 16);

        // A single 16x16 macroblock at (0, 0).
        active_map.update(&DesktopRegion::from_rect(&rect_xywh(0, 0, 16, 16)));
        assert_eq!(active_map.active_blocks(), 1);
        assert_eq!(active_map.as_span()[0], 1);

        // Repeating the same region does not count a block twice.
        active_map.update(&DesktopRegion::from_rect(&rect_xywh(0, 0, 16, 16)));
        assert_eq!(active_map.active_blocks(), 1);

        // A rect that straddles 2x2 macroblocks at (8, 8) to (24, 24) adds 3 blocks.
        active_map.update(&DesktopRegion::from_rect(&rect_xywh(8, 8, 16, 16)));
        assert_eq!(active_map.active_blocks(), 4);

        // An empty region, such as the one of an extrapolated top-off frame, keeps
        // the map.
        active_map.update(&DesktopRegion::new());
        assert_eq!(active_map.active_blocks(), 4);
    }

    #[test]
    fn set_full_and_clear_update_the_block_count() {
        let mut active_map = VideoEncoderActiveMap::new();
        active_map.initialize(&DesktopSize {
            width: 64,
            height: 64,
        });
        active_map.set_full();
        assert_eq!(active_map.active_blocks(), 16);
        assert!(active_map.as_span().iter().all(|&val| val == 1));

        // Updates while the map is full do nothing.
        active_map.update(&DesktopRegion::from_rect(&rect_xywh(0, 0, 32, 32)));
        assert_eq!(active_map.active_blocks(), 16);

        active_map.clear();
        assert_eq!(active_map.active_blocks(), 0);
        assert!(active_map.as_span().iter().all(|&val| val == 0));
    }
}
