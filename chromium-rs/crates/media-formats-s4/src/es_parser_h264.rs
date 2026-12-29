// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp2t/es_parser_h264.{h,cc}`: the H.264 elementary
//! stream parser.
//!
//! The C++ class keeps an `H264Parser`, which borrows the stream it parses. A
//! Rust struct cannot keep a parser that borrows the queue it owns, so each
//! call of [`EsParser::parse_from_es_queue`] makes a parser. It first feeds it
//! the SPSs and PPSs that the class has stored, with their NAL unit bytes, as
//! `media-gpu-s3` does. The parser then holds the same parameter sets as the
//! C++ parser.
//!
//! The C++ `StreamParserBuffer` is a value of the trait
//! [`StreamParserBufferLike`] (see [`crate::es_adapter_video`]) plus the
//! [`EsParserH264Buffer`] setter for the decrypt config. The `DVLOG` calls are
//! not ported.

use h264_parser::types::nal_unit_type::{AUD, IDR_SLICE, NON_IDR_SLICE, PPS, SPS};
use h264_parser::{H264Error, H264Parser, H264Pps, H264Profile, H264Sps};
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::NO_TRANSFORMATION;
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s3::encryption_pattern::EncryptionPattern;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::ranges::Ranges;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s6::stream_parser_buffer::{DecodeTimestamp, TrackId, NO_DECODE_TIMESTAMP};
use media_formats_s2::es_parser::{EsParser, EsParserState};
use media_formats_s2::offset_byte_queue::OffsetByteQueue;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::es_adapter_video::{
    EmitBufferCb, EsAdapterVideo, NewVideoConfigCb, StreamParserBufferLike,
};

/// `kSampleAESMaxUnprotectedNALULength`.
const SAMPLE_AES_MAX_UNPROTECTED_NALU_LENGTH: i32 = 48;
/// `kSampleAESClearLeaderSize`.
const SAMPLE_AES_CLEAR_LEADER_SIZE: i32 = 32;
/// `kSampleAESEncryptBlocks`.
const SAMPLE_AES_ENCRYPT_BLOCKS: u32 = 1;
/// `kSampleAESSkipBlocks`.
const SAMPLE_AES_SKIP_BLOCKS: u32 = 9;
/// `kSampleAESPatternUnit`: (encrypt + skip) blocks of 16 bytes.
const SAMPLE_AES_PATTERN_UNIT: i32 =
    (SAMPLE_AES_ENCRYPT_BLOCKS as i32 + SAMPLE_AES_SKIP_BLOCKS as i32) * 16;

/// `kMinAUDSize`: an AUD NALU is at least 4 bytes, 3 for the start code and 1
/// for the NALU type.
const MIN_AUD_SIZE: i64 = 4;

/// `kMp2tVideoTrackId`.
const MP2T_VIDEO_TRACK_ID: TrackId = 2;

/// The AUD that `Flush` adds to the queue: a start code and the NALU type.
const FLUSH_AUD: [u8; 4] = [0x00, 0x00, 0x01, 0x09];

/// `GetDecryptConfigCB`: returns the decrypt config of the stream, when it is
/// encrypted. The C++ callback returns a pointer, which is `None` here.
pub type GetDecryptConfigCb = Box<dyn FnMut() -> Option<DecryptConfig>>;

/// The calls that the parser makes on the buffers it emits, beyond those of
/// the ES adapter.
pub trait EsParserH264Buffer: StreamParserBufferLike {
    /// `set_decrypt_config(config)`.
    fn set_decrypt_config(&mut self, decrypt_config: DecryptConfig);
}

/// `FindEP3B`: returns the offset of the emulation prevention 3 byte in
/// `buffer`, or 0 if there is none.
///
/// The C++ loop reads the first four bytes of `buffer` on every pass, not the
/// bytes at the reader's position, so the result is 2 or 0. Here the same
/// four bytes are compared: `00 00 03` followed by a byte of 0 to 3.
fn find_ep3b(buffer: &[u8]) -> usize {
    match buffer.get(..4) {
        Some(&[0x00, 0x00, 0x03, last]) if last <= 0x03 => 2,
        _ => 0,
    }
}

