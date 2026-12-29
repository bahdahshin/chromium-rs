// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test copy of `media/formats/webm/opus_packet_builder.{h,cc}`, used only by
//! the tests of `webm_cluster_parser`. The ported module in
//! `components-segmentation-platform-s9` is not declared by that crate's
//! `lib.rs`, so it cannot be used from here.
//!
//! Port of `media/formats/webm/opus_packet_builder.{h,cc}`.
//!
//! Differences from the C++:
//! - `WebMClusterParser::kOpusFrameDurationsMu` lives in
//!   `webm_cluster_parser.h`, which is not ported in this crate. Its values are
//!   copied into [`OPUS_FRAME_DURATIONS_MU`] unchanged.
//! - The `DCHECK`s of the constructor are checked at run time: [`OpusPacket::new`]
//!   returns `None` for a config or a frame count out of range, instead of
//!   reading past the table.
//! - The constructor returns `Option<OpusPacket>`, and `BuildAllOpusPackets`
//!   returns the packets in a `Vec`, not `unique_ptr`s.

/// The number of possible Opus configs (`kNumPossibleOpusConfigs`).
pub const NUM_POSSIBLE_OPUS_CONFIGS: u8 = 32;
/// The smallest frame count of a packet (`kMinOpusPacketFrameCount`).
pub const MIN_OPUS_PACKET_FRAME_COUNT: u8 = 1;
/// The largest frame count of a packet (`kMaxOpusPacketFrameCount`).
pub const MAX_OPUS_PACKET_FRAME_COUNT: u8 = 48;

/// `WebMClusterParser::kOpusFrameDurationsMu`: the duration of one frame in
/// microseconds, for each Opus config. See RFC 6716, page 14.
const OPUS_FRAME_DURATIONS_MU: [u16; 32] = [
    10000, 20000, 40000, 60000, 10000, 20000, 40000, 60000, //
    10000, 20000, 40000, 60000, 10000, 20000, 10000, 20000, //
    2500, 5000, 10000, 20000, 2500, 5000, 10000, 20000, //
    2500, 5000, 10000, 20000, 2500, 5000, 10000, 20000,
];

/// `OpusPacket`: one Opus packet with a TOC byte and a dummy padding byte.
#[derive(Debug, Clone, PartialEq)]
pub struct OpusPacket {
    data: Vec<u8>,
    duration_ms: f64,
}

impl OpusPacket {
    /// `OpusPacket::OpusPacket`. Returns `None` when `config` or
    /// `frame_count` is out of range.
    pub fn new(config: u8, frame_count: u8, is_vbr: bool) -> Option<Self> {
        if config >= NUM_POSSIBLE_OPUS_CONFIGS
            || !(MIN_OPUS_PACKET_FRAME_COUNT..=MAX_OPUS_PACKET_FRAME_COUNT).contains(&frame_count)
        {
            return None;
        }

        // The C++ computes this in float, with the integer product converted
        // first.
        let frame_duration_us = OPUS_FRAME_DURATIONS_MU[usize::from(config)];
        let duration_ms = (f32::from(frame_count) * f32::from(frame_duration_us) / 1000.0) as f64;

        let frame_count_code: u8;
        let mut frame_count_byte: u8 = 0;
        if frame_count == 1 {
            frame_count_code = 0;
        } else if frame_count == 2 {
            frame_count_code = if is_vbr { 2 } else { 1 };
        } else {
            frame_count_code = 3;
            frame_count_byte = (if is_vbr { 1 << 7 } else { 0 }) | frame_count;
        }

        // All opus packets must have TOC byte.
        let opus_toc_byte = (config << 3) | frame_count_code;
        let mut data = vec![opus_toc_byte];

        // For code 3 packets, the number of frames is signaled in the "frame
        // count byte".
        if frame_count_code == 3 {
            data.push(frame_count_byte);
        }

        // The packet conforms to the layout specification for the TOC byte and
        // the optional frame count byte above. This last byte is dummy padding
        // where frame size data or encoded data might otherwise start.
        data.push(0);

        Some(OpusPacket { data, duration_ms })
    }

    /// `OpusPacket::data`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// `OpusPacket::duration_ms`.
    pub fn duration_ms(&self) -> f64 {
        self.duration_ms
    }
}

/// `BuildAllOpusPackets`: every packet for every config and frame count, with
/// the VBR flag off, and also on for frame counts of 2 or more.
pub fn build_all_opus_packets() -> Vec<OpusPacket> {
    let mut opus_packets = Vec::new();
    for frame_count in MIN_OPUS_PACKET_FRAME_COUNT..=MAX_OPUS_PACKET_FRAME_COUNT {
        for opus_config_num in 0..NUM_POSSIBLE_OPUS_CONFIGS {
            // Every value is in range, so the packets are always built.
            if let Some(packet) = OpusPacket::new(opus_config_num, frame_count, false) {
                opus_packets.push(packet);
            }
            if frame_count >= 2 {
                // Add another packet with the VBR flag set. For frame counts of
                // 2 or more, VBR changes the packet framing.
                if let Some(packet) = OpusPacket::new(opus_config_num, frame_count, true) {
                    opus_packets.push(packet);
                }
            }
        }
    }
    opus_packets
}
