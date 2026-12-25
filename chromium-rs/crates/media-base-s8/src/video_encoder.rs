// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_encoder.h` and `video_encoder.cc`.
//!
//! [`VideoEncoder`] is the trait for video encoders. The C++ class has four
//! pure virtual methods, and `DisablePostedCallbacks`. The C++ `VideoEncoderInfo`
//! is in `media/video/video_encoder_info.h`, which no crate ports yet. It is the
//! associated type [`VideoEncoder::EncoderInfo`].

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use media_base_s2::media_switches::WEB_CODECS_VIDEO_ENCODER_FRAME_DROP;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::bitrate::Bitrate;
use media_base_s4::video_types::{video_chroma_sampling_to_string, VideoChromaSampling};
use media_base_s5::encoder_status::EncoderStatus;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s3::color_space::ColorSpace;

use crate::svc_scalability_mode::{get_scalability_mode_name, SVCScalabilityMode};
use crate::video_decoder::number_of_processors;

/// The output of an encoder: one encoded frame, or part of one.
#[derive(Debug, Default)]
pub struct VideoEncoderOutput {
    pub data: Vec<u8>,
    pub alpha_data: Vec<u8>,
    pub timestamp: TimeDelta,
    pub key_frame: bool,
    pub temporal_id: i32,
    pub color_space: ColorSpace,
    pub encoded_size: Option<Size>,
    pub qp: Option<f64>,
}

/// Options of AVC (H.264) output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvcOptions {
    pub produce_annexb: bool,
}

/// Options of HEVC (H.265) output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HevcOptions {
    pub produce_annexb: bool,
}

/// How much the encoder may delay its output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LatencyMode {
    #[default]
    Realtime,
    Quality,
}

/// What the content of the input is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentHint {
    Camera,
    Screen,
}

/// The name of a content hint, as used in [`Options::to_string_form`].
fn get_content_hint_name(content_hint: ContentHint) -> &'static str {
    match content_hint {
        ContentHint::Camera => "camera",
        ContentHint::Screen => "screen",
    }
}

/// The options of an encoder.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub bitrate: Option<Bitrate>,
    pub framerate: Option<f64>,
    pub frame_size: Size,
    pub keyframe_interval: Option<i32>,
    pub latency_mode: LatencyMode,
    pub scalability_mode: Option<SVCScalabilityMode>,
    pub content_hint: Option<ContentHint>,
    pub subsampling: Option<VideoChromaSampling>,
    pub bit_depth: Option<u8>,
    pub avc: AvcOptions,
    pub hevc: HevcOptions,
    pub manual_reference_buffer_control: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bitrate: None,
            framerate: None,
            frame_size: Size::default(),
            keyframe_interval: Some(10000),
            latency_mode: LatencyMode::Realtime,
            scalability_mode: None,
            content_hint: None,
            subsampling: None,
            bit_depth: None,
            avc: AvcOptions::default(),
            hevc: HevcOptions::default(),
            manual_reference_buffer_control: false,
        }
    }
}

impl Options {
    /// Returns true if `other` differs from this only in the bitrate and the
    /// framerate.
    pub fn only_rates_changed(&self, other: &Options) -> bool {
        let mut without_rate_changes = other.clone();
        without_rate_changes.bitrate = self.bitrate;
        without_rate_changes.framerate = self.framerate;
        *self == without_rate_changes
    }