/// The `(start, end)` of range `i` of `ranges`, if it exists.
fn range_at(ranges: &Ranges<i32>, i: usize) -> Option<(i32, i32)> {
    Some((ranges.start(i)?, ranges.end(i)?))
}

/// The bytes of `au` from `start` to `end`, when they are in `au`.
fn au_range(au: &[u8], start: i32, end: i32) -> Option<&[u8]> {
    let start = usize::try_from(start).ok()?;
    let len = usize::try_from(end.checked_sub(i32::try_from(start).ok()?)?).ok()?;
    au.get(start..start.checked_add(len)?)
}

/// `AdjustAUForSampleAES`: removes the emulation prevention 3 bytes that are in
/// the protected blocks of the access unit `au`, and computes the subsamples of
/// the result into `subsamples`.
///
/// Returns the copy of the access unit without the emulation prevention bytes,
/// or an empty vector when none had to be removed. The caller then uses `au`.
fn adjust_au_for_sample_aes(
    au: &[u8],
    au_end_pos: usize,
    protected_blocks: &Ranges<i32>,
    subsamples: &mut Vec<SubsampleEntry>,
) -> Vec<u8> {
    // 1. For each protected block, find the emulation prevention 3 bytes in
    // it, and the protected block positions after they are removed.
    let mut adjusted_protected_blocks = Ranges::<i32>::default();
    let mut epbs: Vec<usize> = Vec::new();
    let mut adjustment: i32 = 0;
    for i in 0..protected_blocks.size() {
        let Some((mut start_pos, mut end_pos)) = range_at(protected_blocks, i) else {
            continue;
        };
        let mut search_pos = start_pos;
        let mut block_adjustment: i32 = 0;
        while let Some(sub) = au_range(au, search_pos, end_pos) {
            let epb_pos_in_relative = find_ep3b(sub);
            if epb_pos_in_relative == 0 {
                break;
            }
            let epb_pos = search_pos + epb_pos_in_relative as i32;
            let Ok(epb) = usize::try_from(epb_pos) else {
                break;
            };
            epbs.push(epb);
            block_adjustment += 1;
            search_pos = epb_pos + 2;
        }
        // Adjust the start and end positions for the emulation prevention
        // bytes that are removed before them.
        start_pos -= adjustment;
        adjustment += block_adjustment;
        end_pos -= adjustment;
        if end_pos - start_pos > SAMPLE_AES_MAX_UNPROTECTED_NALU_LENGTH {
            adjusted_protected_blocks.add(start_pos, end_pos);
        }
    }

    // 2. If an emulation prevention byte was found, copy the access unit
    // without them.
    let mut au_end = au_end_pos;
    let mut result: Vec<u8> = Vec::new();
    if adjustment != 0 {
        au_end -= epbs.len();
        result.reserve(au_end);
        let mut start = 0usize;
        let mut copied = true;
        for &epb in &epbs {
            match au.get(start..epb) {
                Some(part) => result.extend_from_slice(part),
                None => {
                    copied = false;
                    break;
                }
            }
            start = epb + 1;
        }
        match au.get(start..) {
            Some(rest) if copied => result.extend_from_slice(rest),
            _ => return Vec::new(),
        }
    }

    // 3. The clear ranges: the leader of each protected block, the bytes
    // beyond whole AES blocks, and the bytes outside the protected blocks.
    let mut clear_ranges = Ranges::<i32>::default();
    let mut previous_pos: i32 = 0;
    for i in 0..adjusted_protected_blocks.size() {
        let Some((start_pos, end_pos)) = range_at(&adjusted_protected_blocks, i) else {
            continue;
        };
        clear_ranges.add(previous_pos, start_pos);
        let mut block_size = end_pos - start_pos;
        clear_ranges.add(start_pos, start_pos + SAMPLE_AES_CLEAR_LEADER_SIZE);
        block_size -= SAMPLE_AES_CLEAR_LEADER_SIZE;
        // The bytes beyond an integral multiple of AES blocks are clear. If the
        // last 16 bytes would be the only block of a pattern unit, they are
        // clear too.
        let mut residual_bytes = block_size % SAMPLE_AES_PATTERN_UNIT;
        if residual_bytes > 16 {
            residual_bytes %= 16;
        }
        clear_ranges.add(end_pos - residual_bytes, end_pos);
        previous_pos = end_pos;
    }
    let au_end_i32 = i32::try_from(au_end).unwrap_or(i32::MAX);
    clear_ranges.add(previous_pos, au_end_i32);

    // 4. Each clear range becomes a subsample: its clear bytes, then the bytes
    // up to the next clear range, which are protected.
    subsamples.clear();
    for i in 0..clear_ranges.size() {
        let Some((start_pos, end_pos)) = range_at(&clear_ranges, i) else {
            continue;
        };
        let clear_size = end_pos - start_pos;
        let encrypt_end_pos = if i + 1 < clear_ranges.size() {
            clear_ranges.start(i + 1).unwrap_or(au_end_i32)
        } else {
            au_end_i32
        };
        subsamples.push(SubsampleEntry::new(
            u32::try_from(clear_size).unwrap_or(0),
            u32::try_from(encrypt_end_pos - end_pos).unwrap_or(0),
        ));
    }
    result
}

