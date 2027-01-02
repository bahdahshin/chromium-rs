// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/alpha_video_encoder_wrapper.h` and `.cc`.
//!
//! The wrapper encodes an I420A frame with two encoders: one for the YUV
//! planes, and one for the alpha plane, which is wrapped as an I420 frame with
//! neutral chroma planes. Both encoders must be synchronous: they call their
//! output and done callbacks before `encode` returns.
//!
//! The C++ constructor takes no task runner. It uses the current sequence for
//! the posted callbacks, so the Rust constructor takes the [`TaskQueue`] that
//! stands for it.
//!
//! The C++ `WrapAsI420VideoFrame` of `media/base/video_util.cc` is written
//! here as a private function, because only this file uses it.
//!
//! Where the C++ has `NOTREACHED()` or `CHECK`, the Rust code panics with the
//! same message. `ChangeOptions` is not implemented in the C++ either.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::bitrate::{Bitrate, Mode};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::encoder_status::{EncoderStatus, EncoderStatusCodes};
use media_base_s7::video_frame::{Plane, VideoFrame};
use media_base_s8::video_encoder::{
    CodecDescription, EncodeOptions, EncoderInfoCb, EncoderStatusCb, Options, OutputCb,
    VideoEncoder, VideoEncoderBase, VideoEncoderOutput,
};
use ui_gfx_s1::geometry::size::Size;

/// The state that the callbacks of the two encoders write to.
#[derive(Default)]
struct Shared {
    yuv_output: Option<VideoEncoderOutput>,
    alpha_output: Option<VideoEncoderOutput>,
    init_status: Option<EncoderStatus>,
    encode_status: Option<EncoderStatus>,
}

/// `AlphaVideoEncoderWrapper`. `I` is the encoder info type of the encoders.
pub struct AlphaVideoEncoderWrapper<I: 'static> {
    base: VideoEncoderBase,
    queue: TaskQueue,
    yuv_encoder: Box<dyn VideoEncoder<EncoderInfo = I>>,
    alpha_encoder: Box<dyn VideoEncoder<EncoderInfo = I>>,
    shared: Rc<RefCell<Shared>>,
    /// The chroma planes of the alpha frame. They are 0x80, which is cheaper
    /// to encode than 0x00.
    dummy_uv_planes: Vec<u8>,
    output_cb: Option<OutputCb>,
}

impl<I: 'static> AlphaVideoEncoderWrapper<I> {
    /// Creates the wrapper. `queue` stands for the current sequence of the
    /// C++ code, where the posted callbacks run.
    pub fn new(
        queue: TaskQueue,
        yuv_encoder: Box<dyn VideoEncoder<EncoderInfo = I>>,
        alpha_encoder: Box<dyn VideoEncoder<EncoderInfo = I>>,
    ) -> Self {
        Self {
            base: VideoEncoderBase::new(),
            queue,
            yuv_encoder,
            alpha_encoder,
            shared: Rc::new(RefCell::new(Shared::default())),
            dummy_uv_planes: Vec::new(),
            output_cb: None,
        }
    }
}

/// The done callback of an encoder that stores its status in `init_status` or
/// `encode_status`. The first error is kept, as in the C++ code.
fn status_recorder(shared: Weak<RefCell<Shared>>, is_init: bool) -> EncoderStatusCb {
    Box::new(move |status: EncoderStatus| {
        let Some(shared) = shared.upgrade() else {
            panic!("Underlying encoder must be synchronous");
        };
        let mut shared = shared.borrow_mut();
        let slot = if is_init {
            &mut shared.init_status
        } else {
            &mut shared.encode_status
        };
        match slot {
            Some(previous) if !previous.is_ok() => {}
            _ => *slot = Some(status),
        }
    })
}

/// The output callback of the YUV or the alpha encoder.
fn output_recorder(shared: Weak<RefCell<Shared>>, is_alpha: bool) -> OutputCb {
    Rc::new(
        move |output: VideoEncoderOutput, desc: Option<CodecDescription>| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if desc.is_some() {
                panic!("AlphaVideoEncoderWrapper doesn't support codecs with extra data");
            }
            let mut shared = shared.borrow_mut();
            if is_alpha {
                shared.alpha_output = Some(output);
            } else {
                shared.yuv_output = Some(output);
            }
        },
    )
}

