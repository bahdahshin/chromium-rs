// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts an H.265 Annex B chunk to HEVC length-prefixed NAL units, after
//! `media/formats/mp4/h265_annex_b_to_hevc_bitstream_converter.{h,cc}`.
//!
//! The C++ uses `H265Parser` from `media/parsers`, which is not in this crate
//! and has no crate here. The converter's own logic is ported in full. The
//! parser is supplied by the caller through the [`HevcParser`] trait, and the
//! caller must keep the parser's state across calls, as the C++ parser does.
//!
//! The types for the parameter sets are the fields the converter reads. Their
//! names are the C++ field names.

use crate::mp4_status::{ChunkOutput, ConvertError, Mp4Status};
use std::collections::{BTreeMap, BTreeSet};

/// NAL unit types for H.265, from Table 7-1. The C++ `H265NALU` values.
pub mod nal_unit_type {
    pub const TRAIL_N: u8 = 0;
    pub const TRAIL_R: u8 = 1;
    pub const TSA_N: u8 = 2;
    pub const TSA_R: u8 = 3;
    pub const STSA_N: u8 = 4;
    pub const STSA_R: u8 = 5;
    pub const RADL_N: u8 = 6;
    pub const RADL_R: u8 = 7;
    pub const RASL_N: u8 = 8;
    pub const RASL_R: u8 = 9;
    pub const BLA_W_LP: u8 = 16;
    pub const BLA_W_RADL: u8 = 17;
    pub const BLA_N_LP: u8 = 18;
    pub const IDR_W_RADL: u8 = 19;
    pub const IDR_N_LP: u8 = 20;
    pub const CRA_NUT: u8 = 21;
    pub const VPS_NUT: u8 = 32;
    pub const SPS_NUT: u8 = 33;
    pub const PPS_NUT: u8 = 34;
    pub const AUD_NUT: u8 = 35;
    pub const PREFIX_SEI_NUT: u8 = 39;
}

/// The parallel processing tools in the decoder configuration. The C++ enum
/// in `HEVCDecoderConfigurationRecord`.
pub mod parallelism_type {
    /// Mixed mode of slice-based, tile-based and wavefront.
    pub const MIXED_PARALLEL: u8 = 0;
    /// Slices can be decoded independently.
    pub const SLICE_PARALLEL: u8 = 1;
    /// Tiles can be decoded independently.
    pub const TILE_PARALLEL: u8 = 2;
    /// The first row of CTUs is decoded normally, and the rest in parallel.
    pub const WAVEFRONT_PARALLEL: u8 = 3;
}

/// A NAL unit from an Annex B stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HevcNalu<'a> {
    /// `nal_unit_type` from the NAL header.
    pub nal_unit_type: u8,
    /// The NAL unit, starting at the NAL header and without the start code.
    pub data: &'a [u8],
}

/// An error from the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HevcParseError {
    /// The stream or a parameter set is malformed.
    Invalid,
    /// The stream uses something the parser does not support.
    Unsupported,
}

/// The fields of a video parameter set that the converter uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcVps {
    pub vps_video_parameter_set_id: i32,
}

/// The general profile, tier and level fields of an SPS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcProfileTierLevel {
    pub general_profile_idc: u8,
    pub general_profile_compatibility_flags: u32,
    pub general_level_idc: u8,
    pub general_progressive_source_flag: bool,
    pub general_interlaced_source_flag: bool,
    pub general_non_packed_constraint_flag: bool,
    pub general_frame_only_constraint_flag: bool,
    pub general_one_picture_only_constraint_flag: bool,
}

/// The VUI fields of an SPS that the converter uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcVuiParameters {
    pub min_spatial_segmentation_idc: u16,
}

/// The fields of a sequence parameter set that the converter uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcSps {
    pub sps_video_parameter_set_id: i32,
    pub sps_seq_parameter_set_id: i32,
    pub profile_tier_level: HevcProfileTierLevel,
    pub vui_parameters: HevcVuiParameters,
    pub chroma_format_idc: u8,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
    pub sps_max_sub_layers_minus1: u8,
    pub sps_temporal_id_nesting_flag: bool,
}

