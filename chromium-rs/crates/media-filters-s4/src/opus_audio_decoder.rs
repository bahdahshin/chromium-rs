// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/opus_audio_decoder.h` and `opus_audio_decoder.cc`.
//!
//! The libopus calls are behind the [`OpusLibrary`] and [`OpusMultistream`]
//! traits. The caller supplies an implementation, which wraps libopus. All
//! the logic of the decoder is here: the parsing of the Opus extra data, the
//! channel mapping, the discard of the codec delay and the decode loop.
//!
//! Callbacks run as the C++ runs them. With [`ExecutionMode::Asynchronous`]
//! they are posted to the task queue, with [`ExecutionMode::Synchronous`]
//! they run at once.

use chromium_base::task::TaskQueue;
use device_bluetooth_s1::media::opus_constants::{
    get_vorbis_to_chromium_channel_layout_offsets, OPUS_CHANNEL_MAPPING_FAMILY_DEFAULT,
    OPUS_CHANNEL_MAPPING_FAMILY_VORBIS, OPUS_DEFAULT_SAMPLE_RATE, OPUS_EXTRADATA_CHANNELS_OFFSET,
    OPUS_EXTRADATA_GAIN_OFFSET, OPUS_EXTRADATA_SIZE, OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT,
    OPUS_MAX_VORBIS_CHANNELS,
};
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::ABSOLUTE_MAX_CHANNELS;
use media_base_s1::sample_format::SampleFormat;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s10::audio_discard_helper::{AudioDiscardHelper, TimeInfo};
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferMemoryPool, AudioBufferSpec};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder::{AudioDecoderType, Decoder};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::audio_decoder::{AudioDecoder, CdmContext, DecodeCb, InitCb, OutputCb};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use std::rc::Rc;
use std::sync::Arc;

/// `OPUS_OK`, the success status of libopus. It is not in the source tree, so
/// this value is the libopus one, and it is not compared with a header.
pub const OPUS_OK: i32 = 0;

/// `kMaxOpusOutputPacketSizeSamples`: the frames of the output buffer of one
/// packet, 6 frames of 960 samples.
const MAX_OPUS_OUTPUT_PACKET_SIZE_SAMPLES: i32 = 960 * 6;

/// The calls of one libopus multistream decoder that the decoder makes. Each
/// `ctl` returns the libopus status, `OPUS_OK` on success.
pub trait OpusMultistream {
    /// `opus_multistream_decoder_ctl(decoder, OPUS_SET_GAIN(gain_db))`.
    fn set_gain(&mut self, gain_db: i32) -> i32;
    /// `OPUS_SET_PHASE_INVERSION_DISABLED(disabled)`.
    fn set_phase_inversion_disabled(&mut self, disabled: bool) -> i32;
    /// `OPUS_RESET_STATE`.
    fn reset_state(&mut self) -> i32;
    /// `opus_multistream_decode_float` with `decode_fec` set to 0. Writes
    /// `frames * channels` interleaved samples into `output`, and returns the
    /// number of frames, or a negative libopus status.
    fn decode_float(&mut self, data: &[u8], output: &mut [f32], frame_size: usize) -> i32;
}

/// `opus_multistream_decoder_create`. The library is the libopus wrapper.
pub trait OpusLibrary {
    /// Creates a decoder. On failure the libopus status is returned.
    fn create(
        &self,
        sample_rate: i32,
        channels: i32,
        streams: i32,
        coupled: i32,
        mapping: &[u8],
    ) -> Result<Box<dyn OpusMultistream>, i32>;
}

/// `OpusAudioDecoder::ExecutionMode`.
///
/// The C++ takes a task runner, which it checks only in asynchronous mode.
/// Here the task queue is part of the asynchronous variant, so the
/// synchronous mode needs none.
pub enum ExecutionMode {
    /// Callbacks are posted to this task queue.
    Asynchronous(Rc<TaskQueue>),
    /// Callbacks run where they are called.
    Synchronous,
}

