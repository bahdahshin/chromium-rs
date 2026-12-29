// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_parameters.h` and `media/base/audio_parameters.cc`.
//!
//! The nested C++ types are top-level here: `AudioParameters::Format` is
//! [`Format`], `AudioParameters::HardwareCapabilities` is
//! [`HardwareCapabilities`], and the `PlatformEffectsMask` values are the
//! constants of this module.
//!
//! The shared-memory buffer structs keep their parameters. The audio bytes
//! that follow them in memory are not part of the Rust structs.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use chromium_base::time::TimeDelta;

use crate::audio_bus::AudioBus;
use crate::audio_glitch_info::AudioGlitchInfo;
use crate::audio_latency::AudioLatencyType;
use crate::audio_point::{points_to_string, Point};
use crate::channel_layout::{channel_layout_to_channel_count, ChannelLayout, ChannelLayoutConfig};
use crate::limits;
use crate::sample_format::{sample_format_to_bytes_per_channel, SampleFormat};

/// `kParametersAlignment`.
pub const PARAMETERS_ALIGNMENT: usize = 16;

/// `AudioInputBufferParameters`: the parameters of one input buffer in shared
/// memory. The voice isolation effort is `None` when absent. The C++ struct
/// has `NaN` there, and it is read through `AudioProcessingMetadata`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C, align(16))]
pub struct AudioInputBufferParameters {
    pub volume: f64,
    /// `base::TimeTicks` in microseconds.
    pub capture_time_us: i64,
    /// `base::TimeDelta` in microseconds.
    pub glitch_duration_us: i64,
    pub glitch_count: u32,
    pub size: u32,
    pub id: u32,
    pub has_unread_data: u32,
    /// Voice isolation effort in [0.0, 1.0]. Values outside this range
    /// (including non-finite values) are treated as absent.
    pub voice_isolation_effort: f64,
}

/// `AudioOutputBufferParameters`: the parameters of one output buffer in
/// shared memory. The cumulative glitch fields are atomic, since the audio
/// service accumulates them.
#[derive(Debug, Default)]
#[repr(C, align(16))]
pub struct AudioOutputBufferParameters {
    pub delay_us: i64,
    /// `base::TimeTicks` in microseconds.
    pub delay_timestamp_us: i64,
    /// `base::TimeDelta` in microseconds, accumulated atomically.
    pub cumulative_glitch_duration_us: AtomicI64,
    /// Accumulated atomically.
    pub cumulative_glitch_count: AtomicU64,
    pub bitstream_data_size: u32,
    pub bitstream_frames: u32,
}

/// `AudioOutputBufferParametersHelper`: the glitches seen by the previous call.
#[derive(Debug, Default)]
pub struct AudioOutputBufferParametersHelper {
    previous_glitch_duration: TimeDelta,
    previous_glitch_count: u64,
}

impl AudioOutputBufferParametersHelper {
    /// `GetGlitchIncrementSinceLastCall`: the glitches since the last call.
    pub fn get_glitch_increment_since_last_call(
        &mut self,
        params: &mut AudioOutputBufferParameters,
    ) -> AudioGlitchInfo {
        let current_glitch_duration =
            TimeDelta::from_micros(params.cumulative_glitch_duration_us.load(Ordering::Relaxed));
        let current_glitch_count = params.cumulative_glitch_count.load(Ordering::Relaxed);
        debug_assert!(current_glitch_duration >= self.previous_glitch_duration);
        debug_assert!(current_glitch_count >= self.previous_glitch_count);
        let glitch_info = AudioGlitchInfo {
            duration: current_glitch_duration - self.previous_glitch_duration,
            count: u32::try_from(current_glitch_count.wrapping_sub(self.previous_glitch_count))
                .unwrap_or(u32::MAX),
        };
        self.previous_glitch_duration = current_glitch_duration;
        self.previous_glitch_count = current_glitch_count;
        glitch_info
    }

