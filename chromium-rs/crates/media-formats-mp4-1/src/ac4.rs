// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! AC-4 configuration from the `dac4` box. Port of `media/formats/mp4/ac4.{h,cc}`.
//!
//! The parser follows ETSI TS 103 190-2 V1.2.1 (2018-02), E.5 AC4SpecificBox.
//! For IMS, see the Dolby AC-4 DASH signalling notes cited in the C++.

use crate::bit_reader::BitReader;

/// One substream group's parameters, as the C++ `AC4StreamInfo` struct. All
/// fields are bytes, so the struct has no padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ac4StreamInfo {
    pub bitstream_version: u8,
    pub presentation_version: u8,
    pub presentation_level: u8,
    pub is_ajoc: u8,
    pub is_ims: u8,
    pub channels: u8,
}

/// Number of channels that each speaker group index adds to a channel
/// mask. Table A.27 of ETSI TS 103 190-2 V1.2.1.
const SPEAKER_INDICES_MAP: [u32; 19] = [
    2, // (Group Index 00), Left (L) + Right (R).
    1, // (Group Index 01), Centre (C).
    2, // (Group Index 02), Left Surround (Ls) + Right Surround (Rs).
    2, // (Group Index 03), Left Back (Lb) + Right Back (Rb).
    2, // (Group Index 04), Top Front Left (Tfl) + Top Front Right (Tfr).
    2, // (Group Index 05), Top Back Left (Tbl) + Top Back Right (Tbr).
    1, // (Group Index 06), LFE.
    2, // (Group Index 07), Top Left (Tl) + Top Right (Tr).
    2, // (Group Index 08), Top Side Left (Tsl) + Top Side Right (Tsr).
    1, // (Group Index 09), Top Front Centre (Tfc).
    1, // (Group Index 10), Tfc.
    1, // (Group Index 11), Top Centre (Tc).
    1, // (Group Index 12), LFE2.
    2, // (Group Index 13), Bottom Front Left (Bfl) + Bottom Front Right (Bfr).
    1, // (Group Index 14), Bottom Front Centre (Bfc).
    1, // (Group Index 15), Back Centre (Cb).
    2, // (Group Index 16), Left Screen (Lscr) + Right Screen (Rscr).
    2, // (Group Index 17), Left Wide (Lw) + Right Wide (Rw).
    2, // (Group Index 18), Vertical Height Left (Vhl) + Vertical Height Right (Vhr).
];

/// Counts the channels in a speaker mask.
fn channel_mask_to_channel_count(mask: u32) -> u32 {
    let mut channels = 0;
    for (i, &count) in SPEAKER_INDICES_MAP.iter().enumerate() {
        if (mask >> i) & 0x1 != 0 {
            channels += count;
        }
    }
    channels
}

/// Returns `false` from the enclosing function when the check fails.
macro_rules! rcheck {
    ($cond:expr) => {
        if !($cond) {
            return false;
        }
    };
}

/// Returns `false` from the enclosing function when the read fails. Otherwise
/// gives the value.
macro_rules! take {
    ($e:expr) => {
        match $e {
            Some(value) => value,
            None => return false,
        }
    };
}

/// Skips the bit_rate_mode, bit_rate and bit_rate_precision fields
/// (2 + 32 + 32 bits).
fn parse_ac4_bitrate_dsi(reader: &mut BitReader<'_>) -> bool {
    rcheck!(reader.skip_bits(2 + 32 + 32));
    true
}

fn parse_alternative_info(reader: &mut BitReader<'_>) -> bool {
    // name_len, 16 bits.
    let name_len = take!(reader.read_usize(16));
    // presentation_name, 8 * name_len bits.
    rcheck!(reader.skip_bits(name_len * 8));

    // n_targets, 5 bits.
    let n_targets = take!(reader.read_usize(5));
    // n_targets * (target_md_compat, target_device_category), (3 + 8) bits each.
    rcheck!(reader.skip_bits(n_targets * (3 + 8)));
    true
}

/// Aligns the reader to the next byte boundary.
fn ac4_byte_align(reader: &mut BitReader<'_>) -> bool {
    let bits = reader.bits_read() % 8;
    if bits != 0 {
        rcheck!(reader.skip_bits(8 - bits));
    }
    true
}

/// Parses the AC-4 DSI, as the C++ `AC4` class does. Only DSI version 1 is
/// supported.
#[derive(Clone, Debug, Default)]
pub struct Ac4 {
    /// One entry per substream. Entries are added to the end, and never
    /// removed, so a second `parse()` call adds to the first one's entries.
    /// The C++ does the same.
    stream_info_internals: Vec<Ac4StreamInfo>,
}