/// `FindAUD`: moves `stream_pos` to the AUD at or after it. Returns true when an
/// AUD is found. Otherwise `stream_pos` is at the last start code position.
fn find_aud(queue: &OffsetByteQueue, stream_pos: &mut i64) -> bool {
    loop {
        let span = queue.data_at(*stream_pos);
        // Find a start code and move to it.
        let found = h264_parser::find_start_code(span);
        let start_code_offset = found.map_or(0, |(offset, _)| offset);
        *stream_pos += start_code_offset as i64;

        // No start code, or the NALU type is not in the queue yet.
        let Some((_, start_code_size)) = found else {
            return false;
        };
        if start_code_offset + start_code_size >= span.len() {
            return false;
        }

        // An AUD has nal_ref_idc 0 and nal_unit_type 9.
        if span.get(start_code_offset + start_code_size) == Some(&AUD) {
            return true;
        }

        // Not an AUD: skip the start code and go on.
        *stream_pos += start_code_size as i64;
    }
}

/// The C++ `VideoCodecProfile` of an H.264 profile.
fn to_video_codec_profile(profile: H264Profile) -> VideoCodecProfile {
    match profile {
        H264Profile::Baseline => VideoCodecProfile::H264Baseline,
        H264Profile::Main => VideoCodecProfile::H264Main,
        H264Profile::Extended => VideoCodecProfile::H264Extended,
        H264Profile::High => VideoCodecProfile::H264High,
        H264Profile::High10 => VideoCodecProfile::H264High10,
        H264Profile::High422 => VideoCodecProfile::H264High422,
        H264Profile::High444Predictive => VideoCodecProfile::H264High444Predictive,
        H264Profile::ScalableBaseline => VideoCodecProfile::H264ScalableBaseline,
        H264Profile::ScalableHigh => VideoCodecProfile::H264ScalableHigh,
        H264Profile::StereoHigh => VideoCodecProfile::H264StereoHigh,
        H264Profile::MultiviewHigh => VideoCodecProfile::H264MultiviewHigh,
    }
}

/// The offset of `sub` inside `base`, when `sub` is a part of `base`.
fn offset_in(base: &[u8], sub: &[u8]) -> Option<usize> {
    let start = (sub.as_ptr() as usize).checked_sub(base.as_ptr() as usize)?;
    let end = start.checked_add(sub.len())?;
    (end <= base.len()).then_some(start)
}

/// `[0, 0, 1]` followed by the NAL unit: the bytes that parse it again.
fn start_code_prefixed(nalu: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(nalu.len() + 3);
    bytes.extend_from_slice(&[0x00, 0x00, 0x01]);
    bytes.extend_from_slice(nalu);
    bytes
}