    /// `AddGlitchIncrementToBuffer`: adds `glitch_info` to the cumulative
    /// glitches of `params`.
    pub fn add_glitch_increment_to_buffer(
        params: &mut AudioOutputBufferParameters,
        glitch_info: AudioGlitchInfo,
    ) {
        params
            .cumulative_glitch_duration_us
            .fetch_add(glitch_info.duration.in_micros(), Ordering::Relaxed);
        params
            .cumulative_glitch_count
            .fetch_add(u64::from(glitch_info.count), Ordering::Relaxed);
    }
}

const _: () = assert!(std::mem::align_of::<AudioInputBufferParameters>() == PARAMETERS_ALIGNMENT);
const _: () =
    assert!(std::mem::size_of::<AudioInputBufferParameters>().is_multiple_of(PARAMETERS_ALIGNMENT));
const _: () = assert!(std::mem::align_of::<AudioOutputBufferParameters>() == PARAMETERS_ALIGNMENT);
const _: () = assert!(
    std::mem::size_of::<AudioOutputBufferParameters>().is_multiple_of(PARAMETERS_ALIGNMENT)
);

/// `AudioRendererAlgorithmParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioRendererAlgorithmParameters {
    /// The maximum size for the audio buffer.
    pub max_capacity: TimeDelta,
    /// The minimum size for the audio buffer.
    pub starting_capacity: TimeDelta,
    /// The minimum size for the audio buffer for encrypted streams. It is
    /// larger than `max_capacity`, as encrypted playback is always slower.
    pub starting_capacity_for_encrypted: TimeDelta,
}

/// `AudioParameters::Format`: the stream format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Format {
    /// Creates a fake AudioOutputStream object.
    Fake = 0x000,
    /// PCM is 'raw' amplitude samples.
    PcmLinear = 0x001,
    /// Linear PCM, low latency requested.
    PcmLowLatency = 0x002,
    /// Compressed AC3 bitstream.
    BitstreamAc3 = 0x004,
    /// Compressed E-AC3 bitstream.
    BitstreamEac3 = 0x008,
    /// Compressed DTS bitstream.
    BitstreamDts = 0x010,
    /// Compressed DTS-HD bitstream.
    BitstreamDtsHd = 0x020,
    /// Compressed DTSX Profile 2 bitstream.
    BitstreamDtsxP2 = 0x040,
    /// Compressed IEC61937 bitstream.
    BitstreamIec61937 = 0x080,
    /// Compressed DTS-HD Master Audio bitstream.
    BitstreamDtsHdMa = 0x100,
}

/// `AudioParameters::AUDIO_FORMAT_LAST`.
pub const AUDIO_FORMAT_LAST: Format = Format::BitstreamDtsHdMa;

/// `AudioParameters::kTelephoneSampleRate`.
pub const TELEPHONE_SAMPLE_RATE: i32 = 8000;
/// `AudioParameters::kAudioCDSampleRate`: 2x2x3x3x5x5x7x7.
pub const AUDIO_CD_SAMPLE_RATE: i32 = 44100;
/// `AudioParameters::kMaxFramesPerCompressedAudioBuffer`: the most PCM frames
/// that one compressed frame (MP3, AAC, AC-3) decodes to.
pub const MAX_FRAMES_PER_COMPRESSED_AUDIO_BUFFER: i32 = 4096;

