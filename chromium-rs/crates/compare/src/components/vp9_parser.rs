// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use vp9_parser::{
    extract_frames, FrameContext, FrameHeader, LoopFilterParams, ParserContext, RawBitsReader,
    SegmentationParams, Vp9Parser,
};

use crate::fields;
use crate::input::{put_block, BitWriter, In, Rng};
use crate::output::Out;

const VIDEOS: [&[u8]; 3] = [
    include_bytes!("../../../vp9-parser/tests/data/test-25fps.vp9"),
    include_bytes!("../../../vp9-parser/tests/data/test-25fps.vp9.first2.ivf"),
    include_bytes!("../../../vp9-parser/tests/data/test-25fps.vp9_2.first2.ivf"),
];

/// The payloads of the first frames of an IVF file.
fn real_frames(rng: &mut Rng) -> Vec<Vec<u8>> {
    let mut parser = vp8_parser::IvfParser::new(rng.pick(&VIDEOS)).expect("test video is valid");
    let mut frames = Vec::new();
    for _ in 0..rng.range(1, 6) {
        let Some(frame) = parser.next_frame() else {
            break;
        };
        frames.push(frame.data[..frame.data.len().min(rng.range(200, 1500))].to_vec());
    }
    frames
}

fn flag(rng: &mut Rng, w: &mut BitWriter, one_in: usize) -> bool {
    let value = rng.one_in(one_in);
    w.bits(1, value.into());
    value
}

/// An optional signed value: a flag, a magnitude and a sign.
fn delta(rng: &mut Rng, w: &mut BitWriter, bits: u32) {
    if flag(rng, w, 3) {
        w.bits(bits + 1, rng.u64());
    }
}

fn color_config(rng: &mut Rng, w: &mut BitWriter, profile: u64) {
    if profile >= 2 {
        flag(rng, w, 2);
    }
    let space = if rng.one_in(4) {
        7
    } else {
        rng.range(0, 6) as u64
    };
    w.bits(3, space);
    if space != 7 {
        flag(rng, w, 2);
        if profile == 1 || profile == 3 {
            w.bits(2, *rng.pick(&[0, 1, 2, 2, 1, 3]));
            flag(rng, w, 30);
        }
    } else if profile == 1 || profile == 3 {
        flag(rng, w, 30);
    }
}

fn frame_size(rng: &mut Rng, w: &mut BitWriter) {
    for _ in 0..2 {
        let size = if rng.one_in(6) {
            rng.u64()
        } else {
            rng.range(15, 700) as u64
        };
        w.bits(16, size);
    }
}

fn render_size(rng: &mut Rng, w: &mut BitWriter) {
    if flag(rng, w, 4) {
        frame_size(rng, w);
    }
}

