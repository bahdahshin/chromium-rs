// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/h264_builder.h` and `media/gpu/h264_builder.cc`.
//!
//! `BuildPackedH264SPS` is not ported here. The C++ writes the VUI timing and
//! HRD parameters, which `h264_parser::types::H264Sps` does not keep.

use h264_parser::types::{nal_unit_type, H264Pps};
use media_parsers_s1::h26x_parser::{H26xSEIContentLightLevelInfo, H26xSEIMasteringDisplayInfo};
use remoting_base_s3::h26x_annex_b_bitstream_builder::H26xAnnexBBitstreamBuilder;

// SEI payload types (T-REC H.264 Table D.1.29, D.1.31).
const SEI_PAYLOAD_TYPE_MASTERING_DISPLAY_COLOUR_VOLUME: i32 = 137;
const SEI_PAYLOAD_TYPE_CONTENT_LIGHT_LEVEL_INFO: i32 = 144;

// SEI payload sizes in bytes.
const SEI_PAYLOAD_SIZE_MASTERING_DISPLAY_COLOUR_VOLUME: i32 = 24;
const SEI_PAYLOAD_SIZE_CONTENT_LIGHT_LEVEL_INFO: i32 = 4;

// Profile of the H.264 SPS that has the chroma and bit depth fields.
const PROFILE_IDC_HIGH: i32 = h264_parser::types::profile_idc::HIGH;

/// D.1.1 / 7.3.2.3.1 sei_message() header: writes the payload type and payload
/// size using the 0xFF continuation form (last byte < 0xFF).
fn build_packed_h264_sei_message_header(
    builder: &mut H26xAnnexBBitstreamBuilder,
    mut payload_type: i32,
    mut payload_size: i32,
) {
    while payload_type >= 0xFF {
        builder.append_bits(8, 0xFF);
        payload_type -= 0xFF;
    }
    builder.append_bits(8, payload_type as u64);
    while payload_size >= 0xFF {
        builder.append_bits(8, 0xFF);
        payload_size -= 0xFF;
    }
    builder.append_bits(8, payload_size as u64);
}

/// Builds the packed bitstream of `pps` into `bitstream_builder`.
///
/// # Panics
///
/// Panics where the C++ `CHECK`s fail: when `num_slice_groups_minus1` is not
/// 0, or when `pic_scaling_matrix_present_flag` is set for a High profile SPS.
pub fn build_packed_h264_pps(
    bitstream_builder: &mut H26xAnnexBBitstreamBuilder,
    sps: &h264_parser::types::H264Sps,
    pps: &H264Pps,
) {
    bitstream_builder.begin_nalu_h264(nal_unit_type::PPS, 3);

    bitstream_builder.append_ue(pps.pic_parameter_set_id as u32);
    bitstream_builder.append_ue(pps.seq_parameter_set_id as u32);
    bitstream_builder.append_bool(pps.entropy_coding_mode_flag);
    bitstream_builder.append_bool(pps.bottom_field_pic_order_in_frame_present_flag);
    assert_eq!(pps.num_slice_groups_minus1, 0);
    bitstream_builder.append_ue(pps.num_slice_groups_minus1 as u32);

    bitstream_builder.append_ue(pps.num_ref_idx_l0_default_active_minus1 as u32);
    bitstream_builder.append_ue(pps.num_ref_idx_l1_default_active_minus1 as u32);

    bitstream_builder.append_bool(pps.weighted_pred_flag);
    bitstream_builder.append_bits(2, pps.weighted_bipred_idc as u64);

    bitstream_builder.append_se(pps.pic_init_qp_minus26);
    bitstream_builder.append_se(pps.pic_init_qs_minus26);
    bitstream_builder.append_se(pps.chroma_qp_index_offset);

    bitstream_builder.append_bool(pps.deblocking_filter_control_present_flag);
    bitstream_builder.append_bool(pps.constrained_intra_pred_flag);
    bitstream_builder.append_bool(pps.redundant_pic_cnt_present_flag);

    if i32::from(sps.profile_idc) >= PROFILE_IDC_HIGH {
        bitstream_builder.append_bool(pps.transform_8x8_mode_flag);
        bitstream_builder.append_bool(pps.pic_scaling_matrix_present_flag);
        // Ignoring the scaling matrix branch as we don't produce it.
        assert!(!pps.pic_scaling_matrix_present_flag);
        bitstream_builder.append_se(pps.second_chroma_qp_index_offset);
    }

    bitstream_builder.finish_nalu();
}

