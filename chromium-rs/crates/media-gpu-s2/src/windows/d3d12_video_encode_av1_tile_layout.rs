// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d12_video_encode_av1_tile_layout.{h,cc}`.

use media_gpu_s1::av1_builder::AV1BitstreamBuilder;
use ui_gfx_s1::geometry::Size;

/// `kAV1MaxTileRows`.
pub const K_AV1_MAX_TILE_ROWS: usize = 64;
/// `kAV1MaxTileCols`.
pub const K_AV1_MAX_TILE_COLS: usize = 64;

/// `AV1TileLayout`: the uniform tile grid of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AV1TileLayout {
    pub rows: u32,
    pub cols: u32,
    pub rows_log2: u32,
    pub cols_log2: u32,
    /// Height of each tile row in superblocks; the first `rows` entries are used.
    pub row_heights_sb: [u64; K_AV1_MAX_TILE_ROWS],
    /// Width of each tile column in superblocks; the first `cols` entries are used.
    pub col_widths_sb: [u64; K_AV1_MAX_TILE_COLS],
}

impl Default for AV1TileLayout {
    fn default() -> Self {
        Self {
            rows: 1,
            cols: 1,
            rows_log2: 0,
            cols_log2: 0,
            row_heights_sb: [0; K_AV1_MAX_TILE_ROWS],
            col_widths_sb: [0; K_AV1_MAX_TILE_COLS],
        }
    }
}

/// `FillUniformTileSizes()`: writes the uniform tile sizes of `total_sb`
/// superblocks split into `2^log2` tiles, and returns the number of tiles.
///
/// # Panics
///
/// Panics if the tile size is zero (C++ `CHECK_GT`), or if `out` is too short
/// for the tiles.
fn fill_uniform_tile_sizes(total_sb: i32, log2: i32, out: &mut [u64]) -> u32 {
    let size_sb = (total_sb + (1i32 << log2) - 1) >> log2;
    assert!(size_sb > 0);
    let mut count: usize = 0;
    let mut start_sb = 0;
    while start_sb < total_sb {
        out[count] = size_sb.min(total_sb - start_sb) as u64;
        count += 1;
        start_sb += size_sb;
    }
    count as u32
}

/// `AV1LevelLimits`: the limits of one AV1 level.
struct AV1LevelLimits {
    level_idx: u8,
    /// Luma samples.
    max_pic_size: u64,
    max_h_size: u32,
    max_v_size: u32,
    max_tiles: u32,
    max_tile_cols: u32,
}

const K_AV1_LEVEL_LIMITS: [AV1LevelLimits; 14] = [
    AV1LevelLimits {
        level_idx: 0,
        max_pic_size: 147456,
        max_h_size: 2048,
        max_v_size: 1152,
        max_tiles: 8,
        max_tile_cols: 4,
    }, // 2.0
    AV1LevelLimits {
        level_idx: 1,
        max_pic_size: 278784,
        max_h_size: 2816,
        max_v_size: 1584,
        max_tiles: 8,
        max_tile_cols: 4,
    }, // 2.1
    AV1LevelLimits {
        level_idx: 4,
        max_pic_size: 665856,
        max_h_size: 4352,
        max_v_size: 2448,
        max_tiles: 16,
        max_tile_cols: 6,
    }, // 3.0
    AV1LevelLimits {
        level_idx: 5,
        max_pic_size: 1065024,
        max_h_size: 5504,
        max_v_size: 3096,
        max_tiles: 16,
        max_tile_cols: 6,
    }, // 3.1
    AV1LevelLimits {
        level_idx: 8,
        max_pic_size: 2359296,
        max_h_size: 6144,
        max_v_size: 3456,
        max_tiles: 32,
        max_tile_cols: 8,
    }, // 4.0
    AV1LevelLimits {
        level_idx: 9,
        max_pic_size: 2359296,
        max_h_size: 6144,
        max_v_size: 3456,
        max_tiles: 32,
        max_tile_cols: 8,
    }, // 4.1
    AV1LevelLimits {
        level_idx: 12,
        max_pic_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_tiles: 64,
        max_tile_cols: 8,
    }, // 5.0
    AV1LevelLimits {
        level_idx: 13,
        max_pic_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_tiles: 64,
        max_tile_cols: 8,
    }, // 5.1
    AV1LevelLimits {
        level_idx: 14,
        max_pic_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_tiles: 64,
        max_tile_cols: 8,
    }, // 5.2
    AV1LevelLimits {
        level_idx: 15,
        max_pic_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_tiles: 64,
        max_tile_cols: 8,
    }, // 5.3
    AV1LevelLimits {
        level_idx: 16,
        max_pic_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_tiles: 128,
        max_tile_cols: 16,
    }, // 6.0
    AV1LevelLimits {
        level_idx: 17,
        max_pic_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_tiles: 128,
        max_tile_cols: 16,
    }, // 6.1
    AV1LevelLimits {
        level_idx: 18,
        max_pic_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_tiles: 128,
        max_tile_cols: 16,
    }, // 6.2
    AV1LevelLimits {
        level_idx: 19,
        max_pic_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_tiles: 128,
        max_tile_cols: 16,
    }, // 6.3
];

