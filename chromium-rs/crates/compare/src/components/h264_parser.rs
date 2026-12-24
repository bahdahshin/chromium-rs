// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use h264_parser::level_limits::{
    check_level_limits, find_valid_level, level_to_max_dpb_mbs, level_to_max_fs, level_to_max_mbps,
    profile_level_to_max_br,
};
use h264_parser::{
    find_start_code, parse_nalus, H264BitReader, H264Error, H264Parser, H264Poc, H264Pps,
    H264Profile, H264SeiMessage, H264SliceHeader, H264Sps,
};

use h264_parser::types::{ChromaSampling, H264ModificationOfPicNum, H264WeightingFactors};

use crate::fields;
use crate::input::{put_block, BitWriter, In, Rng};
use crate::output::Out;

const VIDEO: &[u8] = include_bytes!("../../../h264-parser/tests/data/test-25fps.h264");

/// Settings that later NAL units depend on.
#[derive(Clone, Copy, Default)]
struct Settings {
    profile: u64,
    chroma: u64,
    frame_num_bits: u32,
    poc_type: u64,
    poc_bits: u32,
    delta_always_zero: bool,
    bottom_field_order: bool,
    redundant: bool,
    weighted: bool,
    weighted_bi: u64,
    deblocking: bool,
    entropy: bool,
}

/// A value that is usually in `0..=max` and sometimes far outside.
fn field(rng: &mut Rng, max: usize) -> u64 {
    if rng.one_in(120) {
        rng.edge() & 0xffff_ffff
    } else {
        rng.range(0, max) as u64
    }
}

fn signed(rng: &mut Rng, max: usize) -> i64 {
    if rng.one_in(120) {
        rng.edge() as i32 as i64
    } else {
        rng.range(0, 2 * max) as i64 - max as i64
    }
}

fn flag(rng: &mut Rng, w: &mut BitWriter, one_in: usize) -> bool {
    let value = rng.one_in(one_in);
    w.bits(1, value.into());
    value
}

fn scaling_lists(rng: &mut Rng, w: &mut BitWriter, count: usize) {
    for index in 0..count {
        if !flag(rng, w, 2) {
            continue;
        }
        let size = if index < 6 { 16 } else { 64 };
        let mut last = 8i64;
        for position in 0..size {
            let delta = if rng.one_in(30) {
                -last
            } else {
                signed(rng, 5)
            };
            w.se(delta);
            last = (last + delta + 256) % 256;
            // A zero after the first entry repeats the last value to the end.
            if last == 0 {
                let _ = position;
                break;
            }
        }
    }
}

fn hrd(rng: &mut Rng, w: &mut BitWriter) {
    let count = field(rng, 3);
    w.ue(count);
    w.bits(8, rng.u64());
    for _ in 0..=count.min(40) {
        w.ue(field(rng, 100));
        w.ue(field(rng, 100));
        w.bits(1, rng.u64());
    }
    w.bits(20, rng.u64());
}

fn vui(rng: &mut Rng, w: &mut BitWriter) {
    if flag(rng, w, 2) {
        let idc = *rng.pick(&[0, 1, 5, 16, 17, 255, 255]);
        w.bits(8, idc);
        if idc == 255 {
            w.bits(16, field(rng, 100));
            w.bits(16, field(rng, 100));
        }
    }
    if flag(rng, w, 2) {
        flag(rng, w, 2);
    }
    if flag(rng, w, 2) {
        w.bits(4, rng.u64());
        if flag(rng, w, 2) {
            w.bits(24, rng.u64());
        }
    }
    if flag(rng, w, 3) {
        w.ue(field(rng, 5));
        w.ue(field(rng, 5));
    }
    if flag(rng, w, 3) {
        w.bits(64, rng.u64());
        w.bits(1, 1);
    }
    let nal = flag(rng, w, 4);
    if nal {
        hrd(rng, w);
    }
    let vcl = flag(rng, w, 4);
    if vcl {
        hrd(rng, w);
    }
    if nal || vcl {
        w.bits(1, 0);
    }
    w.bits(1, 0);
    if flag(rng, w, 2) {
        w.bits(1, 1);
        for max in [2, 1, 16, 16] {
            w.ue(field(rng, max));
        }
        let reorder = field(rng, 4);
        w.ue(reorder);
        w.ue(reorder + field(rng, 4));
    }
}

