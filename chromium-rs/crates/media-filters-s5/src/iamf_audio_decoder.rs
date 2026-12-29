// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/iamf_audio_decoder.h` and `.cc`.
//!
//! [`IamfAudioDecoder`] decodes IAMF audio streams. It can decode for a target
//! hardware layout, which is taken from the decoder config.
//!
//! The IAMF library (`third_party/iamf_tools`) has no binding in this tree.
//! The calls that the decoder makes to it are the traits [`IamfDecoderInterface`]
//! and [`IamfDecoderFactory`], and the caller supplies an implementation.
//!
//! ## Not ported
//!
//! - The `iamf_tools` library itself. Its enums are represented by
//!   [`OutputLayout`] and [`OutputSampleType`]. The numeric values of these
//!   enums come from the library, which is not in the tree, so they were not
//!   compared with it. [`OutputLayout::as_i32`] returns the Rust numbering that
//!   is used for the histogram values and log messages.
//! - `DVLOG` and `DLOG` messages. Only `MEDIA_LOG` messages are ported.
//! - Tracing and the sequence checker (`DCHECK_CALLED_ON_VALID_SEQUENCE`). The
//!   decoder is used from one thread, as with the other decoders of this crate.
//! - The UMA recording. The C++ code calls `base::UmaHistogram*` directly. The
//!   port sends each histogram sample to an [`IamfMetricsSink`] supplied by the
//!   caller. [`NoMetrics`] drops the samples.
//!
//! ## Tests not ported
//!
//! None. The tests use a fake [`IamfDecoderFactory`] that reports the requested
//! output layout as the selected mix, so they test the decoder logic and not
//! the output of the IAMF library.
//!
//! ## Differences from the C++
//!
//! - The C++ `CHECK` calls are `assert!`s with a `# Panics` note. Caller misuse
//!   (an invalid config, a decode before initialization, a null callback) panics.
//! - A partial frame from the IAMF library (`CHECK_EQ(bytes_written %
//!   bytes_per_frame, 0)` in C++) is an error result here: the decode fails with
//!   `Failed` and the decoder enters the error state.
//! - `AudioBuffer::create_buffer` always returns a buffer, so the C++ null check
//!   after `CreateBuffer` is not needed. A frame count that is not positive
//!   panics in the buffer constructor. The decoder validates the frame size first,
//!   so this cannot happen.
//! - The output callback and the init and decode callbacks are posted to the
//!   [`TaskQueue`] in asynchronous mode, as `BindCallbackIfNeeded` does in C++.
//! - The C++ `Reset()` closure is posted in asynchronous mode and run inline in
//!   synchronous mode.

use std::rc::Rc;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::limits::MAX_CHANNELS;
use media_base_s1::limits::{MAX_SAMPLES_PER_PACKET, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE};
use media_base_s1::sample_format::{sample_format_to_bytes_per_channel, SampleFormat};
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferMemoryPool, AudioBufferSpec};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;
use media_base_s5::decoder::{AudioDecoderType, Decoder};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::audio_decoder::{AudioDecoder, CdmContext, DecodeCb, InitCb, OutputCb};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;

/// `kOutputSampleFormat`: the IAMF library outputs signed 32-bit samples.
pub const OUTPUT_SAMPLE_FORMAT: SampleFormat = SampleFormat::S32;

/// The sample type that the IAMF library outputs, `OutputSampleType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputSampleType {
    /// `kInt32LittleEndian`.
    Int32LittleEndian,
    /// Any other value that the library reports. The number is the value.
    Other(i32),
}

/// The output layout of the IAMF library, `iamf_tools::api::OutputLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputLayout {
    /// `kIAMF_SoundSystemExtension_0_1_0`.
    SoundSystemExtension010,
    /// `kItu2051_SoundSystemA_0_2_0`.
    SoundSystemA020,
    /// `kItu2051_SoundSystemB_0_5_0`.
    SoundSystemB050,
    /// `kItu2051_SoundSystemI_0_7_0`.
    SoundSystemI070,
    /// `kItu2051_SoundSystemD_4_5_0`.
    SoundSystemD450,
    /// `kItu2051_SoundSystemJ_4_7_0`.
    SoundSystemJ470,
    /// `kIAMF_Binaural`.
    Binaural,
    /// Any other value that the library reports. The number is the value.
    Other(i32),
}

impl OutputLayout {
    /// The number of the layout, as `static_cast<int>` gives it in C++. The
    /// numbers of the known layouts are in declaration order, which was not
    /// compared with the library. The last known layout is `Binaural`.
    pub fn as_i32(self) -> i32 {
        match self {
            Self::SoundSystemExtension010 => 0,
            Self::SoundSystemA020 => 1,
            Self::SoundSystemB050 => 2,
            Self::SoundSystemI070 => 3,
            Self::SoundSystemD450 => 4,
            Self::SoundSystemJ470 => 5,
            Self::Binaural => 6,
            Self::Other(value) => value,
        }
    }
}

/// `iamf_tools::api::IamfStatus`: whether the library call succeeded, and its
/// error message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IamfStatus {
    ok: bool,
    /// `error_message`.
    pub error_message: String,
}

impl IamfStatus {
    /// A status that is OK.
    pub fn ok() -> Self {
        Self {
            ok: true,
            error_message: String::new(),
        }
    }

    /// A status that failed with `error_message`.
    pub fn error(error_message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error_message: error_message.into(),
        }
    }

    /// `IamfStatus::ok()`.
    pub fn is_ok(&self) -> bool {
        self.ok
    }
}

/// `iamf_tools::api::RequestedMix`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestedMix {
    /// `output_layout`.
    pub output_layout: OutputLayout,
}

/// `iamf_tools::api::SelectedMix`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedMix {
    /// `output_layout`.
    pub output_layout: OutputLayout,
}

/// `iamf_tools::api::ChannelOrdering`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelOrdering {
    /// `kOrderingForAndroid`.
    OrderingForAndroid,
}

/// `IamfDecoderFactory::Settings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IamfDecoderSettings {
    /// `requested_mix`.
    pub requested_mix: RequestedMix,
    /// `channel_ordering`.
    pub channel_ordering: ChannelOrdering,
}