/// The SPSs and PPSs of the stream, each with the bytes that parse it.
///
/// `H264Parser` keeps these in its own tables, which the parser of a call
/// loses when it ends. The class keeps the bytes and feeds them to the next
/// parser, so that the tables are the same as the C++ parser's.
#[derive(Debug, Default)]
struct ParamSets {
    /// Each SPS, and the start-code-prefixed NAL unit that parses it.
    sps: std::collections::BTreeMap<i32, (H264Sps, Vec<u8>)>,
    /// Each PPS, and the start-code-prefixed NAL unit that parses it.
    pps: std::collections::BTreeMap<i32, (H264Pps, Vec<u8>)>,
}

impl ParamSets {
    /// Stores an SPS as `H264Parser::ParseSPS` does: a PPS that refers to an
    /// SPS that changes is removed.
    fn insert_sps(&mut self, sps_id: i32, sps: H264Sps, nalu: Vec<u8>) {
        if self.sps.get(&sps_id).map(|(old, _)| old) != Some(&sps) {
            self.pps
                .retain(|_, (pps, _)| pps.seq_parameter_set_id != sps_id);
        }
        self.sps.insert(sps_id, (sps, nalu));
    }

    /// Stores a PPS, replacing any PPS with the same id.
    fn insert_pps(&mut self, pps_id: i32, pps: H264Pps, nalu: Vec<u8>) {
        self.pps.insert(pps_id, (pps, nalu));
    }

    /// The bytes that parse each stored set: the SPSs, then the PPSs.
    fn replay_bytes(&self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        (
            self.sps.values().map(|(_, nalu)| nalu.clone()).collect(),
            self.pps.values().map(|(_, nalu)| nalu.clone()).collect(),
        )
    }
}

/// Makes `parser` hold the parameter sets whose bytes are given. The bytes were
/// parsed without error when they were stored, so the results are not checked.
fn replay_param_sets<'a>(parser: &mut H264Parser<'a>, sps: &'a [Vec<u8>], pps: &'a [Vec<u8>]) {
    for nalu in sps {
        parser.set_stream(nalu);
        if parser.advance_to_next_nalu().is_ok() {
            let _ = parser.parse_sps();
        }
    }
    for nalu in pps {
        parser.set_stream(nalu);
        if parser.advance_to_next_nalu().is_ok() {
            let _ = parser.parse_pps();
        }
    }
}

/// `mp2t::EsParserH264`: the H.264 elementary stream parser.
///
/// The frames are split at the access unit delimiters (AUDs). Each frame is
/// emitted through the ES adapter of [`crate::es_adapter_video`].
pub struct EsParserH264<B: EsParserH264Buffer> {
    /// The base class `EsParser`: the queue and the timings.
    state: EsParserState,
    es_adapter: EsAdapterVideo<B>,
    /// The parameter sets of the H.264 parser.
    param_sets: ParamSets,
    /// Position in the queue of the AnnexB start code of the first NALU of the
    /// current access unit.
    current_access_unit_pos: i64,
    /// Position in the queue of the next access unit's AUD.
    next_access_unit_pos: i64,
    init_encryption_scheme: EncryptionScheme,
    /// Returns the decrypt config of the stream.
    get_decrypt_config_cb: Option<GetDecryptConfigCb>,
    /// The protected blocks of the current access unit, as positions in it.
    protected_blocks: Ranges<i32>,
    /// The last video decoder config.
    last_video_decoder_config: VideoDecoderConfig,
}

impl<B: EsParserH264Buffer> EsParserH264<B> {
    /// `EsParserH264(new_video_config_cb, emit_buffer_cb)`: an unencrypted
    /// stream.
    pub fn new(new_video_config_cb: NewVideoConfigCb, emit_buffer_cb: EmitBufferCb<B>) -> Self {
        Self::with_encryption(
            new_video_config_cb,
            emit_buffer_cb,
            EncryptionScheme::Unencrypted,
            None,
        )
    }