fn sps(rng: &mut Rng, s: &mut Settings) -> Vec<u8> {
    let mut w = BitWriter::default();
    s.profile = *rng.pick(&[
        66, 77, 77, 100, 100, 100, 110, 122, 244, 83, 86, 118, 128, 44, 88,
    ]);
    w.bits(8, s.profile);
    w.bits(6, rng.u64());
    w.bits(2, if rng.one_in(50) { 1 } else { 0 });
    let level = *rng.pick(&[9, 10, 11, 12, 13, 20, 21, 30, 31, 40, 41, 51, 62, 0, 255]);
    w.bits(8, level);
    w.ue(if rng.one_in(20) { field(rng, 32) } else { 0 });
    s.chroma = 1;
    if matches!(s.profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128) {
        s.chroma = if rng.one_in(3) { field(rng, 3) } else { 1 };
        w.ue(s.chroma);
        if s.chroma == 3 {
            flag(rng, &mut w, 10);
        }
        w.ue(field(rng, 6));
        w.ue(field(rng, 6));
        flag(rng, &mut w, 2);
        if flag(rng, &mut w, 3) {
            scaling_lists(rng, &mut w, if s.chroma == 3 { 12 } else { 8 });
        }
    }
    let bits = field(rng, 12);
    s.frame_num_bits = bits.min(28) as u32 + 4;
    w.ue(bits);
    s.poc_type = field(rng, 2);
    w.ue(s.poc_type);
    if s.poc_type == 0 {
        let bits = field(rng, 12);
        s.poc_bits = bits.min(28) as u32 + 4;
        w.ue(bits);
    } else if s.poc_type == 1 {
        s.delta_always_zero = flag(rng, &mut w, 2);
        w.se(signed(rng, 20));
        w.se(signed(rng, 20));
        let count = if rng.one_in(30) {
            field(rng, 256)
        } else {
            field(rng, 4)
        };
        w.ue(count);
        for _ in 0..count.min(300) {
            w.se(signed(rng, 10));
        }
    }
    w.ue(field(rng, 16));
    flag(rng, &mut w, 2);
    w.ue(field(rng, 130));
    w.ue(field(rng, 70));
    if rng.one_in(30) {
        w.bits(2, rng.u64());
    } else {
        w.bits(1, 1);
    }
    flag(rng, &mut w, 2);
    if flag(rng, &mut w, 2) {
        for _ in 0..4 {
            w.ue(field(rng, 10));
        }
    }
    if flag(rng, &mut w, 2) {
        vui(rng, &mut w);
    }
    w.bits(1, 1);
    w.finish()
}

fn pps(rng: &mut Rng, s: &mut Settings) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(if rng.one_in(20) { field(rng, 256) } else { 0 });
    w.ue(if rng.one_in(20) { field(rng, 32) } else { 0 });
    s.entropy = flag(rng, &mut w, 2);
    s.bottom_field_order = flag(rng, &mut w, 2);
    w.ue(if rng.one_in(40) { field(rng, 8) } else { 0 });
    w.ue(field(rng, 5));
    w.ue(field(rng, 5));
    s.weighted = flag(rng, &mut w, 2);
    s.weighted_bi = rng.range(0, 20).min(3) as u64 % 3;
    w.bits(2, s.weighted_bi);
    w.se(signed(rng, 26));
    w.se(signed(rng, 26));
    w.se(signed(rng, 12));
    s.deblocking = flag(rng, &mut w, 2);
    flag(rng, &mut w, 2);
    s.redundant = flag(rng, &mut w, 4);
    if flag(rng, &mut w, 2) {
        flag(rng, &mut w, 2);
        if flag(rng, &mut w, 2) {
            scaling_lists(rng, &mut w, if s.chroma == 3 { 12 } else { 8 });
        }
        w.se(signed(rng, 12));
    }
    w.bits(1, 1);
    w.finish()
}