    /// Describes the options, for logs. The C++ `ToString`.
    pub fn to_string_form(&self) -> String {
        let mut keys: Vec<String> = Vec::new();
        if let Some(bitrate) = &self.bitrate {
            keys.push(format!("bitrate: {}", bitrate.to_string_form()));
        }
        if let Some(framerate) = self.framerate {
            // `%f` prints six decimal places, as the C++ does.
            keys.push(format!("framerate: {framerate:.6}"));
        }
        keys.push(format!("frame_size: {}", self.frame_size));
        if let Some(keyframe_interval) = self.keyframe_interval {
            keys.push(format!("keyframe_interval: {keyframe_interval}"));
        }
        let latency = match self.latency_mode {
            LatencyMode::Quality => "quality",
            LatencyMode::Realtime => "realtime",
        };
        keys.push(format!("latency_mode: {latency}"));
        if let Some(scalability_mode) = self.scalability_mode {
            keys.push(format!(
                "scalability_mode: {}",
                get_scalability_mode_name(scalability_mode)
            ));
        }
        if let Some(content_hint) = self.content_hint {
            keys.push(format!(
                "content_hint: {}",
                get_content_hint_name(content_hint)
            ));
        }
        if let Some(subsampling) = self.subsampling {
            keys.push(format!(
                "subsampling: {}",
                video_chroma_sampling_to_string(subsampling)
            ));
        }
        if let Some(bit_depth) = self.bit_depth {
            keys.push(format!("bit_depth: {bit_depth}"));
        }
        let annexb = self.avc.produce_annexb || self.hevc.produce_annexb;
        keys.push(format!("produce_annexb: {annexb}"));
        keys.join(",  ")
    }
}

/// Options of one call to `encode`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncodeOptions {
    pub key_frame: bool,
    pub quantizer: Option<i32>,
    /// The C++ `absl::InlinedVector<uint8_t, 4>`.
    pub reference_buffers: Vec<u8>,
    pub update_buffer: Option<u8>,
}

impl EncodeOptions {
    /// Options with only the key frame flag set.
    pub fn new(key_frame: bool) -> Self {
        Self {
            key_frame,
            ..Self::default()
        }
    }
}

/// The description of the codec, for example the extra data of AVC.
pub type CodecDescription = Vec<u8>;

/// The callback that gets the encoder info. `I` is the encoder info type.
pub type EncoderInfoCb<I> = Rc<dyn Fn(&I)>;

/// The callback that gets each encoded output.
pub type OutputCb = Rc<dyn Fn(VideoEncoderOutput, Option<CodecDescription>)>;

/// The callback that runs when an operation finishes.
pub type EncoderStatusCb = Box<dyn FnOnce(EncoderStatus)>;

/// An encode request that has not finished yet.
#[derive(Default)]
pub struct PendingEncode {
    pub done_callback: Option<EncoderStatusCb>,
    pub frame: Option<Rc<VideoFrame>>,
    pub options: EncodeOptions,
}

/// The state that every encoder has, the C++ base class of [`VideoEncoder`].
#[derive(Clone, Copy, Debug)]
pub struct VideoEncoderBase {
    post_callbacks: bool,
}

impl Default for VideoEncoderBase {
    fn default() -> Self {
        Self {
            post_callbacks: true,
        }
    }
}

impl VideoEncoderBase {
    /// Creates the base state, with posted callbacks enabled as in C++.
    pub fn new() -> Self {
        Self::default()
    }

    /// Stops the callbacks from being posted to the current loop. The C++
    /// `DisablePostedCallbacks`.
    pub fn disable_posted_callbacks(&mut self) {
        self.post_callbacks = false;
    }

    /// Returns true if callbacks are posted to the current loop.
    pub fn posts_callbacks(&self) -> bool {
        self.post_callbacks
    }

