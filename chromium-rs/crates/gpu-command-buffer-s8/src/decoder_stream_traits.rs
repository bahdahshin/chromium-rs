// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decoder_stream_traits.h` and `.cc`.
//!
//! The C++ class is a template with two specializations, one for audio and
//! one for video. Here they are two structs, [`AudioDecoderStreamTraits`] and
//! [`VideoDecoderStreamTraits`]. The static members of the C++ class are
//! associated functions, named `type_name` and `create_eos_output`, and
//! `needs_bitstream_conversion`.
//!
//! The C++ passes raw decoder pointers and binds callbacks to a `WeakPtr` of
//! the traits object. Here the decoder is an `Rc<RefCell<dyn ...>>`, and the
//! initialization callback holds a `Weak` to the decoder and to the
//! statistics. If the traits object is gone, the callback is dropped without
//! running, as the C++ cancels a callback bound to a `WeakPtr`.
//!
//! `base::TimeTicks::Now()` is counted from the first call in the process,
//! since `chromium-base` has no system clock.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s1::channel_layout::ChannelLayoutConfig;
use media_base_s1::sample_format::SampleFormat;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s2::video_transformation::VideoTransformation;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s3::demuxer_stream::DemuxerStream;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::pipeline_status::{EncryptionType, PipelineStatistics, StatisticsCb};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::{self, AudioDecoder, CdmContext};
use media_base_s6::decoder_status::DecoderStatus;
use media_base_s6::media_log::MediaLog;
use media_base_s6::media_log_properties::MediaLogProperty;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{self, VideoDecoder};
use sql_s2::audio_timestamp_validator::AudioTimestampValidator;

/// `PostDecodeAction`: whether a decoded buffer is delivered or dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostDecodeAction {
    Deliver,
    Drop,
}

/// `base::TimeTicks::Now()`, counted from the first call in the process.
fn time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::default() + TimeDelta::from_micros(micros)
}

/// The part of `base::MovingAverage<TimeDelta, TimeDelta>` that this file
/// uses: the mean of the last `window` samples, and their count.
///
/// The sum is kept in microseconds and saturates, as `TimeDelta` arithmetic
/// does. The mean is the sum divided by the count, truncated toward zero.
#[derive(Debug)]
struct MovingAverage {
    window: usize,
    samples: VecDeque<i64>,
    sum: i64,
}

impl MovingAverage {
    fn new(window: usize) -> Self {
        Self {
            window,
            samples: VecDeque::new(),
            sum: 0,
        }
    }

    fn add_sample(&mut self, sample: TimeDelta) {
        let micros = sample.in_micros();
        if self.samples.len() >= self.window {
            if let Some(oldest) = self.samples.pop_front() {
                self.sum = self.sum.saturating_sub(oldest);
            }
        }
        self.samples.push_back(micros);
        self.sum = self.sum.saturating_add(micros);
    }

    /// `MovingWindow::Count`.
    fn count(&self) -> usize {
        self.samples.len()
    }

    /// `MovingWindow::Mean()`. The C++ requires a count above zero, and this
    /// returns zero for an empty window.
    fn mean(&self) -> TimeDelta {
        match i64::try_from(self.samples.len()) {
            Ok(count) if count > 0 => TimeDelta::from_micros(self.sum / count),
            _ => TimeDelta::ZERO,
        }
    }
}

/// Calls `statistics_cb` with a copy of `stats`. The borrow of the statistics
/// is released before the callback runs.
fn run_statistics_cb(stats: &RefCell<PipelineStatistics>, statistics_cb: &StatisticsCb) {
    let snapshot = *stats.borrow();
    (statistics_cb)(&snapshot);
}

/// `DecoderStreamTraits<DemuxerStream::AUDIO>`.
pub struct AudioDecoderStreamTraits {
    /// Validates encoded timestamps against decoded output duration. It is
    /// `None` until the first stream reset or config change, as in C++.
    audio_ts_validator: Option<AudioTimestampValidator>,
    media_log: Option<MediaLog>,
    /// HW layout at the time the pipeline was started.
    initial_hw_layout: ChannelLayoutConfig,
    /// HW sample format at the time the pipeline was started.
    initial_hw_sample_format: SampleFormat,
    stats: Rc<RefCell<PipelineStatistics>>,
    config: AudioDecoderConfig,
}