fn slice(rng: &mut Rng, s: &Settings, idr: bool, reference: bool) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(field(rng, 3));
    let kind = if idr && !rng.one_in(20) {
        7
    } else {
        field(rng, 9)
    };
    w.ue(kind);
    let kind = kind % 5;
    w.ue(if rng.one_in(20) { field(rng, 256) } else { 0 });
    let mask = (1u64 << s.frame_num_bits) - 1;
    w.bits(s.frame_num_bits, if idr { 0 } else { rng.u64() & mask });
    if idr {
        w.ue(field(rng, 65535));
    }
    if s.poc_type == 0 {
        w.bits(s.poc_bits, rng.u64());
        if s.bottom_field_order {
            w.se(signed(rng, 10));
        }
    } else if s.poc_type == 1 && !s.delta_always_zero {
        w.se(signed(rng, 10));
        if s.bottom_field_order {
            w.se(signed(rng, 10));
        }
    }
    if s.redundant {
        w.ue(field(rng, 5));
    }
    if kind == 1 {
        flag(rng, &mut w, 2);
    }
    let mut counts = [5, 5];
    if matches!(kind, 0 | 1 | 3) && flag(rng, &mut w, 1) {
        for count in counts.iter_mut().take(if kind == 1 { 2 } else { 1 }) {
            *count = if rng.one_in(10) {
                field(rng, 33)
            } else {
                field(rng, 3)
            };
            w.ue(*count);
        }
    }
    let lists = match kind {
        0 | 3 => 1,
        1 => 2,
        _ => 0,
    };
    for _ in 0..lists {
        if flag(rng, &mut w, 2) {
            for _ in 0..rng.range(0, 4) {
                w.ue(rng.range(0, 2) as u64);
                w.ue(field(rng, 20));
            }
            w.ue(3);
        }
    }
    if (s.weighted && matches!(kind, 0 | 3)) || (s.weighted_bi == 1 && kind == 1) {
        w.ue(field(rng, 7));
        if s.chroma != 0 {
            w.ue(field(rng, 7));
        }
        for count in counts.iter().take(lists) {
            for _ in 0..=(*count).min(40) {
                if flag(rng, &mut w, 2) {
                    w.se(signed(rng, 127));
                    w.se(signed(rng, 127));
                }
                if s.chroma != 0 && flag(rng, &mut w, 2) {
                    for _ in 0..4 {
                        w.se(signed(rng, 127));
                    }
                }
            }
        }
    }
    if reference {
        if idr {
            flag(rng, &mut w, 2);
            flag(rng, &mut w, 2);
        } else if flag(rng, &mut w, 2) {
            for _ in 0..rng.range(0, 5) {
                let operation = rng.range(1, 6);
                w.ue(operation as u64);
                for _ in 0..[0, 1, 1, 2, 1, 0, 1][operation] {
                    w.ue(field(rng, 10));
                }
            }
            w.ue(0);
        }
    }
    if s.entropy && !matches!(kind, 2 | 4) {
        w.ue(field(rng, 2));
    }
    w.se(signed(rng, 20));
    if kind >= 3 {
        if kind == 3 {
            flag(rng, &mut w, 2);
        }
        w.se(signed(rng, 20));
    }
    if s.deblocking {
        let idc = field(rng, 2);
        w.ue(idc);
        if idc != 1 {
            w.se(signed(rng, 6));
            w.se(signed(rng, 6));
        }
    }
    w.bits(1, 1);
    let mut data = w.finish();
    let len = rng.range(0, 12);
    data.extend(rng.bytes(len));
    data
}