    /// The C++ `BindCallbackToCurrentLoopIfNeeded` for a one-time callback.
    /// If posting is enabled, the callback runs as a task on `queue`, which
    /// stands for the current loop. Otherwise it runs where it is called.
    pub fn bind_once_to_current_loop_if_needed<A: 'static>(
        &self,
        queue: &TaskQueue,
        callback: Box<dyn FnOnce(A)>,
    ) -> Box<dyn FnOnce(A)> {
        if !self.post_callbacks {
            return callback;
        }
        let queue = queue.clone();
        Box::new(move |arg: A| {
            queue.post(move || callback(arg));
        })
    }

    /// The C++ `BindCallbackToCurrentLoopIfNeeded` for a repeating callback.
    /// See [`VideoEncoderBase::bind_once_to_current_loop_if_needed`].
    pub fn bind_repeating_to_current_loop_if_needed<A: 'static>(
        &self,
        queue: &TaskQueue,
        callback: Rc<dyn Fn(A)>,
    ) -> Rc<dyn Fn(A)> {
        if !self.post_callbacks {
            return callback;
        }
        let queue = queue.clone();
        Rc::new(move |arg: A| {
            let callback = Rc::clone(&callback);
            queue.post(move || callback(arg));
        })
    }
}

/// The C++ `VideoEncoder`: the interface of video encoders.
pub trait VideoEncoder {
    /// The C++ `VideoEncoderInfo`, which is not ported in this crate.
    type EncoderInfo;

    /// Returns the base state of the encoder, which holds whether callbacks
    /// are posted.
    fn base(&self) -> &VideoEncoderBase;

    /// Returns the mutable base state of the encoder.
    fn base_mut(&mut self) -> &mut VideoEncoderBase;

    /// Initializes the encoder for `profile` with `options`. `info_cb` reports
    /// the encoder info, `output_cb` gets the output, and `done_cb` runs when
    /// the initialization finishes.
    fn initialize(
        &mut self,
        profile: VideoCodecProfile,
        options: &Options,
        info_cb: EncoderInfoCb<Self::EncoderInfo>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    );

    /// Encodes `frame`, and runs `done_cb` when the encode finishes.
    fn encode(&mut self, frame: Rc<VideoFrame>, options: &EncodeOptions, done_cb: EncoderStatusCb);

    /// Changes the options of the encoder, and runs `done_cb` when the change
    /// finishes.
    fn change_options(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb);

    /// Flushes the encoder, and runs `done_cb` when the flush finishes.
    fn flush(&mut self, done_cb: EncoderStatusCb);

    /// Stops the callbacks from being posted to the current loop.
    fn disable_posted_callbacks(&mut self) {
        self.base_mut().disable_posted_callbacks();
    }
}

/// Returns the default drop frame threshold, which is 30 when the
/// `WebCodecsVideoEncoderFrameDrop` feature is enabled and 0 otherwise.
pub fn get_default_video_encoder_drop_frame_threshold(features: &FeatureList) -> u8 {
    if features.is_enabled(&WEB_CODECS_VIDEO_ENCODER_FRAME_DROP) {
        30
    } else {
        0
    }
}

/// Returns the default bitrate for a frame size and framerate, in bits per
/// second.
///
/// The base is 2 Mbps for HD at 30 fps. It scales with the framerate, clamped
/// to `[1, 300]`, and with the area, clamped to `[1, 8000 * 8000]`. The result
/// is at least 10000 and at most `u32::MAX`.
///
/// # Panics
///
/// Panics if the area of `frame_size` overflows `i32`. The C++ `GetArea` CHECK
/// fails in that case.
pub fn get_default_video_encode_bitrate(frame_size: Size, framerate: u32) -> u32 {
    const DEFAULT_BITRATE_FOR_HD_30FPS: u64 = 2_000_000;
    const HD_AREA: u32 = 1280 * 720;
    const MAX_AREA: i32 = 8000 * 8000;
    const MIN_BITRATE: u64 = 10000;
    const MAX_BITRATE: u64 = u32::MAX as u64;

    let area = match frame_size.get_area() {
        Some(area) => area,
        None => panic!("the area of the frame size overflows"),
    };
    let mut result: u64 = DEFAULT_BITRATE_FOR_HD_30FPS;
    result = result.saturating_mul(u64::from(framerate.clamp(1, 300)));
    result = result.saturating_mul(area.clamp(1, MAX_AREA) as u64);
    // HD resolution at 30 fps.
    result /= u64::from(HD_AREA * 30);
    result.clamp(MIN_BITRATE, MAX_BITRATE) as u32
}