/// Builds an SEI NALU carrying the HDR static metadata messages, i.e. the
/// mastering display colour volume (payload type 137) and content light level
/// information (payload type 144). Only the messages that are present are
/// emitted; if both are absent, nothing is appended.
pub fn build_packed_h264_sei(
    bitstream_builder: &mut H26xAnnexBBitstreamBuilder,
    mastering_display: Option<&H26xSEIMasteringDisplayInfo>,
    content_light_level: Option<&H26xSEIContentLightLevelInfo>,
) {
    if mastering_display.is_none() && content_light_level.is_none() {
        return;
    }

    bitstream_builder.begin_nalu_h264(nal_unit_type::SEI_MESSAGE, 0);

    if let Some(mastering_display) = mastering_display {
        build_packed_h264_sei_message_header(
            bitstream_builder,
            SEI_PAYLOAD_TYPE_MASTERING_DISPLAY_COLOUR_VOLUME,
            SEI_PAYLOAD_SIZE_MASTERING_DISPLAY_COLOUR_VOLUME,
        );
        for primary in &mastering_display.display_primaries {
            bitstream_builder.append_bits(16, u64::from(primary[0])); // display_primaries_x[c]
            bitstream_builder.append_bits(16, u64::from(primary[1])); // display_primaries_y[c]
        }
        bitstream_builder.append_bits(16, u64::from(mastering_display.white_points[0]));
        bitstream_builder.append_bits(16, u64::from(mastering_display.white_points[1]));
        bitstream_builder.append_bits(32, u64::from(mastering_display.max_luminance));
        bitstream_builder.append_bits(32, u64::from(mastering_display.min_luminance));
    }

    if let Some(content_light_level) = content_light_level {
        build_packed_h264_sei_message_header(
            bitstream_builder,
            SEI_PAYLOAD_TYPE_CONTENT_LIGHT_LEVEL_INFO,
            SEI_PAYLOAD_SIZE_CONTENT_LIGHT_LEVEL_INFO,
        );
        bitstream_builder.append_bits(16, u64::from(content_light_level.max_content_light_level));
        bitstream_builder.append_bits(
            16,
            u64::from(content_light_level.max_picture_average_light_level),
        );
    }

    bitstream_builder.finish_nalu();
}