impl AudioDecoderStreamTraits {
    /// `kDecoderName` of the header.
    pub const DECODER_NAME: MediaLogProperty = MediaLogProperty::AudioDecoderName;
    /// `kIsPlatformDecoder` of the header.
    pub const IS_PLATFORM_DECODER: MediaLogProperty = MediaLogProperty::IsPlatformAudioDecoder;
    /// `kIsDecryptingDemuxerStream` of the header.
    pub const IS_DECRYPTING_DEMUXER_STREAM: MediaLogProperty =
        MediaLogProperty::IsAudioDecryptingDemuxerStream;

    /// The C++ constructor. `MediaLog::CloneSafely` is applied to `media_log`.
    pub fn new(
        media_log: Option<&MediaLog>,
        initial_hw_layout: ChannelLayoutConfig,
        initial_hw_sample_format: SampleFormat,
    ) -> Self {
        Self {
            audio_ts_validator: None,
            media_log: MediaLog::clone_safely(media_log),
            initial_hw_layout,
            initial_hw_sample_format,
            stats: Rc::new(RefCell::new(PipelineStatistics::default())),
            config: AudioDecoderConfig::default(),
        }
    }

    /// `DecoderStreamTraits<AUDIO>::ToString()`.
    pub fn type_name() -> &'static str {
        "audio"
    }

    /// `NeedsBitstreamConversion(decoder)`.
    pub fn needs_bitstream_conversion(decoder: &dyn AudioDecoder) -> bool {
        decoder.needs_bitstream_conversion()
    }

    /// `CreateEOSOutput()`.
    pub fn create_eos_output() -> AudioBuffer {
        AudioBuffer::create_eos_buffer()
    }

    pub fn set_is_platform_decoder(&self, is_platform_decoder: bool) {
        self.stats
            .borrow_mut()
            .audio_pipeline_info
            .is_platform_decoder = is_platform_decoder;
    }

    pub fn set_is_decrypting_demuxer_stream(&self, is_dds: bool) {
        self.stats
            .borrow_mut()
            .audio_pipeline_info
            .has_decrypting_demuxer_stream = is_dds;
    }

    pub fn set_encryption_type(&self, encryption_type: EncryptionType) {
        self.stats.borrow_mut().audio_pipeline_info.encryption_type = encryption_type;
    }

    /// `GetDecoderConfig(stream)`. The demuxer does not know the HW layout,
    /// so the layout and sample format of the pipeline start are set here.
    pub fn get_decoder_config<S>(&self, stream: &mut S) -> AudioDecoderConfig
    where
        S: DemuxerStream<AudioDecoderConfig = AudioDecoderConfig>,
    {
        let mut config = stream.audio_decoder_config();
        config.set_target_output_channel_layout(self.initial_hw_layout);
        config.set_target_output_sample_format(self.initial_hw_sample_format);
        config
    }

    /// `ReportStatistics(statistics_cb, bytes_decoded)`. The C++ `int` is
    /// converted to `uint64_t` the same way, with `as`.
    pub fn report_statistics(&self, statistics_cb: &StatisticsCb, bytes_decoded: i32) {
        self.stats.borrow_mut().audio_bytes_decoded = bytes_decoded as u64;
        run_statistics_cb(&self.stats, statistics_cb);
    }

    /// `InitializeDecoder`. `low_delay` is unused for audio, as in C++.
    ///
    /// The decoder must not call `init_cb` from inside `initialize`: the
    /// decoder type is then not recorded, since the decoder is still borrowed.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_decoder(
        &mut self,
        decoder: &Rc<RefCell<dyn AudioDecoder>>,
        config: &AudioDecoderConfig,
        _low_delay: bool,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: audio_decoder::InitCb,
        output_cb: audio_decoder::OutputCb,
        waiting_cb: WaitingCb,
    ) {
        debug_assert!(config.is_valid_config());
        if self.config.is_valid_config() && !self.config.matches(config) {
            self.on_config_changed(config);
        }
        self.config = config.clone();

        self.stats.borrow_mut().audio_pipeline_info.decoder_type =
            media_base_s5::decoder::AudioDecoderType::Unknown;

        let weak_stats: Weak<RefCell<PipelineStatistics>> = Rc::downgrade(&self.stats);
        let weak_decoder: Weak<RefCell<dyn AudioDecoder>> = Rc::downgrade(decoder);
        let wrapped_init_cb: audio_decoder::InitCb = Box::new(move |result: DecoderStatus| {
            // The C++ WeakPtr-bound callback is cancelled when the traits
            // object is gone, and then `init_cb` never runs.
            let Some(stats) = weak_stats.upgrade() else {
                return;
            };
            if result.is_ok() {
                if let Some(decoder) = weak_decoder.upgrade() {
                    if let Ok(decoder) = decoder.try_borrow() {
                        stats.borrow_mut().audio_pipeline_info.decoder_type =
                            decoder.get_decoder_type();
                    }
                }
            }
            init_cb(result);
        });
        decoder.borrow_mut().initialize(
            config,
            cdm_context,
            wrapped_init_cb,
            output_cb,
            waiting_cb,
        );
    }

    /// `OnStreamReset(stream)`. A new validator builds new timestamp
    /// expectations, since the stream is probably seeked.
    pub fn on_stream_reset<S>(&mut self, stream: &mut S)
    where
        S: DemuxerStream<AudioDecoderConfig = AudioDecoderConfig>,
    {
        let config = stream.audio_decoder_config();
        self.audio_ts_validator = Some(AudioTimestampValidator::new(
            &config,
            self.media_log.as_ref(),
        ));
    }

    /// `OnDecode(buffer)`. The check runs when there is a validator, which is
    /// made by the first stream reset or config change. Before that, there is
    /// no validator, and nothing is checked.
    pub fn on_decode(&mut self, buffer: &DecoderBuffer) {
        if let Some(validator) = self.audio_ts_validator.as_mut() {
            validator.check_for_timestamp_gap(buffer);
        }
    }

    /// `OnDecodeDone(buffer)`. Audio buffers are always delivered.
    pub fn on_decode_done(&mut self, buffer: &AudioBuffer) -> PostDecodeAction {
        if let Some(validator) = self.audio_ts_validator.as_mut() {
            validator.record_output_duration(buffer);
        }
        PostDecodeAction::Deliver
    }

    fn on_config_changed(&mut self, config: &AudioDecoderConfig) {
        // Resets the validator with the latest config, so that timestamps are
        // not matched across config boundaries.
        self.audio_ts_validator = Some(AudioTimestampValidator::new(
            config,
            self.media_log.as_ref(),
        ));
    }

    /// `OnOutputReady(buffer)`. Does nothing for audio, as in C++.
    pub fn on_output_ready(&self, _buffer: &AudioBuffer) {}
}