/// `WrapAsI420VideoFrame` of `media/base/video_util.cc`. The frame must be
/// I420A, and the result has the I420 format of the same visible area.
fn wrap_as_i420_video_frame(frame: &Rc<VideoFrame>) -> Option<Rc<VideoFrame>> {
    debug_assert_eq!(VideoPixelFormat::I420A, frame.format());
    VideoFrame::wrap_video_frame(
        Rc::clone(frame),
        VideoPixelFormat::I420,
        frame.visible_rect(),
        frame.natural_size(),
    )
}

/// The result of an encode that the C++ gives up on: it has no output and no
/// status from the encoders.
fn failed_encode_status() -> EncoderStatus {
    EncoderStatus::from_code(EncoderStatusCodes::EncoderFailedEncode)
}

impl<I: 'static> VideoEncoder for AlphaVideoEncoderWrapper<I> {
    type EncoderInfo = I;

    fn base(&self) -> &VideoEncoderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut VideoEncoderBase {
        &mut self.base
    }

    fn initialize(
        &mut self,
        profile: VideoCodecProfile,
        options: &Options,
        info_cb: EncoderInfoCb<I>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    ) {
        let done_cb = self
            .base
            .bind_once_to_current_loop_if_needed(&self.queue, done_cb);
        // The output callback is called with two arguments. The posting helper
        // takes one argument, so it gets a tuple.
        let output_pair: Rc<dyn Fn((VideoEncoderOutput, Option<CodecDescription>))> =
            Rc::new(move |(output, desc)| output_cb(output, desc));
        let output_pair = self
            .base
            .bind_repeating_to_current_loop_if_needed(&self.queue, output_pair);
        let output_cb: OutputCb = Rc::new(move |output, desc| output_pair((output, desc)));
        self.output_cb = Some(output_cb);

        if options.scalability_mode.is_some() {
            done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderUnsupportedConfig,
            ));
            return;
        }

        let mut yuv_options = options.clone();
        let mut alpha_options = options.clone();
        // Split the bitrate: three quarters for the color planes, one quarter
        // for alpha.
        if let Some(bitrate) = options.bitrate {
            match bitrate.mode() {
                Mode::Constant => {
                    yuv_options.bitrate =
                        Some(Bitrate::constant_bitrate(bitrate.target_bps() / 4 * 3));
                    alpha_options.bitrate =
                        Some(Bitrate::constant_bitrate(bitrate.target_bps() / 4));
                }
                Mode::Variable => {
                    yuv_options.bitrate = Some(Bitrate::variable_bitrate(
                        bitrate.target_bps() / 4 * 3,
                        bitrate.peak_bps() / 4 * 3,
                    ));
                    alpha_options.bitrate = Some(Bitrate::variable_bitrate(
                        bitrate.target_bps() / 4,
                        bitrate.peak_bps() / 4,
                    ));
                }
                Mode::External => {}
            }
        }

        self.yuv_encoder.disable_posted_callbacks();
        self.alpha_encoder.disable_posted_callbacks();
        self.shared.borrow_mut().init_status = None;

        let weak = Rc::downgrade(&self.shared);
        self.yuv_encoder.initialize(
            profile,
            &yuv_options,
            info_cb,
            output_recorder(weak.clone(), false),
            status_recorder(weak.clone(), true),
        );
        // The C++ passes a null info callback here. The encoder gets one that
        // does nothing, which is the same for an encoder that does not call
        // it.
        let no_info: EncoderInfoCb<I> = Rc::new(|_: &I| {});
        self.alpha_encoder.initialize(
            profile,
            &alpha_options,
            no_info,
            output_recorder(weak.clone(), true),
            status_recorder(weak, true),
        );

        let init_status = self.shared.borrow_mut().init_status.take();
        let init_status =
            init_status.unwrap_or_else(|| panic!("Underlying encoder must be synchronous"));
        done_cb(init_status);
    }

    fn encode(
        &mut self,
        frame: Rc<VideoFrame>,
        encode_options: &EncodeOptions,
        done_cb: EncoderStatusCb,
    ) {
        let done_cb = self
            .base
            .bind_once_to_current_loop_if_needed(&self.queue, done_cb);
        let format = frame.format();
        if format != VideoPixelFormat::I420A {
            done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::UnsupportedFrameFormat,
            ));
            return;
        }

        let frame_size: Size = *frame.coded_size();
        let dummy_plane_size = VideoFrame::plane_size(format, Plane::V, &frame_size).area64();
        if dummy_plane_size != self.dummy_uv_planes.len() as u64 {
            // It is more expensive to encode 0x00, so use 0x80 instead.
            self.dummy_uv_planes.resize(dummy_plane_size as usize, 0x80);
        }

        {
            let mut shared = self.shared.borrow_mut();
            shared.yuv_output = None;
            shared.alpha_output = None;
            shared.encode_status = None;
        }
        let uv_stride = VideoFrame::row_bytes_for(Plane::U, format, frame_size.width());

        let Some(yuv_frame) = wrap_as_i420_video_frame(&frame) else {
            done_cb(failed_encode_status());
            return;
        };
        let visible_rect = *frame.visible_rect();
        let Some(mut alpha_frame) = VideoFrame::wrap_external_yuv_data(
            VideoPixelFormat::I420,
            visible_rect.size(),
            &visible_rect,
            frame.natural_size(),
            frame.stride(Plane::A),
            uv_stride,
            uv_stride,
            frame.get_visible_plane_data(Plane::A),
            &self.dummy_uv_planes,
            &self.dummy_uv_planes,
            frame.timestamp(),
        ) else {
            done_cb(failed_encode_status());
            return;
        };
        let Some(alpha_mut) = Rc::get_mut(&mut alpha_frame) else {
            done_cb(failed_encode_status());
            return;
        };
        alpha_mut
            .metadata_mut()
            .merge_metadata_from(frame.metadata());

        let weak = Rc::downgrade(&self.shared);
        self.yuv_encoder.encode(
            yuv_frame,
            encode_options,
            status_recorder(weak.clone(), false),
        );

        let yuv_key_frame = self
            .shared
            .borrow()
            .yuv_output
            .as_ref()
            .map(|o| o.key_frame);
        let Some(yuv_output_key_frame) = yuv_key_frame else {
            // This wrapper only works with synchronous encoders that are
            // done by the time `encode` returns. Without the output and
            // the status, it gives up.
            let status = self
                .shared
                .borrow_mut()
                .encode_status
                .get_or_insert_with(failed_encode_status)
                .clone();
            done_cb(status);
            return;
        };

        self.shared.borrow_mut().encode_status = None;
        let mut alpha_options = encode_options.clone();
        alpha_options.key_frame = yuv_output_key_frame;
        self.alpha_encoder.encode(
            alpha_frame,
            &alpha_options,
            status_recorder(weak.clone(), false),
        );

        let alpha_key_frame = self
            .shared
            .borrow()
            .alpha_output
            .as_ref()
            .map(|o| o.key_frame);
        let Some(alpha_output_key_frame) = alpha_key_frame else {
            let status = self
                .shared
                .borrow_mut()
                .encode_status
                .get_or_insert_with(failed_encode_status)
                .clone();
            done_cb(status);
            return;
        };

        let encode_ok = {
            let shared = self.shared.borrow();
            let status = shared
                .encode_status
                .as_ref()
                .unwrap_or_else(|| panic!("Underlying encoder must be synchronous"));
            status.is_ok()
        };
        if encode_ok {
            if yuv_output_key_frame && !alpha_output_key_frame {
                // The alpha encoder was asked for a key frame and did not
                // produce one. That breaks seeking, so this is an error.
                done_cb(EncoderStatus::from_code(
                    EncoderStatusCodes::EncoderIllegalState,
                ));
                return;
            }

            let (yuv_output, alpha_output) = {
                let mut shared = self.shared.borrow_mut();
                (shared.yuv_output.take(), shared.alpha_output.take())
            };
            let (Some(mut output), Some(alpha_output)) = (yuv_output, alpha_output) else {
                panic!("Underlying encoder must be synchronous");
            };
            output.alpha_data = alpha_output.data;
            let output_cb = self
                .output_cb
                .as_ref()
                .unwrap_or_else(|| panic!("Encode() before Initialize()"));
            output_cb(output, None);
        }

        let status = self
            .shared
            .borrow_mut()
            .encode_status
            .take()
            .unwrap_or_else(|| panic!("Underlying encoder must be synchronous"));
        done_cb(status);
    }

    fn change_options(
        &mut self,
        _options: &Options,
        _output_cb: OutputCb,
        _done_cb: EncoderStatusCb,
    ) {
        panic!("Not implemented. Implement when needed.");
    }

    fn flush(&mut self, done_cb: EncoderStatusCb) {
        let done_cb = self
            .base
            .bind_once_to_current_loop_if_needed(&self.queue, done_cb);
        done_cb(EncoderStatus::from_code(EncoderStatusCodes::Ok));
    }
}

#[cfg(test)]
mod tests;