/// `media::OpusAudioDecoder`.
pub struct OpusAudioDecoder {
    mode: ExecutionMode,
    library: Box<dyn OpusLibrary>,
    sample_rate: i32,
    channels: i32,
    channel_layout: ChannelLayout,
    codec_delay: i32,
    should_discard_decoder_delay: bool,
    output_cb: Option<OutputCb>,
    opus_decoder: Option<Box<dyn OpusMultistream>>,
    /// `None` until a sample rate is set, as the helper needs one.
    discard_helper: Option<AudioDiscardHelper>,
    pool: Arc<AudioBufferMemoryPool>,
}

impl OpusAudioDecoder {
    /// `OpusAudioDecoder(task_runner, mode)`.
    pub fn new(mode: ExecutionMode, library: Box<dyn OpusLibrary>) -> Self {
        Self {
            mode,
            library,
            sample_rate: 0,
            channels: 0,
            channel_layout: ChannelLayout::None,
            codec_delay: 0,
            should_discard_decoder_delay: true,
            output_cb: None,
            opus_decoder: None,
            discard_helper: None,
            pool: AudioBufferMemoryPool::new(),
        }
    }

    /// `BindCallbackIfNeeded` for a status callback: posts it, or runs it.
    fn complete(&self, cb: DecodeCb, status: DecoderStatus) {
        match &self.mode {
            ExecutionMode::Asynchronous(task_runner) => {
                task_runner.post(move || cb(status));
            }
            ExecutionMode::Synchronous => cb(status),
        }
    }

    /// `BindCallbackIfNeeded` for the output callback: posts the buffer, or
    /// runs the callback at once.
    fn send_output(&self, output_cb: &OutputCb, buffer: Arc<AudioBuffer>) {
        match &self.mode {
            ExecutionMode::Asynchronous(task_runner) => {
                let output_cb = Rc::clone(output_cb);
                task_runner.post(move || output_cb(buffer));
            }
            ExecutionMode::Synchronous => output_cb(buffer),
        }
    }

    /// `BindCallbackIfNeeded` for a closure: posts it, or runs it at once.
    fn run_closure(&self, closure: Box<dyn FnOnce()>) {
        match &self.mode {
            ExecutionMode::Asynchronous(task_runner) => {
                task_runner.post(closure);
            }
            ExecutionMode::Synchronous => closure(),
        }
    }

    /// `ConfigureDecoder()`. Returns false if the configuration is not
    /// supported.
    ///
    /// The C++ CHECKs that the config is not encrypted. Here that is an
    /// `assert!`, so it panics in the same case.
    fn configure_decoder(&mut self, config: &AudioDecoderConfig) -> bool {
        if config.codec() != AudioCodec::Opus {
            return false;
        }
        if !config.is_valid_config() || config.channels() > ABSOLUTE_MAX_CHANNELS {
            return false;
        }

        assert!(!config.is_encrypted());
        self.opus_decoder = None;

        let Some(extra_data) = parse_opus_extra_data(config.extra_data(), config) else {
            return false;
        };

        if config.codec_delay() < 0 {
            return false;
        }
        // The C++ records a UMA histogram of the codec delay mismatch here.
        // This crate does not record metrics.

        self.sample_rate = OPUS_DEFAULT_SAMPLE_RATE;
        self.channels = config.channels();
        self.channel_layout = config.channel_layout();
        self.codec_delay = i32::from(extra_data.skip_samples);
        self.should_discard_decoder_delay = config.should_discard_decoder_delay();

        let Some(channel_mapping) = build_opus_channel_mapping(self.channels, &extra_data) else {
            return false;
        };

        self.opus_decoder = match self.library.create(
            self.sample_rate,
            self.channels,
            extra_data.num_streams,
            extra_data.num_coupled,
            &channel_mapping,
        ) {
            Ok(decoder) => Some(decoder),
            Err(_status) => return false,
        };
        let Some(decoder) = self.opus_decoder.as_mut() else {
            return false;
        };

        if decoder.set_gain(i32::from(extra_data.gain_db)) != OPUS_OK {
            return false;
        }

        if *config.target_output_channel_layout() == ChannelLayoutConfig::mono() {
            // A failure here is only a warning in the C++, so it is ignored.
            decoder.set_phase_inversion_disabled(true);
        }

        self.reset_timestamp_state();
        true
    }

