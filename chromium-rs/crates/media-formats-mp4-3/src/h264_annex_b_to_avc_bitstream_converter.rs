// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts an H.264 Annex B chunk to AVC length-prefixed NAL units, after
//! `media/formats/mp4/h264_annex_b_to_avc_bitstream_converter.{h,cc}`.
//!
//! The parser is `h264-parser`. The C++ parser object lives across calls and
//! keeps the SPS and PPS it has seen. The Rust parser borrows the stream, so
//! it cannot be kept across calls. Instead each call feeds the stored SPS,
//! SPS extension and PPS NAL units back into a fresh parser, in front of the
//! chunk. The parser then has the same state the C++ one has.

use crate::mp4_status::{ChunkOutput, ConvertError, Mp4Status};
use h264_parser::types::nal_unit_type;
use h264_parser::types::H264Error;
use h264_parser::H264Parser;
use std::collections::{BTreeMap, BTreeSet};

/// The Annex B start code written in front of each stored NAL unit when the
/// stored units are fed back into the parser.
const START_CODE: [u8; 4] = [0x00, 0x00, 0x00, 0x01];

/// The AVC decoder configuration, after `AVCDecoderConfigurationRecord` in
/// `box_definitions.h`. That header is not part of this crate, so only the
/// fields the converter sets are here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvcDecoderConfigurationRecord {
    pub version: u8,
    pub profile_indication: u8,
    pub profile_compatibility: u8,
    pub avc_level: u8,
    /// The size of the NAL unit length field in bytes: 1, 2 or 4.
    pub length_size: u8,
    pub sps_list: Vec<Vec<u8>>,
    pub pps_list: Vec<Vec<u8>>,
    pub sps_ext_list: Vec<Vec<u8>>,
    pub chroma_format: u8,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
}

/// Converts Annex B H.264 to AVC, and keeps the latest decoder configuration.
pub struct H264AnnexBToAvcBitstreamConverter {
    config: AvcDecoderConfigurationRecord,
    id2sps: BTreeMap<i32, Vec<u8>>,
    id2sps_ext: BTreeMap<i32, Vec<u8>>,
    id2pps: BTreeMap<i32, Vec<u8>>,
    active_sps_id: i32,
    active_pps_id: i32,
    add_parameter_sets_in_bitstream: bool,
}

impl H264AnnexBToAvcBitstreamConverter {
    /// Creates the converter.
    ///
    /// `add_parameter_sets_in_bitstream` says whether the parameter sets are
    /// also written into the output. When false they are only in the
    /// configuration, which is what `avc1` needs. When true they are in both,
    /// which is what `avc3` needs. The C++ always inserts them when the
    /// configuration changes in this mode, and so does this.
    pub fn new(add_parameter_sets_in_bitstream: bool) -> Self {
        // These parts of the configuration never change.
        let config = AvcDecoderConfigurationRecord {
            version: 1,
            length_size: 4,
            ..AvcDecoderConfigurationRecord::default()
        };
        Self {
            config,
            id2sps: BTreeMap::new(),
            id2sps_ext: BTreeMap::new(),
            id2pps: BTreeMap::new(),
            active_sps_id: -1,
            active_pps_id: -1,
            add_parameter_sets_in_bitstream,
        }
    }

