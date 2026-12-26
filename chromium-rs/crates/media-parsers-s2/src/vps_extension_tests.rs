// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `VpsExtension*` tests of `media/parsers/h265_parser_unittest.cc`.
//! The C++ tests build their VPS NAL units with the helper
//! `BuildVpsWithExtension` in an anonymous namespace of that file, which is
//! ported here as [`build_vps_with_extension`]. It uses only the
//! `H26xAnnexBBitstreamBuilder`, so it does not need the writers of
//! `media/gpu/h265_builder.cc`.

use chromium_base::feature::FeatureList;
use media_base_s2::media_switches::EXTENDED_VIDEO_BITSTREAM_VALIDATION;
use media_parsers_s1::h265_nalu_parser::{H265Nalu, H265NaluResult};
use remoting_base_s3::h26x_annex_b_bitstream_builder::H26xAnnexBBitstreamBuilder;

use crate::H265Parser;

/// `TestVpsExtensionConfig` of the C++ test. Field defaults are the C++ ones.
#[derive(Clone, Debug)]
struct TestVpsExtensionConfig {
    max_layers_minus1: i32,
    max_layer_id: i32,
    layer_set_1_ids: Vec<i32>,
    nuh_layer_id_present: bool,
    /// Length `max_layers_minus1` (i = 1..N).
    layer_id_in_nuh: Vec<i32>,
    /// 1-based layer index with AuxId = 1.
    alpha_layer_index: i32,
    /// Optional ViewOrderIdx for i = 1..max_layers_minus1.
    view_order_idx: Vec<i32>,
    view_id_len: i32,
    view_id_vals: Vec<i32>,
    /// Pairs (i, j) with 1 <= i <= max_layers_minus1 and 0 <= j < i whose
    /// direct_dependency_flag is 1.
    direct_dependencies: Vec<(i32, i32)>,
    num_add_layer_sets: u32,
    /// Entries of (bit_width, value) for highest_layer_idx_plus1.
    highest_layer_idx_plus1: Vec<(i32, i32)>,
}

impl Default for TestVpsExtensionConfig {
    fn default() -> Self {
        Self {
            max_layers_minus1: 1,
            max_layer_id: 1,
            layer_set_1_ids: Vec::new(),
            nuh_layer_id_present: true,
            layer_id_in_nuh: Vec::new(),
            alpha_layer_index: 1,
            view_order_idx: Vec::new(),
            view_id_len: 0,
            view_id_vals: Vec::new(),
            direct_dependencies: Vec::new(),
            num_add_layer_sets: 0,
            highest_layer_idx_plus1: Vec::new(),
        }
    }
}

/// The C++ lambdas `append_bits`, `append_bool` and `append_ue`, which also
/// count the RBSP bits. The count decides the byte alignment, and the builder
/// counts emulation prevention bytes, so it cannot be used for that.
struct VpsWriter<'b> {
    builder: &'b mut H26xAnnexBBitstreamBuilder,
    rbsp_bits: usize,
}

impl VpsWriter<'_> {
    fn bits(&mut self, num_bits: usize, val: u64) {
        self.builder.append_bits(num_bits, val);
        self.rbsp_bits += num_bits;
    }

    fn bool(&mut self, val: bool) {
        self.builder.append_bool(val);
        self.rbsp_bits += 1;
    }

    fn ue(&mut self, val: u32) {
        self.builder.append_ue(val);
        // Exp-Golomb: 2 * floor(log2(val + 1)) + 1 bits.
        let v = u64::from(val) + 1;
        let num_zeros = 63 - v.leading_zeros() as usize;
        self.rbsp_bits += 2 * num_zeros + 1;
    }
}

