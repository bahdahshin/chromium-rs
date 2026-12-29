// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `es_parser_h264`, from `es_parser_h264_unittest.cc`.
//!
//! The C++ tests read `bear.h264`, which is not in the source tree. These
//! tests build a stream with the same structure instead: access units of a
//! delimiter, a slice, and parameter sets in the first one, each access unit
//! with a slice of more than 487 bytes. The helper functions of the C++ test
//! base (`LoadH264Stream`, `GetPesTimestamps`, `Process`, `CheckAccessUnits`)
//! have the same logic here.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_formats_s2::es_parser::EsParser;

use super::*;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, TrackId, NO_DECODE_TIMESTAMP};

/// A stream parser buffer with the fields that the parser sets.
#[derive(Clone, Debug)]
struct FakeBuffer {
    timestamp: TimeDelta,
    duration: TimeDelta,
    is_key_frame: bool,
    decode_timestamp: Option<DecodeTimestamp>,
    type_: DemuxerStreamType,
    track_id: TrackId,
    data: Vec<u8>,
}

impl StreamParserBufferLike for FakeBuffer {
    fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }
    fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }
    fn duration(&self) -> TimeDelta {
        self.duration
    }
    fn set_duration(&mut self, duration: TimeDelta) {
        self.duration = duration;
    }
    fn is_key_frame(&self) -> bool {
        self.is_key_frame
    }
    fn get_decode_timestamp(&self) -> DecodeTimestamp {
        self.decode_timestamp
            .unwrap_or_else(|| DecodeTimestamp::from_presentation_time(self.timestamp))
    }
    fn set_decode_timestamp(&mut self, timestamp: DecodeTimestamp) {
        self.decode_timestamp = Some(timestamp);
    }
    fn type_(&self) -> DemuxerStreamType {
        self.type_
    }
    fn track_id(&self) -> TrackId {
        self.track_id
    }
    fn data(&self) -> &[u8] {
        &self.data
    }
    fn copy_from(
        data: &[u8],
        is_key_frame: bool,
        type_: DemuxerStreamType,
        track_id: TrackId,
    ) -> Self {
        FakeBuffer {
            timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            is_key_frame,
            decode_timestamp: None,
            type_,
            track_id,
            data: data.to_vec(),
        }
    }
}

impl EsParserH264Buffer for FakeBuffer {
    /// The test streams are not encrypted, so no decrypt config is set.
    fn set_decrypt_config(&mut self, _decrypt_config: DecryptConfig) {}
}

/// `EsParserTestBase::Packet`.
#[derive(Clone, Copy, Debug, Default)]
struct Packet {
    offset: usize,
    size: usize,
    pts: TimeDelta,
}

/// What the callbacks of the parser record.
#[derive(Default)]
struct Recorder {
    buffers: Vec<FakeBuffer>,
}

/// Writes bits, most significant first.
#[derive(Default)]
struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn u(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            self.bits.push((value >> shift) & 1 == 1);
        }
    }

    /// `ue(v)`: an unsigned Exp-Golomb code.
    fn ue(&mut self, value: u32) {
        let code = u64::from(value) + 1;
        let len = 64 - code.leading_zeros();
        for _ in 0..len - 1 {
            self.bits.push(false);
        }
        for shift in (0..len).rev() {
            self.bits.push((code >> shift) & 1 == 1);
        }
    }

    /// `rbsp_trailing_bits()`: a stop bit, then zeros up to a byte boundary.
    fn trailing_bits(&mut self) {
        self.bits.push(true);
        while !self.bits.len().is_multiple_of(8) {
            self.bits.push(false);
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bits
            .chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0u8, |byte, (i, &bit)| byte | (u8::from(bit) << (7 - i)))
            })
            .collect()
    }
}

/// The sequence parameter set of a baseline 320x240 stream with frame
/// macroblocks only.
fn sps_rbsp() -> Vec<u8> {
    let mut w = BitWriter::default();
    w.u(66, 8); // profile_idc: baseline
    w.u(0, 8); // constraint flags and reserved bits
    w.u(30, 8); // level_idc
    w.ue(0); // seq_parameter_set_id
    w.ue(0); // log2_max_frame_num_minus4: 4 bits of frame_num
    w.ue(0); // pic_order_cnt_type
    w.ue(0); // log2_max_pic_order_cnt_lsb_minus4: 4 bits of the lsb
    w.ue(1); // max_num_ref_frames
    w.u(0, 1); // gaps_in_frame_num_value_allowed_flag
    w.ue(19); // pic_width_in_mbs_minus1: 320 pixels
    w.ue(14); // pic_height_in_map_units_minus1: 240 pixels
    w.u(1, 1); // frame_mbs_only_flag
    w.u(1, 1); // direct_8x8_inference_flag
    w.u(0, 1); // frame_cropping_flag
    w.u(0, 1); // vui_parameters_present_flag
    w.trailing_bits();
    w.into_bytes()
}