impl Ac4 {
    /// Creates a parser with no stream information.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses the `dac4` payload in `data`.
    ///
    /// The C++ also takes a `MediaLog`, and its only use is debug logging, so
    /// it is not taken here.
    pub fn parse(&mut self, data: &[u8]) -> bool {
        if data.is_empty() {
            return false;
        }

        let mut reader = BitReader::new(data);

        // ac4_dsi_version, 3 bits.
        let ac4_dsi_version = take!(reader.read_u8(3));
        // Only DSI version 1 is supported, since version 0 is not used in
        // practice.
        if ac4_dsi_version == 1 {
            rcheck!(self.parse_ac4_dsi_v1(&mut reader));
        } else {
            return false;
        }

        !self.stream_info_internals.is_empty()
    }

    /// The stream information of the first substream, as six bytes: the
    /// bitstream version, presentation version, presentation level, AJOC
    /// flag, IMS flag and channel count. `None` when no substream was parsed.
    ///
    /// The C++ returns the vector without a check, and its `DCHECK` fails
    /// when the list is empty.
    pub fn stream_info(&self) -> Option<Vec<u8>> {
        let info = self.stream_info_internals.first()?;
        Some(vec![
            info.bitstream_version,
            info.presentation_version,
            info.presentation_level,
            info.is_ajoc,
            info.is_ims,
            info.channels,
        ])
    }

    fn parse_ac4_dsi_v1(&mut self, reader: &mut BitReader<'_>) -> bool {
        // bitstream_version, 7 bits.
        let bitstream_version = take!(reader.read_u8(7));
        // fs_index and frame_rate_index, (1 + 4) bits.
        rcheck!(reader.skip_bits(1 + 4));
        // n_presentations, 9 bits.
        let n_presentations = take!(reader.read_u16(9));

        if bitstream_version > 1 {
            // b_program_id, 1 bit.
            let b_program_id = take!(reader.read_u8(1));
            if b_program_id != 0 {
                // short_program_id, 16 bits.
                rcheck!(reader.skip_bits(16));
                // b_uuid, 1 bit.
                let b_uuid = take!(reader.read_u8(1));
                if b_uuid != 0 {
                    // program_uuid, 16 * 8 bits.
                    rcheck!(reader.skip_bits(16 * 8));
                }
            }
        }

        rcheck!(parse_ac4_bitrate_dsi(reader));
        rcheck!(ac4_byte_align(reader));

        for _ in 0..n_presentations {
            // presentation_version, 8 bits.
            let presentation_version = take!(reader.read_u8(8));
            // pres_bytes is 8 bits, and becomes 8 + 16 bits when it is 255.
            // The sum can be 65790, which does not fit in a `u16`.
            let mut pres_bytes = take!(reader.read_usize(8));
            if pres_bytes == 255 {
                // add_pres_bytes, 16 bits.
                let add_pres_bytes = take!(reader.read_u16(16));
                pres_bytes += usize::from(add_pres_bytes);
            }

            let mut consumed_pres_bytes = 0usize;
            if presentation_version == 0 {
                // This case is not supported anymore.
                return false;
            } else if presentation_version == 1 || presentation_version == 2 {
                rcheck!(self.parse_ac4_presentation_v1_dsi(
                    reader,
                    pres_bytes,
                    &mut consumed_pres_bytes,
                    bitstream_version,
                    presentation_version,
                ));
            }

            rcheck!(pres_bytes >= consumed_pres_bytes);
            let skip_bytes = pres_bytes - consumed_pres_bytes;
            rcheck!(reader.skip_bits(skip_bytes * 8));
        }

        true
    }