// `AudioParameters::PlatformEffectsMask`. EffectsMaskToString must be kept in
// step with these.
pub const NO_EFFECTS: i32 = 0x0;
pub const ECHO_CANCELLER: i32 = 1 << 0;
/// Enables ducking if the OS supports it.
pub const DUCKING: i32 = 1 << 1;
// KEYBOARD_MIC used to hold 1 << 2, but has been deprecated.
pub const HOTWORD: i32 = 1 << 3;
pub const NOISE_SUPPRESSION: i32 = 1 << 4;
pub const AUTOMATIC_GAIN_CONTROL: i32 = 1 << 5;
// EXPERIMENTAL_ECHO_CANCELLER used to hold 1 << 6, but has been deprecated.
pub const MULTIZONE: i32 = 1 << 7;
pub const AUDIO_PREFETCH: i32 = 1 << 8;
pub const ALLOW_DSP_ECHO_CANCELLER: i32 = 1 << 9;
pub const ALLOW_DSP_NOISE_SUPPRESSION: i32 = 1 << 10;
pub const ALLOW_DSP_AUTOMATIC_GAIN_CONTROL: i32 = 1 << 11;
/// Bits 12 to 15 hold the "usage" of an audio stream.
pub const FUCHSIA_RENDER_USAGE_SHIFT: i32 = 12;
pub const FUCHSIA_RENDER_USAGE_MASK: i32 = 0xF << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_UNKNOWN: i32 = 0 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_BACKGROUND: i32 = 1 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_MEDIA: i32 = 2 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_INTERRUPTION: i32 = 3 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_SYSTEM_AGENT: i32 = 4 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_COMMUNICATION: i32 = 5 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const FUCHSIA_RENDER_USAGE_ACCESSIBILITY: i32 = 6 << FUCHSIA_RENDER_USAGE_SHIFT;
pub const IGNORE_UI_GAINS: i32 = 1 << 16;
/// Voice isolation is supported for the stream or device, by the system or by
/// software in Chrome.
pub const VOICE_ISOLATION_SUPPORTED: i32 = 1 << 17;
/// Platform voice isolation can be set by the client (ChromeOS). Unset means
/// the platform default.
pub const CLIENT_CONTROLLED_VOICE_ISOLATION: i32 = 1 << 18;
/// Enables or disables platform voice isolation. Only meaningful with
/// `CLIENT_CONTROLLED_VOICE_ISOLATION`.
pub const VOICE_ISOLATION: i32 = 1 << 19;
/// Also called Voice Focus on Windows.
pub const DEEP_NOISE_SUPPRESSION: i32 = 1 << 20;

/// `AudioParameters::HardwareCapabilities`: what the audio hardware supports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HardwareCapabilities {
    /// Minimum buffer size of the hardware. 0 when not known.
    pub min_frames_per_buffer: i32,
    /// Maximum buffer size of the hardware. 0 when not known.
    pub max_frames_per_buffer: i32,
    /// The default buffer size of the device, 0 when not known.
    pub default_frames_per_buffer: i32,
    /// Bitstream formats, OR'ed `Format` values.
    pub bitstream_formats: i32,
    /// The bitstream must be encapsulated in IEC61937.
    pub require_encapsulation: bool,
    /// Requires audio processing offload.
    pub require_audio_offload: bool,
    /// The total channels of the device, clamped to `limits::MAX_CHANNELS`,
    /// or 0 when not reported.
    pub total_channels: i32,
}

impl HardwareCapabilities {
    /// `HardwareCapabilities(min, max, default, require_offload)`.
    pub fn new(
        min_frames_per_buffer: i32,
        max_frames_per_buffer: i32,
        default_frames_per_buffer: i32,
        require_offload: bool,
    ) -> Self {
        Self {
            min_frames_per_buffer,
            max_frames_per_buffer,
            default_frames_per_buffer,
            require_audio_offload: require_offload,
            ..Self::default()
        }
    }

    /// `HardwareCapabilities(min, max)`.
    pub fn from_range(min_frames_per_buffer: i32, max_frames_per_buffer: i32) -> Self {
        Self {
            min_frames_per_buffer,
            max_frames_per_buffer,
            ..Self::default()
        }
    }

    /// `HardwareCapabilities(bitstream_formats, require_encapsulation)`.
    pub fn from_bitstream(bitstream_formats: i32, require_encapsulation: bool) -> Self {
        Self {
            bitstream_formats,
            require_encapsulation,
            ..Self::default()
        }
    }
}