    /// `EsParserH264(new_video_config_cb, emit_buffer_cb, init_encryption_scheme,
    /// get_decrypt_config_cb)`.
    pub fn with_encryption(
        new_video_config_cb: NewVideoConfigCb,
        emit_buffer_cb: EmitBufferCb<B>,
        init_encryption_scheme: EncryptionScheme,
        get_decrypt_config_cb: Option<GetDecryptConfigCb>,
    ) -> Self {
        Self {
            state: EsParserState::new(),
            es_adapter: EsAdapterVideo::new(new_video_config_cb, emit_buffer_cb),
            param_sets: ParamSets::default(),
            current_access_unit_pos: 0,
            next_access_unit_pos: 0,
            init_encryption_scheme,
            get_decrypt_config_cb,
            protected_blocks: Ranges::default(),
            last_video_decoder_config: VideoDecoderConfig::default(),
        }
    }

    /// `UpdateVideoDecoderConfig(sps, scheme)`: returns false if the SPS does
    /// not give a valid config.
    fn update_video_decoder_config(&mut self, sps: &H264Sps, scheme: EncryptionScheme) -> bool {
        // The SAR is 1 when the stream does not give one.
        let sar_width = if sps.sar_width == 0 { 1 } else { sps.sar_width };
        let sar_height = if sps.sar_height == 0 {
            1
        } else {
            sps.sar_height
        };

        let Some(coded_size) = sps.coded_size() else {
            return false;
        };
        let Some(visible_rect) = sps.visible_rect() else {
            return false;
        };

        if visible_rect.width > i32::MAX / sar_width {
            return false;
        }
        let Some(natural_width) = visible_rect
            .width
            .checked_mul(sar_width)
            .and_then(|w| w.checked_div(sar_height))
        else {
            return false;
        };
        let natural_size = Size::new(natural_width, visible_rect.height);
        if natural_size.width() == 0 {
            return false;
        }

        let Some(h264_profile) = H264Profile::from_profile_idc(i32::from(sps.profile_idc)) else {
            return false;
        };

        let video_decoder_config = VideoDecoderConfig::new(
            VideoCodec::H264,
            to_video_codec_profile(h264_profile),
            AlphaMode::IsOpaque,
            VideoColorSpace::rec709(),
            NO_TRANSFORMATION,
            Size::new(coded_size.width, coded_size.height),
            Rect::from_xywh(
                visible_rect.x,
                visible_rect.y,
                visible_rect.width,
                visible_rect.height,
            ),
            natural_size,
            &[],
            scheme,
        );

        if !video_decoder_config.is_valid_config() {
            return false;
        }

        if !video_decoder_config.matches(&self.last_video_decoder_config) {
            self.last_video_decoder_config = video_decoder_config.clone();
            self.es_adapter.on_config_changed(&video_decoder_config);
        }

        true
    }