fn build_vps_with_extension(
    builder: &mut H26xAnnexBBitstreamBuilder,
    cfg: &TestVpsExtensionConfig,
) {
    builder.begin_nalu_h265(H265Nalu::VPS_NUT);
    let mut w = VpsWriter {
        builder,
        rbsp_bits: 0,
    };

    w.bits(4, 0); // vps_video_parameter_set_id
    w.bool(true); // vps_base_layer_internal_flag
    w.bool(true); // vps_base_layer_available_flag
    w.bits(6, cfg.max_layers_minus1 as u64);
    w.bits(3, 0); // vps_max_sub_layers_minus1
    w.bool(true); // vps_temporal_id_nesting_flag
    w.bits(16, 0xffff); // vps_reserved_0xffff_16bits
                        // profile_tier_level(profilePresentFlag=true, maxNumSubLayersMinus1=0):
                        // 12 bytes (Main profile, level 3.0).
    const PTL: [u8; 12] = [
        0x01, 0x60, 0x00, 0x00, 0x00, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x5a,
    ];
    for b in PTL {
        w.bits(8, u64::from(b));
    }
    w.bool(false); // vps_sub_layer_ordering_info_present_flag
    w.ue(4); // vps_max_dec_pic_buffering_minus1[0]
    w.ue(0); // vps_max_num_reorder_pics[0]
    w.ue(0); // vps_max_latency_increase_plus1[0]
    w.bits(6, cfg.max_layer_id as u64);
    let has_layer_set_1 = !cfg.layer_set_1_ids.is_empty();
    w.ue(u32::from(has_layer_set_1)); // vps_num_layer_sets_minus1
    if has_layer_set_1 {
        for j in 0..=cfg.max_layer_id {
            w.bool(cfg.layer_set_1_ids.contains(&j));
        }
    }
    w.bool(false); // vps_timing_info_present_flag
    w.bool(true); // vps_extension_flag
                  // Byte-align with vps_extension_alignment_bit_equal_to_one.
    while !w.rbsp_bits.is_multiple_of(8) {
        w.bool(true);
    }

    // vps_extension()
    if cfg.max_layers_minus1 > 0 {
        w.bits(8, 93); // profile_tier_level(0, 0): general_level_idc
    }
    let has_views = !cfg.view_order_idx.is_empty();
    w.bool(false); // splitting_flag
    for i in 0..16 {
        // scalability_mask_flag: ViewOrderIdx (1, optional) and AuxId (3).
        w.bool((has_views && i == 1) || i == 3);
    }
    if has_views {
        w.bits(3, 1); // dimension_id_len_minus1[0]: 2 bits for ViewOrderIdx
    }
    w.bits(3, 0); // dimension_id_len_minus1: 1 bit for AuxId
    w.bool(cfg.nuh_layer_id_present);
    for i in 1..=cfg.max_layers_minus1 {
        let idx = (i - 1) as usize;
        if cfg.nuh_layer_id_present {
            w.bits(6, cfg.layer_id_in_nuh[idx] as u64);
        }
        if has_views {
            w.bits(2, cfg.view_order_idx[idx] as u64); // ViewOrderIdx
        }
        w.bits(1, u64::from(i == cfg.alpha_layer_index)); // AuxId
    }
    w.bits(4, cfg.view_id_len as u64);
    if cfg.view_id_len > 0 {
        for &val in &cfg.view_id_vals {
            w.bits(cfg.view_id_len as usize, val as u64);
        }
    }
    for i in 1..=cfg.max_layers_minus1 {
        for j in 0..i {
            w.bool(cfg.direct_dependencies.contains(&(i, j)));
        }
    }
    if cfg.max_layers_minus1 > 0 {
        let mut num_independent = 1;
        for i in 1..=cfg.max_layers_minus1 {
            let has_dep = (0..i).any(|j| cfg.direct_dependencies.contains(&(i, j)));
            if !has_dep {
                num_independent += 1;
            }
        }
        if num_independent > 1 {
            w.ue(cfg.num_add_layer_sets);
            for &(bits, val) in &cfg.highest_layer_idx_plus1 {
                w.bits(bits as usize, val as u64);
            }
        }
    }
    w.builder.finish_nalu();
    w.builder.flush();
}

fn build_stream(cfg: &TestVpsExtensionConfig) -> Vec<u8> {
    let mut builder = H26xAnnexBBitstreamBuilder::new(true);
    build_vps_with_extension(&mut builder, cfg);
    builder.data().to_vec()
}

#[test]
fn vps_extension_valid_multilayer_with_add_layer_sets() {
    let cfg = TestVpsExtensionConfig {
        max_layers_minus1: 2,
        max_layer_id: 3,
        layer_set_1_ids: vec![0, 1, 3],
        layer_id_in_nuh: vec![1, 3],
        alpha_layer_index: 1,
        // Layer 2 depends on layer 1 -> Tree 0 = {0} (size 1), Tree 1 = {1, 2}
        // (size 2, so highest_layer_idx_plus1 uses 2 bits with max valid value
        // 2).
        direct_dependencies: vec![(2, 1)],
        num_add_layer_sets: 1,
        highest_layer_idx_plus1: vec![(2, 2)],
        ..Default::default()
    };
    let stream = build_stream(&cfg);

    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&stream);
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    assert_eq!(nalu.nal_unit_type, H265Nalu::VPS_NUT);
    let mut vps_id = -1;
    assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::Ok);
    let vps = parser.get_vps(vps_id).expect("VPS is stored");
    assert_eq!(vps.aux_alpha_layer_id, 1);
}

#[test]
fn vps_extension_multiview_with_view_ids() {
    // 4 layers with ViewOrderIdx = {0 (base), 1, 1 (duplicate), 2} -> NumViews =
    // 3, exercising view deduplication and skipping view_id_val[0..2].
    let mut cfg = TestVpsExtensionConfig {
        max_layers_minus1: 3,
        max_layer_id: 3,
        layer_id_in_nuh: vec![1, 2, 3],
        alpha_layer_index: 1,
        view_order_idx: vec![1, 1, 2],
        view_id_len: 4,
        view_id_vals: vec![0xa, 0xb, 0xc],
        // Tree 0 = {0} (size 1), Tree 1 = {1, 2} (size 2, 2 bits), Tree 2 = {3}
        // (size 1, 1 bit).
        direct_dependencies: vec![(2, 1)],
        num_add_layer_sets: 1,
        highest_layer_idx_plus1: vec![(2, 2), (1, 1)],
        ..Default::default()
    };
    {
        let stream = build_stream(&cfg);
        let features = FeatureList::default();
        let mut parser = H265Parser::new(&features);
        parser.set_stream(&stream);
        let mut nalu = H265Nalu::default();
        assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
        let mut vps_id = -1;
        assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::Ok);
        let vps = parser.get_vps(vps_id).expect("VPS is stored");
        assert_eq!(vps.aux_alpha_layer_id, 1);
    }

    // With the same multiview view_id_val prefix, an out-of-range
    // highest_layer_idx_plus1 (3 > Tree 1 size 2) must still be caught, proving
    // bit alignment after skipping NumViews * view_id_len bits.
    cfg.highest_layer_idx_plus1 = vec![(2, 3), (1, 1)];
    let stream = build_stream(&cfg);
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&stream);
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    let mut vps_id = -1;
    assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::InvalidStream);
}