    /// Parses one presentation. Sets `consumed_pres_bytes` to the number of
    /// bytes the presentation used, counted from its start.
    fn parse_ac4_presentation_v1_dsi(
        &mut self,
        reader: &mut BitReader<'_>,
        pres_bytes: usize,
        consumed_pres_bytes: &mut usize,
        bitstream_version: u8,
        presentation_version: u8,
    ) -> bool {
        let initial_bits_read = reader.bits_read();

        // presentation_config_v1, 5 bits.
        let presentation_config_v1 = take!(reader.read_u8(5));

        let b_add_emdf_substreams: u8 = if presentation_config_v1 == 0x06 {
            1
        } else {
            // mdcompat, 3 bits.
            let mdcompat = take!(reader.read_u8(3));
            // b_presentation_id, 1 bit.
            let b_presentation_id = take!(reader.read_u8(1));
            if b_presentation_id != 0 {
                // presentation_id, 5 bits.
                rcheck!(reader.skip_bits(5));
            }
            // dsi_frame_rate_multiply_info, dsi_frame_rate_fraction_info,
            // presentation_emdf_version, presentation_key_id, (2 + 2 + 5 + 10)
            // bits.
            rcheck!(reader.skip_bits(19));

            // b_presentation_channel_coded, 1 bit.
            let b_presentation_channel_coded = take!(reader.read_u8(1));
            if b_presentation_channel_coded != 0 {
                // dsi_presentation_ch_mode, 5 bits.
                let dsi_presentation_ch_mode = take!(reader.read_u8(5));
                if matches!(dsi_presentation_ch_mode, 11..=14) {
                    // pres_b_4_back_channels_present, pres_top_channel_pairs,
                    // (1 + 2) bits.
                    rcheck!(reader.skip_bits(3));
                }
                // presentation_channel_mask_v1, 24 bits.
                rcheck!(reader.skip_bits(24));
            }

            // b_presentation_core_differs, 1 bit.
            let b_presentation_core_differs = take!(reader.read_u8(1));
            if b_presentation_core_differs != 0 {
                // b_presentation_core_channel_coded, 1 bit.
                let b_presentation_core_channel_coded = take!(reader.read_u8(1));
                if b_presentation_core_channel_coded != 0 {
                    // dsi_presentation_channel_mode_core, 2 bits.
                    rcheck!(reader.skip_bits(2));
                }
            }

            // b_presentation_filter, 1 bit.
            let b_presentation_filter = take!(reader.read_u8(1));
            if b_presentation_filter != 0 {
                // b_enable_presentation, 1 bit.
                rcheck!(reader.skip_bits(1));
                // n_filter_bytes, 8 bits.
                let n_filter_bytes = take!(reader.read_usize(8));
                // filter_data, n_filter_bytes * 8 bits.
                rcheck!(reader.skip_bits(n_filter_bytes * 8));
            }

            let ac4_substream_groups: usize = if presentation_config_v1 == 0x1f {
                1
            } else {
                // b_multi_pid, 1 bit.
                let _b_multi_pid = take!(reader.read_u8(1));

                match presentation_config_v1 {
                    0..=2 => 2,
                    3 | 4 => 3,
                    5 => {
                        // n_substream_groups_minus2, 3 bits.
                        let n_substream_groups_minus2 = take!(reader.read_usize(3));
                        n_substream_groups_minus2 + 2
                    }
                    _ => {
                        // n_skip_bytes, 7 bits.
                        let n_skip_bytes = take!(reader.read_usize(7));
                        // skip_data, n_skip_bytes * 8 bits.
                        rcheck!(reader.skip_bits(n_skip_bytes * 8));
                        0
                    }
                }
            };

            for _ in 0..ac4_substream_groups {
                rcheck!(self.parse_ac4_substream_group_dsi(
                    reader,
                    bitstream_version,
                    presentation_version,
                    mdcompat,
                ));
            }

            // b_pre_virtualized, 1 bit.
            rcheck!(reader.skip_bits(1));
            // b_add_emdf_substreams, 1 bit.
            take!(reader.read_u8(1))
        };

        if b_add_emdf_substreams != 0 {
            // n_add_emdf_substreams, 7 bits.
            let n_add_emdf_substreams = take!(reader.read_usize(7));
            // substream_emdf_version, substream_key_id, (5 + 10) bits each.
            rcheck!(reader.skip_bits(15 * n_add_emdf_substreams));
        }

        // b_presentation_bitrate_info, 1 bit.
        let b_presentation_bitrate_info = take!(reader.read_u8(1));
        if b_presentation_bitrate_info != 0 {
            rcheck!(parse_ac4_bitrate_dsi(reader));
        }

        // b_alternative, 1 bit.
        let b_alternative = take!(reader.read_u8(1));
        if b_alternative != 0 {
            rcheck!(ac4_byte_align(reader));
            rcheck!(parse_alternative_info(reader));
        }

        rcheck!(ac4_byte_align(reader));

        let consumed_bytes = reader.bits_read().saturating_sub(initial_bits_read) / 8;
        if consumed_bytes < pres_bytes {
            // de_indicator, 1 bit.
            rcheck!(reader.skip_bits(1));
            // dolby_atmos_indicator, 1 bit.
            rcheck!(reader.skip_bits(1));
            // reserved, 4 bits.
            rcheck!(reader.skip_bits(4));
            // b_extended_presentation_id, 1 bit.
            let b_extended_presentation_id = take!(reader.read_u8(1));
            if b_extended_presentation_id != 0 {
                // extended_presentation_id, 9 bits.
                rcheck!(reader.skip_bits(9));
            } else {
                // reserved, 1 bit.
                rcheck!(reader.skip_bits(1));
            }
        }

        *consumed_pres_bytes = reader.bits_read().saturating_sub(initial_bits_read) / 8;
        true
    }