/// The calls that [`IamfAudioDecoder`] makes to an `IamfDecoderInterface`.
pub trait IamfDecoderInterface {
    /// `Decode(data, size)`.
    fn decode(&mut self, data: &[u8]) -> IamfStatus;
    /// `SignalEndOfDecoding()`.
    fn signal_end_of_decoding(&mut self) -> IamfStatus;
    /// `Reset()`.
    fn reset(&mut self) -> IamfStatus;
    /// `IsTemporalUnitAvailable()`.
    fn is_temporal_unit_available(&mut self) -> bool;
    /// `GetOutputTemporalUnit(data, size, bytes_written)`. On success returns
    /// the number of bytes written to `output`.
    fn get_output_temporal_unit(&mut self, output: &mut [u8]) -> Result<usize, IamfStatus>;
    /// `GetOutputSampleType()`.
    fn get_output_sample_type(&self) -> OutputSampleType;
    /// `GetNumberOfOutputChannels(channels)`.
    fn get_number_of_output_channels(&self) -> Result<i32, IamfStatus>;
    /// `GetSampleRate(sample_rate)`.
    fn get_sample_rate(&self) -> Result<u32, IamfStatus>;
    /// `GetOutputMix(selected_mix)`.
    fn get_output_mix(&self) -> Result<SelectedMix, IamfStatus>;
    /// `GetFrameSize(frame_size)`.
    fn get_frame_size(&self) -> Result<u32, IamfStatus>;
}

/// `IamfDecoderFactory::CreateFromDescriptors`. The IAMF library is supplied
/// through this trait.
pub trait IamfDecoderFactory {
    /// Returns `None` if the decoder cannot be created from `extra_data`.
    fn create_from_descriptors(
        &self,
        settings: &IamfDecoderSettings,
        extra_data: &[u8],
    ) -> Option<Box<dyn IamfDecoderInterface>>;
}

/// A histogram sample that the decoder records (`base::UmaHistogram*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IamfHistogram {
    /// `Media.Audio.Iamf.UsageTime`, the decoded duration of the decoder.
    UsageTime(TimeDelta),
    /// `Media.Audio.Iamf.InitStatus`, the code of an initialization status.
    InitStatus(Option<DecoderStatusCodes>),
    /// `Media.Audio.Iamf.InputChannelCount`.
    InputChannelCount(i32),
    /// `Media.Audio.Iamf.OutputLayout`, an exact linear histogram with
    /// `exclusive_max` buckets.
    OutputLayout {
        /// The layout number.
        value: i32,
        /// The number of buckets.
        exclusive_max: i32,
    },
    /// `Media.Audio.Iamf.MixMode`.
    MixMode(IamfMixMode),
}

impl IamfHistogram {
    /// The name of the histogram in the C++ code.
    pub fn name(&self) -> &'static str {
        match self {
            Self::UsageTime(_) => "Media.Audio.Iamf.UsageTime",
            Self::InitStatus(_) => "Media.Audio.Iamf.InitStatus",
            Self::InputChannelCount(_) => "Media.Audio.Iamf.InputChannelCount",
            Self::OutputLayout { .. } => "Media.Audio.Iamf.OutputLayout",
            Self::MixMode(_) => "Media.Audio.Iamf.MixMode",
        }
    }
}

/// `IamfMixMode`. These values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IamfMixMode {
    /// `kNoMix`.
    NoMix = 0,
    /// `kDownmix`.
    Downmix = 1,
    /// `kUpmix`.
    Upmix = 2,
}

/// Receives the histogram samples of the decoder.
pub trait IamfMetricsSink {
    /// Records one sample.
    fn record(&self, histogram: IamfHistogram);
}

/// A sink that drops the samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoMetrics;

impl IamfMetricsSink for NoMetrics {
    fn record(&self, _histogram: IamfHistogram) {}
}

/// `IamfAudioDecoder::ExecutionMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionMode {
    /// Callbacks are posted to the task queue.
    Asynchronous,
    /// Callbacks run inline.
    Synchronous,
}

/// The states of the decoder, `IamfAudioDecoder::DecoderState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecoderState {
    Uninitialized,
    Normal,
    DecodeFinished,
    Error,
}

/// `ToDecoderStatus(status)`.
fn to_decoder_status(status: &IamfStatus) -> DecoderStatus {
    if status.is_ok() {
        DecoderStatus::from_code(DecoderStatusCodes::Ok)
    } else {
        DecoderStatus::from_code_with_message(
            DecoderStatusCodes::Failed,
            status.error_message.clone(),
        )
    }
}

/// `BindCallbackIfNeeded` for a callback with one argument: posts it to the
/// task queue in asynchronous mode.
fn bind_once<A: 'static>(
    queue: &TaskQueue,
    mode: ExecutionMode,
    callback: Box<dyn FnOnce(A)>,
) -> Box<dyn FnOnce(A)> {
    match mode {
        ExecutionMode::Asynchronous => {
            let queue = queue.clone();
            Box::new(move |arg| {
                let _ = queue.post(move || callback(arg));
            })
        }
        ExecutionMode::Synchronous => callback,
    }
}

/// `ConvertIamfLayout(iamf_layout, media_log)`.
pub fn convert_iamf_layout(
    layout: OutputLayout,
    media_log: Option<&MediaLog>,
) -> ChannelLayoutConfig {
    match layout {
        OutputLayout::SoundSystemExtension010 => {
            ChannelLayoutConfig::from_layout(ChannelLayout::Mono)
        }
        OutputLayout::SoundSystemA020 | OutputLayout::Binaural => ChannelLayoutConfig::stereo(),
        OutputLayout::SoundSystemB050 => ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne),
        OutputLayout::SoundSystemI070 => ChannelLayoutConfig::from_layout(ChannelLayout::SevenOne),
        OutputLayout::SoundSystemD450 => {
            ChannelLayoutConfig::from_layout(ChannelLayout::FiveOneFour)
        }
        OutputLayout::SoundSystemJ470 => {
            ChannelLayoutConfig::from_layout(ChannelLayout::SevenOneFour)
        }
        OutputLayout::Other(_) => {
            if let Some(media_log) = media_log {
                media_log.add_message(
                    MediaLogMessageLevel::Warning,
                    format!("Unsupported IAMF layout: {}", layout.as_i32()),
                );
            }
            ChannelLayoutConfig::from_layout(ChannelLayout::Unsupported)
        }
    }
}

/// `ConvertMediaLayoutToIamfLayout(layout_config, media_log)`.
pub fn convert_media_layout_to_iamf_layout(
    layout_config: &ChannelLayoutConfig,
    media_log: Option<&MediaLog>,
) -> OutputLayout {
    let media_layout = layout_config.channel_layout();
    let channel_count = layout_config.channels();

    match media_layout {
        ChannelLayout::Mono => OutputLayout::SoundSystemExtension010,
        ChannelLayout::Stereo => OutputLayout::SoundSystemA020,
        ChannelLayout::FiveOne => OutputLayout::SoundSystemB050,
        ChannelLayout::SevenOne => OutputLayout::SoundSystemI070,
        ChannelLayout::FiveOneFour => OutputLayout::SoundSystemD450,
        ChannelLayout::SevenOneFour => OutputLayout::SoundSystemJ470,
        ChannelLayout::Discrete if channel_count == 12 => OutputLayout::SoundSystemJ470,
        ChannelLayout::Discrete if channel_count == 10 => OutputLayout::SoundSystemD450,
        _ => {
            if let Some(media_log) = media_log {
                media_log.add_message(
                    MediaLogMessageLevel::Warning,
                    format!(
                        "Unsupported media layout: {} w/ {} channels. Falling back to Stereo.",
                        media_layout as i32, channel_count
                    ),
                );
            }
            OutputLayout::SoundSystemA020
        }
    }
}