/// `ComputeAV1TileLayout()`: the smallest uniform tile grid that meets the
/// tile limits of `coded_size`.
///
/// # Panics
///
/// Panics if a dimension of `coded_size` is negative or does not fit the
/// limits of the bitstream builder (C++ `checked_cast` and `CHECK`).
pub fn compute_av1_tile_layout(coded_size: Size) -> AV1TileLayout {
    // D3D12VideoEncodeAV1Delegate only ever uses 64x64 superblocks.
    let width = u32::try_from(coded_size.width()).expect("the width is not negative");
    let height = u32::try_from(coded_size.height()).expect("the height is not negative");
    let limits = AV1BitstreamBuilder::get_tile_info_limits(width, height, false);

    // Smallest TileColsLog2, then the smallest TileRowsLog2 for it.
    let log2_cols = limits.min_log2_tile_cols;
    let log2_rows = std::cmp::max(limits.min_log2_tiles - log2_cols, 0);

    let mut layout = AV1TileLayout {
        cols_log2: log2_cols as u32,
        rows_log2: log2_rows as u32,
        ..Default::default()
    };
    layout.cols = fill_uniform_tile_sizes(limits.sb_cols, log2_cols, &mut layout.col_widths_sb);
    layout.rows = fill_uniform_tile_sizes(limits.sb_rows, log2_rows, &mut layout.row_heights_sb);
    assert!(layout.cols as usize <= K_AV1_MAX_TILE_COLS);
    assert!(layout.rows as usize <= K_AV1_MAX_TILE_ROWS);
    layout
}

/// `GetAV1ConformantLevelIdx()`: the lowest AV1 level whose limits hold for a
/// picture of `width` x `height` with `tile_cols` x `tile_rows` tiles. Returns
/// 31 (no level-based constraints) if no level fits.
pub fn get_av1_conformant_level_idx(width: u32, height: u32, tile_cols: u32, tile_rows: u32) -> u8 {
    let pic_size = u64::from(width) * u64::from(height);
    for level in &K_AV1_LEVEL_LIMITS {
        if pic_size <= level.max_pic_size
            && width <= level.max_h_size
            && height <= level.max_v_size
            && u64::from(tile_cols) * u64::from(tile_rows) <= u64::from(level.max_tiles)
            && tile_cols <= level.max_tile_cols
        {
            return level.level_idx;
        }
    }
    // seq_level_idx 31 has no level-based constraints.
    31
}

/// The fields of `D3D12_VIDEO_ENCODER_FRAME_SUBREGION_METADATA` that
/// `finalize_av1_tile_data()` reads. The D3D12 struct is taken as a trait,
/// since the D3D12 API is not ported.
pub trait FrameSubregionMetadata {
    /// `bStartOffset`: the offset of the tile data in the subregion, which is
    /// the size of the driver-reserved prefix.
    fn b_start_offset(&self) -> u64;
    /// `bSize`: the size of the subregion in bytes.
    fn b_size(&self) -> u64;
}