    /// `ResetTimestampState()`. Creates a fresh discard helper that discards
    /// the codec delay, if the config asks for it.
    fn reset_timestamp_state(&mut self) {
        if self.sample_rate <= 0 {
            self.discard_helper = None;
            return;
        }
        let mut helper = AudioDiscardHelper::new(self.sample_rate, 0, false);
        let initial_discard = if self.should_discard_decoder_delay {
            usize::try_from(self.codec_delay).unwrap_or(0)
        } else {
            0
        };
        helper.reset(initial_discard);
        self.discard_helper = Some(helper);
    }

    /// `DecodeBuffer()`. Returns false if the packet could not be decoded.
    fn decode_buffer(&mut self, input: &DecoderBuffer) -> bool {
        let frame_count = MAX_OPUS_OUTPUT_PACKET_SIZE_SAMPLES;
        let spec = AudioBufferSpec {
            sample_format: SampleFormat::F32,
            channel_layout: self.channel_layout,
            channel_count: self.channels,
            sample_rate: self.sample_rate,
            frame_count,
        };
        let mut output_buffer = AudioBuffer::create_buffer(spec, Some(Arc::clone(&self.pool)));

        let samples_len =
            usize::try_from(frame_count).unwrap_or(0) * usize::try_from(self.channels).unwrap_or(0);
        let mut samples = vec![0.0f32; samples_len];

        // Without a decoder, libopus returns an invalid state, which is a
        // failure.
        let Some(decoder) = self.opus_decoder.as_mut() else {
            return false;
        };
        let frames_decoded = decoder.decode_float(
            input.first(input.size()),
            &mut samples,
            usize::try_from(frame_count).unwrap_or(0),
        );
        if frames_decoded < 0 {
            return false;
        }
        // libopus never decodes more frames than the buffer holds: the C++
        // CHECKs it, and so does this `assert!`.
        assert!(frames_decoded <= frame_count);

        output_buffer.update_interleaved_cast(&samples);
        let trim_frames = frame_count - frames_decoded;
        if trim_frames > 0 {
            output_buffer.trim_end(trim_frames);
        }

        // Without a helper the decoder is not configured, which the decoder
        // above already rules out. This is a failure, as no output is made.
        let Some(helper) = self.discard_helper.as_mut() else {
            return false;
        };
        if !helper.process_buffers(&TimeInfo::from_buffer(input), Some(&mut output_buffer)) {
            // The buffer is discarded, or nothing was decoded. Still a success.
            return true;
        }

        if let Some(output_cb) = self.output_cb.clone() {
            // `output_cb_` is set by `Initialize`. Its type is `Rc` here, which
            // the `OutputCb` signature fixes. The lint does not apply to the
            // single thread that owns the decoder.
            #[allow(clippy::arc_with_non_send_sync)]
            let output = Arc::new(output_buffer);
            self.send_output(&output_cb, output);
        }
        true
    }
}

impl Drop for OpusAudioDecoder {
    /// `~OpusAudioDecoder()`: resets and destroys the libopus decoder.
    fn drop(&mut self) {
        if let Some(decoder) = self.opus_decoder.as_mut() {
            decoder.reset_state();
        }
    }
}

impl Decoder for OpusAudioDecoder {}

impl AudioDecoder for OpusAudioDecoder {
    /// `GetDecoderType()`.
    fn get_decoder_type(&self) -> AudioDecoderType {
        AudioDecoderType::Opus
    }

    /// `Initialize()`. The C++ `CdmContext` and `WaitingCB` are not used.
    fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        _cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        if config.is_encrypted() {
            self.complete(
                init_cb,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
            );
            return;
        }