/// A frame with a correct uncompressed header, written field by field.
fn made_frame(rng: &mut Rng, first: bool) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.bits(2, if rng.one_in(80) { 1 } else { 2 });
    let profile = if rng.one_in(4) {
        rng.range(0, 3) as u64
    } else {
        0
    };
    w.bits(1, profile & 1);
    w.bits(1, profile >> 1);
    if profile == 3 {
        flag(rng, &mut w, 20);
    }
    if flag(rng, &mut w, 12) {
        w.bits(3, rng.u64());
        return w.finish();
    }
    let key = first && !rng.one_in(20) || rng.one_in(4);
    w.bits(1, (!key).into());
    let show = flag(rng, &mut w, 2);
    let resilient = flag(rng, &mut w, 3);
    let sync = if rng.one_in(80) { 0 } else { 0x49_83_42 };
    let mut intra = key;
    if key {
        w.bits(24, sync);
        color_config(rng, &mut w, profile);
        frame_size(rng, &mut w);
        render_size(rng, &mut w);
    } else {
        intra = !show && flag(rng, &mut w, 3);
        if !resilient {
            w.bits(2, rng.u64());
        }
        if intra {
            w.bits(24, sync);
            if profile > 0 {
                color_config(rng, &mut w, profile);
            }
            w.bits(8, rng.u64());
            frame_size(rng, &mut w);
            render_size(rng, &mut w);
        } else {
            w.bits(8, rng.u64());
            w.bits(12, rng.u64());
            let found = (0..3).any(|_| flag(rng, &mut w, 2));
            if !found {
                frame_size(rng, &mut w);
            }
            render_size(rng, &mut w);
            flag(rng, &mut w, 2);
            if !flag(rng, &mut w, 2) {
                w.bits(2, rng.u64());
            }
        }
    }
    let _ = intra;
    if !resilient {
        flag(rng, &mut w, 2);
        flag(rng, &mut w, 2);
    }
    w.bits(2, rng.u64());
    // Loop filter.
    w.bits(6, if rng.one_in(6) { 0 } else { rng.u64() });
    w.bits(3, rng.u64());
    if flag(rng, &mut w, 2) && flag(rng, &mut w, 2) {
        (0..6).for_each(|_| delta(rng, &mut w, 6));
    }
    // Quantization.
    w.bits(8, if rng.one_in(6) { 0 } else { rng.u64() });
    (0..3).for_each(|_| delta(rng, &mut w, 4));
    // Segmentation.
    if flag(rng, &mut w, 2) {
        if flag(rng, &mut w, 2) {
            for _ in 0..7 {
                if flag(rng, &mut w, 2) {
                    w.bits(8, rng.u64());
                }
            }
            if flag(rng, &mut w, 2) {
                for _ in 0..3 {
                    if flag(rng, &mut w, 2) {
                        w.bits(8, rng.u64());
                    }
                }
            }
        }
        if flag(rng, &mut w, 2) {
            flag(rng, &mut w, 2);
            for _ in 0..8 {
                for bits in [9, 7, 2, 0] {
                    if flag(rng, &mut w, 3) {
                        w.bits(bits, rng.u64());
                    }
                }
            }
        }
    }
    // Tiles. The number of column bits depends on the width.
    w.bits(rng.range(1, 4) as u32, 0);
    w.bits(1, rng.u64());
    w.bits(
        16,
        if rng.one_in(10) {
            rng.u64()
        } else {
            rng.range(0, 40) as u64
        },
    );
    let mut data = w.finish();
    let len = rng.range(0, 60);
    data.extend(rng.bytes(len));
    data
}

/// Joins frames and adds a superframe index.
fn superframe(rng: &mut Rng, frames: &[Vec<u8>]) -> Vec<u8> {
    let mut out = frames.concat();
    let bytes = rng.range(if out.len() > 255 { 2 } else { 1 }, 4);
    let marker = 0xc0 | ((bytes - 1) << 3) as u8 | (frames.len() - 1) as u8;
    out.push(marker);
    for frame in frames {
        out.extend_from_slice(&(frame.len() as u32).to_le_bytes()[..bytes]);
    }
    out.push(marker);
    out
}

fn stream(rng: &mut Rng, out: &mut Vec<u8>, first: bool) {
    let mut frames = Vec::new();
    for index in 0..rng.range(1, 3) {
        frames.push(made_frame(rng, first && index == 0));
    }
    let mut layers: Vec<u32> = Vec::new();
    let mut data = match rng.range(0, 3) {
        0 => superframe(rng, &frames),
        1 => {
            layers = frames.iter().map(|f| f.len() as u32).collect();
            if rng.one_in(4) {
                *layers.last_mut().expect("not empty") = rng.edge() as u32;
            }
            frames.concat()
        }
        _ => frames.swap_remove(0),
    };
    if rng.one_in(4) {
        rng.mutate(&mut data);
    }
    out.push(layers.len() as u8);
    layers
        .iter()
        .for_each(|l| out.extend_from_slice(&l.to_le_bytes()));
    put_block(out, &data);
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 0, 0, 1, 2]);
    let mut out = vec![mode];
    match mode {
        0 => {
            if rng.one_in(6) {
                for mut frame in real_frames(rng) {
                    if rng.one_in(3) {
                        rng.mutate(&mut frame);
                    }
                    out.push(0);
                    put_block(&mut out, &frame);
                }
            } else {
                for index in 0..rng.range(1, 5) {
                    stream(rng, &mut out, index == 0);
                }
            }
        }
        1 => {
            let len = rng.range(0, 30);
            let data = rng.bytes(len);
            put_block(&mut out, &data);
            let len = rng.range(0, 40);
            out.extend(rng.bytes(len));
        }
        _ => {
            let frames: Vec<Vec<u8>> = (0..rng.range(1, 8))
                .map(|_| {
                    let len = rng.range(0, 20);
                    rng.bytes(len)
                })
                .collect();
            let mut data = superframe(rng, &frames);
            if rng.one_in(2) {
                rng.mutate(&mut data);
            }
            out.extend(data);
        }
    }
    out
}

fn dump_segmentation(s: &SegmentationParams, out: &mut Out) {
    fields!(out, s, enabled update_map update_data temporal_update
        abs_or_delta_update tree_probs pred_probs feature_enabled feature_data
        y_dequant uv_dequant);
}