/// `IamfAudioDecoder`.
pub struct IamfAudioDecoder {
    task_runner: TaskQueue,
    /// `media_log_`: a clone of the log that was passed in.
    media_log: MediaLog,
    /// `mode_`.
    mode: ExecutionMode,
    factory: Rc<dyn IamfDecoderFactory>,
    metrics: Rc<dyn IamfMetricsSink>,
    /// `output_cb_`.
    output_cb: Option<OutputCb>,
    /// `state_`.
    state: DecoderState,
    /// `iamf_decoder_`.
    iamf_decoder: Option<Box<dyn IamfDecoderInterface>>,
    /// `config_`.
    config: AudioDecoderConfig,
    /// `timestamp_helper_`.
    timestamp_helper: Option<AudioTimestampHelper>,
    /// `pool_`.
    pool: Arc<AudioBufferMemoryPool>,
    /// `output_layout_config_`.
    output_layout_config: ChannelLayoutConfig,
    /// `output_sample_rate_`.
    output_sample_rate: u32,
    /// `frame_size_`.
    frame_size: u32,
    /// `decoded_duration_`.
    decoded_duration: Option<TimeDelta>,
}

impl IamfAudioDecoder {
    /// `IamfAudioDecoder(task_runner, media_log, mode)`.
    ///
    /// # Panics
    ///
    /// Panics if `media_log` is `None` (`CHECK(media_log_)`).
    pub fn new(
        task_runner: TaskQueue,
        media_log: Option<&MediaLog>,
        mode: ExecutionMode,
        factory: Rc<dyn IamfDecoderFactory>,
        metrics: Rc<dyn IamfMetricsSink>,
    ) -> Self {
        let media_log = match MediaLog::clone_safely(media_log) {
            Some(media_log) => media_log,
            None => panic!("IamfAudioDecoder requires a MediaLog"),
        };
        Self {
            task_runner,
            media_log,
            mode,
            factory,
            metrics,
            output_cb: None,
            state: DecoderState::Uninitialized,
            iamf_decoder: None,
            config: AudioDecoderConfig::default(),
            timestamp_helper: None,
            pool: AudioBufferMemoryPool::new(),
            output_layout_config: ChannelLayoutConfig::default(),
            output_sample_rate: 0,
            frame_size: 0,
            decoded_duration: None,
        }
    }

    /// `BindCallbackIfNeeded` for a `DecodeCB` or an `InitCB`.
    fn bind_status(
        &self,
        callback: Box<dyn FnOnce(DecoderStatus)>,
    ) -> Box<dyn FnOnce(DecoderStatus)> {
        bind_once(&self.task_runner, self.mode, callback)
    }

    /// `BindCallbackIfNeeded` for the output callback.
    fn bind_output(&self, output_cb: OutputCb) -> OutputCb {
        match self.mode {
            ExecutionMode::Asynchronous => {
                let queue = self.task_runner.clone();
                Rc::new(move |buffer: Arc<AudioBuffer>| {
                    let output_cb = output_cb.clone();
                    let _ = queue.post(move || output_cb(buffer));
                })
            }
            ExecutionMode::Synchronous => output_cb,
        }
    }

    /// Logs `message` at `level` as `MEDIA_LOG` does.
    fn log(&self, level: MediaLogMessageLevel, message: String) {
        self.media_log.add_message(level, message);
    }

    /// `ConfigureDecoder(config)`.
    ///
    /// # Panics
    ///
    /// Panics if the config is not valid or is encrypted (`CHECK`).
    fn configure_decoder(&mut self, config: &AudioDecoderConfig) -> DecoderStatus {
        assert!(config.is_valid_config(), "config must be valid");
        assert!(
            !config.is_encrypted(),
            "encrypted configs are not supported"
        );

        let target = config.target_output_channel_layout();
        let layout_config = if target.channel_layout() != ChannelLayout::None
            && target.channel_layout() != ChannelLayout::Unsupported
        {
            self.log(
                MediaLogMessageLevel::Debug,
                format!(
                    "Using target HW layouts: {} w/ {} channels.",
                    media_base_s1::channel_layout::channel_layout_to_string(
                        target.channel_layout()
                    ),
                    target.channels()
                ),
            );
            *target
        } else {
            let config_layout = config.channel_layout_config();
            self.log(
                MediaLogMessageLevel::Debug,
                format!(
                    "Using config layouts: {} w/ {} channels.",
                    media_base_s1::channel_layout::channel_layout_to_string(
                        config_layout.channel_layout()
                    ),
                    config_layout.channels()
                ),
            );
            config_layout
        };

        let requested_mix = RequestedMix {
            output_layout: convert_media_layout_to_iamf_layout(
                &layout_config,
                Some(&self.media_log),
            ),
        };
        // The comment in the C++ code says "Android", the order is the one of
        // Windows, which is the order that the output channels are set to.
        let settings = IamfDecoderSettings {
            requested_mix,
            channel_ordering: ChannelOrdering::OrderingForAndroid,
        };

        self.iamf_decoder = self
            .factory
            .create_from_descriptors(&settings, config.extra_data());
        if self.iamf_decoder.is_none() {
            self.log(
                MediaLogMessageLevel::Error,
                "Decoder creation failed.".to_owned(),
            );
            return DecoderStatus::from_code(DecoderStatusCodes::FailedToCreateDecoder);
        }
        DecoderStatus::from_code(DecoderStatusCodes::Ok)
    }