/// `AudioParameters`: the format, layout, rate and buffer size of a stream.
#[derive(Clone, Debug)]
pub struct AudioParameters {
    format: Format,
    channel_layout_config: ChannelLayoutConfig,
    sample_rate: i32,
    frames_per_buffer: i32,
    effects: i32,
    mic_positions: Vec<Point>,
    latency_tag: AudioLatencyType,
    hardware_capabilities: Option<HardwareCapabilities>,
}

impl Default for AudioParameters {
    /// The C++ default constructor: PCM linear, no channels, rate 0 and no
    /// frames.
    fn default() -> Self {
        Self::new(
            Format::PcmLinear,
            ChannelLayoutConfig::from_layout(ChannelLayout::None),
            0,
            0,
        )
    }
}

/// `operator<(const AudioParameters&, const AudioParameters&)`: the format,
/// then the channels, the rate and the frames.
pub fn audio_parameters_less(a: &AudioParameters, b: &AudioParameters) -> bool {
    if a.format() != b.format() {
        return a.format() < b.format();
    }
    if a.channels() != b.channels() {
        return a.channels() < b.channels();
    }
    if a.sample_rate() != b.sample_rate() {
        return a.sample_rate() < b.sample_rate();
    }
    a.frames_per_buffer() < b.frames_per_buffer()
}

/// `FormatToString`.
pub const fn format_to_string(format: Format) -> &'static str {
    match format {
        Format::PcmLinear => "PCM_LINEAR",
        Format::PcmLowLatency => "PCM_LOW_LATENCY",
        Format::BitstreamAc3 => "BITSTREAM_AC3",
        Format::BitstreamEac3 => "BITSTREAM_EAC3",
        Format::BitstreamDts => "BITSTREAM_DTS",
        Format::BitstreamDtsHd => "BITSTREAM_DTS_HD",
        Format::BitstreamDtsxP2 => "BITSTREAM_DTSX_P2",
        Format::BitstreamIec61937 => "BITSTREAM_IEC61937",
        Format::BitstreamDtsHdMa => "BITSTREAM_DTS_HD_MA",
        Format::Fake => "FAKE",
    }
}

/// `FuchsiaRenderUsageToString`. Used by `EffectsMaskToString` on every
/// platform.
fn fuchsia_render_usage_to_string(usage: i32) -> &'static str {
    match usage {
        FUCHSIA_RENDER_USAGE_UNKNOWN => "FUCHSIA_RENDER_USAGE_UNKNOWN",
        FUCHSIA_RENDER_USAGE_BACKGROUND => "FUCHSIA_RENDER_USAGE_BACKGROUND",
        FUCHSIA_RENDER_USAGE_MEDIA => "FUCHSIA_RENDER_USAGE_MEDIA",
        FUCHSIA_RENDER_USAGE_INTERRUPTION => "FUCHSIA_RENDER_USAGE_INTERRUPTION",
        FUCHSIA_RENDER_USAGE_SYSTEM_AGENT => "FUCHSIA_RENDER_USAGE_SYSTEM_AGENT",
        FUCHSIA_RENDER_USAGE_COMMUNICATION => "FUCHSIA_RENDER_USAGE_COMMUNICATION",
        FUCHSIA_RENDER_USAGE_ACCESSIBILITY => "FUCHSIA_RENDER_USAGE_ACCESSIBILITY",
        _ => "FUCHSIA_RENDER_USAGE_INVALID",
    }
}

/// `ComputeAudioInputBufferSizeChecked` for the given channels and frames:
/// `None` when the size does not fit a `u32`.
fn compute_audio_input_buffer_size_checked_for(
    channels: i32,
    frames: i32,
    shared_memory_count: u32,
) -> Option<u32> {
    let bus_size = u32::try_from(AudioBus::calculate_memory_size(channels, frames)).ok()?;
    let per_buffer = bus_size
        .checked_add(u32::try_from(std::mem::size_of::<AudioInputBufferParameters>()).ok()?)?;
    per_buffer.checked_mul(shared_memory_count)
}

