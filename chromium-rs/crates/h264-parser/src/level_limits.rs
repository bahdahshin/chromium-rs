// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! H.264 level limits from Tables A-1 and A-2.
//!
//! Ported from `media/parsers/h264_level_limits.{h,cc}`. Unknown levels give
//! zero limits, as in the C++.

use crate::types::{level_idc, H264Profile};

/// Limits for one level, from Table A-1. Names follow the spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LevelLimits {
    /// MaxMBPS: maximum macroblock processing rate (MB/s).
    max_mbps: u32,
    /// MaxFS: maximum frame size (MBs).
    max_fs: u32,
    /// MaxDpbMbs: maximum decoded picture buffer size (MBs).
    max_dpb_mbs: u32,
    /// MaxBR for Baseline, Main and Extended profiles (kbit/s).
    max_main_br: u32,
}

const UNKNOWN_LEVEL: LevelLimits = LevelLimits {
    max_mbps: 0,
    max_fs: 0,
    max_dpb_mbs: 0,
    max_main_br: 0,
};

fn level_to_limits(level: u8) -> LevelLimits {
    // Table A-1: { MaxMBPS, MaxFS, MaxDpbMbs, MaxBR }.
    let (max_mbps, max_fs, max_dpb_mbs, max_main_br) = match level {
        level_idc::LEVEL_1_0 => (1485, 99, 396, 64),
        level_idc::LEVEL_1B => (1485, 99, 396, 128),
        level_idc::LEVEL_1_1 => (3000, 396, 900, 192),
        level_idc::LEVEL_1_2 => (6000, 396, 2376, 384),
        level_idc::LEVEL_1_3 => (11800, 396, 2376, 768),
        level_idc::LEVEL_2_0 => (11880, 396, 2376, 2000),
        level_idc::LEVEL_2_1 => (19800, 792, 4752, 4000),
        level_idc::LEVEL_2_2 => (20250, 1620, 8100, 4000),
        level_idc::LEVEL_3_0 => (40500, 1620, 8100, 10000),
        level_idc::LEVEL_3_1 => (108000, 3600, 18000, 14000),
        level_idc::LEVEL_3_2 => (216000, 5120, 20480, 20000),
        level_idc::LEVEL_4_0 => (245760, 8192, 32768, 20000),
        level_idc::LEVEL_4_1 => (245760, 8192, 32768, 50000),
        level_idc::LEVEL_4_2 => (522240, 8704, 34816, 50000),
        level_idc::LEVEL_5_0 => (589824, 22080, 110400, 135000),
        level_idc::LEVEL_5_1 => (983040, 36864, 184320, 240000),
        level_idc::LEVEL_5_2 => (2073600, 36864, 184320, 240000),
        level_idc::LEVEL_6_0 => (4177920, 139264, 696320, 240000),
        level_idc::LEVEL_6_1 => (8355840, 139264, 696320, 480000),
        level_idc::LEVEL_6_2 => (16711680, 139264, 696320, 800000),
        _ => return UNKNOWN_LEVEL,
    };
    LevelLimits {
        max_mbps,
        max_fs,
        max_dpb_mbs,
        max_main_br,
    }
}

/// Returns MaxMBPS, the maximum macroblock processing rate in macroblocks per
/// second, for `level`. Returns 0 for an unknown level.
pub fn level_to_max_mbps(level: u8) -> u32 {
    level_to_limits(level).max_mbps
}

/// Returns MaxFS, the maximum frame size in macroblocks, for `level`. Returns
/// 0 for an unknown level.
pub fn level_to_max_fs(level: u8) -> u32 {
    level_to_limits(level).max_fs
}

/// Returns MaxDpbMbs, the maximum decoded picture buffer size in macroblocks,
/// for `level`. Returns 0 for an unknown level.
pub fn level_to_max_dpb_mbs(level: u8) -> u32 {
    level_to_limits(level).max_dpb_mbs
}

/// Returns MaxBR, the maximum video bitrate in kbit/s, for `profile` and
/// `level` (Table A-2). Returns 0 for profiles without a rule, including
/// `None`.
pub fn profile_level_to_max_br(profile: Option<H264Profile>, level: u8) -> u32 {
    let max_main_br = level_to_limits(level).max_main_br;
    // High is 1.25 times the Baseline, Main and Extended value. Hi10P is 3
    // times, and Hi422P and Hi444PP are 4 times.
    match profile {
        Some(H264Profile::Baseline | H264Profile::Main | H264Profile::Extended) => max_main_br,
        Some(H264Profile::High) => max_main_br.saturating_mul(5) / 4,
        Some(H264Profile::High10) => max_main_br.saturating_mul(3),
        Some(H264Profile::High422 | H264Profile::High444Predictive) => {
            max_main_br.saturating_mul(4)
        }
        _ => 0,
    }
}