/// Returns the H264 Prefix NALU bitstream for temporal layer encoding with
/// the arguments.
///
/// `associated_nalu_type` is the `nal_unit_type` of the associated slice, an
/// IDR slice or a non-IDR slice.
///
/// # Panics
///
/// Panics where the C++ `CHECK`s fail: when `associated_nalu_type` is neither
/// an IDR nor a non-IDR slice, or when an IDR picture has a `temporal_id` other
/// than 0.
pub fn build_prefix_nalu(nal_ref_idc: i32, associated_nalu_type: u8, temporal_id: u8) -> Vec<u8> {
    // The C++ uses the default builder, which does not insert emulation
    // prevention bytes.
    let mut bitstream_builder = H26xAnnexBBitstreamBuilder::new(false);
    // G.7.4.1: NAL unit semantics
    // For NAL units with nal_unit_type equal to 14, nal_ref_idc shall be
    // identical to nal_ref_idc of the associated NAL unit, which succeeds the
    // NAL unit with nal_unit_type equal to 14 in decoding order.
    bitstream_builder.begin_nalu_h264(nal_unit_type::PREFIX, nal_ref_idc);
    // 7.3.1: nal_unit()
    bitstream_builder.append_bool(true); // svc_extension_flag.

    // G.7.3.1.1:  nal_unit_header_svc_extension()
    let idr_flag = associated_nalu_type == nal_unit_type::IDR_SLICE;
    assert_eq!(
        idr_flag,
        associated_nalu_type != nal_unit_type::NON_IDR_SLICE
    );
    bitstream_builder.append_bool(idr_flag);

    // We don't use the sub-bitstreams, so set priority_id to zero (higher
    // priority) simply.
    bitstream_builder.append_bits(6, 0); // priority_id.
                                         // For prefix NAL units, no_inter_layer_pred_flag shall be equal to 1.
    bitstream_builder.append_bool(true); // no_inter_layer_pred_flag.

    // dependency_id shall be equal to 0 in prefix NAL units.
    bitstream_builder.append_bits(3, 0); // dependency_id.
                                         // quality_id shall be equal to 0 in prefix NAL units.
    bitstream_builder.append_bits(4, 0); // quality_id.

    assert!(!idr_flag || temporal_id == 0);
    bitstream_builder.append_bits(3, u64::from(temporal_id));

    // Our encoder does not use the reference base pictures.
    bitstream_builder.append_bool(false); // use_ref_base_pic_flag.
                                          // |discardable_flag| = 0 means if the frame is used for a frame which
                                          // belongs to higher |dependency_id| and |quality_id|. As they are both
                                          // zero, |discardable_flag| should be 1.
    bitstream_builder.append_bool(true); // discardable_flag.
                                         // Our encoder always produces the output video frame.
    bitstream_builder.append_bool(true); // output_flag
    bitstream_builder.append_bits(2, 3); // reserved_three_2bits

    // G.7.3.1.1:  prefix_nal_unit_svc()
    if nal_ref_idc != 0 {
        // Our encoder does not use the reference base pictures.
        bitstream_builder.append_bool(false); // store_ref_base_pic_flag
                                              // Our encoder doesn't use any own customized svc extension value.
                                              // additional_prefix_nal_unit_extension_flag
        bitstream_builder.append_bool(false);
    }
    bitstream_builder.finish_nalu();

    bitstream_builder.data().to_vec()
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use h264_parser::types::{nal_unit_type, H264SeiMessage};
    use h264_parser::H264Parser;
    use media_base_s3::video_codecs::VideoCodec;
    use media_parsers_s1::temporal_scalability_id_extractor::{
        BitstreamMetadata, TemporalScalabilityIdExtractor,
    };

    use super::*;

    /// `TestPrefixNALU`: the prefix NALU of the given parameters carries the
    /// temporal id.
    fn test_prefix_nalu(
        num_temporal_layers: i32,
        nal_ref_idc: i32,
        associated_nalu_type: u8,
        temporal_id: u8,
    ) {
        let prefix_nalu = build_prefix_nalu(nal_ref_idc, associated_nalu_type, temporal_id);
        assert!(!prefix_nalu.is_empty());

        let features = FeatureList::default();
        let mut extractor =
            TemporalScalabilityIdExtractor::new(VideoCodec::H264, num_temporal_layers, &features);
        let mut metadata = BitstreamMetadata::default();
        assert!(extractor.parse_chunk(&prefix_nalu, 0, &mut metadata));
        assert_eq!(metadata.temporal_id, i32::from(temporal_id));
    }

    #[derive(Clone, Copy)]
    struct PrefixNaluParams {
        nal_ref_idc: i32,
        associated_nalu_type: u8,
        temporal_id: u8,
    }

    fn generate_params(num_temporal_layers: u8) -> Vec<PrefixNaluParams> {
        let mut params = Vec::new();
        for is_ref in [false, true] {
            for is_idr in [false, true] {
                for tid in 0..num_temporal_layers {
                    // If the frame is IDR, then it must be the bottom temporal layer.
                    if is_idr && tid != 0 {
                        continue;
                    }
                    // The highest temporal layer must not be a reference frame.
                    // The other temporal layers must be reference frames.
                    if is_ref == (tid == num_temporal_layers - 1) {
                        continue;
                    }
                    params.push(PrefixNaluParams {
                        nal_ref_idc: if is_idr { 3 } else { i32::from(is_ref) },
                        associated_nalu_type: if is_idr {
                            nal_unit_type::IDR_SLICE
                        } else {
                            nal_unit_type::NON_IDR_SLICE
                        },
                        temporal_id: tid,
                    });
                }
            }
        }
        params
    }

    #[test]
    fn h264_build_prefix_nalu() {
        for param in generate_params(2) {
            test_prefix_nalu(
                2,
                param.nal_ref_idc,
                param.associated_nalu_type,
                param.temporal_id,
            );
        }
        for param in generate_params(3) {
            test_prefix_nalu(
                3,
                param.nal_ref_idc,
                param.associated_nalu_type,
                param.temporal_id,
            );
        }
    }

    /// The bytes of the prefix NALU are the start code, the NAL unit header and
    /// the SVC extension bits with the RBSP stop bit, as the C++ writes them
    /// without emulation prevention bytes.
    #[test]
    fn build_prefix_nalu_bytes() {
        // A non-reference, non-IDR frame in temporal layer 0. The header is
        // 0x0E (type 14), then 1 0 000000 1 000 0000 000 0 1 1 11 and the
        // stop bit.
        assert_eq!(
            build_prefix_nalu(0, nal_unit_type::NON_IDR_SLICE, 0),
            vec![0x00, 0x00, 0x00, 0x01, 0x0E, 0x80, 0x80, 0x0F, 0x80]
        );
        // An IDR frame with nal_ref_idc 3 has the header 0x6E, the extension
        // bits, store_ref_base_pic_flag and additional_prefix_nal_unit_
        // extension_flag, and the stop bit.
        assert_eq!(
            build_prefix_nalu(3, nal_unit_type::IDR_SLICE, 0),
            vec![0x00, 0x00, 0x00, 0x01, 0x6E, 0xC0, 0x80, 0x0F, 0x20]
        );
    }

    #[test]
    fn build_hdr_static_metadata_sei() {
        let mdcv = H26xSEIMasteringDisplayInfo {
            display_primaries: [[13250, 34500], [7500, 3000], [34000, 16000]],
            white_points: [15635, 16450],
            max_luminance: 10_000_000,
            // Contains a 0x000001 sequence, exercising emulation prevention.
            min_luminance: 500,
        };
        let clli = H26xSEIContentLightLevelInfo {
            max_content_light_level: 1000,
            max_picture_average_light_level: 400,
        };

        let mut builder = H26xAnnexBBitstreamBuilder::new(true);
        build_packed_h264_sei(&mut builder, Some(&mdcv), Some(&clli));
        builder.flush();

        let mut parser = H264Parser::new();
        parser.set_stream(builder.data());
        let nalu = parser.advance_to_next_nalu().unwrap();
        assert_eq!(nalu.nal_unit_type, nal_unit_type::SEI_MESSAGE);

        let messages = parser.parse_sei().unwrap();
        let mut found_mdcv = false;
        let mut found_clli = false;
        for msg in &messages {
            match msg {
                H264SeiMessage::MasteringDisplayInfo(info) => {
                    found_mdcv = true;
                    assert_eq!(info.display_primaries, mdcv.display_primaries);
                    assert_eq!(info.white_points, mdcv.white_points);
                    assert_eq!(info.max_luminance, mdcv.max_luminance);
                    assert_eq!(info.min_luminance, mdcv.min_luminance);
                }
                H264SeiMessage::ContentLightLevelInfo(info) => {
                    found_clli = true;
                    assert_eq!(info.max_content_light_level, clli.max_content_light_level);
                    assert_eq!(
                        info.max_picture_average_light_level,
                        clli.max_picture_average_light_level
                    );
                }
                _ => {}
            }
        }
        assert!(found_mdcv);
        assert!(found_clli);
    }
}