/// The picture parameter set of the stream.
fn pps_rbsp() -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(0); // pic_parameter_set_id
    w.ue(0); // seq_parameter_set_id
    w.u(0, 1); // entropy_coding_mode_flag
    w.u(0, 1); // bottom_field_pic_order_in_frame_present_flag
    w.ue(0); // num_slice_groups_minus1
    w.ue(0); // num_ref_idx_l0_default_active_minus1
    w.ue(0); // num_ref_idx_l1_default_active_minus1
    w.u(0, 1); // weighted_pred_flag
    w.u(0, 2); // weighted_bipred_idc
    w.ue(0); // pic_init_qp_minus26 as se(0): the same code as ue(0)
    w.ue(0); // pic_init_qs_minus26
    w.ue(0); // chroma_qp_index_offset
    w.u(0, 1); // deblocking_filter_control_present_flag
    w.u(0, 1); // constrained_intra_pred_flag
    w.u(0, 1); // redundant_pic_cnt_present_flag
    w.trailing_bits();
    w.into_bytes()
}

/// An IDR or non-IDR slice of an I picture, with `filler` bytes of slice data.
fn slice_nalu(idr: bool, index: u32, filler: usize) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(0); // first_mb_in_slice
    w.ue(7); // slice_type: I, all slices
    w.ue(0); // pic_parameter_set_id
             // frame_num: 0 for an IDR picture.
    w.u(if idr { 0 } else { index % 16 }, 4);
    if idr {
        w.ue(index); // idr_pic_id
    }
    w.u(index % 16, 4); // pic_order_cnt_lsb
    if idr {
        w.u(0, 1); // no_output_of_prior_pics_flag
        w.u(0, 1); // long_term_reference_flag
    } else {
        w.u(0, 1); // adaptive_ref_pic_marking_mode_flag
    }
    w.ue(0); // slice_qp_delta as se(0)
    w.trailing_bits();
    let mut bytes = w.into_bytes();
    // The slice data. Its bytes are never zero, so no start code is inside.
    bytes.extend((0..filler).map(|i| 0x40 + (i % 0x3f) as u8));
    let header = if idr { 0x65 } else { 0x41 };
    let mut nalu = vec![header];
    nalu.extend(bytes);
    nalu
}

/// Appends a NAL unit with a three-byte start code. The RBSP must not hold a
/// zero run that looks like a start code, as the test streams are not escaped.
fn push_nalu(stream: &mut Vec<u8>, nalu: &[u8]) {
    assert!(
        !nalu.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] <= 3),
        "the test stream must not hold a start code inside a NAL unit"
    );
    stream.extend_from_slice(&[0x00, 0x00, 0x01]);
    stream.extend_from_slice(nalu);
}

/// The stream of the tests and the access units it has. Each access unit is an
/// access unit delimiter, then the parameter sets (first access unit only) and
/// one slice. The access units are 40 ms apart, as in `LoadH264Stream`.
struct Stream {
    bytes: Vec<u8>,
    access_units: Vec<Packet>,
}

fn load_h264_stream() -> Stream {
    const ACCESS_UNIT_COUNT: u32 = 10;
    let mut bytes = Vec::new();
    let mut access_units = Vec::new();
    for k in 0..ACCESS_UNIT_COUNT {
        let start = bytes.len();
        // The AUD of InsertAUD: a start code and the NALU type 9.
        bytes.extend_from_slice(&[0x00, 0x00, 0x01, 0x09]);
        if k == 0 {
            let mut sps = vec![0x67];
            sps.extend(sps_rbsp());
            push_nalu(&mut bytes, &sps);
            let mut pps = vec![0x68];
            pps.extend(pps_rbsp());
            push_nalu(&mut bytes, &pps);
        }
        // Every fourth access unit is an IDR picture. The slices are longer
        // than 487 bytes, so the PES packets of the tests can end in one.
        let filler = 500 + (k as usize * 37) % 200;
        let idr = k % 4 == 0;
        push_nalu(&mut bytes, &slice_nalu(idr, k, filler));
        access_units.push(Packet {
            offset: start,
            size: bytes.len() - start,
            pts: TimeDelta::from_millis(i64::from(k) * 40),
        });
    }
    Stream {
        bytes,
        access_units,
    }
}

/// `EsParserTestBase::ComputePacketSize`: each packet runs to the next one, and
/// the last one runs to the end of the stream.
fn compute_packet_size(packets: &mut [Packet], stream_len: usize) {
    let offsets: Vec<usize> = packets.iter().map(|p| p.offset).collect();
    for (i, packet) in packets.iter_mut().enumerate() {
        let end = offsets.get(i + 1).copied().unwrap_or(stream_len);
        packet.size = end - packet.offset;
    }
}