    /// `VerifyStreamParameters()`.
    fn verify_stream_parameters(&mut self) -> bool {
        let Some(decoder) = self.iamf_decoder.as_ref() else {
            return false;
        };

        let sample_type = decoder.get_output_sample_type();
        if let OutputSampleType::Other(value) = sample_type {
            self.log(
                MediaLogMessageLevel::Error,
                format!("IAMF decoder created with unexpected sample type: {value}"),
            );
            return false;
        }

        let Ok(channels) = decoder.get_number_of_output_channels() else {
            self.log(
                MediaLogMessageLevel::Error,
                "Failed to get number of output channels.".to_owned(),
            );
            return false;
        };

        let Ok(sample_rate) = decoder.get_sample_rate() else {
            self.log(
                MediaLogMessageLevel::Error,
                "Failed to get sample rate.".to_owned(),
            );
            return false;
        };
        self.output_sample_rate = sample_rate;

        if sample_rate < MIN_SAMPLE_RATE as u32 || sample_rate > MAX_SAMPLE_RATE as u32 {
            self.log(
                MediaLogMessageLevel::Error,
                format!("Unsupported sample rate: {sample_rate}"),
            );
            return false;
        }

        let Ok(selected_mix) = decoder.get_output_mix() else {
            self.log(
                MediaLogMessageLevel::Error,
                "Failed to get output mix.".to_owned(),
            );
            return false;
        };

        let max_iamf_output_layout = OutputLayout::Binaural.as_i32();
        self.metrics.record(IamfHistogram::OutputLayout {
            value: selected_mix.output_layout.as_i32(),
            exclusive_max: max_iamf_output_layout + 1,
        });

        let mut layout_config =
            convert_iamf_layout(selected_mix.output_layout, Some(&self.media_log));
        if layout_config.channel_layout() == ChannelLayout::Unsupported {
            self.log(
                MediaLogMessageLevel::Error,
                format!(
                    "Unsupported IAMF channel layout: {}",
                    selected_mix.output_layout.as_i32()
                ),
            );
            return false;
        }

        if layout_config.channel_layout() == ChannelLayout::Discrete {
            if channels <= 0 || channels > MAX_CHANNELS {
                self.log(
                    MediaLogMessageLevel::Error,
                    format!("Invalid discrete channel count: {channels}"),
                );
                return false;
            }
            layout_config = ChannelLayoutConfig::new(ChannelLayout::Discrete, channels);
        } else if channels != layout_config.channels() {
            self.log(
                MediaLogMessageLevel::Error,
                format!(
                    "Inconsistent channel count {} for layout {}",
                    channels,
                    media_base_s1::channel_layout::channel_layout_to_string(
                        layout_config.channel_layout()
                    )
                ),
            );
            return false;
        }

        self.output_layout_config = layout_config;

        let Ok(frame_size) = decoder.get_frame_size() else {
            self.log(
                MediaLogMessageLevel::Error,
                "Failed to get frame size.".to_owned(),
            );
            return false;
        };
        self.frame_size = frame_size;

        if frame_size == 0 || frame_size > MAX_SAMPLES_PER_PACKET as u32 {
            self.log(
                MediaLogMessageLevel::Error,
                format!("Invalid frame size: {frame_size}"),
            );
            return false;
        }

        true
    }

    /// `DrainTemporalUnits()`: creates and outputs one buffer for each
    /// temporal unit that the library has.
    // The output buffers are `Arc`s because the `AudioDecoder` trait passes them so.
    // The decoder runs on one thread, so they are never sent to another thread.
    #[allow(clippy::arc_with_non_send_sync)]
    fn drain_temporal_units(&mut self) -> DecoderStatus {
        loop {
            let Some(decoder) = self.iamf_decoder.as_mut() else {
                return DecoderStatus::from_code(DecoderStatusCodes::Failed);
            };
            if !decoder.is_temporal_unit_available() {
                break;
            }

            let spec = AudioBufferSpec {
                sample_format: OUTPUT_SAMPLE_FORMAT,
                channel_layout: self.output_layout_config.channel_layout(),
                channel_count: self.output_layout_config.channels(),
                sample_rate: self.output_sample_rate as i32,
                frame_count: self.frame_size as i32,
            };
            let mut buffer = AudioBuffer::create_buffer(spec, Some(self.pool.clone()));

            let bytes_written =
                match decoder.get_output_temporal_unit(buffer.interleaved_data_mut()) {
                    Ok(bytes_written) => bytes_written,
                    Err(status) => {
                        self.log(
                            MediaLogMessageLevel::Error,
                            format!("GetOutputTemporalUnit failed: {}", status.error_message),
                        );
                        return to_decoder_status(&status);
                    }
                };

            if bytes_written == 0 {
                break;
            }

            let bytes_per_frame = match usize::try_from(
                sample_format_to_bytes_per_channel(buffer.sample_format()) * buffer.channel_count(),
            ) {
                Ok(bytes_per_frame) if bytes_per_frame > 0 => bytes_per_frame,
                _ => return DecoderStatus::from_code(DecoderStatusCodes::Failed),
            };
            // The library does not return partial frames. The C++ code checks
            // this with a CHECK, and here it is an error result.
            if bytes_written % bytes_per_frame != 0 {
                return DecoderStatus::from_code_with_message(
                    DecoderStatusCodes::Failed,
                    "IAMF decoder returned a partial frame",
                );
            }
            let decoded_frames = bytes_written / bytes_per_frame;
            let frame_count = buffer.frame_count() as usize;
            if decoded_frames < frame_count {
                let frames_to_trim = match i32::try_from(frame_count - decoded_frames) {
                    Ok(frames_to_trim) => frames_to_trim,
                    Err(_) => return DecoderStatus::from_code(DecoderStatusCodes::Failed),
                };
                buffer.trim_end(frames_to_trim);
            }

            let timestamp = match self.timestamp_helper.as_ref() {
                Some(helper) => helper.get_timestamp(),
                None => return DecoderStatus::from_code(DecoderStatusCodes::Failed),
            };
            buffer.set_timestamp(timestamp);

            let Ok(decoded_frames_i32) = i32::try_from(decoded_frames) else {
                return DecoderStatus::from_code(DecoderStatusCodes::Failed);
            };
            if let Some(helper) = self.timestamp_helper.as_mut() {
                helper.add_frames(decoded_frames_i32);
            }
            let duration = buffer.duration();
            self.decoded_duration = Some(self.decoded_duration.unwrap_or_default() + duration);

            if let Some(output_cb) = self.output_cb.as_ref() {
                output_cb(Arc::new(buffer));
            }
        }

        DecoderStatus::from_code(DecoderStatusCodes::Ok)
    }

    /// `IamfDecode(buffer)`.
    fn iamf_decode(&mut self, buffer: &DecoderBuffer) -> DecoderStatus {
        if buffer.end_of_stream() {
            let Some(decoder) = self.iamf_decoder.as_mut() else {
                return DecoderStatus::from_code(DecoderStatusCodes::Failed);
            };
            let result = decoder.signal_end_of_decoding();
            if !result.is_ok() {
                self.log(
                    MediaLogMessageLevel::Error,
                    format!(
                        "Failed to signal end of stream to IAMF decoder: {}",
                        result.error_message
                    ),
                );
                return to_decoder_status(&result);
            }
            return self.drain_temporal_units();
        }

        let Some(decoder) = self.iamf_decoder.as_mut() else {
            return DecoderStatus::from_code(DecoderStatusCodes::Failed);
        };
        let result = decoder.decode(buffer.subspan(0, buffer.size()));
        if !result.is_ok() {
            self.log(
                MediaLogMessageLevel::Error,
                format!("Decode failed: {}", result.error_message),
            );
            return to_decoder_status(&result);
        }
        self.drain_temporal_units()
    }