/// `FinalizeAV1TileData()`: checks the tiles the driver wrote into `data`, and
/// fills in the `tile_size_minus_1` prefixes of the tiles if the driver left
/// them reserved. Returns the error message if the tiles do not match `data`.
///
/// # Panics
///
/// Panics if there is not more than one tile, or if `tile_size_bytes` is not
/// in 1..=4 (C++ `CHECK`s).
pub fn finalize_av1_tile_data<T: FrameSubregionMetadata>(
    tiles: &[T],
    tile_size_bytes: usize,
    data: &mut [u8],
) -> Result<(), String> {
    assert!(tiles.len() > 1);
    // tile_size_bytes_minus_1 is 2 bits (spec 5.9.15).
    assert!((1..=4).contains(&tile_size_bytes));
    let max_tile_size: u64 = 1u64 << (8 * tile_size_bytes);
    let tile_size_bytes_u64 = tile_size_bytes as u64;

    // The first tile decides who writes the size prefixes; all tiles must agree.
    let driver_reserved = tiles[0].b_start_offset() != 0;
    let mut pos: usize = 0;
    for (i, tile) in tiles.iter().enumerate() {
        let last = i + 1 == tiles.len();
        // The last tile has no tile_size_minus_1 (spec 5.11.1).
        let expected_offset = if driver_reserved && !last {
            tile_size_bytes_u64
        } else {
            0
        };
        if tile.b_start_offset() != expected_offset {
            return Err(format!(
                "tile {i}: bStartOffset={}, expected {expected_offset}.",
                tile.b_start_offset()
            ));
        }
        let remaining = data.len() - pos;
        if tile.b_size() > remaining as u64 {
            return Err(format!(
                "tile {i}: bSize={} exceeds the {remaining} bytes left.",
                tile.b_size()
            ));
        }
        if last {
            if tile.b_size() == 0 || pos as u64 + tile.b_size() != data.len() as u64 {
                return Err(format!(
                    "tiles cover {} bytes, the driver wrote {}.",
                    pos as u64 + tile.b_size(),
                    data.len()
                ));
            }
            break;
        }
        if tile.b_size() <= tile_size_bytes_u64 {
            return Err(format!(
                "tile {i}: bSize={} leaves no tile data.",
                tile.b_size()
            ));
        }
        let tile_size = tile.b_size() - tile_size_bytes_u64;
        if tile_size > max_tile_size {
            return Err(format!(
                "tile {i}: {tile_size} bytes don't fit TileSizeBytes={tile_size_bytes}."
            ));
        }
        // le(TileSizeBytes) tile_size_minus_1 (spec 4.10.4, 5.11.1).
        let prefix = &mut data[pos..pos + tile_size_bytes];
        if driver_reserved {
            let little_endian = (tile_size - 1).to_le_bytes();
            prefix.copy_from_slice(&little_endian[..tile_size_bytes]);
        } else {
            let mut tile_size_minus_1: u64 = 0;
            for (b, byte) in prefix.iter().enumerate() {
                tile_size_minus_1 |= u64::from(*byte) << (8 * b);
            }
            if tile_size_minus_1 != tile_size - 1 {
                return Err(format!(
                    "tile {i}: tile_size_minus_1={tile_size_minus_1} in the bitstream, {} from bSize.",
                    tile_size - 1
                ));
            }
        }
        pos += tile.b_size() as usize;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `D3D12_VIDEO_ENCODER_FRAME_SUBREGION_METADATA` with the two fields the
    /// finalization reads.
    #[derive(Clone, Copy)]
    struct TileMetadata {
        b_size: u64,
        b_start_offset: u64,
    }

    impl FrameSubregionMetadata for TileMetadata {
        fn b_start_offset(&self) -> u64 {
            self.b_start_offset
        }
        fn b_size(&self) -> u64 {
            self.b_size
        }
    }

    const K_AV1_SB_SIZE: i32 = 64;
    const K_AV1_MAX_TILE_WIDTH_SB: u64 = (4096 / K_AV1_SB_SIZE) as u64;
    const K_AV1_MAX_TILE_AREA_SB: u64 = (4096 * 2304 / (K_AV1_SB_SIZE * K_AV1_SB_SIZE)) as u64;

    fn ceil_div(value: i32, divisor: i32) -> i32 {
        (value + divisor - 1) / divisor
    }

    fn make_tile_data(size: usize) -> Vec<u8> {
        vec![0xAB; size]
    }

    fn tile(b_size: u64, b_start_offset: u64) -> TileMetadata {
        TileMetadata {
            b_size,
            b_start_offset,
        }
    }

    #[test]
    fn small_resolution_stays_single_tile() {
        let layout = compute_av1_tile_layout(Size::new(1280, 720));
        assert_eq!(layout.rows, 1);
        assert_eq!(layout.cols, 1);
        assert_eq!(
            layout.col_widths_sb[0],
            ceil_div(1280, K_AV1_SB_SIZE) as u64
        );
        assert_eq!(
            layout.row_heights_sb[0],
            ceil_div(720, K_AV1_SB_SIZE) as u64
        );
    }

    #[test]
    fn known_good_boundary_stays_single_tile() {
        // 4032x2268: 2268 superblocks <= MAX_TILE_AREA (2304).
        let layout = compute_av1_tile_layout(Size::new(4032, 2268));
        assert_eq!(layout.rows, 1);
        assert_eq!(layout.cols, 1);
    }

    #[test]
    fn square_max_resolution_requires_multi_tile() {
        // 4096x4096: 4096 superblocks > MAX_TILE_AREA (2304).
        let layout = compute_av1_tile_layout(Size::new(4096, 4096));
        assert!(layout.rows * layout.cols > 1);
    }

    #[test]
    fn near_max_square_resolution_requires_multi_tile() {
        // 3968x3968: 3844 superblocks > MAX_TILE_AREA (2304).
        let layout = compute_av1_tile_layout(Size::new(3968, 3968));
        assert!(layout.rows * layout.cols > 1);
    }

    #[test]
    fn very_large_resolution_uses_multi_row_and_col() {
        let layout = compute_av1_tile_layout(Size::new(8192, 8192));
        assert!(layout.rows > 1);
        assert!(layout.cols > 1);
    }

    fn verify_layout_invariants(coded_size: Size) {
        let layout = compute_av1_tile_layout(coded_size);
        let sb_cols = ceil_div(coded_size.width(), K_AV1_SB_SIZE);
        let sb_rows = ceil_div(coded_size.height(), K_AV1_SB_SIZE);
        assert!(layout.cols as usize <= K_AV1_MAX_TILE_COLS);
        assert!(layout.rows as usize <= K_AV1_MAX_TILE_ROWS);

        let cols = &layout.col_widths_sb[..layout.cols as usize];
        let rows = &layout.row_heights_sb[..layout.rows as usize];
        assert_eq!(cols.iter().sum::<u64>(), sb_cols as u64);
        assert_eq!(rows.iter().sum::<u64>(), sb_rows as u64);
        let widest_col = *cols.iter().max().expect("at least one column");
        let tallest_row = *rows.iter().max().expect("at least one row");
        assert!(widest_col <= K_AV1_MAX_TILE_WIDTH_SB);
        assert!(widest_col * tallest_row <= K_AV1_MAX_TILE_AREA_SB);
        // Every tile is non-empty.
        assert!(*cols.iter().min().expect("at least one column") > 0);
        assert!(*rows.iter().min().expect("at least one row") > 0);

        // `cols` / `rows` match the counts spec 5.9.15 derives from the log2
        // values.
        let col_size_sb = ceil_div(sb_cols, 1 << layout.cols_log2);
        let row_size_sb = ceil_div(sb_rows, 1 << layout.rows_log2);
        assert_eq!(layout.cols, ceil_div(sb_cols, col_size_sb) as u32);
        assert_eq!(layout.rows, ceil_div(sb_rows, row_size_sb) as u32);
    }

    #[test]
    fn invariants_hold_across_resolutions() {
        for (width, height) in [
            (1280, 720),
            (1920, 1080),
            (4032, 2268),
            (3840, 2160),
            (4096, 4096),
            (4094, 4094),
            (4080, 4096),
            (4096, 4080),
            (3968, 3968),
            (8192, 8192),
            (8192, 128),
            (192, 8192),
            (4100, 4608),
            (8200, 1000),
            (4096, 36928),
        ] {
            verify_layout_invariants(Size::new(width, height));
        }
    }

    #[test]
    fn tile_count_can_be_below_power_of_two() {
        let layout = compute_av1_tile_layout(Size::new(4096, 36928));
        assert_eq!(layout.cols_log2, 0);
        assert_eq!(layout.cols, 1);
        assert_eq!(layout.rows_log2, 5);
        assert_eq!(layout.rows, 31);
        for i in 0..(layout.rows as usize - 1) {
            assert_eq!(layout.row_heights_sb[i], 19);
        }
        assert_eq!(layout.row_heights_sb[layout.rows as usize - 1], 7);
    }

    #[test]
    fn conformant_level_by_picture_size() {
        // 8192x8192 exceeds level 6.3; no ratified level covers it.
        assert_eq!(get_av1_conformant_level_idx(8192, 8192, 2, 4), 31);
        // 3204x2896 fits level 6.0.
        assert_eq!(get_av1_conformant_level_idx(3204, 2896, 1, 2), 16);
        // 1280x720 fits level 3.1.
        assert_eq!(get_av1_conformant_level_idx(1280, 720, 1, 1), 5);
        assert_eq!(get_av1_conformant_level_idx(192, 128, 1, 1), 0);
    }

    #[test]
    fn conformant_level_by_tile_grid() {
        // 16 columns exceed 5.3's MaxTileCols (8) but fit 6.0's (16).
        assert_eq!(get_av1_conformant_level_idx(3840, 2160, 16, 8), 16);
        // 256 tiles exceed level 6.3's MaxTiles (128).
        assert_eq!(get_av1_conformant_level_idx(3840, 2160, 16, 16), 31);
    }

    #[test]
    fn conformant_level_falls_back_to_max() {
        // 16384x17408 exceeds level 6.3.
        assert_eq!(get_av1_conformant_level_idx(16384, 17408, 1, 1), 31);
        assert_eq!(get_av1_conformant_level_idx(65536, 65536, 1, 1), 31);
    }

    #[test]
    fn fills_driver_reserved_prefixes() {
        let tiles = [tile(10, 1), tile(10, 1), tile(7, 0)];
        let mut data = make_tile_data(27);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_ok());
        // tile_size_minus_1 = 10 - 1 - 1 = 8.
        assert_eq!(data[0], 8);
        assert_eq!(data[10], 8);
        // Tile data and the last tile are left in place.
        assert_eq!(data[1], 0xAB);
        assert_eq!(data[20], 0xAB);
    }

    #[test]
    fn fills_multi_byte_prefix_little_endian() {
        // tile_size_minus_1 = 261 - 2 - 1 = 0x0102.
        let tiles = [tile(261, 2), tile(5, 0)];
        let mut data = make_tile_data(266);
        assert!(finalize_av1_tile_data(&tiles, 2, &mut data).is_ok());
        assert_eq!(data[0], 0x02);
        assert_eq!(data[1], 0x01);
    }

    #[test]
    fn keeps_matching_driver_written_prefixes() {
        let tiles = [tile(8, 0), tile(8, 0), tile(8, 0)];
        let mut data = make_tile_data(24);
        // tile_size_minus_1 = 8 - 1 - 1 = 6.
        data[0] = 6;
        data[8] = 6;
        let expected = data.clone();
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_ok());
        assert_eq!(data, expected);
    }

    #[test]
    fn rejects_mismatching_driver_written_prefix() {
        let tiles = [tile(8, 0), tile(8, 0)];
        let mut data = make_tile_data(16);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_err());
    }

    #[test]
    fn rejects_mixed_layouts() {
        let tiles = [tile(10, 1), tile(8, 0), tile(7, 0)];
        let mut data = make_tile_data(25);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_err());
    }

    #[test]
    fn rejects_reservation_not_matching_tile_size() {
        let tiles = [tile(10, 2), tile(7, 0)];
        let mut data = make_tile_data(17);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_err());
        assert!(finalize_av1_tile_data(&tiles, 3, &mut data).is_err());
    }

    #[test]
    fn rejects_offset_on_last_tile() {
        let tiles = [tile(10, 1), tile(7, 1)];
        let mut data = make_tile_data(17);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_err());
    }

    #[test]
    fn rejects_tile_without_data() {
        let tiles = [tile(1, 1), tile(7, 0)];
        let mut data = make_tile_data(8);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut data).is_err());

        let empty_last = [tile(10, 1), tile(0, 0)];
        let mut data2 = make_tile_data(10);
        assert!(finalize_av1_tile_data(&empty_last, 1, &mut data2).is_err());
    }

    #[test]
    fn rejects_size_mismatch() {
        let tiles = [tile(10, 1), tile(7, 0)];
        let mut longer = make_tile_data(18);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut longer).is_err());
        let mut shorter = make_tile_data(16);
        assert!(finalize_av1_tile_data(&tiles, 1, &mut shorter).is_err());
    }

    #[test]
    fn rejects_tile_too_large_for_tile_size_bytes() {
        // 256 bytes of tile data: tile_size_minus_1 = 255 fits 1 byte.
        let fits = [tile(257, 1), tile(1, 0)];
        let mut data = make_tile_data(258);
        assert!(finalize_av1_tile_data(&fits, 1, &mut data).is_ok());
        assert_eq!(data[0], 255);

        // 257 bytes of tile data: tile_size_minus_1 = 256 doesn't.
        let too_large = [tile(258, 1), tile(1, 0)];
        let mut data2 = make_tile_data(259);
        assert!(finalize_av1_tile_data(&too_large, 1, &mut data2).is_err());
    }
}