/// Returns the number of threads for software encoding of a frame of size
/// `frame_size`, given `processors` logical processors. See
/// [`get_number_of_threads_for_software_encoding`].
pub fn get_number_of_threads_for_software_encoding_for_processors(
    frame_size: Size,
    processors: i32,
) -> i32 {
    // The area is checked, and a frame whose area overflows counts as 1.
    let area = frame_size.get_checked_area().unwrap_or(1);
    let desired_threads = if area >= 3840 * 2160 {
        16
    } else if area >= 1920 * 1080 {
        8
    } else if area >= 1280 * 720 {
        4
    } else if area >= 640 * 480 {
        2
    } else {
        1
    };
    desired_threads.min(processors)
}

/// Returns the number of threads for software encoding of a frame of size
/// `frame_size`, at most the number of logical processors.
pub fn get_number_of_threads_for_software_encoding(frame_size: Size) -> i32 {
    get_number_of_threads_for_software_encoding_for_processors(frame_size, number_of_processors())
}

/// Converts a quantizer index of `codec` to a quantizer. AV1 and VP9 use a
/// different scale, and the other codecs use the index as it is.
pub fn q_index_to_quantizer(codec: VideoCodec, q_index: u8) -> u8 {
    if codec == VideoCodec::AV1 || codec == VideoCodec::VP9 {
        if q_index <= 244 {
            // (q_index + 3) / 4, rounded up, without overflow.
            return q_index.div_ceil(4);
        }
        if q_index <= 249 {
            return 62;
        }
        return 63;
    }
    q_index
}