        self.output_cb = Some(output_cb);
        if !self.configure_decoder(config) {
            self.complete(
                init_cb,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedConfig),
            );
            return;
        }

        self.complete(init_cb, DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    /// `Decode()`.
    fn decode(&mut self, input: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        if input.end_of_stream() {
            self.complete(decode_cb, DecoderStatus::from_code(DecoderStatusCodes::Ok));
            return;
        }

        if input.is_encrypted() {
            self.complete(
                decode_cb,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
            );
            return;
        }

        if input.timestamp() == NO_TIMESTAMP {
            self.complete(
                decode_cb,
                DecoderStatus::from_code(DecoderStatusCodes::Failed),
            );
            return;
        }

        if input.size() == 0 {
            // A buffer with no data only carries discard padding, which the
            // helper handles. Without a helper, the decoder is not configured,
            // and this fails.
            let Some(helper) = self.discard_helper.as_mut() else {
                self.complete(
                    decode_cb,
                    DecoderStatus::from_code(DecoderStatusCodes::Failed),
                );
                return;
            };
            helper.process_buffers(&TimeInfo::from_buffer(&input), None);
            self.complete(decode_cb, DecoderStatus::from_code(DecoderStatusCodes::Ok));
            return;
        }

        let result = self.decode_buffer(&input);
        let status = if result {
            DecoderStatus::from_code(DecoderStatusCodes::Ok)
        } else {
            DecoderStatus::from_code(DecoderStatusCodes::Failed)
        };
        self.complete(decode_cb, status);
    }

    /// `Reset()`. Resets the libopus state and the timestamps, then runs the
    /// closure.
    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        if let Some(decoder) = self.opus_decoder.as_mut() {
            decoder.reset_state();
        }
        self.reset_timestamp_state();
        self.run_closure(closure);
    }
}

// The helpers of the C++ anonymous namespace: `RemapOpusChannelLayout`,
// `ParseOpusExtraData` and `BuildOpusChannelMapping`. The C++
// `OpusMSDecoderDeleter` is the `Drop` of the libopus decoder, which the
// `OpusMultistream` implementation owns.

/// `OpusExtraData`: the fields of the Opus extra data (the OpusHead packet).
#[derive(Debug, PartialEq, Eq)]
struct OpusExtraData {
    channels: i32,
    skip_samples: u16,
    channel_mapping: i32,
    num_streams: i32,
    num_coupled: i32,
    gain_db: i16,
    stream_map: Vec<u8>,
}

/// `base::SpanReader`: reads the fields of the extra data in order, and
/// fails without reading past the end.
struct SpanReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SpanReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// `num_read()`: the number of bytes read or skipped so far.
    fn num_read(&self) -> usize {
        self.pos
    }

    /// `Skip(n)`.
    fn skip(&mut self, count: usize) -> bool {
        self.take(count).is_some()
    }

    /// Takes the next `count` bytes, or `None` if there are fewer.
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(count)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    /// `ReadU8BigEndian`.
    fn read_u8(&mut self) -> Option<u8> {
        self.take(1).and_then(|b| b.first().copied())
    }

    /// `ReadU16LittleEndian`.
    fn read_u16_le(&mut self) -> Option<u16> {
        let bytes: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(u16::from_le_bytes(bytes))
    }

    /// `ReadI16LittleEndian`.
    fn read_i16_le(&mut self) -> Option<i16> {
        let bytes: [u8; 2] = self.take(2)?.try_into().ok()?;
        Some(i16::from_le_bytes(bytes))
    }
}

/// `RemapOpusChannelLayout`: maps the stream order of Opus to the Chromium
/// channel order, for the Vorbis mapping family.
///
/// The C++ CHECKs `num_channels` (at most 8) and the size of
/// `channel_layout`. Here those cases give `None`, and the callers check the
/// same conditions first.
fn remap_opus_channel_layout(
    opus_mapping: &[u8],
    num_channels: usize,
    channel_layout: &mut [u8],
) -> Option<()> {
    if num_channels > usize::from(OPUS_MAX_VORBIS_CHANNELS) {
        return None;
    }
    if num_channels != channel_layout.len() {
        return None;
    }
    let vorbis_layout_offset = get_vorbis_to_chromium_channel_layout_offsets(num_channels)?;
    for (channel, slot) in channel_layout.iter_mut().enumerate() {
        let offset = usize::from(*vorbis_layout_offset.get(channel)?);
        *slot = *opus_mapping.get(offset)?;
    }
    Some(())
}