    /// `EmitFrame`: emits the frame of the access unit `au`, which starts at
    /// `access_unit_pos` in the queue. `h264_parser` holds the parameter sets
    /// of the stream and the stream `au`.
    fn emit_frame(
        &mut self,
        h264_parser: &H264Parser<'_>,
        au: &[u8],
        access_unit_pos: i64,
        is_key_frame: bool,
        pps_id: i32,
    ) -> bool {
        // Get the timing of the access unit. Its PTS can be missing: the ES
        // adapter then provides it.
        let mut timing_desc = self.state.get_timing_descriptor(access_unit_pos);

        // If only the PTS is given, the DTS is the PTS.
        if timing_desc.dts == NO_DECODE_TIMESTAMP {
            timing_desc.dts = DecodeTimestamp::from_presentation_time(timing_desc.pts);
        }

        // Update the video decoder config when the PPS is known.
        match h264_parser.pps(pps_id) {
            None => {
                // An invalid PPS is accepted only at the beginning, before a
                // valid config.
                if self.last_video_decoder_config.is_valid_config() {
                    return false;
                }
            }
            Some(pps) => {
                let Some(sps) = h264_parser.sps(pps.seq_parameter_set_id) else {
                    return false;
                };
                let scheme = self.init_encryption_scheme;
                if !self.update_video_decoder_config(sps, scheme) {
                    return false;
                }
            }
        }

        let base_decrypt_config = match self.get_decrypt_config_cb.as_mut() {
            Some(cb) => cb(),
            None => None,
        };

        let mut subsamples: Vec<SubsampleEntry> = Vec::new();
        let mut adjusted_au: Vec<u8> = Vec::new();
        if base_decrypt_config.is_some() {
            adjusted_au =
                adjust_au_for_sample_aes(au, au.len(), &self.protected_blocks, &mut subsamples);
            self.protected_blocks.clear();
        }
        let data: &[u8] = if adjusted_au.is_empty() {
            au
        } else {
            &adjusted_au
        };

        let mut stream_parser_buffer = B::copy_from(
            data,
            is_key_frame,
            DemuxerStreamType::Video,
            MP2T_VIDEO_TRACK_ID,
        );
        stream_parser_buffer.set_decode_timestamp(timing_desc.dts);
        stream_parser_buffer.set_timestamp(timing_desc.pts);
        if let Some(config) = base_decrypt_config {
            let decrypt_config = match config.encryption_scheme() {
                // A stream that is given a decrypt config is encrypted, so
                // this does not happen. The C++ NOTREACHED() ends the process.
                EncryptionScheme::Unencrypted => {
                    unreachable!("a decrypt config is given for an unencrypted stream")
                }
                EncryptionScheme::Cenc => {
                    DecryptConfig::create_cenc_config(config.key_id(), config.iv(), &subsamples)
                }
                // For SampleAES the (encrypt, skip) pattern is constant.
                EncryptionScheme::Cbcs => DecryptConfig::create_cbcs_config(
                    config.key_id(),
                    config.iv(),
                    &subsamples,
                    EncryptionPattern::create(SAMPLE_AES_ENCRYPT_BLOCKS, SAMPLE_AES_SKIP_BLOCKS),
                ),
            };
            stream_parser_buffer.set_decrypt_config(decrypt_config);
        }
        self.es_adapter.on_new_buffer(stream_parser_buffer)
    }
}

impl<B: EsParserH264Buffer> EsParser for EsParserH264<B> {
    fn state(&mut self) -> &mut EsParserState {
        &mut self.state
    }

    fn flush(&mut self) {
        if !find_aud(&self.state.es_queue, &mut self.current_access_unit_pos) {
            return;
        }

        // Add an AUD, which makes the last access unit complete, so that it is
        // emitted. Its push must not fail: the parse that follows would
        // otherwise depend on memory.
        assert!(
            self.state.es_queue.push(&FLUSH_AUD),
            "the AUD of Flush must fit in the queue"
        );

        let _ = self.parse_from_es_queue();
        self.es_adapter.flush();
    }