/// `ComputeAudioInputBufferSizeChecked`.
pub fn compute_audio_input_buffer_size_checked(
    parameters: &AudioParameters,
    audio_bus_count: u32,
) -> Option<u32> {
    compute_audio_input_buffer_size_checked_for(
        parameters.channels(),
        parameters.frames_per_buffer(),
        audio_bus_count,
    )
}

/// `ComputeAudioInputBufferSize`.
///
/// # Panics
///
/// Panics when the size does not fit a `u32`, as the C++ `ValueOrDie` does.
pub fn compute_audio_input_buffer_size(parameters: &AudioParameters, audio_bus_count: u32) -> u32 {
    compute_audio_input_buffer_size_checked(parameters, audio_bus_count)
        .unwrap_or_else(|| panic!("audio input buffer size overflows"))
}

/// `ComputeAudioInputBufferSize(channels, frames, count)`.
///
/// # Panics
///
/// Panics when the size does not fit a `u32`.
pub fn compute_audio_input_buffer_size_for(
    channels: i32,
    frames: i32,
    shared_memory_count: u32,
) -> u32 {
    compute_audio_input_buffer_size_checked_for(channels, frames, shared_memory_count)
        .unwrap_or_else(|| panic!("audio input buffer size overflows"))
}

/// `ComputeAudioOutputBufferSizeChecked` for the given channels and frames.
fn compute_audio_output_buffer_size_checked_for(channels: i32, frames: i32) -> Option<u32> {
    let bus_size = u32::try_from(AudioBus::calculate_memory_size(channels, frames)).ok()?;
    bus_size.checked_add(u32::try_from(std::mem::size_of::<AudioOutputBufferParameters>()).ok()?)
}

/// `ComputeAudioOutputBufferSizeChecked`.
pub fn compute_audio_output_buffer_size_checked(parameters: &AudioParameters) -> Option<u32> {
    compute_audio_output_buffer_size_checked_for(
        parameters.channels(),
        parameters.frames_per_buffer(),
    )
}

/// `ComputeAudioOutputBufferSize(params)`.
///
/// # Panics
///
/// Panics when the size does not fit a `u32`.
pub fn compute_audio_output_buffer_size(parameters: &AudioParameters) -> u32 {
    compute_audio_output_buffer_size_for(parameters.channels(), parameters.frames_per_buffer())
}

/// `ComputeAudioOutputBufferSize(channels, frames)`.
///
/// # Panics
///
/// Panics when the size does not fit a `u32`.
pub fn compute_audio_output_buffer_size_for(channels: i32, frames: i32) -> u32 {
    let Some(size) = compute_audio_output_buffer_size_checked_for(channels, frames) else {
        panic!("audio output buffer size overflows");
    };
    size
}