fn dump_loop_filter(l: &LoopFilterParams, out: &mut Out) {
    fields!(out, l, level sharpness delta_enabled delta_update update_ref_deltas
        ref_deltas update_mode_deltas mode_deltas lvl);
}

fn dump_context(c: &FrameContext, out: &mut Out) {
    fields!(out, c, tx_probs_8x8 tx_probs_16x16 tx_probs_32x32 coef_probs skip_prob
        inter_mode_probs interp_filter_probs is_inter_prob comp_mode_prob
        single_ref_prob comp_ref_prob y_mode_probs uv_mode_probs partition_probs
        mv_joint_probs mv_sign_prob mv_class_probs mv_class0_bit_prob mv_bits_prob
        mv_class0_fr_probs mv_fr_probs mv_class0_hp_prob mv_hp_prob);
    out.f("context_valid", c.is_valid());
}

fn dump(h: &FrameHeader, out: &mut Out) {
    fields!(out, h, profile show_existing_frame frame_to_show_map_idx);
    out.f("frame_type", h.frame_type as u8);
    fields!(out, h, show_frame error_resilient_mode bit_depth);
    out.f("color_space", h.color_space as u8);
    fields!(out, h, color_range subsampling_x subsampling_y frame_width frame_height
        render_width render_height intra_only reset_frame_context
        refresh_frame_flags ref_frame_idx ref_frame_sign_bias
        allow_high_precision_mv);
    out.f("interpolation_filter", h.interpolation_filter as u8);
    fields!(out, h, refresh_frame_context frame_parallel_decoding_mode
        frame_context_idx frame_context_idx_to_save_probs tile_cols_log2
        tile_rows_log2 header_size_in_bytes uncompressed_header_size);
    fields!(out, h.quant_params, base_q_idx delta_q_y_dc delta_q_uv_dc delta_q_uv_ac);
    out.f("lossless", h.quant_params.is_lossless());
    out.f("keyframe", h.is_keyframe());
    out.f("intra", h.is_intra());
    dump_context(&h.frame_context, out);
    dump_segmentation(&h.segmentation, out);
    dump_loop_filter(&h.loop_filter, out);
}

fn dump_state(c: &ParserContext, out: &mut Out) {
    dump_segmentation(c.segmentation(), out);
    dump_loop_filter(c.loop_filter(), out);
    for slot in (0..8).filter_map(|i| c.ref_slot(i)) {
        fields!(out, slot, initialized frame_width frame_height subsampling_x
            subsampling_y bit_depth profile);
        out.f("color_space", slot.color_space as u8);
    }
}

fn streams(input: &mut In, out: &mut Out) {
    let mut parser = Vp9Parser::new();
    while !input.is_empty() {
        let layers: Vec<u32> = (0..input.u8() % 5).map(|_| input.u32()).collect();
        out.line("stream");
        parser.set_stream_with_spatial_layers(input.block(), &layers);
        loop {
            let frame = parser.parse_next_frame();
            let code = match &frame {
                Ok(Some(_)) => 0u8,
                Err(_) => 1,
                Ok(None) => 2,
            };
            out.f("result", code);
            let Ok(Some(frame)) = frame else { break };
            out.accept();
            out.f("allocate_width", frame.allocate_size.width);
            out.f("allocate_height", frame.allocate_size.height);
            dump(&frame.header, out);
        }
        dump_state(parser.context(), out);
    }
}

fn bits(input: &mut In, out: &mut Out) {
    let mut reader = RawBitsReader::new(input.block());
    while !input.is_empty() {
        let op = input.u8();
        let count = u32::from(op) % 31 + 1;
        let value = match op {
            0..=59 => i64::from(reader.read_bool()),
            60..=149 => i64::from(reader.read_literal(count)),
            150..=239 => i64::from(reader.read_signed_literal(count)),
            240..=255 => i64::from(reader.consume_trailing_bits()),
        };
        out.f("valid", reader.is_valid());
        if !reader.is_valid() {
            return;
        }
        out.accept();
        out.f("value", value);
        out.f("bytes", reader.bytes_read());
    }
}

fn frames(input: &mut In, out: &mut Out) {
    for frame in extract_frames(input.rest()).unwrap_or_default() {
        out.accept();
        out.hex("frame", frame);
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 3 {
        0 => streams(input, out),
        1 => bits(input, out),
        _ => frames(input, out),
    }
}
