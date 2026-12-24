// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use vp8_parser::{
    is_lossy_webp_image, parse_webp_image, BoolDecoder, FrameHeader, IvfParser, Vp8Parser,
};

use crate::fields;
use crate::input::{put_block, In, Rng};
use crate::output::Out;

const WEBP: &[u8] = include_bytes!("../../../vp8-parser/tests/data/bouncy_ball.webp");
const IVF: &[u8] = include_bytes!("../../../vp8-parser/tests/data/test-25fps.vp8");
const START_CODE: [u8; 3] = [0x9d, 0x01, 0x2a];

/// The beginning of a random frame of the test video. The frame tag is updated
/// so that the first partition still fits.
fn real_frame(rng: &mut Rng) -> Vec<u8> {
    let skip = if rng.one_in(3) { 0 } else { rng.range(0, 249) };
    let mut parser = IvfParser::new(IVF).expect("test video is valid");
    let frame = (0..=skip).filter_map(|_| parser.next_frame()).last();
    let mut frame = frame.expect("test video has frames").data.to_vec();
    frame.truncate(rng.range(40, 600));
    if frame.len() > 30 {
        set_first_part_size(&mut frame, rng);
    }
    frame
}

fn set_first_part_size(frame: &mut [u8], rng: &mut Rng) {
    let size = (rng.range(0, frame.len()) as u32) << 5;
    frame[0] = (frame[0] & 0x1f) | size as u8;
    frame[1] = (size >> 8) as u8;
    frame[2] = (size >> 16) as u8;
}

/// Random data behind a valid start. The bool decoder accepts any data, so this
/// reaches every branch of the header.
fn random_frame(rng: &mut Rng) -> Vec<u8> {
    let len = rng.range(20, 400);
    let mut frame = rng.bytes(len);
    if rng.one_in(4) {
        // Mostly zero or one bits, so that parsing gets further.
        let fill = *rng.pick(&[0x00, 0xff]);
        frame
            .iter_mut()
            .skip(rng.range(10, 20))
            .for_each(|b| *b = fill);
    }
    frame[0] = (frame[0] & 0xf1) | (rng.range(0, 3) as u8) << 1;
    set_first_part_size(&mut frame, rng);
    if frame[0] & 1 == 0 {
        frame[3..6].copy_from_slice(&START_CODE);
    }
    frame
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 0, 1, 1, 2, 3]);
    let mut out = vec![mode];
    match mode {
        0 => {
            for _ in 0..rng.range(1, 4) {
                let mut frame = if rng.one_in(3) {
                    real_frame(rng)
                } else {
                    random_frame(rng)
                };
                if rng.one_in(3) {
                    rng.mutate(&mut frame);
                }
                put_block(&mut out, &frame);
            }
        }
        1 => {
            let len = rng.range(0, 40);
            let data = rng.bytes(len);
            put_block(&mut out, &data);
            let len = rng.range(0, 120);
            out.extend(rng.bytes(len));
        }
        2 => {
            out.extend_from_slice(&IVF[..32]);
            for _ in 0..rng.range(0, 4) {
                let len = rng.range(0, 30);
                let size = if rng.one_in(8) {
                    rng.edge() as u32
                } else {
                    len as u32
                };
                out.extend_from_slice(&size.to_le_bytes());
                out.extend(rng.bytes(8 + len));
            }
            if rng.one_in(2) {
                let mut file = out.split_off(1);
                rng.mutate(&mut file);
                out.extend(file);
            }
        }
        _ => {
            let mut image = WEBP.to_vec();
            if rng.one_in(2) {
                // A short frame, with matching RIFF and chunk sizes.
                image.truncate(20);
                let frame = random_frame(rng);
                image.extend_from_slice(&frame);
                image[4..8].copy_from_slice(&(frame.len() as u32 + 12).to_le_bytes());
                image[16..20].copy_from_slice(&(frame.len() as u32).to_le_bytes());
            }
            if rng.one_in(2) {
                rng.mutate(&mut image);
            }
            out.extend(image);
        }
    }
    out
}