/// The fields of a picture parameter set that the converter uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcPps {
    pub pps_pic_parameter_set_id: i32,
    pub pps_seq_parameter_set_id: i32,
    pub entropy_coding_sync_enabled_flag: bool,
    pub tiles_enabled_flag: bool,
}

/// The H.265 parser that the converter uses.
///
/// The caller keeps the parser's state across calls, as the C++ `H265Parser`
/// does. Each `parse_*` call works on the NAL unit it is given. The `*()`
/// lookups return the latest parameter set with that ID.
pub trait HevcParser {
    /// Finds the next NAL unit in `stream` at or after `*cursor`, and moves
    /// the cursor past it. Returns `Ok(None)` at the end of the stream.
    fn next_nalu<'s>(
        &mut self,
        stream: &'s [u8],
        cursor: &mut usize,
    ) -> Result<Option<HevcNalu<'s>>, HevcParseError>;

    /// Parses a video parameter set, stores it, and returns its ID.
    fn parse_vps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError>;

    /// Parses a sequence parameter set, stores it, and returns its ID.
    fn parse_sps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError>;

    /// Parses a picture parameter set, stores it, and returns its ID.
    fn parse_pps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError>;

    /// Parses a prefix SEI NAL unit. Returns true if it carries mastering
    /// display or content light level information.
    fn parse_prefix_sei_has_hdr_metadata(
        &mut self,
        nalu: &HevcNalu<'_>,
    ) -> Result<bool, HevcParseError>;

    /// Parses the slice header far enough to find its picture parameter set,
    /// and returns that PPS ID.
    fn parse_slice_header_for_picture_parameter_sets(
        &mut self,
        nalu: &HevcNalu<'_>,
    ) -> Result<i32, HevcParseError>;

    /// The latest video parameter set with `id`.
    fn vps(&self, id: i32) -> Option<&HevcVps>;

    /// The latest sequence parameter set with `id`.
    fn sps(&self, id: i32) -> Option<&HevcSps>;

    /// The latest picture parameter set with `id`.
    fn pps(&self, id: i32) -> Option<&HevcPps>;
}

/// One array of NAL units in the decoder configuration. The C++
/// `HVCCNALArray`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HvccNalArray {
    /// array_completeness (1), reserved (1) and NAL_unit_type (6).
    pub first_byte: u8,
    pub units: Vec<Vec<u8>>,
}

/// The HEVC decoder configuration, after `HEVCDecoderConfigurationRecord` in
/// `hevc.h`. That header is not part of this crate, so the fields are here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HevcDecoderConfigurationRecord {
    pub configuration_version: u8,
    pub general_profile_space: u8,
    pub general_tier_flag: u8,
    pub general_profile_idc: u8,
    pub general_profile_compatibility_flags: u32,
    pub general_constraint_indicator_flags: u64,
    pub general_level_idc: u8,
    pub min_spatial_segmentation_idc: u16,
    pub parallelism_type: u8,
    pub chroma_format: u8,
    pub bit_depth_luma_minus8: u8,
    pub bit_depth_chroma_minus8: u8,
    pub avg_frame_rate: u16,
    pub constant_frame_rate: u8,
    pub num_temporal_layers: u8,
    pub temporal_id_nested: u8,
    pub length_size_minus_one: u8,
    pub num_of_arrays: u8,
    pub arrays: Vec<HvccNalArray>,
}

/// Converts Annex B H.265 to HEVC, and keeps the latest decoder configuration.
pub struct H265AnnexBToHevcBitstreamConverter<P: HevcParser> {
    parser: P,
    config: HevcDecoderConfigurationRecord,
    id2sps: BTreeMap<i32, Vec<u8>>,
    id2pps: BTreeMap<i32, Vec<u8>>,
    id2vps: BTreeMap<i32, Vec<u8>>,
    hdr_sei_nalus: Vec<Vec<u8>>,
    active_sps_id: i32,
    active_pps_id: i32,
    active_vps_id: i32,
    add_parameter_sets_in_bitstream: bool,
}