/// Converts a quantizer of `codec` to a quantizer index. The inverse of
/// [`q_index_to_quantizer`] for AV1 and VP9.
///
/// The result is truncated to 8 bits, as the C++ implicit conversion does.
pub fn quantizer_to_q_index(codec: VideoCodec, quantizer: u8) -> u8 {
    if codec == VideoCodec::AV1 || codec == VideoCodec::VP9 {
        if quantizer == 62 {
            return 249;
        }
        if quantizer == 63 {
            return 255;
        }
        // The C++ product is an int, and the return value is cut to 8 bits.
        return (u32::from(quantizer) * 4) as u8;
    }
    quantizer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bitrate_for_hd_30fps() {
        assert_eq!(
            get_default_video_encode_bitrate(Size::new(1280, 720), 30),
            2_000_000
        );
    }

    #[test]
    fn default_bitrate_is_clamped() {
        // The minimum is 10000 bps.
        assert_eq!(get_default_video_encode_bitrate(Size::new(1, 1), 1), 10000);
        // The framerate is clamped to 300.
        assert_eq!(
            get_default_video_encode_bitrate(Size::new(1280, 720), 1000),
            get_default_video_encode_bitrate(Size::new(1280, 720), 300)
        );
        // A zero framerate is treated as 1.
        assert_eq!(
            get_default_video_encode_bitrate(Size::new(1280, 720), 0),
            get_default_video_encode_bitrate(Size::new(1280, 720), 1)
        );
        // A huge frame is clamped to the area limit, and the result to u32.
        assert_eq!(
            get_default_video_encode_bitrate(Size::new(30000, 30000), 300),
            (2_000_000u64 * 300 * 64_000_000 / (1280 * 720 * 30)).min(u32::MAX as u64) as u32
        );
    }

    #[test]
    #[should_panic]
    fn default_bitrate_panics_on_area_overflow() {
        get_default_video_encode_bitrate(Size::new(i32::MAX, i32::MAX), 30);
    }

    #[test]
    fn threads_for_software_encoding() {
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(3840, 2160), 64),
            16
        );
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(1920, 1080), 64),
            8
        );
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(1280, 720), 64),
            4
        );
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(640, 480), 64),
            2
        );
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(639, 480), 64),
            1
        );
        // The result is at most the number of processors.
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(Size::new(3840, 2160), 3),
            3
        );
        // An area that overflows counts as 1.
        assert_eq!(
            get_number_of_threads_for_software_encoding_for_processors(
                Size::new(i32::MAX, i32::MAX),
                64
            ),
            1
        );
    }

    #[test]
    fn drop_frame_threshold_follows_feature() {
        let disabled = FeatureList::default();
        assert_eq!(get_default_video_encoder_drop_frame_threshold(&disabled), 0);
        let mut enabled = FeatureList::default();
        enabled.set_enabled(&WEB_CODECS_VIDEO_ENCODER_FRAME_DROP, true);
        assert_eq!(get_default_video_encoder_drop_frame_threshold(&enabled), 30);
    }

    #[test]
    fn q_index_conversions_for_av1_and_vp9() {
        assert_eq!(q_index_to_quantizer(VideoCodec::VP9, 0), 0);
        assert_eq!(q_index_to_quantizer(VideoCodec::AV1, 244), 61);
        assert_eq!(q_index_to_quantizer(VideoCodec::VP9, 245), 62);
        assert_eq!(q_index_to_quantizer(VideoCodec::VP9, 249), 62);
        assert_eq!(q_index_to_quantizer(VideoCodec::AV1, 250), 63);
        assert_eq!(quantizer_to_q_index(VideoCodec::AV1, 62), 249);
        assert_eq!(quantizer_to_q_index(VideoCodec::AV1, 63), 255);
        assert_eq!(quantizer_to_q_index(VideoCodec::VP9, 10), 40);
        // The product is cut to 8 bits, as in C++.
        assert_eq!(quantizer_to_q_index(VideoCodec::VP9, 61), 244);
        assert_eq!(quantizer_to_q_index(VideoCodec::VP9, 100), 144);
    }

    #[test]
    fn q_index_is_identity_for_other_codecs() {
        assert_eq!(q_index_to_quantizer(VideoCodec::H264, 200), 200);
        assert_eq!(quantizer_to_q_index(VideoCodec::H264, 200), 200);
    }

    #[test]
    fn options_to_string() {
        let options = Options {
            frame_size: Size::new(320, 240),
            ..Options::default()
        };
        assert_eq!(
            options.to_string_form(),
            "frame_size: 320x240,  keyframe_interval: 10000,  latency_mode: realtime,  produce_annexb: false"
        );
        let options = Options {
            framerate: Some(30.5),
            latency_mode: LatencyMode::Quality,
            content_hint: Some(ContentHint::Screen),
            keyframe_interval: None,
            hevc: HevcOptions {
                produce_annexb: true,
            },
            ..options
        };
        assert_eq!(
            options.to_string_form(),
            "framerate: 30.500000,  frame_size: 320x240,  latency_mode: quality,  content_hint: screen,  produce_annexb: true"
        );
    }

    #[test]
    fn only_rates_changed() {
        let base = Options {
            frame_size: Size::new(320, 240),
            ..Options::default()
        };
        let rates = Options {
            framerate: Some(60.0),
            ..base.clone()
        };
        assert!(base.only_rates_changed(&rates));
        let size = Options {
            frame_size: Size::new(640, 480),
            ..base.clone()
        };
        assert!(!base.only_rates_changed(&size));
    }

    #[test]
    fn encode_options_new_sets_key_frame() {
        let options = EncodeOptions::new(true);
        assert!(options.key_frame);
        assert!(options.reference_buffers.is_empty());
        assert!(!EncodeOptions::default().key_frame);
    }

    #[test]
    fn base_disables_posted_callbacks() {
        let mut base = VideoEncoderBase::new();
        assert!(base.posts_callbacks());
        base.disable_posted_callbacks();
        assert!(!base.posts_callbacks());
    }
}