    /// Converts one chunk of Annex B data into `output`, with each NAL unit
    /// prefixed by its length.
    ///
    /// If `output` is too small, the error is [`Mp4Status::BufferTooSmall`],
    /// and `size_out` holds the size needed. Some state may change even when
    /// the call fails, as in the C++.
    pub fn convert_chunk(
        &mut self,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<ChunkOutput, ConvertError> {
        // Feed the stored parameter sets to a new parser, in front of the
        // chunk. SPS come first, so that the PPS can be parsed.
        let mut prefix: Vec<u8> = Vec::new();
        let mut prefix_count: usize = 0;
        for blob in self
            .id2sps
            .values()
            .chain(self.id2sps_ext.values())
            .chain(self.id2pps.values())
        {
            prefix.extend_from_slice(&START_CODE);
            prefix.extend_from_slice(blob);
            prefix_count += 1;
        }
        let owned: Vec<u8>;
        let stream: &[u8] = if prefix_count == 0 {
            input
        } else {
            prefix.extend_from_slice(input);
            owned = prefix;
            &owned
        };
        let mut parser = H264Parser::new();
        parser.set_stream(stream);
        for _ in 0..prefix_count {
            // The stored units were valid when they were stored, so errors
            // here are not expected. If one happens, the parser stays as far
            // as it got.
            let Ok(nalu) = parser.advance_to_next_nalu() else {
                break;
            };
            match nalu.nal_unit_type {
                nal_unit_type::SPS => {
                    let _ = parser.parse_sps();
                }
                nal_unit_type::SPS_EXT => {
                    let _ = parser.parse_sps_ext();
                }
                nal_unit_type::PPS => {
                    let _ = parser.parse_pps();
                }
                _ => {}
            }
        }

        // Scan the chunk. Parameter sets are stored, and slices are kept with
        // the active configuration.
        let length_size = usize::from(self.config.length_size);
        let mut slice_units: Vec<&[u8]> = Vec::new();
        let mut data_size: usize = 0;
        let mut config_changed = false;
        let mut new_active_sps_id: i32 = -1;
        let mut new_active_pps_id: i32 = -1;
        // The IDs to put in the configuration. A BTreeSet is iterated in
        // key order, as the C++ flat_set is.
        let mut sps_to_include: BTreeSet<i32> = BTreeSet::new();
        let mut pps_to_include: BTreeSet<i32> = BTreeSet::new();

        loop {
            let nalu = match parser.advance_to_next_nalu() {
                Ok(nalu) => nalu,
                Err(H264Error::EndOfStream) => break,
                Err(H264Error::UnsupportedStream) => {
                    return Err(ConvertError::new(Mp4Status::UnsupportedStream));
                }
                Err(H264Error::InvalidStream) => {
                    return Err(ConvertError::new(Mp4Status::FailedToParse));
                }
            };
            match nalu.nal_unit_type {
                nal_unit_type::AUD => {}
                nal_unit_type::SPS => {
                    let sps_id = parser
                        .parse_sps()
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidSps))?;
                    self.id2sps.insert(sps_id, nalu.data.to_vec());
                    self.id2sps_ext.remove(&sps_id);
                    sps_to_include.insert(sps_id);
                    config_changed = true;
                }
                nal_unit_type::SPS_EXT => {
                    let sps_id = parser
                        .parse_sps_ext()
                        .map_err(|_| ConvertError::new(Mp4Status::FailedToParse))?;
                    self.id2sps_ext.insert(sps_id, nalu.data.to_vec());
                    config_changed = true;
                }
                nal_unit_type::PPS => {
                    let pps_id = parser
                        .parse_pps()
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidPps))?;
                    self.id2pps.insert(pps_id, nalu.data.to_vec());
                    pps_to_include.insert(pps_id);
                    if let Some(pps) = parser.pps(pps_id) {
                        sps_to_include.insert(pps.seq_parameter_set_id);
                    }
                    config_changed = true;
                }
                nal_unit_type::SLICE_DATA_A
                | nal_unit_type::SLICE_DATA_B
                | nal_unit_type::SLICE_DATA_C
                | nal_unit_type::NON_IDR_SLICE
                | nal_unit_type::IDR_SLICE => {
                    let slice_hdr = parser
                        .parse_slice_header(&nalu)
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidSliceHeader))?;
                    let pps = parser
                        .pps(slice_hdr.pic_parameter_set_id)
                        .ok_or(ConvertError::new(Mp4Status::FailedToLookupPps))?;
                    let pps_id = pps.pic_parameter_set_id;
                    let sps = parser
                        .sps(pps.seq_parameter_set_id)
                        .ok_or(ConvertError::new(Mp4Status::FailedToLookupSps))?;
                    new_active_pps_id = pps_id;
                    new_active_sps_id = sps.seq_parameter_set_id;
                    pps_to_include.insert(new_active_pps_id);
                    sps_to_include.insert(new_active_sps_id);
                    if new_active_sps_id != self.active_sps_id {
                        // The C++ checks that only an IDR slice changes the
                        // SPS here, in a DCHECK. That is not enforced.
                        config_changed = true;
                    }
                    slice_units.push(nalu.data);
                    data_size += length_size + nalu.data.len();
                }
                _ => {
                    slice_units.push(nalu.data);
                    data_size += length_size + nalu.data.len();
                }
            }
        }

        if config_changed && self.add_parameter_sets_in_bitstream {
            // Insert the parameter sets at the front, as the C++ does. Each
            // insert goes before the previous ones, so the final order is
            // SPS, SPS extension, then PPS, each in key order.
            for id in &pps_to_include {
                let Some(blob) = self.id2pps.get(id) else {
                    return Err(ConvertError::new(Mp4Status::FailedToLookupPps));
                };
                slice_units.insert(0, blob.as_slice());
                data_size += length_size + blob.len();
            }
            for id in &sps_to_include {
                let Some(blob) = self.id2sps.get(id) else {
                    return Err(ConvertError::new(Mp4Status::FailedToLookupSps));
                };
                if let Some(ext) = self.id2sps_ext.get(id) {
                    slice_units.insert(0, ext.as_slice());
                    data_size += length_size + ext.len();
                }
                slice_units.insert(0, blob.as_slice());
                data_size += length_size + blob.len();
            }
        }

        // From here on the size is known, and the C++ has set size_out.
        let size_known = |status: Mp4Status| ConvertError {
            status,
            size_out: Some(data_size),
        };
        if data_size > output.len() {
            return Err(size_known(Mp4Status::BufferTooSmall));
        }

        // Write each slice NAL unit, with its 32-bit big-endian length.
        let mut pos: usize = 0;
        for unit in &slice_units {
            // The C++ writes the length as a 32-bit value.
            let length = (unit.len() as u32).to_be_bytes();
            let Some(dst) = output.get_mut(pos..pos + length.len()) else {
                return Err(size_known(Mp4Status::BufferTooSmall));
            };
            dst.copy_from_slice(&length);
            pos += length.len();
            let Some(dst) = output.get_mut(pos..pos + unit.len()) else {
                return Err(size_known(Mp4Status::BufferTooSmall));
            };
            dst.copy_from_slice(unit);
            pos += unit.len();
        }

        // Only now that everything is written is the configuration updated.
        if config_changed {
            if new_active_sps_id < 0 {
                new_active_sps_id = self.active_sps_id;
            }
            if new_active_pps_id < 0 {
                new_active_pps_id = self.active_pps_id;
            }
            let active_sps = parser
                .sps(new_active_sps_id)
                .ok_or(size_known(Mp4Status::FailedToLookupSps))?;
            self.active_pps_id = new_active_pps_id;
            self.active_sps_id = new_active_sps_id;

            self.config.sps_list.clear();
            self.config.pps_list.clear();
            self.config.sps_ext_list.clear();
            // Key order, as in the C++ flat_set.
            for id in &sps_to_include {
                let Some(blob) = self.id2sps.get(id) else {
                    return Err(size_known(Mp4Status::FailedToLookupSps));
                };
                self.config.sps_list.push(blob.clone());
                if let Some(ext) = self.id2sps_ext.get(id) {
                    self.config.sps_ext_list.push(ext.clone());
                }
            }
            for id in &pps_to_include {
                let Some(blob) = self.id2pps.get(id) else {
                    return Err(size_known(Mp4Status::FailedToLookupPps));
                };
                self.config.pps_list.push(blob.clone());
            }

            self.config.profile_indication = active_sps.profile_idc;
            // Bits 0 and 1 are reserved and must always be zero.
            self.config.profile_compatibility = (u8::from(active_sps.constraint_set0_flag) << 7)
                | (u8::from(active_sps.constraint_set1_flag) << 6)
                | (u8::from(active_sps.constraint_set2_flag) << 5)
                | (u8::from(active_sps.constraint_set3_flag) << 4)
                | (u8::from(active_sps.constraint_set4_flag) << 3)
                | (u8::from(active_sps.constraint_set5_flag) << 2);
            self.config.avc_level = active_sps.level_idc;
            self.config.chroma_format = active_sps.chroma_format_idc as u8;
            self.config.bit_depth_luma_minus8 = active_sps.bit_depth_luma_minus8 as u8;
            self.config.bit_depth_chroma_minus8 = active_sps.bit_depth_chroma_minus8 as u8;
        }

        Ok(ChunkOutput {
            config_changed,
            size: data_size,
        })
    }

    /// The latest decoder configuration, from the converted chunks.
    pub fn current_config(&self) -> &AvcDecoderConfigurationRecord {
        &self.config
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use media_formats_mp4_1::avc::convert_avc_to_annexb_in_place_for_length_size4;

    /// Parses the Annex B NAL units in `data`, and returns the parameter
    /// sets in order, as their NAL unit types. Checks that each one parses.
    fn parameter_set_types(data: &[u8]) -> Vec<u8> {
        let mut parser = H264Parser::new();
        parser.set_stream(data);
        let mut types = Vec::new();
        loop {
            let nalu = match parser.advance_to_next_nalu() {
                Ok(nalu) => nalu,
                Err(H264Error::EndOfStream) => break,
                Err(e) => panic!("unexpected parse error {e:?}"),
            };
            match nalu.nal_unit_type {
                nal_unit_type::SPS => {
                    let sps_id = parser.parse_sps().expect("SPS parses");
                    assert!(parser.sps(sps_id).is_some());
                    types.push(nalu.nal_unit_type);
                }
                nal_unit_type::PPS => {
                    let pps_id = parser.parse_pps().expect("PPS parses");
                    assert!(parser.pps(pps_id).is_some());
                    types.push(nalu.nal_unit_type);
                }
                nal_unit_type::SPS_EXT => {
                    let sps_id = parser.parse_sps_ext().expect("SPS ext parses");
                    assert!(parser.sps(sps_id).is_some());
                    types.push(nalu.nal_unit_type);
                }
                _ => {}
            }
        }
        types
    }

    #[test]
    fn success() {
        let chunks: [(&str, &[u8]); 8] = [
            (
                "chunk1-config-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk1-config-idr.bin"),
            ),
            (
                "chunk2-non-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk2-non-idr.bin"),
            ),
            (
                "chunk3-non-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk3-non-idr.bin"),
            ),
            (
                "chunk4-non-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk4-non-idr.bin"),
            ),
            (
                "chunk5-non-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk5-non-idr.bin"),
            ),
            (
                "chunk6-config-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk6-config-idr.bin"),
            ),
            (
                "chunk7-non-idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/chunk7-non-idr.bin"),
            ),
            (
                "pps_neq_sps_config_idr.bin",
                include_bytes!("../tests/data/h264_annex_b_fuzz_corpus/pps_neq_sps_config_idr.bin"),
            ),
        ];
        for add_parameter_sets_in_bitstream in [false, true] {
            let mut converter =
                H264AnnexBToAvcBitstreamConverter::new(add_parameter_sets_in_bitstream);
            for (name, input) in chunks {
                let mut output: Vec<u8> = Vec::new();
                // The first call has no room, so it reports the size needed.
                let err = converter
                    .convert_chunk(input, &mut output)
                    .expect_err("empty output is too small");
                assert_eq!(err.status, Mp4Status::BufferTooSmall, "{name}");
                let desired_size = err.size_out.expect("size is reported");
                output.resize(desired_size, 0);
                let result = converter
                    .convert_chunk(input, &mut output)
                    .unwrap_or_else(|e| panic!("{name}: {:?}", e.status));
                let config_changed = result.config_changed;

                // Convert back to Annex B, and check where the parameter sets are.
                convert_avc_to_annexb_in_place_for_length_size4(&mut output);
                let parameter_sets = parameter_set_types(&output);
                if add_parameter_sets_in_bitstream && config_changed {
                    assert_eq!(
                        parameter_sets,
                        [nal_unit_type::SPS, nal_unit_type::PPS],
                        "{name}"
                    );
                } else {
                    assert!(parameter_sets.is_empty(), "{name}");
                }

                let config = converter.current_config();
                if name.contains("config") {
                    assert!(config_changed, "{name}");
                    assert_eq!(config.version, 1);
                    assert_eq!(config.profile_indication, 66);
                    assert_eq!(config.profile_compatibility, 0xC0);
                    assert_eq!(config.avc_level, 30);
                    assert_eq!(config.length_size, 4);
                    assert_eq!(config.sps_list.len(), 1);
                    assert_eq!(config.pps_list.len(), 1);
                } else {
                    assert!(!config_changed, "{name}");
                }
            }
        }
    }

    #[test]
    fn pps_switch_without_reconfig() {
        let sps: [u8; 16] = [
            0x00, 0x00, 0x00, 0x01, 0x27, 0x42, 0x00, 0x1E, 0x89, 0x8A, 0x12, 0x05, 0x01, 0x7F,
            0xCA, 0x80,
        ];
        let pps1: [u8; 8] = [0x00, 0x00, 0x00, 0x01, 0x28, 0xce, 0x3c, 0x80];
        let pps2: [u8; 8] = [0x00, 0x00, 0x00, 0x01, 0x28, 0x53, 0x8f, 0x20];
        let pps3: [u8; 8] = [0x00, 0x00, 0x00, 0x01, 0x28, 0x73, 0x8F, 0x20];
        let first_frame_idr: [u8; 20] = [
            0x00, 0x00, 0x00, 0x01, 0x25, 0xb4, 0x00, 0x10, 0x00, 0x24, 0xff, 0xff, 0xf8, 0x7a,
            0x28, 0x00, 0x08, 0x0a, 0x7b,
            0xdd,
            // Encoded data omitted here, it's not important for NALU parsing
        ];
        let mut first_chunk = Vec::new();
        first_chunk.extend_from_slice(&sps);
        first_chunk.extend_from_slice(&pps1);
        first_chunk.extend_from_slice(&pps2);
        first_chunk.extend_from_slice(&pps3);
        first_chunk.extend_from_slice(&first_frame_idr);
        let second_non_idr_chunk: [u8; 24] = [
            0x00, 0x00, 0x00, 0x01, 0x21, 0xd8, 0x00, 0x80, 0x04, 0x95, 0x9d, 0x45, 0x70, 0xd9,
            0xbe, 0x21, 0xff, 0x87, 0x20, 0x03, 0x9c, 0x66, 0x84,
            0xe1,
            // Encoded data omitted here, it's not important for NALU parsing
        ];

        for add_parameter_sets_in_bitstream in [false, true] {
            let mut converter =
                H264AnnexBToAvcBitstreamConverter::new(add_parameter_sets_in_bitstream);
            let mut output = vec![0u8; 10000];
            let result = converter
                .convert_chunk(&first_chunk, &mut output)
                .expect("first chunk converts");
            assert!(result.config_changed);
            // The output has trailing zeros, so it is not a valid AVC stream.
            assert!(!convert_avc_to_annexb_in_place_for_length_size4(
                &mut output
            ));
            let parameter_sets = parameter_set_types(&output);
            if add_parameter_sets_in_bitstream {
                // SPS, then the three PPS in key order.
                assert_eq!(
                    parameter_sets,
                    [
                        nal_unit_type::SPS,
                        nal_unit_type::PPS,
                        nal_unit_type::PPS,
                        nal_unit_type::PPS
                    ]
                );
            } else {
                assert!(parameter_sets.is_empty());
            }

            let result = converter
                .convert_chunk(&second_non_idr_chunk, &mut output)
                .expect("second chunk converts");
            assert!(!result.config_changed);
        }
    }

    #[test]
    fn rext() {
        let sps: [u8; 19] = [
            0, 0, 0, 1, 39, 100, 0, 31, 172, 86, 128, 80, 5, 186, 106, 12, 2, 12, 4,
        ];
        let spsext: [u8; 6] = [0, 0, 0, 1, 45, 208];
        let pps: [u8; 8] = [0, 0, 0, 1, 40, 238, 60, 176];
        let idr: [u8; 16] = [
            0, 0, 0, 1, 37, 184, 32, 1, 239, 27, 89, 188, 127, 248, 98, 186,
        ];
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&sps);
        chunk.extend_from_slice(&spsext);
        chunk.extend_from_slice(&pps);
        chunk.extend_from_slice(&idr);

        for add_parameter_sets_in_bitstream in [false, true] {
            let mut converter =
                H264AnnexBToAvcBitstreamConverter::new(add_parameter_sets_in_bitstream);
            let mut output = vec![0u8; 10000];
            let result = converter
                .convert_chunk(&chunk, &mut output)
                .expect("chunk converts");
            assert!(result.config_changed);
            assert!(!convert_avc_to_annexb_in_place_for_length_size4(
                &mut output
            ));
            let parameter_sets = parameter_set_types(&output);
            if add_parameter_sets_in_bitstream {
                // SPS, then SPS extension, then PPS.
                assert_eq!(
                    parameter_sets,
                    [
                        nal_unit_type::SPS,
                        nal_unit_type::SPS_EXT,
                        nal_unit_type::PPS
                    ]
                );
            } else {
                assert!(parameter_sets.is_empty());
            }

            let config = converter.current_config();
            assert_eq!(config.version, 1);
            assert_eq!(config.profile_indication, 100);
            assert_eq!(config.profile_compatibility, 0);
            assert_eq!(config.avc_level, 31);
            assert_eq!(config.length_size, 4);
            assert_eq!(config.sps_list.len(), 1);
            assert_eq!(config.pps_list.len(), 1);
            assert_eq!(config.chroma_format, 1);
            assert_eq!(config.bit_depth_luma_minus8, 0);
            assert_eq!(config.bit_depth_chroma_minus8, 0);
            assert_eq!(config.sps_ext_list.len(), 1);
        }
    }

    #[test]
    fn failure_reports_invalid_sps() {
        for add_parameter_sets_in_bitstream in [false, true] {
            let mut converter =
                H264AnnexBToAvcBitstreamConverter::new(add_parameter_sets_in_bitstream);
            let input = [
                0x0, 0x0, 0x0, 0x1, 0x9, 0x10, 0x0, 0x0, 0x0, 0x1, 0x67, 0x42,
            ];
            let mut output = vec![0u8; input.len()];
            let err = converter
                .convert_chunk(&input, &mut output)
                .expect_err("truncated SPS fails");
            assert_eq!(err.status, Mp4Status::InvalidSps);
        }
    }

    #[test]
    fn nalu_type_constants_are_the_h264_values() {
        // The NAL unit types used by the converter, in Table 7-1.
        assert_eq!(nal_unit_type::SPS, 7);
        assert_eq!(nal_unit_type::PPS, 8);
        assert_eq!(nal_unit_type::SPS_EXT, 13);
        assert_eq!(nal_unit_type::IDR_SLICE, 5);
    }
}