impl<P: HevcParser> H265AnnexBToHevcBitstreamConverter<P> {
    /// Creates the converter, with the parser it will use.
    ///
    /// See the H.264 converter for `add_parameter_sets_in_bitstream`. The
    /// `hvc1` and `hev1` sample entries are the H.265 equivalents.
    pub fn new(parser: P, add_parameter_sets_in_bitstream: bool) -> Self {
        // These configuration items never change.
        let config = HevcDecoderConfigurationRecord {
            configuration_version: 1,
            length_size_minus_one: 3,
            ..HevcDecoderConfigurationRecord::default()
        };
        Self {
            parser,
            config,
            id2sps: BTreeMap::new(),
            id2pps: BTreeMap::new(),
            id2vps: BTreeMap::new(),
            hdr_sei_nalus: Vec::new(),
            active_sps_id: -1,
            active_pps_id: -1,
            active_vps_id: -1,
            add_parameter_sets_in_bitstream,
        }
    }

    /// Converts one chunk of Annex B data into `output`. Each NAL unit is
    /// prefixed by its length.
    ///
    /// See the H.264 converter for the error behaviour. The output must hold
    /// the `size_out` bytes that the error reports.
    pub fn convert_chunk(
        &mut self,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<ChunkOutput, ConvertError> {
        let length_size = usize::from(self.config.length_size_minus_one) + 1;
        let mut slice_units: Vec<&[u8]> = Vec::new();
        let mut data_size: usize = 0;
        let mut config_changed = false;
        let mut new_active_sps_id: i32 = -1;
        let mut new_active_pps_id: i32 = -1;
        let mut new_active_vps_id: i32 = -1;
        // The IDs to put in the configuration, in key order as in the C++.
        let mut sps_to_include: BTreeSet<i32> = BTreeSet::new();
        let mut pps_to_include: BTreeSet<i32> = BTreeSet::new();
        let mut vps_to_include: BTreeSet<i32> = BTreeSet::new();
        // Prefix SEI NAL units with HDR10 static metadata. Muxers that only
        // read the configuration record need them.
        let mut hdr_sei_to_include: Vec<Vec<u8>> = Vec::new();
        let mut has_parameter_sets = false;

        let mut cursor: usize = 0;
        loop {
            let nalu = match self.parser.next_nalu(input, &mut cursor) {
                Ok(Some(nalu)) => nalu,
                Ok(None) => break,
                Err(HevcParseError::Unsupported) => {
                    return Err(ConvertError::new(Mp4Status::UnsupportedStream));
                }
                Err(HevcParseError::Invalid) => {
                    return Err(ConvertError::new(Mp4Status::FailedToParse));
                }
            };
            match nalu.nal_unit_type {
                nal_unit_type::AUD_NUT => {}
                nal_unit_type::SPS_NUT => {
                    let sps_id = self
                        .parser
                        .parse_sps(&nalu)
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidSps))?;
                    self.id2sps.insert(sps_id, nalu.data.to_vec());
                    sps_to_include.insert(sps_id);
                    if let Some(sps) = self.parser.sps(sps_id) {
                        vps_to_include.insert(sps.sps_video_parameter_set_id);
                    }
                    has_parameter_sets = true;
                    config_changed = true;
                }
                nal_unit_type::VPS_NUT => {
                    let vps_id = self
                        .parser
                        .parse_vps(&nalu)
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidVps))?;
                    self.id2vps.insert(vps_id, nalu.data.to_vec());
                    vps_to_include.insert(vps_id);
                    has_parameter_sets = true;
                    config_changed = true;
                }
                nal_unit_type::PPS_NUT => {
                    let pps_id = self
                        .parser
                        .parse_pps(&nalu)
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidPps))?;
                    self.id2pps.insert(pps_id, nalu.data.to_vec());
                    pps_to_include.insert(pps_id);
                    if let Some(pps) = self.parser.pps(pps_id) {
                        sps_to_include.insert(pps.pps_seq_parameter_set_id);
                    }
                    has_parameter_sets = true;
                    config_changed = true;
                }
                nal_unit_type::PREFIX_SEI_NUT => {
                    // A SEI that fails to parse is kept in the bitstream but
                    // not in the configuration.
                    if self.parser.parse_prefix_sei_has_hdr_metadata(&nalu) == Ok(true) {
                        hdr_sei_to_include.push(nalu.data.to_vec());
                    }
                    slice_units.push(nalu.data);
                    data_size += length_size + nalu.data.len();
                }
                // VCL, non-IRAP
                nal_unit_type::TRAIL_N
                | nal_unit_type::TRAIL_R
                | nal_unit_type::TSA_N
                | nal_unit_type::TSA_R
                | nal_unit_type::STSA_N
                | nal_unit_type::STSA_R
                | nal_unit_type::RADL_N
                | nal_unit_type::RADL_R
                | nal_unit_type::RASL_N
                | nal_unit_type::RASL_R
                // VCL, IRAP
                | nal_unit_type::BLA_W_LP
                | nal_unit_type::BLA_W_RADL
                | nal_unit_type::BLA_N_LP
                | nal_unit_type::IDR_W_RADL
                | nal_unit_type::IDR_N_LP
                | nal_unit_type::CRA_NUT => {
                    let pps_id = self
                        .parser
                        .parse_slice_header_for_picture_parameter_sets(&nalu)
                        .map_err(|_| ConvertError::new(Mp4Status::InvalidSliceHeader))?;
                    let pps = self
                        .parser
                        .pps(pps_id)
                        .ok_or(ConvertError::new(Mp4Status::FailedToLookupPps))?;
                    let pps_out_id = pps.pps_pic_parameter_set_id;
                    let sps = self
                        .parser
                        .sps(pps.pps_seq_parameter_set_id)
                        .ok_or(ConvertError::new(Mp4Status::FailedToLookupSps))?;
                    let sps_out_id = sps.sps_seq_parameter_set_id;
                    let vps = self
                        .parser
                        .vps(sps.sps_video_parameter_set_id)
                        .ok_or(ConvertError::new(Mp4Status::FailedToLookupVps))?;
                    let vps_out_id = vps.vps_video_parameter_set_id;
                    new_active_pps_id = pps_out_id;
                    new_active_sps_id = sps_out_id;
                    new_active_vps_id = vps_out_id;
                    pps_to_include.insert(new_active_pps_id);
                    sps_to_include.insert(new_active_sps_id);
                    vps_to_include.insert(new_active_vps_id);
                    if new_active_sps_id != self.active_sps_id
                        || new_active_vps_id != self.active_vps_id
                    {
                        // The C++ checks that only an IDR slice changes the
                        // SPS or VPS here, in a DCHECK. That is not enforced.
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

        // The HDR10 SEI describes the same configuration as the parameter
        // sets it travels with. It is refreshed only by chunks that carry
        // parameter sets, so an encoder that repeats it on every frame does
        // not keep reporting a configuration change.
        if has_parameter_sets && self.hdr_sei_nalus != hdr_sei_to_include {
            self.hdr_sei_nalus = hdr_sei_to_include;
            config_changed = true;
        }

        if config_changed && self.add_parameter_sets_in_bitstream {
            // Insert the parameter sets at the front: PPS first, then SPS,
            // then VPS, so the final order is VPS, SPS, PPS.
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
                slice_units.insert(0, blob.as_slice());
                data_size += length_size + blob.len();
            }
            for id in &vps_to_include {
                let Some(blob) = self.id2vps.get(id) else {
                    return Err(ConvertError::new(Mp4Status::FailedToLookupVps));
                };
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

        // The configuration is updated only once the output is written.
        if config_changed {
            self.update_config(
                new_active_vps_id,
                new_active_sps_id,
                new_active_pps_id,
                &vps_to_include,
                &sps_to_include,
                &pps_to_include,
            )
            .map_err(size_known)?;
        }

        Ok(ChunkOutput {
            config_changed,
            size: data_size,
        })
    }

    /// Rebuilds the configuration from the active parameter sets. Fields that
    /// the C++ never resets, such as the constraint flags, keep their values.
    fn update_config(
        &mut self,
        mut new_active_vps_id: i32,
        mut new_active_sps_id: i32,
        mut new_active_pps_id: i32,
        vps_to_include: &BTreeSet<i32>,
        sps_to_include: &BTreeSet<i32>,
        pps_to_include: &BTreeSet<i32>,
    ) -> Result<(), Mp4Status> {
        if new_active_sps_id < 0 {
            new_active_sps_id = self.active_sps_id;
        }
        if new_active_pps_id < 0 {
            new_active_pps_id = self.active_pps_id;
        }
        if new_active_vps_id < 0 {
            new_active_vps_id = self.active_vps_id;
        }
        let active_sps = *self
            .parser
            .sps(new_active_sps_id)
            .ok_or(Mp4Status::FailedToLookupSps)?;
        let active_pps = *self
            .parser
            .pps(new_active_pps_id)
            .ok_or(Mp4Status::FailedToLookupPps)?;
        self.active_pps_id = new_active_pps_id;
        self.active_sps_id = new_active_sps_id;
        self.active_vps_id = new_active_vps_id;

        self.config.arrays.clear();
        // The general profile space and tier are not provided by the parser,
        // and they are always 0.
        self.config.general_profile_space = 0;
        self.config.general_tier_flag = 0;
        let ptl = active_sps.profile_tier_level;
        self.config.general_profile_idc = ptl.general_profile_idc;
        self.config.general_profile_compatibility_flags = ptl.general_profile_compatibility_flags;
        self.config.general_level_idc = ptl.general_level_idc;
        // The constraint flags are bits of a 48-bit field, counted from the
        // top. The ORs are not reset, as in the C++.
        if ptl.general_progressive_source_flag {
            self.config.general_constraint_indicator_flags |= 1u64 << 47;
        }
        if ptl.general_interlaced_source_flag {
            self.config.general_constraint_indicator_flags |= 1u64 << 46;
        }
        if ptl.general_non_packed_constraint_flag {
            self.config.general_constraint_indicator_flags |= 1u64 << 45;
        }
        if ptl.general_frame_only_constraint_flag {
            self.config.general_constraint_indicator_flags |= 1u64 << 44;
        }
        if ptl.general_one_picture_only_constraint_flag {
            self.config.general_constraint_indicator_flags |= 1u64 << 35;
        }

        self.config.min_spatial_segmentation_idc =
            active_sps.vui_parameters.min_spatial_segmentation_idc;
        // A zero minimum means the spatial segmentation is not known, and the
        // mixed mode is the safe answer. Otherwise the PPS tools decide.
        // The C++ has separate branches for the two mixed mode cases. They
        // give the same value, so they are one branch here.
        self.config.parallelism_type = if active_sps.vui_parameters.min_spatial_segmentation_idc
            == 0
            || (active_pps.entropy_coding_sync_enabled_flag && active_pps.tiles_enabled_flag)
        {
            parallelism_type::MIXED_PARALLEL
        } else if active_pps.entropy_coding_sync_enabled_flag {
            parallelism_type::WAVEFRONT_PARALLEL
        } else if active_pps.tiles_enabled_flag {
            parallelism_type::TILE_PARALLEL
        } else {
            parallelism_type::SLICE_PARALLEL
        };

        self.config.chroma_format = active_sps.chroma_format_idc;
        self.config.bit_depth_luma_minus8 = active_sps.bit_depth_luma_minus8;
        self.config.bit_depth_chroma_minus8 = active_sps.bit_depth_chroma_minus8;
        // Zero means the average frame rate is not specified.
        self.config.avg_frame_rate = 0;
        // Zero means the stream may or may not be of constant frame rate.
        self.config.constant_frame_rate = 0;
        self.config.num_temporal_layers = active_sps.sps_max_sub_layers_minus1.wrapping_add(1);
        self.config.temporal_id_nested = u8::from(active_sps.sps_temporal_id_nesting_flag);

        // The arrays are in the order from ISO/IEC 14496-15 8.3.3.1.2: VPS,
        // SPS, PPS, then prefix SEI. The completeness bit is 1 when the NAL
        // units are only in the configuration. That is when they are not
        // also in the stream.
        let completeness: u8 = if self.add_parameter_sets_in_bitstream {
            0
        } else {
            1 << 7
        };
        if !vps_to_include.is_empty() {
            let mut units = Vec::with_capacity(vps_to_include.len());
            for id in vps_to_include {
                let Some(blob) = self.id2vps.get(id) else {
                    return Err(Mp4Status::FailedToLookupVps);
                };
                units.push(blob.clone());
            }
            self.config.arrays.push(HvccNalArray {
                first_byte: completeness | (nal_unit_type::VPS_NUT & 0x3f),
                units,
            });
        }
        if !sps_to_include.is_empty() {
            let mut units = Vec::with_capacity(sps_to_include.len());
            for id in sps_to_include {
                let Some(blob) = self.id2sps.get(id) else {
                    return Err(Mp4Status::FailedToLookupSps);
                };
                units.push(blob.clone());
            }
            self.config.arrays.push(HvccNalArray {
                first_byte: completeness | (nal_unit_type::SPS_NUT & 0x3f),
                units,
            });
        }
        if !pps_to_include.is_empty() {
            let mut units = Vec::with_capacity(pps_to_include.len());
            for id in pps_to_include {
                let Some(blob) = self.id2pps.get(id) else {
                    return Err(Mp4Status::FailedToLookupPps);
                };
                units.push(blob.clone());
            }
            self.config.arrays.push(HvccNalArray {
                first_byte: completeness | (nal_unit_type::PPS_NUT & 0x3f),
                units,
            });
        }
        // The prefix SEI NAL units stay in the bitstream as well, so this
        // array is never complete.
        if !self.hdr_sei_nalus.is_empty() {
            self.config.arrays.push(HvccNalArray {
                first_byte: nal_unit_type::PREFIX_SEI_NUT & 0x3f,
                units: self.hdr_sei_nalus.clone(),
            });
        }
        // The count fits in a byte: at most four arrays are ever pushed.
        self.config.num_of_arrays = self.config.arrays.len() as u8;
        Ok(())
    }

    /// The latest decoder configuration, from the converted chunks.
    pub fn current_config(&self) -> &HevcDecoderConfigurationRecord {
        &self.config
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// A parser for the tests. Each NAL unit's first payload byte after the
    /// two-byte header is its ID. The parameter sets are read from the bytes
    /// given, so the tests can say what they hold.
    #[derive(Default)]
    struct FakeParser {
        vps: BTreeMap<i32, HevcVps>,
        sps: BTreeMap<i32, HevcSps>,
        pps: BTreeMap<i32, HevcPps>,
        // The SEI NAL units whose payload says they carry HDR metadata.
        hdr_sei_payload: u8,
    }

    fn id_of(nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError> {
        // Byte 2 is the ID. A NAL unit shorter than that is malformed.
        nalu.data
            .get(2)
            .map(|&id| i32::from(id))
            .ok_or(HevcParseError::Invalid)
    }

    impl HevcParser for FakeParser {
        fn next_nalu<'s>(
            &mut self,
            stream: &'s [u8],
            cursor: &mut usize,
        ) -> Result<Option<HevcNalu<'s>>, HevcParseError> {
            // Each NAL unit is preceded by its 4-byte length, for simplicity.
            let Some(len_bytes) = stream.get(*cursor..*cursor + 4) else {
                return Ok(None);
            };
            let Ok(len_array) = <[u8; 4]>::try_from(len_bytes) else {
                return Err(HevcParseError::Invalid);
            };
            let len = u32::from_be_bytes(len_array) as usize;
            let start = *cursor + 4;
            let Some(data) = stream.get(start..start + len) else {
                return Err(HevcParseError::Invalid);
            };
            *cursor = start + len;
            let Some(&header) = data.first() else {
                return Err(HevcParseError::Invalid);
            };
            Ok(Some(HevcNalu {
                nal_unit_type: header >> 1,
                data,
            }))
        }

        fn parse_vps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError> {
            let id = id_of(nalu)?;
            self.vps.insert(
                id,
                HevcVps {
                    vps_video_parameter_set_id: id,
                },
            );
            Ok(id)
        }

        fn parse_sps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError> {
            let id = id_of(nalu)?;
            // The VPS is the same ID as the SPS, and the SPS has a 1 in its
            // byte 3 for the sub layers, to make the field visible.
            let sps = HevcSps {
                sps_video_parameter_set_id: id,
                sps_seq_parameter_set_id: id,
                profile_tier_level: HevcProfileTierLevel {
                    general_profile_idc: 1,
                    general_level_idc: 120,
                    general_progressive_source_flag: true,
                    ..HevcProfileTierLevel::default()
                },
                vui_parameters: HevcVuiParameters {
                    min_spatial_segmentation_idc: 0,
                },
                chroma_format_idc: 1,
                sps_max_sub_layers_minus1: 0,
                sps_temporal_id_nesting_flag: true,
                ..HevcSps::default()
            };
            self.sps.insert(id, sps);
            Ok(id)
        }

        fn parse_pps(&mut self, nalu: &HevcNalu<'_>) -> Result<i32, HevcParseError> {
            let id = id_of(nalu)?;
            // The PPS refers to the SPS with the same ID.
            self.pps.insert(
                id,
                HevcPps {
                    pps_pic_parameter_set_id: id,
                    pps_seq_parameter_set_id: id,
                    ..HevcPps::default()
                },
            );
            Ok(id)
        }

        fn parse_prefix_sei_has_hdr_metadata(
            &mut self,
            nalu: &HevcNalu<'_>,
        ) -> Result<bool, HevcParseError> {
            let payload = nalu.data.get(2).copied().ok_or(HevcParseError::Invalid)?;
            Ok(payload == self.hdr_sei_payload)
        }

        fn parse_slice_header_for_picture_parameter_sets(
            &mut self,
            nalu: &HevcNalu<'_>,
        ) -> Result<i32, HevcParseError> {
            // The PPS ID is the byte after the header.
            nalu.data
                .get(2)
                .map(|&id| i32::from(id))
                .ok_or(HevcParseError::Invalid)
        }

        fn vps(&self, id: i32) -> Option<&HevcVps> {
            self.vps.get(&id)
        }

        fn sps(&self, id: i32) -> Option<&HevcSps> {
            self.sps.get(&id)
        }

        fn pps(&self, id: i32) -> Option<&HevcPps> {
            self.pps.get(&id)
        }
    }

    /// Builds one length-prefixed NAL unit with the given type and payload.
    /// The first byte after the header is `id`.
    fn nalu(nal_type: u8, id: u8, rest: &[u8]) -> Vec<u8> {
        let mut data = vec![nal_type << 1, 0x01, id];
        data.extend_from_slice(rest);
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(&data);
        out
    }

    fn convert(
        converter: &mut H265AnnexBToHevcBitstreamConverter<FakeParser>,
        input: &[u8],
    ) -> Result<(ChunkOutput, Vec<u8>), ConvertError> {
        let mut output = vec![0u8; 4096];
        let result = converter.convert_chunk(input, &mut output)?;
        output.truncate(result.size);
        Ok((result, output))
    }

    #[test]
    fn config_chunk_builds_the_configuration() {
        let mut stream = Vec::new();
        stream.extend(nalu(nal_unit_type::VPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::SPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::PPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::IDR_W_RADL, 0, &[0xaa]));

        let mut converter = H265AnnexBToHevcBitstreamConverter::new(FakeParser::default(), false);
        let (result, _) = convert(&mut converter, &stream).expect("converts");
        assert!(result.config_changed);

        let config = converter.current_config();
        assert_eq!(config.configuration_version, 1);
        assert_eq!(config.length_size_minus_one, 3);
        assert_eq!(config.general_profile_idc, 1);
        assert_eq!(config.general_level_idc, 120);
        // The progressive flag is bit 47.
        assert_eq!(config.general_constraint_indicator_flags, 1 << 47);
        // The fake SPS has min_spatial_segmentation_idc 0, which is mixed mode.
        assert_eq!(config.parallelism_type, parallelism_type::MIXED_PARALLEL);
        assert_eq!(config.num_temporal_layers, 1);
        assert_eq!(config.temporal_id_nested, 1);
        // One array each for VPS, SPS and PPS. Completeness is 1 without
        // parameter sets in the bitstream.
        assert_eq!(config.num_of_arrays, 3);
        assert_eq!(config.arrays[0].first_byte, 0x80 | nal_unit_type::VPS_NUT);
        assert_eq!(config.arrays[1].first_byte, 0x80 | nal_unit_type::SPS_NUT);
        assert_eq!(config.arrays[2].first_byte, 0x80 | nal_unit_type::PPS_NUT);
    }

    #[test]
    fn parameter_sets_are_written_first_when_requested() {
        let mut stream = Vec::new();
        stream.extend(nalu(nal_unit_type::VPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::SPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::PPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::IDR_W_RADL, 0, &[0xaa]));

        let mut converter = H265AnnexBToHevcBitstreamConverter::new(FakeParser::default(), true);
        let (_, output) = convert(&mut converter, &stream).expect("converts");
        // The output is the same four NAL units, in the same order, with the
        // length prefix for each. The parameter sets are not duplicated because
        // they are already at the front.
        let config = converter.current_config();
        assert_eq!(config.arrays[0].first_byte, nal_unit_type::VPS_NUT);
        assert_eq!(output, stream);
    }

    #[test]
    fn unknown_pps_fails_with_lookup_error() {
        // A slice that refers to PPS 5, which was never sent.
        let stream = nalu(nal_unit_type::IDR_W_RADL, 5, &[]);
        let mut converter = H265AnnexBToHevcBitstreamConverter::new(FakeParser::default(), false);
        let err = convert(&mut converter, &stream).expect_err("fails");
        assert_eq!(err.status, Mp4Status::FailedToLookupPps);
    }

    #[test]
    fn small_output_reports_the_size_needed() {
        // A prefix SEI is written to the output, unlike a parameter set.
        let stream = nalu(nal_unit_type::PREFIX_SEI_NUT, 0x42, &[]);
        let mut converter = H265AnnexBToHevcBitstreamConverter::new(FakeParser::default(), false);
        let mut output = vec![0u8; 2];
        let err = converter
            .convert_chunk(&stream, &mut output)
            .expect_err("too small");
        assert_eq!(err.status, Mp4Status::BufferTooSmall);
        assert_eq!(err.size_out, Some(stream.len()));
    }

    #[test]
    fn hdr_sei_appears_in_the_configuration_once() {
        let mut stream = Vec::new();
        stream.extend(nalu(nal_unit_type::VPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::SPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::PPS_NUT, 0, &[]));
        stream.extend(nalu(nal_unit_type::PREFIX_SEI_NUT, 0x42, &[]));
        stream.extend(nalu(nal_unit_type::IDR_W_RADL, 0, &[0xaa]));
        let parser = FakeParser {
            hdr_sei_payload: 0x42,
            ..FakeParser::default()
        };
        let mut converter = H265AnnexBToHevcBitstreamConverter::new(parser, false);
        let (result, _) = convert(&mut converter, &stream).expect("converts");
        assert!(result.config_changed);
        let config = converter.current_config();
        // Four arrays: VPS, SPS, PPS, then the prefix SEI, which is never complete.
        assert_eq!(config.num_of_arrays, 4);
        assert_eq!(config.arrays[3].first_byte, nal_unit_type::PREFIX_SEI_NUT);

        // A later chunk with the same SEI but no parameter sets changes nothing.
        let mut later = Vec::new();
        later.extend(nalu(nal_unit_type::PREFIX_SEI_NUT, 0x42, &[]));
        later.extend(nalu(nal_unit_type::TRAIL_R, 0, &[0xbb]));
        let (result, _) = convert(&mut converter, &later).expect("converts");
        assert!(!result.config_changed);
    }

    #[test]
    fn parse_error_names_the_parameter_set() {
        // An SPS with no ID byte is malformed.
        let stream = [0x00, 0x00, 0x00, 0x02, nal_unit_type::SPS_NUT << 1, 0x01];
        let mut converter = H265AnnexBToHevcBitstreamConverter::new(FakeParser::default(), false);
        let err = convert(&mut converter, &stream).expect_err("fails");
        assert_eq!(err.status, Mp4Status::InvalidSps);
    }
}