/// Returns true if `bitrate` (bit/s), `framerate` and `framesize_in_mbs` are
/// within the limits of `profile` and `level` from Table A-1 and A-2.
///
/// The macroblock rate is `framesize_in_mbs * framerate` in `u32`. It wraps
/// on overflow, as in the C++.
pub fn check_level_limits(
    profile: Option<H264Profile>,
    level: u8,
    bitrate: u32,
    framerate: u32,
    framesize_in_mbs: u32,
) -> bool {
    let max_bitrate = profile_level_to_max_br(profile, level).saturating_mul(1000);
    if bitrate > max_bitrate {
        return false;
    }
    if framesize_in_mbs > level_to_max_fs(level) {
        return false;
    }
    let mbps = framesize_in_mbs.wrapping_mul(framerate);
    mbps <= level_to_max_mbps(level)
}

/// Returns the lowest level that fits `profile`, `bitrate`, `framerate` and
/// `framesize_in_mbs`, or `None` if no level does.
pub fn find_valid_level(
    profile: Option<H264Profile>,
    bitrate: u32,
    framerate: u32,
    framesize_in_mbs: u32,
) -> Option<u8> {
    const LEVELS: [u8; 20] = [
        level_idc::LEVEL_1_0,
        level_idc::LEVEL_1B,
        level_idc::LEVEL_1_1,
        level_idc::LEVEL_1_2,
        level_idc::LEVEL_1_3,
        level_idc::LEVEL_2_0,
        level_idc::LEVEL_2_1,
        level_idc::LEVEL_2_2,
        level_idc::LEVEL_3_0,
        level_idc::LEVEL_3_1,
        level_idc::LEVEL_3_2,
        level_idc::LEVEL_4_0,
        level_idc::LEVEL_4_1,
        level_idc::LEVEL_4_2,
        level_idc::LEVEL_5_0,
        level_idc::LEVEL_5_1,
        level_idc::LEVEL_5_2,
        level_idc::LEVEL_6_0,
        level_idc::LEVEL_6_1,
        level_idc::LEVEL_6_2,
    ];
    LEVELS
        .into_iter()
        .find(|&level| check_level_limits(profile, level, bitrate, framerate, framesize_in_mbs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_values() {
        assert_eq!(level_to_max_fs(level_idc::LEVEL_3_1), 3600);
        assert_eq!(level_to_max_mbps(level_idc::LEVEL_3_1), 108000);
        assert_eq!(level_to_max_dpb_mbs(level_idc::LEVEL_6_2), 696320);
        assert_eq!(level_to_max_fs(0), 0);
    }

    #[test]
    fn max_bitrate_per_profile() {
        assert_eq!(
            profile_level_to_max_br(Some(H264Profile::Main), level_idc::LEVEL_3_1),
            14000
        );
        assert_eq!(
            profile_level_to_max_br(Some(H264Profile::High), level_idc::LEVEL_3_1),
            17500
        );
        assert_eq!(
            profile_level_to_max_br(Some(H264Profile::High10), level_idc::LEVEL_3_1),
            42000
        );
        assert_eq!(
            profile_level_to_max_br(Some(H264Profile::High422), level_idc::LEVEL_3_1),
            56000
        );
        assert_eq!(
            profile_level_to_max_br(Some(H264Profile::ScalableHigh), level_idc::LEVEL_3_1),
            0
        );
        assert_eq!(profile_level_to_max_br(None, level_idc::LEVEL_3_1), 0);
    }

    #[test]
    fn check_limits_and_find_level() {
        // 1080p30 is 8160 MBs at 30 fps, which needs level 4.0.
        assert!(!check_level_limits(
            Some(H264Profile::High),
            level_idc::LEVEL_3_1,
            1000,
            30,
            8160
        ));
        assert!(check_level_limits(
            Some(H264Profile::High),
            level_idc::LEVEL_4_0,
            10000,
            30,
            8160
        ));
        assert_eq!(
            find_valid_level(Some(H264Profile::High), 10000, 30, 8160),
            Some(level_idc::LEVEL_4_0)
        );
        // Larger than any level.
        assert_eq!(
            find_valid_level(Some(H264Profile::High), 0, 0, u32::MAX),
            None
        );
    }

    #[test]
    fn macroblock_rate_wraps_like_the_cpp() {
        // framesize * framerate = 2 * 2^31 = 2^32, which wraps to 0 in u32.
        // The frame size is within level 6.2 and the rate check passes.
        assert!(check_level_limits(
            Some(H264Profile::Baseline),
            level_idc::LEVEL_6_2,
            0,
            1 << 31,
            2
        ));
    }
}