/// `ParseOpusExtraData`. Returns `None` if the extra data is invalid for the
/// config. The debug log messages of the C++ are not ported.
fn parse_opus_extra_data(data: &[u8], config: &AudioDecoderConfig) -> Option<OpusExtraData> {
    if data.is_empty() && config.channels() <= i32::from(OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT) {
        return Some(OpusExtraData {
            channels: config.channels(),
            // The C++ converts the int codec delay to uint16_t, which wraps.
            skip_samples: config.codec_delay() as u16,
            channel_mapping: 0,
            num_streams: 1,
            num_coupled: if config.channels() > 1 { 1 } else { 0 },
            gain_db: 0,
            stream_map: vec![0, 1],
        });
    }

    if data.len() < usize::from(OPUS_EXTRADATA_SIZE) {
        return None;
    }

    let mut reader = SpanReader::new(data);
    if !reader.skip(usize::from(OPUS_EXTRADATA_CHANNELS_OFFSET)) {
        return None;
    }
    let channels = i32::from(reader.read_u8()?);
    if channels <= 0 || channels > ABSOLUTE_MAX_CHANNELS {
        return None;
    }
    if channels != config.channels() {
        return None;
    }

    // The stream map starts with {0, 1} and is resized to the channel count.
    let mut stream_map = vec![0u8, 1];
    stream_map.resize(usize::try_from(channels).ok()?, 0);

    let skip_samples = reader.read_u16_le()?;
    if !reader.skip(usize::from(OPUS_EXTRADATA_GAIN_OFFSET).checked_sub(reader.num_read())?) {
        return None;
    }
    let gain_db = reader.read_i16_le()?;
    let channel_mapping = i32::from(reader.read_u8()?);

    if channel_mapping == i32::from(OPUS_CHANNEL_MAPPING_FAMILY_DEFAULT) {
        if channels > i32::from(OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT) {
            return None;
        }
        for (index, slot) in stream_map.iter_mut().enumerate() {
            *slot = u8::try_from(index).ok()?;
        }
        return Some(OpusExtraData {
            channels,
            skip_samples,
            channel_mapping,
            num_streams: 1,
            num_coupled: if config.channels() > 1 { 1 } else { 0 },
            gain_db,
            stream_map,
        });
    }

    let num_streams = i32::from(reader.read_u8()?);
    let num_coupled = i32::from(reader.read_u8()?);
    // The C++ logs a warning when the Vorbis mapping counts do not add up to
    // the channel count. The log is not ported.

    for slot in stream_map.iter_mut() {
        *slot = reader.read_u8()?;
    }

    Some(OpusExtraData {
        channels,
        skip_samples,
        channel_mapping,
        num_streams,
        num_coupled,
        gain_db,
        stream_map,
    })
}

/// `BuildOpusChannelMapping`: the channel mapping that libopus takes. `None`
/// if the channel count is not allowed for the mapping family.
fn build_opus_channel_mapping(channels: i32, extra_data: &OpusExtraData) -> Option<Vec<u8>> {
    let count = usize::try_from(channels).ok()?;
    let mut channel_mapping = vec![0u8; count];
    if extra_data.channel_mapping == i32::from(OPUS_CHANNEL_MAPPING_FAMILY_DEFAULT) {
        if channels > i32::from(OPUS_MAX_CHANNELS_WITH_DEFAULT_LAYOUT) {
            return None;
        }
        for (index, slot) in channel_mapping.iter_mut().enumerate() {
            *slot = u8::try_from(index).ok()?;
        }
    } else if extra_data.channel_mapping == i32::from(OPUS_CHANNEL_MAPPING_FAMILY_VORBIS) {
        if channels > i32::from(OPUS_MAX_VORBIS_CHANNELS) {
            return None;
        }
        remap_opus_channel_layout(&extra_data.stream_map, count, &mut channel_mapping)?;
    } else {
        if channels > 255 {
            return None;
        }
        channel_mapping = extra_data.stream_map.clone();
    }
    Some(channel_mapping)
}