    /// Parses one substream group. Adds one entry to `stream_info_internals`
    /// for each substream.
    fn parse_ac4_substream_group_dsi(
        &mut self,
        reader: &mut BitReader<'_>,
        bitstream_version: u8,
        presentation_version: u8,
        presentation_level: u8,
    ) -> bool {
        // presentation_version is 2 when streaming IMS. See the Dolby AC-4
        // DASH signalling notes cited in the module comment.
        // This value is kept across the loop below. The C++ does the same.
        let mut stream_info = Ac4StreamInfo {
            bitstream_version,
            presentation_version,
            presentation_level,
            is_ims: u8::from(presentation_version == 0x02),
            is_ajoc: 0,
            channels: 0,
        };

        // b_substreams_present, 1 bit. The value is not used.
        let _b_substreams_present = take!(reader.read_u8(1));
        // b_hsf_ext, 1 bit.
        rcheck!(reader.skip_bits(1));
        // b_channel_coded, 1 bit.
        let b_channel_coded = take!(reader.read_u8(1));
        // n_substreams, 8 bits.
        let n_substreams = take!(reader.read_u8(8));
        for _ in 0..n_substreams {
            // dsi_sf_multiplier, 2 bits.
            rcheck!(reader.skip_bits(2));
            // b_substream_bitrate_indicator, 1 bit.
            let b_substream_bitrate_indicator = take!(reader.read_u8(1));
            if b_substream_bitrate_indicator != 0 {
                // substream_bitrate_indicator, 5 bits.
                rcheck!(reader.skip_bits(5));
            }
            if b_channel_coded != 0 {
                // dsi_substream_channel_mask, 24 bits.
                let dsi_substream_channel_mask = take!(reader.read_u32(24));
                // The C++ stores this as an `int`, then as a `uint8_t`.
                stream_info.channels =
                    channel_mask_to_channel_count(dsi_substream_channel_mask) as u8;
            } else {
                // b_ajoc, 1 bit.
                let b_ajoc = take!(reader.read_u8(1));
                stream_info.is_ajoc = b_ajoc;

                if b_ajoc != 0 {
                    // b_static_dmx, 1 bit.
                    let b_static_dmx = take!(reader.read_u8(1));
                    if b_static_dmx == 0 {
                        // n_dmx_objects_minus1, 4 bits.
                        rcheck!(reader.skip_bits(4));
                    }
                    // n_umx_objects_minus1, 6 bits.
                    rcheck!(reader.skip_bits(6));
                }

                // b_substream_contains_bed_objects,
                // b_substream_contains_dynamic_objects,
                // b_substream_contains_ISF_objects, reserved, (1 + 1 + 1 + 1)
                // bits.
                rcheck!(reader.skip_bits(4));
            }
            self.stream_info_internals.push(stream_info);
        }

        // b_content_type, 1 bit.
        let b_content_type = take!(reader.read_u8(1));
        if b_content_type != 0 {
            // content_classifier, 3 bits.
            rcheck!(reader.skip_bits(3));
            // b_language_indicator, 1 bit.
            let b_language_indicator = take!(reader.read_u8(1));
            if b_language_indicator != 0 {
                // n_language_tag_bytes, 6 bits.
                let n_language_tag_bytes = take!(reader.read_usize(6));
                // language_tag_bytes, 8 * n_language_tag_bytes bits.
                rcheck!(reader.skip_bits(n_language_tag_bytes * 8));
            }
        }

        true
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// Decodes the first six bytes of `StreamInfo()` as the C++ tests do.
    fn stream_info_of(ac4: &Ac4) -> Ac4StreamInfo {
        let bytes = ac4.stream_info().expect("stream info");
        Ac4StreamInfo {
            bitstream_version: bytes[0],
            presentation_version: bytes[1],
            presentation_level: bytes[2],
            is_ajoc: bytes[3],
            is_ims: bytes[4],
            channels: bytes[5],
        }
    }

    #[test]
    fn no_input_test() {
        let mut ac4 = Ac4::new();
        assert!(!ac4.parse(&[]));
    }

    #[test]
    fn short_invalid_input_test() {
        let mut ac4 = Ac4::new();
        assert!(!ac4.parse(&[0x06, 0xC8]));
    }

    #[test]
    fn channel_based_coding_input_test() {
        // Format              : AC-4
        // Bitstream version   : 2
        // Presentation version: 1
        // Presentation level  : 1
        // Channel mode        : 5.1
        // Channel layout      : L R C LFE Ls Rs
        let data = [
            0x20, 0x9a, 0x01, 0x60, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0x0e,
            0xf9, 0x00, 0x00, 0x09, 0x00, 0x00, 0x11, 0xca, 0x02, 0x00, 0x00, 0x11, 0xc0, 0x80,
        ];
        let mut ac4 = Ac4::new();
        assert!(ac4.parse(&data));

        let stream_info = stream_info_of(&ac4);
        assert_eq!(stream_info.bitstream_version, 0x02);
        assert_eq!(stream_info.presentation_version, 0x01);
        assert_eq!(stream_info.presentation_level, 0x01);
        assert_eq!(stream_info.is_ajoc, 0);
        assert_eq!(stream_info.is_ims, 0);
        assert_eq!(stream_info.channels, 6);
    }

    #[test]
    fn ims_input_test() {
        // Format              : AC-4
        // Bitstream version   : 2
        // Presentation version: 2
        // Presentation level  : 0
        // Channel mode        : Stereo
        // Channel layout      : L R
        let data = [
            0x20, 0xba, 0x02, 0x40, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x02, 0x0f,
            0xf8, 0x80, 0x00, 0x00, 0x42, 0x00, 0x00, 0x02, 0x50, 0x10, 0x00, 0x00, 0x03, 0x08,
            0xc0, 0x01, 0x0f, 0xf8, 0x80, 0x00, 0x00, 0x42, 0x00, 0x00, 0x02, 0x50, 0x10, 0x00,
            0x00, 0x03, 0x00, 0xc0,
        ];
        let mut ac4 = Ac4::new();
        assert!(ac4.parse(&data));

        let stream_info = stream_info_of(&ac4);
        assert_eq!(stream_info.bitstream_version, 0x02);
        assert_eq!(stream_info.presentation_version, 0x02);
        assert_eq!(stream_info.presentation_level, 0x00);
        assert_eq!(stream_info.is_ajoc, 0);
        assert_eq!(stream_info.is_ims, 1);
        assert_eq!(stream_info.channels, 2);
    }

    #[test]
    fn ajoc_input_test() {
        // Format              : AC-4
        // Bitstream version   : 2
        // Presentation version: 1
        // Presentation level  : 4
        let data = [
            0x20, 0xba, 0x01, 0x40, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0x0b,
            0xfc, 0x80, 0x00, 0x00, 0x08, 0x02, 0x28, 0x3d, 0x20, 0x00, 0x00,
        ];
        let mut ac4 = Ac4::new();
        assert!(ac4.parse(&data));

        let stream_info = stream_info_of(&ac4);
        assert_eq!(stream_info.bitstream_version, 0x02);
        assert_eq!(stream_info.presentation_version, 0x01);
        assert_eq!(stream_info.presentation_level, 0x04);
        assert_eq!(stream_info.is_ajoc, 1);
        assert_eq!(stream_info.is_ims, 0);
        assert_eq!(stream_info.channels, 0);
    }

    #[test]
    fn zero_pres_bytes_input_test() {
        // Same header as channel_based_coding_input_test, but with pres_bytes
        // (byte 13) set to 0. Should fail without a checked-cast crash.
        let data = [
            0x20, 0x9a, 0x01, 0x60, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0x00,
            0xf9, 0x00, 0x00, 0x09, 0x00, 0x00, 0x11, 0xca, 0x02, 0x00, 0x00, 0x11, 0xc0, 0x80,
        ];
        let mut ac4 = Ac4::new();
        assert!(!ac4.parse(&data));
    }

    #[test]
    fn extended_pres_bytes_input_test() {
        // Same presentation payload as channel_based_coding_input_test, but
        // with pres_bytes = 255 (0xff) and add_pres_bytes = 1 (0x00, 0x01),
        // giving a 256-byte presentation.
        let mut data = vec![
            0x20, 0x9a, 0x01, 0x60, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0xff,
            0x00, 0x01, 0xf9, 0x00, 0x00, 0x09, 0x00, 0x00, 0x11, 0xca, 0x02, 0x00, 0x00, 0x11,
            0xc0, 0x80,
        ];
        // Pad to 16 (header) + 256 (pres_bytes) = 272 bytes.
        data.resize(16 + 256, 0x00);

        let mut ac4 = Ac4::new();
        assert!(ac4.parse(&data));
    }
}