    /// `DecodeBuffer(buffer, decode_cb_bound)`.
    fn decode_buffer(&mut self, buffer: &DecoderBuffer, decode_cb: Box<dyn FnOnce(DecoderStatus)>) {
        let is_eos = buffer.end_of_stream();
        if !is_eos && buffer.timestamp() == NO_TIMESTAMP {
            decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed));
            return;
        }

        if !is_eos && buffer.is_encrypted() {
            self.state = DecoderState::Error;
            decode_cb(DecoderStatus::from_code(
                DecoderStatusCodes::UnsupportedEncryptionMode,
            ));
            return;
        }

        if !is_eos {
            let Some(helper) = self.timestamp_helper.as_mut() else {
                decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed));
                return;
            };
            if helper.base_timestamp().is_none() {
                helper.set_base_timestamp(buffer.timestamp());
            }
        }

        let status = self.iamf_decode(buffer);
        if !status.is_ok() {
            self.state = DecoderState::Error;
            decode_cb(status);
            return;
        }

        if is_eos {
            self.state = DecoderState::DecodeFinished;
        }

        decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }
}

impl AudioDecoder for IamfAudioDecoder {
    /// `Initialize(config, cdm_context, init_cb, output_cb, waiting_cb)`. The
    /// IAMF decoder does not use a CDM or a waiting callback.
    ///
    /// # Panics
    ///
    /// Panics if the config is not valid (`CHECK`).
    fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        _cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        assert!(config.is_valid_config(), "config must be valid");

        let bound_init_cb = self.bind_status(init_cb);

        if config.codec() != AudioCodec::Iamf {
            // `WithData("codec", config.codec())` serializes the codec with
            // `MediaSerializer<AudioCodec>`, which is `GetCodecName`.
            bound_init_cb(DecoderStatus::from_code_with_named_data(
                DecoderStatusCodes::UnsupportedCodec,
                "",
                "codec",
                Value::String(media_base_s2::audio_codecs::get_codec_name(config.codec())),
            ));
            return;
        }

        let metrics = self.metrics.clone();
        let bound_init_cb: Box<dyn FnOnce(DecoderStatus)> =
            Box::new(move |status: DecoderStatus| {
                metrics.record(IamfHistogram::InitStatus(status.code()));
                bound_init_cb(status);
            });

        if config.is_encrypted() {
            bound_init_cb(DecoderStatus::from_code(
                DecoderStatusCodes::UnsupportedEncryptionMode,
            ));
            return;
        }

        if config.extra_data().is_empty() {
            bound_init_cb(DecoderStatus::from_code_with_message(
                DecoderStatusCodes::UnsupportedConfig,
                "IamfAudioDecoder requires extra_data descriptors",
            ));
            return;
        }

        let configure_result = self.configure_decoder(config);
        if !configure_result.is_ok() {
            bound_init_cb(configure_result);
            return;
        }

        if !self.verify_stream_parameters() {
            self.log(
                MediaLogMessageLevel::Error,
                "Stream parameters verification failed.".to_owned(),
            );
            bound_init_cb(DecoderStatus::from_code(
                DecoderStatusCodes::UnsupportedConfig,
            ));
            return;
        }

        let samples_per_second = self.output_sample_rate as i32;
        self.timestamp_helper = Some(AudioTimestampHelper::new(samples_per_second));

        self.config = config.clone();
        self.output_cb = Some(self.bind_output(output_cb));
        self.state = DecoderState::Normal;
        self.metrics
            .record(IamfHistogram::InputChannelCount(config.channels()));

        let output_channels = self.output_layout_config.channels();
        let mix_mode = if config.channels() > output_channels {
            IamfMixMode::Downmix
        } else if config.channels() < output_channels {
            IamfMixMode::Upmix
        } else {
            IamfMixMode::NoMix
        };
        self.metrics.record(IamfHistogram::MixMode(mix_mode));

        bound_init_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    /// `Decode(buffer, decode_cb)`.
    ///
    /// # Panics
    ///
    /// Panics if the decoder is not initialized (`CHECK_NE`).
    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        assert_ne!(
            self.state,
            DecoderState::Uninitialized,
            "Decode() called before Initialize()"
        );
        let decode_cb = self.bind_status(decode_cb);

        match self.state {
            // Not reached: the assertion above rejects this state.
            DecoderState::Uninitialized | DecoderState::Error => {
                decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Failed));
            }
            DecoderState::DecodeFinished => {
                decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
            }
            DecoderState::Normal => self.decode_buffer(&buffer, decode_cb),
        }
    }

    /// `Reset(closure)`.
    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        if let Some(decoder) = self.iamf_decoder.as_mut() {
            let result = decoder.reset();
            if result.is_ok() {
                self.state = DecoderState::Normal;
            } else {
                self.log(
                    MediaLogMessageLevel::Error,
                    format!("Reset failed: {}", result.error_message),
                );
                self.state = DecoderState::Error;
            }
        }

        if let Some(helper) = self.timestamp_helper.as_mut() {
            helper.reset();
        }

        match self.mode {
            ExecutionMode::Asynchronous => {
                let _ = self.task_runner.post(closure);
            }
            ExecutionMode::Synchronous => closure(),
        }
    }

    /// `GetDecoderType()`.
    fn get_decoder_type(&self) -> AudioDecoderType {
        AudioDecoderType::Iamf
    }
}

impl Decoder for IamfAudioDecoder {}

impl Drop for IamfAudioDecoder {
    /// `~IamfAudioDecoder()`: records the decoded duration.
    fn drop(&mut self) {
        if let Some(duration) = self.decoded_duration {
            self.metrics.record(IamfHistogram::UsageTime(duration));
        }
    }
}

#[cfg(test)]
// The `AudioDecoder` trait takes `Arc<DecoderBuffer>`. The tests run on one thread,
// so the buffers are never sent to another thread.
#[allow(clippy::arc_with_non_send_sync)]
mod tests {
    use super::*;
    use media_base_s1::sample_format::SampleFormat as Sf;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::waiting::WaitingReason;
    use std::cell::{Cell, RefCell};