#[cfg(test)]
#[allow(clippy::arc_with_non_send_sync)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use std::cell::RefCell;

    fn config(channels: ChannelLayoutConfig, extra: &[u8]) -> AudioDecoderConfig {
        AudioDecoderConfig::new(
            AudioCodec::Opus,
            SampleFormat::F32,
            channels,
            48000,
            extra,
            EncryptionScheme::Unencrypted,
        )
    }

    /// An OpusHead of 19 bytes, as the extra data of a Vorbis or family
    /// mapping.
    fn opus_head(channels: u8, skip: u16, gain: i16, mapping: u8, rest: &[u8]) -> Vec<u8> {
        let mut head = b"OpusHead".to_vec();
        head.push(1);
        head.push(channels);
        head.extend_from_slice(&skip.to_le_bytes());
        head.extend_from_slice(&48000u32.to_le_bytes());
        head.extend_from_slice(&gain.to_le_bytes());
        head.push(mapping);
        head.extend_from_slice(rest);
        head
    }

    #[test]
    fn parse_empty_extra_data_mono_and_stereo() {
        let mono = parse_opus_extra_data(&[], &config(ChannelLayoutConfig::mono(), &[]));
        assert_eq!(
            mono,
            Some(OpusExtraData {
                channels: 1,
                skip_samples: 0,
                channel_mapping: 0,
                num_streams: 1,
                num_coupled: 0,
                gain_db: 0,
                stream_map: vec![0, 1],
            })
        );
        let stereo = parse_opus_extra_data(&[], &config(ChannelLayoutConfig::stereo(), &[]));
        assert_eq!(stereo.map(|e| e.num_coupled), Some(1));
    }

    #[test]
    fn parse_empty_extra_data_with_many_channels_fails() {
        let six = ChannelLayoutConfig::guess(6);
        assert_eq!(parse_opus_extra_data(&[], &config(six, &[])), None);
    }

    #[test]
    fn parse_default_family_header() {
        let head = opus_head(2, 312, -3, 0, &[]);
        let extra = parse_opus_extra_data(&head, &config(ChannelLayoutConfig::stereo(), &head));
        assert_eq!(
            extra,
            Some(OpusExtraData {
                channels: 2,
                skip_samples: 312,
                channel_mapping: 0,
                num_streams: 1,
                num_coupled: 1,
                gain_db: -3,
                stream_map: vec![0, 1],
            })
        );
    }

    #[test]
    fn parse_rejects_short_or_mismatched_header() {
        let head = opus_head(2, 0, 0, 0, &[]);
        let cfg = config(ChannelLayoutConfig::stereo(), &head);
        assert_eq!(parse_opus_extra_data(&head[..18], &cfg), None);

        let mismatch = config(ChannelLayoutConfig::mono(), &head);
        assert_eq!(parse_opus_extra_data(&head, &mismatch), None);
    }

    #[test]
    fn parse_vorbis_family_reads_stream_map() {
        // Six channels: two streams, of which two are coupled, and a stream
        // map of the six channels.
        let rest = [2u8, 4, 0, 1, 2, 3, 4, 5];
        let head = opus_head(6, 0, 0, 1, &rest);
        let cfg = config(ChannelLayoutConfig::guess(6), &head);
        let extra = parse_opus_extra_data(&head, &cfg).expect("valid header");
        assert_eq!(extra.num_streams, 2);
        assert_eq!(extra.num_coupled, 4);
        assert_eq!(extra.stream_map, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn parse_fails_when_stream_map_is_short() {
        let rest = [1u8, 1, 0, 1];
        let head = opus_head(3, 0, 0, 1, &rest);
        let cfg = config(ChannelLayoutConfig::guess(3), &head);
        assert_eq!(parse_opus_extra_data(&head, &cfg), None);
    }

    #[test]
    fn remap_vorbis_layout_for_six_channels() {
        let mut layout = [0u8; 6];
        assert_eq!(
            remap_opus_channel_layout(&[0, 1, 2, 3, 4, 5], 6, &mut layout),
            Some(())
        );
        assert_eq!(layout, [0, 2, 1, 5, 3, 4]);
    }

    #[test]
    fn remap_rejects_wrong_sizes() {
        let mut layout = [0u8; 2];
        assert_eq!(remap_opus_channel_layout(&[0, 1], 3, &mut layout), None);
        let mut nine = [0u8; 9];
        assert_eq!(remap_opus_channel_layout(&[0; 9], 9, &mut nine), None);
    }

    #[test]
    fn build_mapping_per_family() {
        let default = OpusExtraData {
            channels: 2,
            skip_samples: 0,
            channel_mapping: 0,
            num_streams: 1,
            num_coupled: 1,
            gain_db: 0,
            stream_map: vec![0, 1],
        };
        assert_eq!(build_opus_channel_mapping(2, &default), Some(vec![0, 1]));
        assert_eq!(build_opus_channel_mapping(3, &default), None);

        let other = OpusExtraData {
            channel_mapping: 255,
            stream_map: vec![7, 3, 5],
            ..default
        };
        assert_eq!(build_opus_channel_mapping(3, &other), Some(vec![7, 3, 5]));
        assert_eq!(build_opus_channel_mapping(-1, &other), None);
    }

    #[test]
    fn span_reader_does_not_read_past_end() {
        let mut reader = SpanReader::new(&[1, 2, 3]);
        assert!(reader.skip(2));
        assert_eq!(reader.num_read(), 2);
        assert_eq!(reader.read_u16_le(), None);
        assert_eq!(reader.read_u8(), Some(3));
        assert_eq!(reader.read_u8(), None);
    }

    /// A libopus stand-in. It decodes every packet into `frames` frames of
    /// 0.5, and can fail or be configured to fail.
    #[derive(Clone, Default)]
    struct FakeLibrary {
        frames: i32,
        fail_create: bool,
        fail_gain: bool,
        log: Rc<RefCell<Vec<String>>>,
    }

    struct FakeDecoder {
        frames: i32,
        fail_gain: bool,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl OpusMultistream for FakeDecoder {
        fn set_gain(&mut self, gain_db: i32) -> i32 {
            self.log.borrow_mut().push(format!("gain {gain_db}"));
            if self.fail_gain {
                -1
            } else {
                OPUS_OK
            }
        }

        fn set_phase_inversion_disabled(&mut self, disabled: bool) -> i32 {
            self.log.borrow_mut().push(format!("phase {disabled}"));
            OPUS_OK
        }

        fn reset_state(&mut self) -> i32 {
            self.log.borrow_mut().push("reset".to_string());
            OPUS_OK
        }

        fn decode_float(&mut self, _data: &[u8], output: &mut [f32], _frame_size: usize) -> i32 {
            if self.frames < 0 {
                return self.frames;
            }
            for sample in output.iter_mut().take(self.frames as usize * 2) {
                *sample = 0.5;
            }
            self.frames
        }
    }

    impl OpusLibrary for FakeLibrary {
        fn create(
            &self,
            _sample_rate: i32,
            _channels: i32,
            _streams: i32,
            _coupled: i32,
            _mapping: &[u8],
        ) -> Result<Box<dyn OpusMultistream>, i32> {
            if self.fail_create {
                return Err(-1);
            }
            Ok(Box::new(FakeDecoder {
                frames: self.frames,
                fail_gain: self.fail_gain,
                log: Rc::clone(&self.log),
            }))
        }
    }

    fn sync_decoder(library: FakeLibrary) -> OpusAudioDecoder {
        OpusAudioDecoder::new(ExecutionMode::Synchronous, Box::new(library))
    }

    fn stereo_config() -> AudioDecoderConfig {
        config(ChannelLayoutConfig::stereo(), &[])
    }

    fn init(decoder: &mut OpusAudioDecoder, cfg: &AudioDecoderConfig) -> Option<DecoderStatus> {
        let status = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&status);
        decoder.initialize(
            cfg,
            None,
            Box::new(move |s| *seen.borrow_mut() = Some(s)),
            Rc::new(|_buffer| {}),
            Rc::new(|_reason| {}),
        );
        let result = status.borrow_mut().take();
        result
    }

    fn decode_status(
        decoder: &mut OpusAudioDecoder,
        buffer: DecoderBuffer,
    ) -> Option<DecoderStatus> {
        let status = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&status);
        decoder.decode(
            Arc::new(buffer),
            Box::new(move |s| *seen.borrow_mut() = Some(s)),
        );
        let result = status.borrow_mut().take();
        result
    }

    fn is_code(status: &Option<DecoderStatus>, code: DecoderStatusCodes) -> bool {
        status
            .as_ref()
            .is_some_and(|s| *s == DecoderStatus::from_code(code))
    }

    #[test]
    fn decoder_type_is_opus() {
        let decoder = sync_decoder(FakeLibrary::default());
        assert_eq!(decoder.get_decoder_type(), AudioDecoderType::Opus);
    }

    #[test]
    fn initialize_succeeds_and_sets_gain() {
        let library = FakeLibrary::default();
        let log = Rc::clone(&library.log);
        let mut decoder = sync_decoder(library);
        let status = init(&mut decoder, &stereo_config());
        assert!(is_code(&status, DecoderStatusCodes::Ok));
        assert_eq!(log.borrow().first().map(String::as_str), Some("gain 0"));
    }

    #[test]
    fn initialize_fails_for_encrypted_config() {
        let mut cfg = stereo_config();
        cfg.set_is_encrypted(true);
        let mut decoder = sync_decoder(FakeLibrary::default());
        let status = init(&mut decoder, &cfg);
        assert!(is_code(
            &status,
            DecoderStatusCodes::UnsupportedEncryptionMode
        ));
    }

    #[test]
    fn initialize_fails_when_library_cannot_create_decoder() {
        let library = FakeLibrary {
            fail_create: true,
            ..FakeLibrary::default()
        };
        let mut decoder = sync_decoder(library);
        let status = init(&mut decoder, &stereo_config());
        assert!(is_code(&status, DecoderStatusCodes::UnsupportedConfig));
    }

    #[test]
    fn initialize_fails_when_gain_is_rejected() {
        let library = FakeLibrary {
            fail_gain: true,
            ..FakeLibrary::default()
        };
        let mut decoder = sync_decoder(library);
        let status = init(&mut decoder, &stereo_config());
        assert!(is_code(&status, DecoderStatusCodes::UnsupportedConfig));
    }

    #[test]
    fn decode_outputs_trimmed_buffer() {
        let library = FakeLibrary {
            frames: 480,
            ..FakeLibrary::default()
        };
        let mut decoder = sync_decoder(library);
        let outputs: Rc<RefCell<Vec<(i32, TimeDelta)>>> = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&outputs);
        let status = Rc::new(RefCell::new(None));
        let done = Rc::clone(&status);
        decoder.initialize(
            &stereo_config(),
            None,
            Box::new(|_| {}),
            Rc::new(move |buffer: Arc<AudioBuffer>| {
                seen.borrow_mut()
                    .push((buffer.frame_count(), buffer.timestamp()));
            }),
            Rc::new(|_| {}),
        );
        let mut input = DecoderBuffer::copy_from(&[1, 2, 3, 4]);
        input.set_timestamp(TimeDelta::from_millis(10));
        decoder.decode(
            Arc::new(input),
            Box::new(move |s| *done.borrow_mut() = Some(s)),
        );
        assert!(is_code(&status.borrow(), DecoderStatusCodes::Ok));
        assert_eq!(
            outputs.borrow().as_slice(),
            &[(480, TimeDelta::from_millis(10))]
        );
    }

    #[test]
    fn decode_failure_is_reported() {
        let library = FakeLibrary {
            frames: -4,
            ..FakeLibrary::default()
        };
        let mut decoder = sync_decoder(library);
        init(&mut decoder, &stereo_config());
        let mut input = DecoderBuffer::copy_from(&[1]);
        input.set_timestamp(TimeDelta::ZERO);
        let status = decode_status(&mut decoder, input);
        assert!(is_code(&status, DecoderStatusCodes::Failed));
    }

    #[test]
    fn decode_without_timestamp_fails() {
        let mut decoder = sync_decoder(FakeLibrary::default());
        init(&mut decoder, &stereo_config());
        // The default timestamp is zero, as in the C++, so it is set to none.
        let mut input = DecoderBuffer::copy_from(&[1]);
        input.set_timestamp(NO_TIMESTAMP);
        let status = decode_status(&mut decoder, input);
        assert!(is_code(&status, DecoderStatusCodes::Failed));
    }

    #[test]
    fn decode_end_of_stream_is_ok() {
        let mut decoder = sync_decoder(FakeLibrary::default());
        init(&mut decoder, &stereo_config());
        let status = decode_status(&mut decoder, DecoderBuffer::create_eos_buffer(None));
        assert!(is_code(&status, DecoderStatusCodes::Ok));
    }

    #[test]
    fn reset_resets_state_and_runs_closure() {
        let library = FakeLibrary::default();
        let log = Rc::clone(&library.log);
        let mut decoder = sync_decoder(library);
        init(&mut decoder, &stereo_config());
        let ran = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&ran);
        decoder.reset(Box::new(move || *flag.borrow_mut() = true));
        assert!(*ran.borrow());
        assert!(log.borrow().iter().any(|entry| entry == "reset"));
    }
}