/// `GetPesTimestamps`: gives the PES packets that hold the start of an access
/// unit that access unit's PTS, and the others a negative PTS.
fn get_pes_timestamps(access_units: &[Packet], pes_packets: &mut [Packet]) {
    // A negative PTS, which the parser must not use.
    for packet in pes_packets.iter_mut() {
        packet.pts = TimeDelta::from_millis(-1);
    }

    let mut pes_idx = 0;
    for access_unit in access_units {
        while pes_idx < pes_packets.len() {
            let pes = pes_packets[pes_idx];
            let pes_start = pes.offset;
            let pes_end = pes.offset + pes.size;
            if pes_start <= access_unit.offset && pes_end > access_unit.offset {
                pes_packets[pes_idx].pts = access_unit.pts;
                break;
            }
            pes_idx += 1;
        }
    }
}

/// `ProcessPesPackets` with `EsParserH264Test::Process`: parses the PES
/// packets, flushes, and returns what was emitted. `None` when a parse failed.
fn process(stream: &Stream, pes_packets: &[Packet], force_timing: bool) -> Option<Recorder> {
    let recorder = Rc::new(RefCell::new(Recorder::default()));
    let buffer_recorder = Rc::clone(&recorder);
    let mut es_parser: EsParserH264<FakeBuffer> = EsParserH264::new(
        Box::new(|_: &VideoDecoderConfig| {}),
        Box::new(move |buffer: FakeBuffer| buffer_recorder.borrow_mut().buffers.push(buffer)),
    );

    for packet in pes_packets {
        // A negative PTS is not used, unless the timings are forced.
        let pts = if packet.pts >= TimeDelta::ZERO || force_timing {
            packet.pts
        } else {
            NO_TIMESTAMP
        };
        let dts = NO_DECODE_TIMESTAMP;
        let bytes = stream
            .bytes
            .get(packet.offset..packet.offset + packet.size)?;
        if !es_parser.parse(bytes, pts, dts) {
            return None;
        }
    }
    es_parser.flush();

    drop(es_parser);
    Some(Rc::try_unwrap(recorder).ok()?.into_inner())
}

/// The timestamps of the emitted buffers, as the C++ test writes them.
fn buffer_timestamps(recorder: &Recorder) -> String {
    recorder
        .buffers
        .iter()
        .map(|buffer| format!("({})", buffer.timestamp.in_millis()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `CheckAccessUnits`: one buffer per access unit, with its PTS.
fn check_access_units(stream: &Stream, recorder: &Recorder) {
    assert_eq!(recorder.buffers.len(), stream.access_units.len());
    let expected: Vec<String> = stream
        .access_units
        .iter()
        .map(|access_unit| format!("({})", access_unit.pts.in_millis()))
        .collect();
    assert_eq!(buffer_timestamps(recorder), expected.join(" "));
}

#[test]
fn one_access_unit_per_pes() {
    let stream = load_h264_stream();

    // One to one equivalence between PES packets and access units.
    let mut pes_packets = stream.access_units.clone();
    get_pes_timestamps(&stream.access_units, &mut pes_packets);

    // Process each PES packet.
    let recorder = process(&stream, &pes_packets, false).expect("the parse must succeed");
    check_access_units(&stream, &recorder);
}

#[test]
fn non_aligned_pes_packet() {
    let stream = load_h264_stream();

    // Generate the PES packets. Each one holds the rest of the previous access
    // unit and 487 bytes of the next one, or fewer if the access unit is
    // shorter.
    let mut pes_packets: Vec<Packet> = Vec::new();
    let mut cur_pes_offset = 0usize;
    for access_unit in &stream.access_units {
        pes_packets.push(Packet {
            offset: cur_pes_offset,
            ..Default::default()
        });
        cur_pes_offset = access_unit.offset + access_unit.size.min(487);
    }
    compute_packet_size(&mut pes_packets, stream.bytes.len());
    get_pes_timestamps(&stream.access_units, &mut pes_packets);

    // Process each PES packet.
    let recorder = process(&stream, &pes_packets, false).expect("the parse must succeed");
    check_access_units(&stream, &recorder);
}

#[test]
fn several_pes_per_access_unit() {
    let stream = load_h264_stream();

    // Use a small PES packet size, or the minimum access unit size if it is
    // even smaller.
    let min_access_unit_size = stream
        .access_units
        .iter()
        .map(|access_unit| access_unit.size)
        .min()
        .unwrap_or(stream.bytes.len())
        .min(stream.bytes.len());
    let pes_size = 512.min(min_access_unit_size);

    let mut pes_packets: Vec<Packet> = Vec::new();
    let mut cur_pes_offset = 0usize;
    while cur_pes_offset < stream.bytes.len() {
        pes_packets.push(Packet {
            offset: cur_pes_offset,
            ..Default::default()
        });
        cur_pes_offset += pes_size;
    }
    compute_packet_size(&mut pes_packets, stream.bytes.len());
    get_pes_timestamps(&stream.access_units, &mut pes_packets);

    // Process each PES packet.
    let recorder = process(&stream, &pes_packets, false).expect("the parse must succeed");
    check_access_units(&stream, &recorder);

    // Process PES packets forcing timings for each PES packet.
    let recorder = process(&stream, &pes_packets, true).expect("the parse must succeed");
    check_access_units(&stream, &recorder);
}
