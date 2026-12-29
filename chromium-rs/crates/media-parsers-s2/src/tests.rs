// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the self-contained tests of `media/parsers/h265_parser_unittest.cc`.
//! The tests that read the `bear*.hevc` files, and the tests that build their
//! streams with the SPS, PPS, VPS and profile-tier-level writers of
//! `media/gpu/h265_builder.cc`, are listed in the crate documentation.

use chromium_base::feature::FeatureList;
use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluResult};
use media_parsers_s1::h26x_parser::{H26xSEIMasteringDisplayInfo, H26xSEIUserDataRegisteredT35};

use crate::types::{H265ProfileTierLevel, H265SEIMessage};
use crate::H265Parser;

fn parse_first_nalu_of_type<'a>(parser: &mut H265Parser<'a>, nal_unit_type: i32) -> H265Nalu<'a> {
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    assert_eq!(nalu.nal_unit_type, nal_unit_type);
    nalu
}

const VPS_ALPHA_LAYER_ID_STREAM: [u8; 44] = [
    0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0c, 0x11, 0xff, 0xff, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00,
    0xb0, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x3e, 0x19, 0x40, 0xbf, 0x3e, 0x08, 0x00, 0x08,
    0x30, 0x20, 0xa4, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0xc5, 0x20,
];

#[test]
fn vps_alpha_layer_id() {
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&VPS_ALPHA_LAYER_ID_STREAM);
    parse_first_nalu_of_type(&mut parser, H265Nalu::VPS_NUT);

    let mut vps_id = 0;
    assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::Ok);
    let vps = parser.get_vps(vps_id).expect("VPS is stored");
    assert_eq!(vps.aux_alpha_layer_id, 1);
}

const ALPHA_CHANNEL_INFO_SEI_STREAM: [u8; 11] = [
    0x00, 0x00, 0x01, 0x4e, 0x01, 0xa5, 0x04, 0x00, 0x00, 0x7f, 0x90,
];

#[test]
fn alpha_channel_info_sei_parsing() {
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&ALPHA_CHANNEL_INFO_SEI_STREAM);
    parse_first_nalu_of_type(&mut parser, H265Nalu::PREFIX_SEI_NUT);

    let mut sei = crate::types::H265SEI::default();
    assert_eq!(parser.parse_sei(&mut sei), H265NaluResult::Ok);
    assert_eq!(sei.msgs.len(), 1);

    match &sei.msgs[0] {
        H265SEIMessage::AlphaChannelInfo(info) => {
            assert!(!info.alpha_channel_cancel_flag);
            assert_eq!(info.alpha_channel_use_idc, 0);
            assert_eq!(info.alpha_channel_bit_depth_minus8, 0);
            assert_eq!(info.alpha_transparent_value, 0);
            assert_eq!(info.alpha_opaque_value, 255);
            assert!(!info.alpha_channel_incr_flag);
            assert!(!info.alpha_channel_clip_flag);
            assert!(!info.alpha_channel_clip_type_flag);
        }
        other => panic!("Unexpected message: {other:?}"),
    }
}

const T35_SEI_STREAM: [u8; 12] = [
    0x00, 0x00, 0x01, 0x4e, 0x01, 0x04, 0x05, 0xb5, 0x01, 0x02, 0x03, 0x04,
];

#[test]
fn t35_sei_parsing() {
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&T35_SEI_STREAM);
    parse_first_nalu_of_type(&mut parser, H265Nalu::PREFIX_SEI_NUT);

    let mut sei = crate::types::H265SEI::default();
    assert_eq!(parser.parse_sei(&mut sei), H265NaluResult::Ok);
    assert_eq!(sei.msgs.len(), 1);

    match &sei.msgs[0] {
        H265SEIMessage::UserDataRegisteredT35(t35) => {
            let expected: H26xSEIUserDataRegisteredT35 = H26xSEIUserDataRegisteredT35 {
                country_code: 0xB5,
                payload: vec![0x01, 0x02, 0x03, 0x04],
                ..Default::default()
            };
            assert_eq!(t35.country_code, expected.country_code);
            assert_eq!(t35.payload, expected.payload);
        }
        other => panic!("Unexpected message: {other:?}"),
    }
}