impl AudioParameters {
    /// `AudioParameters::EffectsMaskToString`: the names of the bits of
    /// `mask`, joined by ` | `, or `NONE` for no bits.
    pub fn effects_mask_to_string(mask: i32) -> String {
        if mask == NO_EFFECTS {
            return "NONE".to_owned();
        }
        let mut effects: Vec<&str> = Vec::new();
        if mask & ECHO_CANCELLER != 0 {
            effects.push("ECHO_CANCELLER");
        }
        if mask & DUCKING != 0 {
            effects.push("DUCKING");
        }
        if mask & HOTWORD != 0 {
            effects.push("HOTWORD");
        }
        if mask & NOISE_SUPPRESSION != 0 {
            effects.push("NOISE_SUPPRESSION");
        }
        if mask & AUTOMATIC_GAIN_CONTROL != 0 {
            effects.push("AUTOMATIC_GAIN_CONTROL");
        }
        if mask & MULTIZONE != 0 {
            effects.push("MULTIZONE");
        }
        if mask & AUDIO_PREFETCH != 0 {
            effects.push("AUDIO_PREFETCH");
        }
        if mask & ALLOW_DSP_ECHO_CANCELLER != 0 {
            effects.push("ALLOW_DSP_ECHO_CANCELLER");
        }
        if mask & ALLOW_DSP_NOISE_SUPPRESSION != 0 {
            effects.push("ALLOW_DSP_NOISE_SUPPRESSION");
        }
        if mask & ALLOW_DSP_AUTOMATIC_GAIN_CONTROL != 0 {
            effects.push("ALLOW_DSP_AUTOMATIC_GAIN_CONTROL");
        }
        let fuchsia_usage = mask & FUCHSIA_RENDER_USAGE_MASK;
        if fuchsia_usage != 0 {
            effects.push(fuchsia_render_usage_to_string(fuchsia_usage));
        }
        if mask & IGNORE_UI_GAINS != 0 {
            effects.push("IGNORE_UI_GAINS");
        }
        if mask & VOICE_ISOLATION_SUPPORTED != 0 {
            effects.push("VOICE_ISOLATION_SUPPORTED");
        }
        if mask & CLIENT_CONTROLLED_VOICE_ISOLATION != 0 {
            effects.push("CLIENT_CONTROLLED_VOICE_ISOLATION");
        }
        if mask & VOICE_ISOLATION != 0 {
            effects.push("VOICE_ISOLATION");
        }
        if mask & DEEP_NOISE_SUPPRESSION != 0 {
            effects.push("WINDOWS_DEEP_NOISE_SUPPRESSION");
        }
        effects.join(" | ")
    }

    /// `AudioParameters(format, config, sample_rate, frames_per_buffer)`.
    ///
    /// # Panics
    ///
    /// Panics when `channel_layout_config` is not valid, as the
    /// [`ChannelLayoutConfig`] constructors do.
    pub fn new(
        format: Format,
        channel_layout_config: ChannelLayoutConfig,
        sample_rate: i32,
        frames_per_buffer: i32,
    ) -> Self {
        let mut params = Self {
            format,
            channel_layout_config,
            sample_rate,
            frames_per_buffer,
            effects: NO_EFFECTS,
            mic_positions: Vec::new(),
            latency_tag: AudioLatencyType::Unknown,
            hardware_capabilities: None,
        };
        params.reset(
            format,
            channel_layout_config,
            sample_rate,
            frames_per_buffer,
        );
        params
    }

    /// `AudioParameters(format, config, sample_rate, frames_per_buffer,
    /// hardware_capabilities)`.
    pub fn new_with_hardware_capabilities(
        format: Format,
        channel_layout_config: ChannelLayoutConfig,
        sample_rate: i32,
        frames_per_buffer: i32,
        hardware_capabilities: HardwareCapabilities,
    ) -> Self {
        let mut params = Self::new(
            format,
            channel_layout_config,
            sample_rate,
            frames_per_buffer,
        );
        params.hardware_capabilities = Some(hardware_capabilities);
        params
    }

    /// `Reset`: sets everything except the hardware capabilities and the
    /// latency tag.
    pub fn reset(
        &mut self,
        format: Format,
        channel_layout_config: ChannelLayoutConfig,
        sample_rate: i32,
        frames_per_buffer: i32,
    ) {
        self.format = format;
        self.channel_layout_config = channel_layout_config;
        self.sample_rate = sample_rate;
        self.frames_per_buffer = frames_per_buffer;
        self.effects = NO_EFFECTS;
        self.mic_positions.clear();
    }