/// Per-frame data for [`VideoDecoderStreamTraits`]. It is kept from the
/// decode of the packet until its output.
#[derive(Clone, Copy, Debug)]
struct FrameMetadata {
    should_drop: bool,
    duration: TimeDelta,
    decode_begin_time: TimeTicks,
}

/// `DecoderStreamTraits<DemuxerStream::VIDEO>`.
pub struct VideoDecoderStreamTraits {
    last_keyframe_timestamp: TimeDelta,
    keyframe_distance_average: MovingAverage,
    /// Keyed by timestamp. Frames are returned in presentation order.
    frame_metadata: BTreeMap<TimeDelta, FrameMetadata>,
    stats: Rc<RefCell<PipelineStatistics>>,
    transform: VideoTransformation,
}

impl VideoDecoderStreamTraits {
    /// `kDecoderName` of the header.
    pub const DECODER_NAME: MediaLogProperty = MediaLogProperty::VideoDecoderName;
    /// `kIsPlatformDecoder` of the header.
    pub const IS_PLATFORM_DECODER: MediaLogProperty = MediaLogProperty::IsPlatformVideoDecoder;
    /// `kIsDecryptingDemuxerStream` of the header.
    pub const IS_DECRYPTING_DEMUXER_STREAM: MediaLogProperty =
        MediaLogProperty::IsVideoDecryptingDemuxerStream;