/// Builds a VPS from `cfg` and checks that `parse_vps` rejects it with the
/// default features.
fn expect_vps_rejected(cfg: &TestVpsExtensionConfig) {
    let stream = build_stream(cfg);
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&stream);
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    let mut vps_id = -1;
    assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::InvalidStream);
}

#[test]
fn vps_extension_rejects_non_increasing_layer_ids() {
    // Duplicate layer_id_in_nuh values.
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 2,
        max_layer_id: 4,
        layer_id_in_nuh: vec![2, 2],
        ..Default::default()
    });

    // Decreasing layer_id_in_nuh values.
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 2,
        max_layer_id: 4,
        layer_id_in_nuh: vec![3, 2],
        ..Default::default()
    });
}

#[test]
fn vps_extension_rejects_reserved_layer_id63() {
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 2,
        max_layer_id: 62,
        // 63 is reserved and out of range [0, 62].
        layer_id_in_nuh: vec![1, 63],
        ..Default::default()
    });
}

#[test]
fn vps_extension_rejects_add_layer_set_exceeding_max_layer_id_width() {
    // Strictly increasing layer_id_in_nuh = {1, 2, 3} with vps_max_layer_id = 0
    // (row width = 1), but an additional layer set containing 3 layers (> 1).
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 3,
        max_layer_id: 0,
        layer_id_in_nuh: vec![1, 2, 3],
        num_add_layer_sets: 1,
        highest_layer_idx_plus1: vec![(1, 1), (1, 1), (1, 1)],
        ..Default::default()
    });
}

#[test]
fn vps_extension_rejects_undeclared_layer_in_layer_set() {
    // Layer ID 5 is not in layer_id_in_nuh = {1}.
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 1,
        max_layer_id: 5,
        layer_set_1_ids: vec![5],
        layer_id_in_nuh: vec![1],
        ..Default::default()
    });
}

#[test]
fn vps_extension_rejects_out_of_range_highest_layer_idx_plus1() {
    // Tree 0 = {0} (size 1), Tree 1 = {1, 2} (size 2). highest_layer_idx_plus1
    // uses Ceil(Log2(2 + 1)) = 2 bits, so 3 is encodable but out of range [0, 2].
    expect_vps_rejected(&TestVpsExtensionConfig {
        max_layers_minus1: 2,
        max_layer_id: 2,
        layer_id_in_nuh: vec![1, 2],
        direct_dependencies: vec![(2, 1)],
        num_add_layer_sets: 1,
        highest_layer_idx_plus1: vec![(2, 3)],
        ..Default::default()
    });
}

#[test]
fn vps_extension_rejects_core_media_oob_layer_config() {
    // Regression test for crbug.com/597318467: 63 layers with vps_max_layer_id
    // = 60, layer set 1 = {60}, non-increasing layer_id_in_nuh with max 40, and
    // an additional layer set containing 62 layers.
    let mut cfg = TestVpsExtensionConfig {
        max_layers_minus1: 62,
        max_layer_id: 60,
        layer_set_1_ids: vec![60],
        num_add_layer_sets: 1,
        ..Default::default()
    };
    cfg.layer_id_in_nuh = vec![1; 62];
    cfg.layer_id_in_nuh[1] = 40;
    cfg.highest_layer_idx_plus1 = vec![(1, 1); 62];

    let stream = build_stream(&cfg);
    let features = FeatureList::default();
    let mut parser = H265Parser::new(&features);
    parser.set_stream(&stream);
    let mut nalu = H265Nalu::default();
    assert_eq!(parser.advance_to_next_nalu(&mut nalu), H265NaluResult::Ok);
    let mut vps_id = -1;
    assert_eq!(parser.parse_vps(&mut vps_id), H265NaluResult::InvalidStream);

    // Verify the validation is gated behind kExtendedVideoBitstreamValidation.
    let mut disabled = FeatureList::default();
    disabled.set_enabled(&EXTENDED_VIDEO_BITSTREAM_VALIDATION, false);
    let mut unvalidated_parser = H265Parser::new(&disabled);
    unvalidated_parser.set_stream(&stream);
    assert_eq!(
        unvalidated_parser.advance_to_next_nalu(&mut nalu),
        H265NaluResult::Ok
    );
    assert_eq!(
        unvalidated_parser.parse_vps(&mut vps_id),
        H265NaluResult::Ok
    );
}