    /// `kIamfExtraData` of the C++ test: the IAMF descriptors.
    const IAMF_EXTRA_DATA: &[u8] = &[
        0xf8, 0x06, 0x69, 0x61, 0x6d, 0x66, 0x00, 0x00, 0x00, 0x14, 0x00, 0x4f, 0x70, 0x75, 0x73,
        0xc0, 0x07, 0xff, 0xfc, 0x01, 0x02, 0x01, 0x38, 0x00, 0x00, 0xbb, 0x80, 0x00, 0x00, 0x00,
        0x08, 0x10, 0x01, 0x00, 0x00, 0x07, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x00, 0x20,
        0x70, 0x07, 0x05, 0x10, 0x41, 0x03, 0x01, 0x65, 0x6e, 0x2d, 0x75, 0x73, 0x00, 0x64, 0x65,
        0x66, 0x61, 0x75, 0x6c, 0x74, 0x5f, 0x6d, 0x69, 0x78, 0x5f, 0x70, 0x72, 0x65, 0x73, 0x65,
        0x6e, 0x74, 0x61, 0x74, 0x69, 0x6f, 0x6e, 0x00, 0x01, 0x01, 0x01, 0x37, 0x2e, 0x31, 0x2e,
        0x34, 0x00, 0x40, 0x00, 0x65, 0x80, 0xf7, 0x02, 0x80, 0x00, 0x00, 0x64, 0x80, 0xf7, 0x02,
        0x80, 0x00, 0x00, 0x01, 0x80, 0x00, 0xec, 0x66, 0xfe, 0x80,
    ];

    /// The fake library. It selects the requested layout, reports the channels
    /// and the frame size of that layout, and gives one temporal unit for each
    /// decoded buffer that has data.
    struct FakeDecoder {
        layout: OutputLayout,
        channels: i32,
        pending_units: usize,
    }

    /// The frame size of the fake library.
    const FAKE_FRAME_SIZE: u32 = 960;

    impl IamfDecoderInterface for FakeDecoder {
        fn decode(&mut self, data: &[u8]) -> IamfStatus {
            if !data.is_empty() {
                self.pending_units += 1;
            }
            IamfStatus::ok()
        }

        fn signal_end_of_decoding(&mut self) -> IamfStatus {
            IamfStatus::ok()
        }

        fn reset(&mut self) -> IamfStatus {
            self.pending_units = 0;
            IamfStatus::ok()
        }

        fn is_temporal_unit_available(&mut self) -> bool {
            self.pending_units > 0
        }

        fn get_output_temporal_unit(&mut self, output: &mut [u8]) -> Result<usize, IamfStatus> {
            self.pending_units -= 1;
            let bytes = FAKE_FRAME_SIZE as usize * self.channels as usize * 4;
            if bytes > output.len() {
                return Err(IamfStatus::error("output too small"));
            }
            output[..bytes].fill(0);
            Ok(bytes)
        }

        fn get_output_sample_type(&self) -> OutputSampleType {
            OutputSampleType::Int32LittleEndian
        }

        fn get_number_of_output_channels(&self) -> Result<i32, IamfStatus> {
            Ok(self.channels)
        }

        fn get_sample_rate(&self) -> Result<u32, IamfStatus> {
            Ok(48000)
        }

        fn get_output_mix(&self) -> Result<SelectedMix, IamfStatus> {
            Ok(SelectedMix {
                output_layout: self.layout,
            })
        }

        fn get_frame_size(&self) -> Result<u32, IamfStatus> {
            Ok(FAKE_FRAME_SIZE)
        }
    }

    /// A factory whose decoders echo the requested layout.
    struct FakeFactory;

    impl IamfDecoderFactory for FakeFactory {
        fn create_from_descriptors(
            &self,
            settings: &IamfDecoderSettings,
            extra_data: &[u8],
        ) -> Option<Box<dyn IamfDecoderInterface>> {
            if extra_data.is_empty() {
                return None;
            }
            let layout = settings.requested_mix.output_layout;
            let channels = convert_iamf_layout(layout, None).channels();
            Some(Box::new(FakeDecoder {
                layout,
                channels,
                pending_units: 0,
            }))
        }
    }

    /// Keeps every histogram sample.
    #[derive(Default)]
    struct RecordingMetrics(RefCell<Vec<IamfHistogram>>);

    impl IamfMetricsSink for RecordingMetrics {
        fn record(&self, histogram: IamfHistogram) {
            self.0.borrow_mut().push(histogram);
        }
    }

    impl RecordingMetrics {
        /// The number of samples of the histogram `name` that equal `sample`.
        fn count(&self, sample: IamfHistogram) -> usize {
            self.0.borrow().iter().filter(|h| **h == sample).count()
        }

        /// The number of samples of the histogram named `name`.
        fn count_name(&self, name: &str) -> usize {
            self.0.borrow().iter().filter(|h| h.name() == name).count()
        }
    }