fn dump(h: &FrameHeader, out: &mut Out) {
    out.f("frame_type", h.frame_type as u8);
    fields!(out, h, version is_experimental show_frame first_part_size width
        horizontal_scale height vertical_scale);
    let s = &h.segmentation_hdr;
    fields!(out, s, segmentation_enabled update_mb_segmentation_map
        update_segment_feature_data);
    out.f("segment_feature_mode", s.segment_feature_mode as u8);
    fields!(out, s, quantizer_update_value lf_update_value segment_prob);
    let l = &h.loopfilter_hdr;
    out.f("filter_type", l.filter_type as u8);
    fields!(out, l, level sharpness_level loop_filter_adj_enable
        mode_ref_lf_delta_update ref_frame_delta mb_mode_delta);
    fields!(out, h.quantization_hdr, y_ac_qi y_dc_delta y2_dc_delta y2_ac_delta
        uv_dc_delta uv_ac_delta);
    fields!(out, h, num_of_dct_partitions);
    fields!(out, h.entropy_hdr, coeff_probs y_mode_probs uv_mode_probs mv_probs);
    fields!(out, h, refresh_entropy_probs refresh_golden_frame
        refresh_alternate_frame);
    out.f("copy_buffer_to_golden", h.copy_buffer_to_golden as u8);
    out.f("copy_buffer_to_alternate", h.copy_buffer_to_alternate as u8);
    fields!(out, h, sign_bias_golden sign_bias_alternate refresh_last
        mb_no_skip_coeff prob_skip_false prob_intra prob_last prob_gf frame_size
        dct_partition_sizes first_part_offset macroblock_bit_offset bool_dec_range
        bool_dec_value bool_dec_count is_full_range);
}

fn frames(input: &mut In, out: &mut Out) {
    let mut parser = Vp8Parser::new();
    while !input.is_empty() {
        let header = parser.parse_frame(input.block());
        out.f("ok", header.is_ok());
        if let Ok(header) = header {
            out.accept();
            dump(&header, out);
        }
    }
}

fn bool_decoder(input: &mut In, out: &mut Out) {
    let decoder = BoolDecoder::new(input.block());
    out.f("ok", decoder.is_ok());
    let Ok(mut decoder) = decoder else { return };
    while !input.is_empty() {
        let op = input.u8();
        let bits = u32::from(op) % 31 + 1;
        let value = match op {
            0..=127 => decoder.read_bool(input.u8()).map(i64::from),
            128..=159 => decoder.read_flag().map(i64::from),
            160..=207 => decoder.read_literal(bits).map(i64::from),
            208..=255 => decoder.read_literal_with_sign(bits).map(i64::from),
        };
        out.f("ok", value.is_ok());
        let Ok(value) = value else { return };
        out.accept();
        out.f("value", value);
        out.f("offset", decoder.bit_offset());
        out.f("bottom", decoder.bottom());
        out.f("range", decoder.range());
    }
}

fn ivf(input: &mut In, out: &mut Out) {
    let parser = IvfParser::new(input.rest());
    out.f("ok", parser.is_ok());
    let Ok(mut parser) = parser else { return };
    let h = parser.file_header();
    out.hex("signature", h.signature);
    fields!(out, h, version header_size fourcc width height timebase_denum
        timebase_num num_frames unused);
    while let Some(frame) = parser.next_frame().filter(|f| !f.data.is_empty()) {
        out.accept();
        fields!(out, frame.header, frame_size timestamp);
        out.hex("data", frame.data);
    }
}

fn webp(input: &mut In, out: &mut Out) {
    let data = input.rest();
    out.f("lossy", is_lossy_webp_image(data));
    let header = parse_webp_image(data);
    out.f("ok", header.is_some());
    if let Some(header) = header {
        out.accept();
        dump(&header, out);
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 4 {
        0 => frames(input, out),
        1 => bool_decoder(input, out),
        2 => ivf(input, out),
        _ => webp(input, out),
    }
}