    fn parse_from_es_queue(&mut self) -> bool {
        // Find the AUD at or after the current access unit. The data before it
        // is not used again.
        let aud_found = find_aud(&self.state.es_queue, &mut self.current_access_unit_pos);
        let _ = self.state.es_queue.trim(self.current_access_unit_pos);
        if self.next_access_unit_pos < self.current_access_unit_pos {
            self.next_access_unit_pos = self.current_access_unit_pos;
        }

        // Resume later if no AUD was found.
        if !aud_found {
            return true;
        }

        // Find the next AUD, so that the access unit is complete.
        if self.next_access_unit_pos < self.current_access_unit_pos + MIN_AUD_SIZE {
            self.next_access_unit_pos = self.current_access_unit_pos + MIN_AUD_SIZE;
        }
        if !find_aud(&self.state.es_queue, &mut self.next_access_unit_pos) {
            return true;
        }

        // At this point, the access unit is complete. The H.264 parser borrows
        // the bytes, so they are copied here.
        let Ok(access_unit_size) =
            usize::try_from(self.next_access_unit_pos - self.current_access_unit_pos)
        else {
            return false;
        };
        let Some(access_unit) = self
            .state
            .es_queue
            .data_at(self.current_access_unit_pos)
            .get(..access_unit_size)
            .map(<[u8]>::to_vec)
        else {
            return false;
        };

        let mut is_key_frame = false;
        let mut has_slice_nalu = false;
        let mut pps_id_for_access_unit: i32 = -1;

        // The parser holds the parameter sets of the earlier access units.
        let (sps_nalus, pps_nalus) = self.param_sets.replay_bytes();
        let mut h264_parser = H264Parser::new();
        replay_param_sets(&mut h264_parser, &sps_nalus, &pps_nalus);
        h264_parser.set_stream(&access_unit);

        let access_unit_pos = self.current_access_unit_pos;
        loop {
            let nalu = match h264_parser.advance_to_next_nalu() {
                Ok(nalu) => nalu,
                Err(H264Error::EndOfStream) => break,
                Err(H264Error::InvalidStream | H264Error::UnsupportedStream) => return false,
            };

            match nalu.nal_unit_type {
                AUD => {}
                SPS => {
                    let Ok(sps_id) = h264_parser.parse_sps() else {
                        return false;
                    };
                    if let Some(sps) = h264_parser.sps(sps_id) {
                        self.param_sets.insert_sps(
                            sps_id,
                            sps.clone(),
                            start_code_prefixed(nalu.data),
                        );
                    }
                }
                PPS => match h264_parser.parse_pps() {
                    Ok(pps_id) => {
                        if let Some(pps) = h264_parser.pps(pps_id) {
                            self.param_sets.insert_pps(
                                pps_id,
                                pps.clone(),
                                start_code_prefixed(nalu.data),
                            );
                        }
                    }
                    Err(_) => {
                        // A PPS may come before its SPS, so its failure is
                        // accepted until a valid config exists.
                        if self.last_video_decoder_config.is_valid_config() {
                            return false;
                        }
                    }
                },
                IDR_SLICE | NON_IDR_SLICE => {
                    has_slice_nalu = true;
                    is_key_frame = nalu.nal_unit_type == IDR_SLICE;
                    match h264_parser.parse_slice_header(&nalu) {
                        Ok(shdr) => pps_id_for_access_unit = shdr.pic_parameter_set_id,
                        Err(_) => {
                            // Accepted only at the beginning, before a valid
                            // config.
                            if self.last_video_decoder_config.is_valid_config() {
                                return false;
                            }
                        }
                    }

                    // With SampleAES, the protected blocks are the IDR and
                    // non-IDR slices longer than 48 bytes.
                    let encrypted = match self.get_decrypt_config_cb.as_mut() {
                        Some(cb) => cb().is_some(),
                        None => false,
                    };
                    if encrypted
                        && nalu.data.len() > SAMPLE_AES_MAX_UNPROTECTED_NALU_LENGTH as usize
                    {
                        if let Some(nal_begin) = offset_in(&access_unit, nalu.data) {
                            if let (Ok(begin), Ok(end)) = (
                                i32::try_from(nal_begin),
                                i32::try_from(nal_begin + nalu.data.len()),
                            ) {
                                self.protected_blocks.add(begin, end);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if has_slice_nalu
            && !self.emit_frame(
                &h264_parser,
                &access_unit,
                access_unit_pos,
                is_key_frame,
                pps_id_for_access_unit,
            )
        {
            return false;
        }

        // Move to the next access unit, and discard what is before it.
        self.current_access_unit_pos = self.next_access_unit_pos;
        let _ = self.state.es_queue.trim(self.current_access_unit_pos);

        true
    }

    fn reset_internal(&mut self) {
        self.param_sets = ParamSets::default();
        self.current_access_unit_pos = 0;
        self.next_access_unit_pos = 0;
        self.last_video_decoder_config = VideoDecoderConfig::default();
        self.es_adapter.reset();
    }
}

#[cfg(test)]
#[path = "es_parser_h264_tests.rs"]
mod tests;