    struct Fixture {
        queue: TaskQueue,
        /// The root log. The decoder's clone stops working when it is dropped.
        _media_log: MediaLog,
        metrics: Rc<RecordingMetrics>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                _media_log: MediaLog::new(),
                metrics: Rc::new(RecordingMetrics::default()),
            }
        }

        fn decoder(&self, mode: ExecutionMode) -> IamfAudioDecoder {
            IamfAudioDecoder::new(
                self.queue.clone(),
                Some(&self._media_log),
                mode,
                Rc::new(FakeFactory),
                self.metrics.clone(),
            )
        }

        /// `InitializeAndGetStatus(decoder, config)`.
        fn initialize_and_get_status(
            &self,
            decoder: &mut IamfAudioDecoder,
            config: &AudioDecoderConfig,
        ) -> Option<DecoderStatusCodes> {
            let result: Rc<RefCell<Option<DecoderStatus>>> = Rc::default();
            let sink = result.clone();
            let init_cb: InitCb = Box::new(move |status| *sink.borrow_mut() = Some(status));
            let output_cb: OutputCb = Rc::new(|_buffer: Arc<AudioBuffer>| {});
            let waiting_cb: WaitingCb = Rc::new(|_reason: WaitingReason| {});
            decoder.initialize(config, None, init_cb, output_cb, waiting_cb);
            self.queue.run_until_idle();
            let status = result.borrow_mut().take();
            status.and_then(|s| s.code())
        }

        /// `DecodeAndGetStatus(decoder, buffer)`.
        fn decode_and_get_status(
            &self,
            decoder: &mut IamfAudioDecoder,
            buffer: Arc<DecoderBuffer>,
        ) -> Option<DecoderStatusCodes> {
            let result: Rc<RefCell<Option<DecoderStatus>>> = Rc::default();
            let sink = result.clone();
            let decode_cb: DecodeCb = Box::new(move |status| *sink.borrow_mut() = Some(status));
            decoder.decode(buffer, decode_cb);
            self.queue.run_until_idle();
            let status = result.borrow_mut().take();
            status.and_then(|s| s.code())
        }

        /// `InitializeDecoder(config_layout, target_layout)`.
        fn initialize_decoder(
            &self,
            config_layout: ChannelLayoutConfig,
            target_layout: Option<ChannelLayoutConfig>,
        ) -> IamfAudioDecoder {
            let mut decoder = self.decoder(ExecutionMode::Asynchronous);
            let mut config = AudioDecoderConfig::default();
            config.initialize(
                AudioCodec::Iamf,
                Sf::S32,
                config_layout,
                48000,
                IAMF_EXTRA_DATA,
                EncryptionScheme::Unencrypted,
                TimeDelta::default(),
                0,
            );
            if let Some(target_layout) = target_layout {
                config.set_target_output_channel_layout(target_layout);
            }
            assert_eq!(
                self.initialize_and_get_status(&mut decoder, &config),
                Some(DecoderStatusCodes::Ok)
            );
            decoder
        }
    }

    fn eos_buffer() -> Arc<DecoderBuffer> {
        Arc::new(DecoderBuffer::create_eos_buffer(None))
    }

    #[test]
    fn get_decoder_type() {
        let fixture = Fixture::new();
        let decoder = fixture.decoder(ExecutionMode::Asynchronous);
        assert_eq!(decoder.get_decoder_type(), AudioDecoderType::Iamf);
    }

    #[test]
    fn initialize_unsupported_codec() {
        let fixture = Fixture::new();
        let mut decoder = fixture.decoder(ExecutionMode::Asynchronous);
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Opus,
            Sf::S32,
            ChannelLayoutConfig::stereo(),
            48000,
            &[],
            EncryptionScheme::Unencrypted,
            TimeDelta::default(),
            0,
        );
        assert_eq!(
            fixture.initialize_and_get_status(&mut decoder, &config),
            Some(DecoderStatusCodes::UnsupportedCodec)
        );
    }

    #[test]
    fn initialize_unsupported_codec_reports_codec_name() {
        let fixture = Fixture::new();
        let mut decoder = fixture.decoder(ExecutionMode::Asynchronous);
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Opus,
            Sf::S32,
            ChannelLayoutConfig::stereo(),
            48000,
            &[],
            EncryptionScheme::Unencrypted,
            TimeDelta::default(),
            0,
        );
        let result: Rc<RefCell<Option<DecoderStatus>>> = Rc::default();
        let sink = result.clone();
        let init_cb: InitCb = Box::new(move |status| *sink.borrow_mut() = Some(status));
        let output_cb: OutputCb = Rc::new(|_buffer: Arc<AudioBuffer>| {});
        let waiting_cb: WaitingCb = Rc::new(|_reason: WaitingReason| {});
        decoder.initialize(&config, None, init_cb, output_cb, waiting_cb);
        fixture.queue.run_until_idle();
        let status = result.borrow_mut().take().expect("init callback ran");
        // The codec is in the data of the status as its name, as the C++
        // `WithData("codec", codec)` serializes it.
        let debug = format!("{status:?}");
        assert!(debug.contains("opus"), "{debug}");
    }

    #[test]
    fn initialize_encrypted_config() {
        let fixture = Fixture::new();
        let mut decoder = fixture.decoder(ExecutionMode::Asynchronous);
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Iamf,
            Sf::S32,
            ChannelLayoutConfig::stereo(),
            48000,
            &[],
            EncryptionScheme::Cenc,
            TimeDelta::default(),
            0,
        );
        assert_eq!(
            fixture.initialize_and_get_status(&mut decoder, &config),
            Some(DecoderStatusCodes::UnsupportedEncryptionMode)
        );
    }

    #[test]
    fn layout_conversion() {
        // ConvertMediaLayoutToIamfLayout.
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::Mono, 1),
                None
            ),
            OutputLayout::SoundSystemExtension010
        );
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::Stereo, 2),
                None
            ),
            OutputLayout::SoundSystemA020
        );
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::FiveOne, 6),
                None
            ),
            OutputLayout::SoundSystemB050
        );
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::SevenOne, 8),
                None
            ),
            OutputLayout::SoundSystemI070
        );

        // Discrete cases.
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::Discrete, 12),
                None
            ),
            OutputLayout::SoundSystemJ470
        );
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::Discrete, 10),
                None
            ),
            OutputLayout::SoundSystemD450
        );
        // Fallback to stereo.
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::Discrete, 8),
                None
            ),
            OutputLayout::SoundSystemA020
        );

        // ConvertIamfLayout high-channel layout mapping.
        let config_d = convert_iamf_layout(OutputLayout::SoundSystemD450, None);
        assert_eq!(config_d.channel_layout(), ChannelLayout::FiveOneFour);
        assert_eq!(config_d.channels(), 10);

        let config_j = convert_iamf_layout(OutputLayout::SoundSystemJ470, None);
        assert_eq!(config_j.channel_layout(), ChannelLayout::SevenOneFour);
        assert_eq!(config_j.channels(), 12);

        // High channel ConvertMediaLayoutToIamfLayout.
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::FiveOneFour, 10),
                None
            ),
            OutputLayout::SoundSystemD450
        );
        assert_eq!(
            convert_media_layout_to_iamf_layout(
                &ChannelLayoutConfig::new(ChannelLayout::SevenOneFour, 12),
                None
            ),
            OutputLayout::SoundSystemJ470
        );
    }

    #[test]
    fn initialize_with_target_layout() {
        let fixture = Fixture::new();
        let decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::SevenOneFour),
            Some(ChannelLayoutConfig::stereo()),
        );
        assert_eq!(
            decoder.output_layout_config.channel_layout(),
            ChannelLayout::Stereo
        );
    }

    #[test]
    fn initialize_without_target_layout() {
        let fixture = Fixture::new();
        let decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::SevenOneFour),
            None,
        );
        assert_eq!(
            decoder.output_layout_config.channel_layout(),
            ChannelLayout::SevenOneFour
        );
    }

    #[test]
    fn initialize_with_discrete_target_layout() {
        let fixture = Fixture::new();
        let decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::SevenOneFour),
            Some(ChannelLayoutConfig::new(ChannelLayout::Discrete, 12)),
        );
        assert_eq!(
            decoder.output_layout_config.channel_layout(),
            ChannelLayout::SevenOneFour
        );
    }

    #[test]
    fn initialize_with_unsupported_target_layout_fallback() {
        let fixture = Fixture::new();
        let decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::SevenOneFour),
            Some(ChannelLayoutConfig::from_layout(ChannelLayout::Surround)),
        );
        assert_eq!(
            decoder.output_layout_config.channel_layout(),
            ChannelLayout::Stereo
        );
    }

    #[test]
    fn decode_after_finished_returns_ok() {
        let fixture = Fixture::new();
        let mut decoder = fixture.initialize_decoder(ChannelLayoutConfig::stereo(), None);

        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, eos_buffer()),
            Some(DecoderStatusCodes::Ok)
        );

        // The buffer has no timestamp, which is not checked after the end of
        // the stream.
        let data = [1u8, 2, 3];
        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, Arc::new(DecoderBuffer::copy_from(&data))),
            Some(DecoderStatusCodes::Ok)
        );

        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, eos_buffer()),
            Some(DecoderStatusCodes::Ok)
        );
    }

    #[test]
    fn decode_without_timestamp_fails() {
        let fixture = Fixture::new();
        let mut decoder = fixture.initialize_decoder(ChannelLayoutConfig::stereo(), None);
        let data = [1u8, 2, 3];
        let mut buffer = DecoderBuffer::copy_from(&data);
        buffer.set_timestamp(NO_TIMESTAMP);
        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, Arc::new(buffer)),
            Some(DecoderStatusCodes::Failed)
        );
        // The state does not change, so the decoder still accepts the end of
        // the stream.
        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, eos_buffer()),
            Some(DecoderStatusCodes::Ok)
        );
    }

    #[test]
    fn decode_outputs_buffers_to_the_output_callback() {
        let fixture = Fixture::new();
        let mut decoder = fixture.decoder(ExecutionMode::Synchronous);
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Iamf,
            Sf::S32,
            ChannelLayoutConfig::stereo(),
            48000,
            IAMF_EXTRA_DATA,
            EncryptionScheme::Unencrypted,
            TimeDelta::default(),
            0,
        );
        let outputs: Rc<RefCell<Vec<Arc<AudioBuffer>>>> = Rc::default();
        let sink = outputs.clone();
        let output_cb: OutputCb = Rc::new(move |buffer| sink.borrow_mut().push(buffer));
        let waiting_cb: WaitingCb = Rc::new(|_reason: WaitingReason| {});
        let init_status: Rc<Cell<Option<DecoderStatusCodes>>> = Rc::new(Cell::new(None));
        let status_sink = init_status.clone();
        decoder.initialize(
            &config,
            None,
            Box::new(move |status| status_sink.set(status.code())),
            output_cb,
            waiting_cb,
        );
        assert_eq!(init_status.get(), Some(DecoderStatusCodes::Ok));

        let mut data = DecoderBuffer::copy_from(&[1u8, 2, 3]);
        data.set_timestamp(TimeDelta::default());
        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, Arc::new(data)),
            Some(DecoderStatusCodes::Ok)
        );
        let outputs = outputs.borrow();
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].frame_count(), FAKE_FRAME_SIZE as i32);
        assert_eq!(outputs[0].channel_count(), 2);
        assert_eq!(outputs[0].timestamp(), TimeDelta::default());
    }

    #[test]
    fn uma_metrics() {
        let fixture = Fixture::new();
        let dummy_data = [1u8, 2, 3];
        const EXPECTED_DECODES: usize = 13;

        let mut decoder = fixture.initialize_decoder(ChannelLayoutConfig::stereo(), None);

        for _ in 0..EXPECTED_DECODES {
            let mut buffer = DecoderBuffer::copy_from(&dummy_data);
            buffer.set_timestamp(TimeDelta::default());
            let status = fixture.decode_and_get_status(&mut decoder, Arc::new(buffer));
            assert_eq!(status, Some(DecoderStatusCodes::Ok));

            let reset_done = Rc::new(Cell::new(false));
            let flag = reset_done.clone();
            decoder.reset(Box::new(move || flag.set(true)));
            fixture.queue.run_until_idle();
            assert!(reset_done.get());
        }

        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, eos_buffer()),
            Some(DecoderStatusCodes::Ok)
        );

        // Exactly one initialization that succeeded with kOk.
        assert_eq!(
            fixture
                .metrics
                .count(IamfHistogram::InitStatus(Some(DecoderStatusCodes::Ok))),
            1
        );
        assert_eq!(fixture.metrics.count_name("Media.Audio.Iamf.InitStatus"), 1);
        // The input channel count is recorded once, and it is the stereo count.
        assert_eq!(
            fixture.metrics.count(IamfHistogram::InputChannelCount(2)),
            1
        );
        assert_eq!(
            fixture
                .metrics
                .count_name("Media.Audio.Iamf.InputChannelCount"),
            1
        );
        // The IAMF output layout is recorded once.
        assert_eq!(
            fixture.metrics.count(IamfHistogram::OutputLayout {
                value: OutputLayout::SoundSystemA020.as_i32(),
                exclusive_max: OutputLayout::Binaural.as_i32() + 1,
            }),
            1
        );
        // No mixing, because the input and the output are both stereo.
        assert_eq!(
            fixture
                .metrics
                .count(IamfHistogram::MixMode(IamfMixMode::NoMix)),
            1
        );
    }

    #[test]
    fn uma_metrics_downmix() {
        let fixture = Fixture::new();
        // 5.1 input (6 channels), but target layout is stereo (2 channels).
        let _decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne),
            Some(ChannelLayoutConfig::stereo()),
        );
        assert_eq!(
            fixture
                .metrics
                .count(IamfHistogram::MixMode(IamfMixMode::Downmix)),
            1
        );
        assert_eq!(fixture.metrics.count_name("Media.Audio.Iamf.MixMode"), 1);
    }

    #[test]
    fn uma_metrics_upmix() {
        let fixture = Fixture::new();
        // Mono input (1 channel), but target layout is stereo (2 channels).
        let _decoder = fixture.initialize_decoder(
            ChannelLayoutConfig::from_layout(ChannelLayout::Mono),
            Some(ChannelLayoutConfig::stereo()),
        );
        assert_eq!(
            fixture
                .metrics
                .count(IamfHistogram::MixMode(IamfMixMode::Upmix)),
            1
        );
        assert_eq!(fixture.metrics.count_name("Media.Audio.Iamf.MixMode"), 1);
    }

    #[test]
    fn synchronous_mode_runs_callbacks_inline() {
        let fixture = Fixture::new();
        let mut decoder = fixture.decoder(ExecutionMode::Synchronous);
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Iamf,
            Sf::S32,
            ChannelLayoutConfig::stereo(),
            48000,
            IAMF_EXTRA_DATA,
            EncryptionScheme::Unencrypted,
            TimeDelta::default(),
            0,
        );
        // No run_until_idle: the callback must run before initialize returns.
        assert_eq!(
            fixture.initialize_and_get_status(&mut decoder, &config),
            Some(DecoderStatusCodes::Ok)
        );
        assert_eq!(
            fixture.decode_and_get_status(&mut decoder, eos_buffer()),
            Some(DecoderStatusCodes::Ok)
        );
    }
}