fn sei(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    let count = if rng.one_in(40) { 70 } else { rng.range(1, 4) };
    for _ in 0..count {
        let kind = *rng.pick(&[4, 6, 137, 144, 5, 1, 255, 700]);
        let size = match kind {
            137 => 24,
            144 => 4,
            _ => rng.range(0, 20),
        };
        let size = if rng.one_in(15) {
            rng.range(0, 600)
        } else {
            size
        };
        for mut value in [kind, size] {
            while value >= 255 {
                out.push(255);
                value -= 255;
            }
            out.push(value as u8);
        }
        let mut payload = rng.bytes(size);
        if kind == 4 && rng.one_in(3) {
            payload.iter_mut().take(1).for_each(|b| *b = 0xff);
        }
        out.extend(payload);
    }
    out.push(0x80);
    out
}

fn put_nalu(rng: &mut Rng, out: &mut Vec<u8>, header: u8, payload: &[u8]) {
    if rng.one_in(3) {
        out.push(0);
    }
    out.extend_from_slice(&[0, 0, 1, header]);
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte <= 3 && !rng.one_in(200) {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
}

fn made_stream(rng: &mut Rng) -> Vec<u8> {
    let mut s = Settings::default();
    let mut out = Vec::new();
    let mut kinds = vec![7, 8];
    for _ in 0..rng.range(1, 5) {
        kinds.push(*rng.pick(&[1, 1, 1, 5, 5, 6, 7, 8, 9, 13, 20]));
    }
    for kind in kinds {
        let reference = kind == 5 || !rng.one_in(3);
        let payload = match kind {
            7 => sps(rng, &mut s),
            8 => pps(rng, &mut s),
            1 | 5 => slice(rng, &s, kind == 5, reference),
            6 => sei(rng),
            _ => {
                let len = rng.range(0, 10);
                rng.bytes(len)
            }
        };
        let idc = if reference { rng.range(1, 3) } else { 0 };
        put_nalu(rng, &mut out, (idc << 5) as u8 | kind, &payload);
    }
    out
}

/// The parameter sets of the test video and one of its first slices.
fn real_stream(rng: &mut Rng) -> Vec<u8> {
    let from = rng.range(0, VIDEO.len() - 4000);
    let mut out = VIDEO[..rng.range(100, 1500)].to_vec();
    if rng.one_in(2) {
        out.extend_from_slice(&VIDEO[from..from + rng.range(0, 4000)]);
    }
    out
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 0, 0, 1, 2, 3]);
    let mut out = vec![mode];
    match mode {
        0 => {
            for _ in 0..rng.range(1, 2) {
                let mut stream = if rng.one_in(8) {
                    real_stream(rng)
                } else {
                    made_stream(rng)
                };
                if rng.one_in(3) {
                    rng.mutate(&mut stream);
                }
                put_block(&mut out, &stream);
            }
        }
        1 => {
            let len = rng.range(0, 30);
            let mut data = rng.bytes(len);
            for byte in &mut data {
                if !rng.one_in(3) {
                    *byte = *rng.pick(&[0, 0, 0, 1, 2, 3, 3, 0x80]);
                }
            }
            put_block(&mut out, &data);
            let len = rng.range(0, 40);
            out.extend(rng.bytes(len));
        }
        2 => {
            let levels = [
                9, 10, 11, 12, 13, 20, 21, 22, 30, 31, 32, 40, 41, 42, 50, 51, 52, 60, 61, 62,
            ];
            out.push(if rng.one_in(10) {
                rng.u8()
            } else {
                *rng.pick(&levels)
            });
            out.push(rng.range(0, 10) as u8);
            for max in [1 << 28, 120, 1 << 18] {
                let value = if rng.one_in(4) {
                    rng.edge() as u32
                } else {
                    rng.range(0, max) as u32
                };
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        _ => {
            for _ in 0..rng.range(0, 60) {
                let byte = rng.u8();
                out.push(*rng.pick(&[0, 0, 0, 1, 1, 3, 0x67, byte]));
            }
        }
    }
    out
}

fn dump_sps(s: &H264Sps, out: &mut Out) {
    fields!(out, s, profile_idc constraint_set0_flag constraint_set1_flag
        constraint_set2_flag constraint_set3_flag constraint_set4_flag
        constraint_set5_flag level_idc seq_parameter_set_id chroma_format_idc
        separate_colour_plane_flag bit_depth_luma_minus8 bit_depth_chroma_minus8
        qpprime_y_zero_transform_bypass_flag seq_scaling_matrix_present_flag
        scaling_list4x4 scaling_list8x8 log2_max_frame_num_minus4
        pic_order_cnt_type log2_max_pic_order_cnt_lsb_minus4
        delta_pic_order_always_zero_flag offset_for_non_ref_pic
        offset_for_top_to_bottom_field num_ref_frames_in_pic_order_cnt_cycle
        expected_delta_per_pic_order_cnt_cycle offset_for_ref_frame
        max_num_ref_frames gaps_in_frame_num_value_allowed_flag
        pic_width_in_mbs_minus1 pic_height_in_map_units_minus1 frame_mbs_only_flag
        mb_adaptive_frame_field_flag direct_8x8_inference_flag frame_cropping_flag
        frame_crop_left_offset frame_crop_right_offset frame_crop_top_offset
        frame_crop_bottom_offset vui_parameters_present_flag sar_width sar_height
        bitstream_restriction_flag max_num_reorder_frames max_dec_frame_buffering
        video_signal_type_present_flag video_format video_full_range_flag
        colour_description_present_flag colour_primaries transfer_characteristics
        matrix_coefficients chroma_array_type);
    if let Some(size) = s.coded_size() {
        out.f("coded_width", size.width);
        out.f("coded_height", size.height);
    } else {
        out.line("no coded size");
    }
    if let Some(rect) = s.visible_rect() {
        out.f("visible_x", rect.x);
        out.f("visible_y", rect.y);
        out.f("visible_width", rect.width);
        out.f("visible_height", rect.height);
    } else {
        out.line("no visible rect");
    }
    let sampling = match s.chroma_sampling() {
        ChromaSampling::Unknown => 0u8,
        ChromaSampling::Yuv420 => 1,
        ChromaSampling::Yuv422 => 2,
        ChromaSampling::Yuv444 => 3,
        ChromaSampling::Yuv400 => 4,
    };
    out.f("chroma_sampling", sampling);
    out.f("indicated_level", s.indicated_level());
    for target in [9, 10, 11, 31, 62] {
        out.f("within", s.indicated_level_within_target(target));
    }
    let profile = H264Profile::from_profile_idc(s.profile_idc.into());
    out.f("profile", profile.map_or(-1, |p| p as i32));
}

fn dump_pps(p: &H264Pps, out: &mut Out) {
    fields!(out, p, pic_parameter_set_id seq_parameter_set_id
        entropy_coding_mode_flag bottom_field_pic_order_in_frame_present_flag
        num_slice_groups_minus1 num_ref_idx_l0_default_active_minus1
        num_ref_idx_l1_default_active_minus1 weighted_pred_flag weighted_bipred_idc
        pic_init_qp_minus26 pic_init_qs_minus26 chroma_qp_index_offset
        deblocking_filter_control_present_flag constrained_intra_pred_flag
        redundant_pic_cnt_present_flag transform_8x8_mode_flag
        pic_scaling_matrix_present_flag scaling_list4x4 scaling_list8x8
        second_chroma_qp_index_offset);
}

fn dump_weights(w: &H264WeightingFactors, out: &mut Out) {
    fields!(out, w, luma_weight_flag chroma_weight_flag luma_weight luma_offset
        chroma_weight chroma_offset);
}

fn dump_modifications(list: &[H264ModificationOfPicNum], out: &mut Out) {
    for item in list {
        out.f("idc", item.modification_of_pic_nums_idc);
        let value = item
            .abs_diff_pic_num_minus1()
            .or_else(|| item.long_term_pic_num());
        if let Some(value) = value {
            out.f("value", value);
        }
    }
}

fn dump_slice(h: &H264SliceHeader, out: &mut Out) {
    fields!(out, h, idr_pic_flag nal_ref_idc nalu_size header_bit_size
        first_mb_in_slice slice_type pic_parameter_set_id colour_plane_id frame_num
        field_pic_flag bottom_field_flag idr_pic_id pic_order_cnt_lsb
        delta_pic_order_cnt_bottom delta_pic_order_cnt0 delta_pic_order_cnt1
        redundant_pic_cnt direct_spatial_mv_pred_flag num_ref_idx_active_override_flag
        num_ref_idx_l0_active_minus1 num_ref_idx_l1_active_minus1
        ref_pic_list_modification_flag_l0 ref_pic_list_modification_flag_l1);
    dump_modifications(&h.ref_list_l0_modifications, out);
    dump_modifications(&h.ref_list_l1_modifications, out);
    fields!(out, h, luma_log2_weight_denom chroma_log2_weight_denom
        luma_weight_l0_flag chroma_weight_l0_flag luma_weight_l1_flag
        chroma_weight_l1_flag);
    dump_weights(&h.pred_weight_table_l0, out);
    dump_weights(&h.pred_weight_table_l1, out);
    fields!(out, h, no_output_of_prior_pics_flag long_term_reference_flag
        adaptive_ref_pic_marking_mode_flag);
    for m in &h.ref_pic_marking {
        fields!(out, m, memory_mgmnt_control_operation difference_of_pic_nums_minus1
            long_term_pic_num long_term_frame_idx max_long_term_frame_idx_plus1);
    }
    fields!(out, h, cabac_init_idc slice_qp_delta sp_for_switch_flag slice_qs_delta
        disable_deblocking_filter_idc slice_alpha_c0_offset_div2
        slice_beta_offset_div2 dec_ref_pic_marking_bit_size pic_order_cnt_bit_size);
    out.f("p", h.is_p_slice());
    out.f("b", h.is_b_slice());
    out.f("i", h.is_i_slice());
    out.f("sp", h.is_sp_slice());
    out.f("si", h.is_si_slice());
}

fn dump_sei(messages: &[H264SeiMessage], out: &mut Out) {
    for message in messages {
        match message {
            H264SeiMessage::RecoveryPoint(r) => {
                out.line("recovery point");
                fields!(out, r, recovery_frame_cnt exact_match_flag broken_link_flag
                    changing_slice_group_idc);
            }
            H264SeiMessage::ContentLightLevelInfo(c) => {
                out.line("content light level");
                fields!(out, c, max_content_light_level max_picture_average_light_level);
            }
            H264SeiMessage::MasteringDisplayInfo(m) => {
                out.line("mastering display");
                fields!(out, m, display_primaries white_points max_luminance min_luminance);
            }
            H264SeiMessage::UserDataRegisteredT35(t) => {
                out.line("user data");
                fields!(out, t, country_code country_code_extension_byte);
                out.hex("payload", &t.payload);
            }
        }
    }
}

/// Writes the result code of the C++ parser, and passes the value on.
fn code<T>(name: &str, result: Result<T, H264Error>, out: &mut Out) -> Option<T> {
    let code = match &result {
        Ok(_) => 0u8,
        Err(H264Error::InvalidStream) => 1,
        Err(H264Error::UnsupportedStream) => 2,
        Err(H264Error::EndOfStream) => 3,
    };
    out.f(name, code);
    result.ok()
}

fn streams(input: &mut In, out: &mut Out) {
    let mut parser = H264Parser::new();
    let mut poc = H264Poc::new();
    while !input.is_empty() {
        let stream = input.block();
        if stream.is_empty() {
            continue;
        }
        out.line("stream");
        parser.set_stream(stream);
        while let Some(nalu) = code("advance", parser.advance_to_next_nalu(), out) {
            fields!(out, nalu, nal_ref_idc nal_unit_type);
            out.hex("data", nalu.data);
            match nalu.nal_unit_type {
                7 => {
                    if let Some(id) = code("sps", parser.parse_sps(), out) {
                        out.f("id", id);
                        dump_sps(parser.sps(id).expect("just parsed"), out);
                    }
                }
                13 => {
                    if let Some(id) = code("sps_ext", parser.parse_sps_ext(), out) {
                        out.f("id", id);
                    }
                }
                8 => {
                    if let Some(id) = code("pps", parser.parse_pps(), out) {
                        out.f("id", id);
                        dump_pps(parser.pps(id).expect("just parsed"), out);
                    }
                }
                6 => {
                    if let Some(messages) = code("sei", parser.parse_sei(), out) {
                        dump_sei(&messages, out);
                    }
                }
                1 | 5 => {
                    if let Some(h) = code("slice", parser.parse_slice_header(&nalu), out) {
                        out.accept();
                        dump_slice(&h, out);
                        let pps = parser.pps(h.pic_parameter_set_id).expect("slice has a PPS");
                        let sps = parser
                            .sps(pps.seq_parameter_set_id)
                            .expect("PPS has an SPS");
                        match poc.compute_pic_order_cnt(sps, &h) {
                            Some(count) => out.f("poc", count),
                            None => out.line("no poc"),
                        }
                        out.f("mmco5", poc.is_pending_mmco5());
                    }
                }
                _ => {}
            }
        }
    }
}

fn bits(input: &mut In, out: &mut Out) {
    let reader = H264BitReader::new(input.block());
    out.f("ok", reader.is_some());
    let Some(mut reader) = reader else { return };
    while !input.is_empty() {
        let op = input.u8();
        if op < 200 {
            let value = reader.read_bits(usize::from(op) % 31 + 1);
            out.f("ok", value.is_some());
            let Some(value) = value else { return };
            out.accept();
            out.f("value", value);
        } else {
            out.f("more", reader.has_more_rbsp_data());
        }
        out.f("left", reader.num_bits_left());
        out.f("emulation", reader.num_emulation_prevention_bytes_read());
    }
}

fn levels(input: &mut In, out: &mut Out) {
    // In the order of VideoCodecProfile.
    const PROFILES: [H264Profile; 11] = [
        H264Profile::Baseline,
        H264Profile::Main,
        H264Profile::Extended,
        H264Profile::High,
        H264Profile::High10,
        H264Profile::High422,
        H264Profile::High444Predictive,
        H264Profile::ScalableBaseline,
        H264Profile::ScalableHigh,
        H264Profile::StereoHigh,
        H264Profile::MultiviewHigh,
    ];
    let level = input.u8();
    let profile = PROFILES[usize::from(input.u8()) % PROFILES.len()];
    let bitrate = input.u32();
    let framerate = input.u32();
    let size = input.u32();
    out.f("mbps", level_to_max_mbps(level));
    out.f("fs", level_to_max_fs(level));
    out.f("dpb", level_to_max_dpb_mbs(level));
    out.f("br", profile_level_to_max_br(Some(profile), level));
    let ok = check_level_limits(Some(profile), level, bitrate, framerate, size);
    out.f("check", ok);
    let valid = find_valid_level(Some(profile), bitrate, framerate, size);
    if valid.is_some() {
        out.accept();
    }
    out.f("valid", valid.unwrap_or(0));
    let (idc, flag) = H264Sps::level_config_from_profile_level(profile, level);
    out.f("idc", idc);
    out.f("flag", flag);
}

fn split(input: &mut In, out: &mut Out) {
    let data = input.rest();
    let start = find_start_code(data);
    out.f("found", start.is_some());
    if let Some((offset, size)) = start {
        out.f("offset", offset);
        out.f("size", size);
    }
    let nalus = parse_nalus(data);
    out.f("ok", nalus.is_ok());
    for nalu in nalus.unwrap_or_default() {
        out.accept();
        fields!(out, nalu, nal_ref_idc nal_unit_type);
        out.hex("data", nalu.data);
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 4 {
        0 => streams(input, out),
        1 => bits(input, out),
        2 => levels(input, out),
        _ => split(input, out),
    }
}