    /// The C++ constructor. The media log is not used by the video traits.
    pub fn new(_media_log: &MediaLog) -> Self {
        Self {
            last_keyframe_timestamp: NO_TIMESTAMP,
            // Randomly selected number of samples to keep.
            keyframe_distance_average: MovingAverage::new(16),
            frame_metadata: BTreeMap::new(),
            stats: Rc::new(RefCell::new(PipelineStatistics::default())),
            transform: VideoTransformation::default(),
        }
    }

    /// `DecoderStreamTraits<VIDEO>::ToString()`.
    pub fn type_name() -> &'static str {
        "video"
    }

    /// `NeedsBitstreamConversion(decoder)`.
    pub fn needs_bitstream_conversion(decoder: &dyn VideoDecoder) -> bool {
        decoder.needs_bitstream_conversion()
    }

    /// `CreateEOSOutput()`. `None` only if no end-of-stream frame can be made.
    pub fn create_eos_output() -> Option<Rc<VideoFrame>> {
        VideoFrame::create_eos_frame()
    }

    pub fn set_is_platform_decoder(&self, is_platform_decoder: bool) {
        self.stats
            .borrow_mut()
            .video_pipeline_info
            .is_platform_decoder = is_platform_decoder;
    }

    pub fn set_is_decrypting_demuxer_stream(&self, is_dds: bool) {
        self.stats
            .borrow_mut()
            .video_pipeline_info
            .has_decrypting_demuxer_stream = is_dds;
    }

    pub fn set_encryption_type(&self, encryption_type: EncryptionType) {
        self.stats.borrow_mut().video_pipeline_info.encryption_type = encryption_type;
    }

    /// `GetDecoderConfig(stream)`.
    pub fn get_decoder_config<S>(&self, stream: &mut S) -> VideoDecoderConfig
    where
        S: DemuxerStream<VideoDecoderConfig = VideoDecoderConfig>,
    {
        stream.video_decoder_config()
    }

    /// `ReportStatistics(statistics_cb, bytes_decoded)`. Before there are
    /// enough keyframes, the average keyframe distance is the maximum value.
    pub fn report_statistics(&self, statistics_cb: &StatisticsCb, bytes_decoded: i32) {
        {
            let mut stats = self.stats.borrow_mut();
            stats.video_bytes_decoded = bytes_decoded as u64;
            stats.video_keyframe_distance_average = if self.keyframe_distance_average.count() > 0 {
                self.keyframe_distance_average.mean()
            } else {
                TimeDelta::MAX
            };
        }
        run_statistics_cb(&self.stats, statistics_cb);
    }

    /// `InitializeDecoder`. The decoder must not call `init_cb` from inside
    /// `initialize`: the decoder type is then not recorded.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_decoder(
        &mut self,
        decoder: &Rc<RefCell<dyn VideoDecoder>>,
        config: &VideoDecoderConfig,
        low_delay: bool,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: video_decoder::InitCb,
        output_cb: video_decoder::OutputCb,
        waiting_cb: WaitingCb,
    ) {
        debug_assert!(config.is_valid_config());
        self.stats.borrow_mut().video_pipeline_info.decoder_type =
            media_base_s5::decoder::VideoDecoderType::Unknown;
        self.transform = config.video_transformation();

        let weak_stats: Weak<RefCell<PipelineStatistics>> = Rc::downgrade(&self.stats);
        let weak_decoder: Weak<RefCell<dyn VideoDecoder>> = Rc::downgrade(decoder);
        let wrapped_init_cb: video_decoder::InitCb = Box::new(move |result: DecoderStatus| {
            // As for audio, a callback of a dropped traits object never runs.
            let Some(stats) = weak_stats.upgrade() else {
                return;
            };
            if result.is_ok() {
                if let Some(decoder) = weak_decoder.upgrade() {
                    if let Ok(decoder) = decoder.try_borrow() {
                        stats.borrow_mut().video_pipeline_info.decoder_type =
                            decoder.get_decoder_type();
                    }
                }
            }
            init_cb(result);
        });
        decoder.borrow_mut().initialize(
            config,
            low_delay,
            cdm_context,
            wrapped_init_cb,
            output_cb,
            waiting_cb,
        );
    }

    /// `OnStreamReset(stream)`. Forgets the last keyframe and all frame
    /// metadata, so that a new keyframe distance starts.
    pub fn on_stream_reset<S: DemuxerStream>(&mut self, _stream: &mut S) {
        self.last_keyframe_timestamp = NO_TIMESTAMP;
        self.frame_metadata.clear();
    }

    /// `OnDecode(buffer)`. Records the packet's metadata, and the distance
    /// between keyframes.
    pub fn on_decode(&mut self, buffer: &DecoderBuffer) {
        if buffer.end_of_stream() {
            self.last_keyframe_timestamp = NO_TIMESTAMP;
            return;
        }

        let should_drop = matches!(
            buffer.discard_padding(),
            Some((first, _)) if first == INFINITE_DURATION
        );
        self.frame_metadata.insert(
            buffer.timestamp(),
            FrameMetadata {
                should_drop,
                duration: buffer.duration(),
                decode_begin_time: time_ticks_now(),
            },
        );

        if !buffer.is_key_frame() {
            return;
        }

        let current_frame_timestamp = buffer.timestamp();
        if self.last_keyframe_timestamp == NO_TIMESTAMP {
            self.last_keyframe_timestamp = current_frame_timestamp;
            return;
        }

        let frame_distance = current_frame_timestamp - self.last_keyframe_timestamp;
        self.last_keyframe_timestamp = current_frame_timestamp;

        // After a decoder fallback, the buffers sent to the previous decoder
        // are decoded again. Going back to a keyframe that was already seen is
        // not a keyframe distance.
        if frame_distance <= TimeDelta::ZERO {
            return;
        }

        self.keyframe_distance_average.add_sample(frame_distance);
    }

    /// `OnDecodeDone(buffer)`. Copies the packet's metadata to the frame and
    /// removes the entries before it, since frames come in presentation order.
    pub fn on_decode_done(&mut self, buffer: &mut VideoFrame) -> PostDecodeAction {
        let timestamp = buffer.timestamp();
        let Some(metadata) = self.frame_metadata.get(&timestamp).copied() else {
            // Such a frame was probably erased on an earlier call. It is
            // delivered, and the video algorithm sorts it.
            return PostDecodeAction::Deliver;
        };

        buffer.metadata_mut().decode_begin_time = Some(metadata.decode_begin_time);
        buffer.metadata_mut().decode_end_time = Some(time_ticks_now());

        let action = if metadata.should_drop {
            PostDecodeAction::Drop
        } else {
            PostDecodeAction::Deliver
        };

        // Provides the duration for the first and last frames, which the
        // rendering algorithm needs.
        if metadata.duration != NO_TIMESTAMP {
            buffer.metadata_mut().frame_duration = Some(metadata.duration);
        }

        // Erases the entries up to and including `timestamp`. `split_off`
        // keeps the entries from `timestamp` on, and then `timestamp` itself
        // is removed.
        let mut rest = self.frame_metadata.split_off(&timestamp);
        rest.remove(&timestamp);
        self.frame_metadata = rest;
        action
    }

    /// `OnOutputReady(buffer)`. Sets the transformation if the decoder did not,
    /// and the processing time from the decode begin.
    pub fn on_output_ready(&self, buffer: &mut VideoFrame) {
        if buffer.metadata().transformation.is_none() {
            buffer.metadata_mut().transformation = Some(self.transform);
        }

        let Some(decode_begin_time) = buffer.metadata().decode_begin_time else {
            return;
        };

        // Tags the buffer with the time elapsed since its decode began.
        buffer.metadata_mut().processing_time = Some(time_ticks_now() - decode_begin_time);
    }
}