    /// `IsValid`: whether every value is in the range the limits give.
    pub fn is_valid(&self) -> bool {
        let max_samples = limits::MAX_SAMPLES_PER_PACKET;
        let hardware_ok = match &self.hardware_capabilities {
            None => true,
            Some(hw) => {
                hw.min_frames_per_buffer >= 0
                    && hw.min_frames_per_buffer <= max_samples
                    && hw.max_frames_per_buffer >= 0
                    && hw.max_frames_per_buffer <= max_samples
                    && hw.max_frames_per_buffer >= hw.min_frames_per_buffer
                    && hw.total_channels >= 0
                    && hw.total_channels <= limits::MAX_CHANNELS
            }
        };
        self.channels() > 0
            && self.channels() <= limits::MAX_CHANNELS
            && self.channel_layout() > ChannelLayout::Unsupported
            && self.sample_rate >= limits::MIN_SAMPLE_RATE
            && self.sample_rate <= limits::MAX_SAMPLE_RATE
            && self.frames_per_buffer > 0
            && self.frames_per_buffer <= max_samples
            && hardware_ok
            && (self.channel_layout() == ChannelLayout::Discrete
                || self.channel_layout() == ChannelLayout::FiveOneFourDownmix
                || self.channels() == channel_layout_to_channel_count(self.channel_layout()))
    }

    /// `AsHumanReadableString`: for debugging and test output only. The
    /// channel layout is written as its number, as a C++ stream does.
    pub fn as_human_readable_string(&self) -> String {
        let mut s = String::new();
        // Writing to a `String` cannot fail.
        let _ = write!(
            s,
            "format: {}, channel_layout: {}, channels: {}, sample_rate: {}, frames_per_buffer: {}, effects: {}, mic_positions: {}, latency_tag: {}",
            format_to_string(self.format()),
            self.channel_layout() as i32,
            self.channels(),
            self.sample_rate(),
            self.frames_per_buffer(),
            Self::effects_mask_to_string(self.effects()),
            points_to_string(&self.mic_positions),
            crate::audio_latency::AudioLatency::type_to_string(self.latency_tag()),
        );
        if let Some(hw) = &self.hardware_capabilities {
            let _ = write!(
                s,
                ", hw_capabilities: min_frames_per_buffer: {}, max_frames_per_buffer: {}, bitstream_formats:{}, require_encapsulation:{}, require_audio_offload:{}, total_channels:{}",
                hw.min_frames_per_buffer,
                hw.max_frames_per_buffer,
                hw.bitstream_formats,
                u8::from(hw.require_encapsulation),
                u8::from(hw.require_audio_offload),
                hw.total_channels,
            );
        }
        s
    }

    /// `GetBytesPerBuffer`.
    ///
    /// # Panics
    ///
    /// Panics when the size overflows an `i32`.
    pub fn get_bytes_per_buffer(&self, fmt: SampleFormat) -> i32 {
        self.get_bytes_per_frame(fmt)
            .checked_mul(self.frames_per_buffer)
            .unwrap_or_else(|| panic!("bytes per buffer overflows an int"))
    }

    /// `GetBytesPerFrame`.
    pub fn get_bytes_per_frame(&self, fmt: SampleFormat) -> i32 {
        self.channels() * sample_format_to_bytes_per_channel(fmt)
    }

    /// `GetBufferDuration`: the duration of a buffer, computed in `f32` as the
    /// C++ code does.
    pub fn get_buffer_duration(&self) -> TimeDelta {
        const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
        let micros = (i64::from(self.frames_per_buffer) * MICROSECONDS_PER_SECOND) as f32
            / self.sample_rate as f32;
        TimeDelta::from_micros(micros as i64)
    }

    /// `Equals`: the same format, rate, layout, frames, effects and microphone
    /// positions. The hardware capabilities and latency tag are not compared.
    pub fn equals(&self, other: &AudioParameters) -> bool {
        self.format == other.format()
            && self.sample_rate == other.sample_rate()
            && self.channel_layout() == other.channel_layout()
            && self.channels() == other.channels()
            && self.frames_per_buffer == other.frames_per_buffer()
            && self.effects == other.effects()
            && self.mic_positions == other.mic_positions
    }

    /// `IsBitstreamFormat`: whether the format is a compressed bitstream.
    pub fn is_bitstream_format(&self) -> bool {
        matches!(
            self.format,
            Format::BitstreamAc3
                | Format::BitstreamEac3
                | Format::BitstreamDts
                | Format::BitstreamDtsHd
                | Format::BitstreamDtsxP2
                | Format::BitstreamIec61937
        )
    }