const RECURSIVE_SEI_STREAM: [u8; 38] = [
    0x00, 0x00, 0x01, 0x4e, 0x01, 0x89, 0x18, 0x33, 0xc1, 0x86, 0xc3, 0x1d, 0x4c, 0x0b, 0xb7, 0x84,
    0xd0, 0x3e, 0x7f, 0x3d, 0x13, 0x40, 0x41, 0x00, 0x98, 0x96, 0x80, 0x00, 0x00, 0x03, 0x00, 0x32,
    0x90, 0x04, 0x03, 0xe8, 0x00, 0xc8,
];

#[test]
fn recursive_sei_parsing() {
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&RECURSIVE_SEI_STREAM);
    parse_first_nalu_of_type(&mut parser, H265Nalu::PREFIX_SEI_NUT);

    let mut sei = crate::types::H265SEI::default();
    assert_eq!(parser.parse_sei(&mut sei), H265NaluResult::Ok);
    assert_eq!(sei.msgs.len(), 2);

    for msg in &sei.msgs {
        match msg {
            H265SEIMessage::ContentLightLevelInfo(info) => {
                assert_eq!(info.max_content_light_level, 1000);
                assert_eq!(info.max_picture_average_light_level, 200);
            }
            H265SEIMessage::MasteringDisplayInfo(info) => {
                let want: H26xSEIMasteringDisplayInfo = H26xSEIMasteringDisplayInfo {
                    display_primaries: [[13249, 34499], [7500, 2999], [34000, 15999]],
                    white_points: [15635, 16449],
                    max_luminance: 10_000_000,
                    min_luminance: 50,
                };
                assert_eq!(info.display_primaries, want.display_primaries);
                assert_eq!(info.white_points, want.white_points);
                assert_eq!(info.max_luminance, want.max_luminance);
                assert_eq!(info.min_luminance, want.min_luminance);
            }
            other => panic!("Unexpected message: {other:?}"),
        }
    }
}

const VALID_SUB_LAYER_COUNT_STREAM: [u8; 139] = [
    0x00, 0x21, 0x21, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x4e, 0x02, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0x21,
    0x21, 0x21, 0x21, 0x21, 0x96, 0x03, 0x1c, 0x94, 0x0d, 0x24, 0xfd, 0x1f, 0x23, 0x45, 0x1b, 0x00,
    0x00, 0x23, 0x45, 0x1b, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x07, 0x40, 0x01, 0x40,
    0x02, 0x00, 0x00, 0x00, 0x00, 0x21, 0x21, 0x21, 0x21, 0x21, 0x21, 0x96, 0x03, 0x1c, 0x94, 0x0d,
    0x24, 0xfd, 0x1f, 0x23, 0x45, 0x1b, 0x00, 0x00, 0x23, 0x45, 0x00, 0x00, 0x21, 0x21, 0x21, 0x21,
    0x21, 0x21, 0x04, 0x96, 0x03, 0x1c, 0x94, 0x0d, 0xa4, 0xfe, 0x21, 0x21, 0x21, 0x21, 0x21, 0x21,
    0x96, 0x03, 0x1c, 0x94, 0x0d, 0x24, 0xfd, 0x1f, 0x23, 0x45, 0x00, 0x23, 0x45, 0x1b, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x07, 0x00, 0x00, 0x01, 0x40, 0x02, 0xff, 0xff,
];

#[test]
fn valid_sub_layer_count() {
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&VALID_SUB_LAYER_COUNT_STREAM);
    parse_first_nalu_of_type(&mut parser, H265Nalu::PREFIX_SEI_NUT);
    parse_first_nalu_of_type(&mut parser, H265Nalu::VPS_NUT);

    let mut unused_vps_id = 0;
    assert_ne!(parser.parse_vps(&mut unused_vps_id), H265NaluResult::Ok);
}

#[test]
fn profile_tier_level_get_max_luma_ps_matches_table_a8() {
    let mut ptl = H265ProfileTierLevel {
        general_level_idc: 156, // 5.2
        ..Default::default()
    };
    assert_eq!(ptl.get_max_luma_ps(), 8_912_896);
    ptl.general_level_idc = 186; // 6.2
    assert_eq!(ptl.get_max_luma_ps(), 35_651_584);
    ptl.general_level_idc = 189; // 6.3
    assert_eq!(ptl.get_max_luma_ps(), 80_216_064);
    ptl.general_level_idc = 210; // 7
    assert_eq!(ptl.get_max_luma_ps(), 142_606_336);
    ptl.general_level_idc = 216; // 7.2
    assert_eq!(ptl.get_max_luma_ps(), 142_606_336);
}