    /// `IsFormatSupportedByHardware`.
    pub fn is_format_supported_by_hardware(&self, format: Format) -> bool {
        self.hardware_capabilities
            .is_some_and(|hw| hw.bitstream_formats & (format as i32) != 0)
    }

    /// `RequireEncapsulation`.
    pub fn require_encapsulation(&self) -> bool {
        self.hardware_capabilities
            .is_some_and(|hw| hw.require_encapsulation)
    }

    /// `RequireOffload`.
    pub fn require_offload(&self) -> bool {
        self.hardware_capabilities
            .is_some_and(|hw| hw.require_audio_offload)
    }

    /// `set_format`.
    pub fn set_format(&mut self, format: Format) {
        self.format = format;
    }

    /// `format`.
    pub fn format(&self) -> Format {
        self.format
    }

    /// `set_channel_layout_config`.
    pub fn set_channel_layout_config(&mut self, config: ChannelLayoutConfig) {
        self.channel_layout_config = config;
    }

    /// `channel_layout_config`.
    pub fn channel_layout_config(&self) -> ChannelLayoutConfig {
        self.channel_layout_config
    }

    /// `channel_layout`.
    pub fn channel_layout(&self) -> ChannelLayout {
        self.channel_layout_config.channel_layout()
    }

    /// `channels`.
    pub fn channels(&self) -> i32 {
        self.channel_layout_config.channels()
    }

    /// `set_sample_rate`.
    pub fn set_sample_rate(&mut self, sample_rate: i32) {
        self.sample_rate = sample_rate;
    }

    /// `sample_rate`.
    pub fn sample_rate(&self) -> i32 {
        self.sample_rate
    }

    /// `set_frames_per_buffer`.
    pub fn set_frames_per_buffer(&mut self, frames_per_buffer: i32) {
        self.frames_per_buffer = frames_per_buffer;
    }

    /// `frames_per_buffer`.
    pub fn frames_per_buffer(&self) -> i32 {
        self.frames_per_buffer
    }

    /// `hardware_capabilities`.
    pub fn hardware_capabilities(&self) -> Option<&HardwareCapabilities> {
        self.hardware_capabilities.as_ref()
    }

    /// `set_hardware_capabilities`.
    pub fn set_hardware_capabilities(
        &mut self,
        hardware_capabilities: Option<HardwareCapabilities>,
    ) {
        self.hardware_capabilities = hardware_capabilities;
    }

    /// `set_effects`.
    pub fn set_effects(&mut self, effects: i32) {
        self.effects = effects;
    }

    /// `effects`.
    pub fn effects(&self) -> i32 {
        self.effects
    }

    /// `set_mic_positions`.
    pub fn set_mic_positions(&mut self, mic_positions: Vec<Point>) {
        self.mic_positions = mic_positions;
    }

    /// `mic_positions`.
    pub fn mic_positions(&self) -> &[Point] {
        &self.mic_positions
    }

    /// `set_latency_tag`.
    pub fn set_latency_tag(&mut self, latency_tag: AudioLatencyType) {
        self.latency_tag = latency_tag;
    }

    /// `latency_tag`.
    pub fn latency_tag(&self) -> AudioLatencyType {
        self.latency_tag
    }

    /// `UnavailableDeviceParams`: a stereo fake stream with 10 ms buffers, which
    /// `WebAudioMediaStreamSource` expects.
    pub fn unavailable_device_params() -> Self {
        Self::new(
            Format::Fake,
            ChannelLayoutConfig::stereo(),
            AUDIO_CD_SAMPLE_RATE,
            AUDIO_CD_SAMPLE_RATE / 100,
        )
    }
}

// The tests are in `audio_parameters_tests.rs`.
#[cfg(test)]
#[path = "audio_parameters_tests.rs"]
mod tests;
