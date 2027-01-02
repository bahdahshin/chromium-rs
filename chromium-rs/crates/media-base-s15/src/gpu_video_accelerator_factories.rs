// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/gpu_video_accelerator_factories.{h,cc}`: the interface
//! that hardware video accelerators use to get their GPU factories.
//!
//! The C++ interface names GPU, viz and shared-image types. Here they are the
//! Rust ports where a crate has them; the raster context provider has no crate,
//! so it is the opaque trait [`RasterContextProvider`], which the factories only
//! pass on.
//!
//! The encoder that `CreateVideoEncodeAccelerator` returns is an associated
//! type, since the encoder trait has associated types of its own.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::task::TaskQueue;
use chromium_base::token::UnguessableToken;
use gpu_command_buffer_client_s1::interfaces::SharedImageInterface;
use gpu_command_buffer_s3::capabilities::Capabilities;
use media_base_s10::supported_video_decoder_config::SupportedVideoDecoderConfigs;
use media_base_s4::overlay_info::RequestOverlayInfoCb;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::media_log::MediaLog;
use media_base_s8::video_decoder::VideoDecoder;
use net_url_request_s2::video_encode_accelerator::SupportedProfile;
use ui_gfx_s3::color_space::ColorSpace;

/// `viz::RasterContextProvider`, which has no crate. The factories only hand
/// it out, so it has no methods here.
pub trait RasterContextProvider {}

/// Whether a configuration is supported, as `GpuVideoAcceleratorFactories`
/// reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supported {
    /// The configuration is not supported.
    False = 0,
    /// The configuration is supported.
    True,
    /// It is not known yet whether the configuration is supported.
    Unknown,
}

/// The pixel format of the hardware video frames created when video frames
/// backed by mappable SharedImages are enabled. The values are persisted to
/// logs. The deprecated formats of the C++ enum (I420, NV12_DUAL_GMB, RGBA and
/// BGRA) are not ported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    /// Unset state.
    #[default]
    Undefined = 0,
    /// 8:8:8 NV12.
    Nv12 = 2,
    /// 10:10:10:2 BGRX (usually Mac).
    Xr30 = 4,
    /// 10:10:10:2 RGBX.
    Xb30 = 5,
    /// 10-bit P010.
    P010 = 8,
    /// YV12.
    Yv12 = 9,
}

/// The largest value of [`OutputFormat`], `kMaxValue` of the C++ enum.
pub const OUTPUT_FORMAT_MAX_VALUE: OutputFormat = OutputFormat::Yv12;

/// `GpuVideoAcceleratorFactories`: the factories that a hardware video
/// accelerator needs.
///
/// The C++ threading model is kept by the callers: the factories are used on
/// their task runner, which [`GpuVideoAcceleratorFactories::get_task_runner`]
/// returns.
pub trait GpuVideoAcceleratorFactories {
    /// The encoder that [`GpuVideoAcceleratorFactories::create_video_encode_accelerator`]
    /// returns. It is the C++ `VideoEncodeAccelerator`.
    type VideoEncodeAccelerator: ?Sized;

    /// Returns whether GPU decoding is enabled.
    fn is_gpu_video_decode_accelerator_enabled(&mut self) -> bool;

    /// Returns whether GPU encoding is enabled.
    fn is_gpu_video_encode_accelerator_enabled(&mut self) -> bool;

    /// Gives the channel token to `cb`, or `None` (the empty token of the C++
    /// code) if the channel is unusable. `UnguessableToken` is never empty, so
    /// `None` stands for it. `cb` may be called again from inside this call.
    fn get_channel_token(&mut self, cb: Box<dyn FnOnce(Option<UnguessableToken>)>);

    /// Returns the route id of the command buffer, or 0 if there is none.
    fn get_command_buffer_route_id(&mut self) -> i32;

    /// Returns [`Supported::True`] if `config` is supported by a decoder made
    /// with [`GpuVideoAcceleratorFactories::create_video_decoder`],
    /// [`Supported::Unknown`] if that is not known yet, and
    /// [`Supported::False`] otherwise.
    fn is_decoder_config_supported(&mut self, config: &VideoDecoderConfig) -> Supported;

    /// Returns [`VideoDecoderType::Unknown`] while
    /// [`GpuVideoAcceleratorFactories::is_decoder_support_known`] is false,
    /// and otherwise the type of the decoder that gave the supported configs.
    fn get_decoder_type(&mut self) -> VideoDecoderType;

    /// `IsDecoderConfigSupportedOrUnknown`: asks for the support of `config`
    /// only once the support is known. Returns [`Supported::Unknown`] before.
    fn is_decoder_config_supported_or_unknown(&mut self, config: &VideoDecoderConfig) -> Supported {
        if !self.is_decoder_support_known() {
            return Supported::Unknown;
        }
        self.is_decoder_config_supported(config)
    }

    /// Returns true once [`GpuVideoAcceleratorFactories::is_decoder_config_supported`]
    /// can answer. It stays true.
    fn is_decoder_support_known(&mut self) -> bool;

    /// Calls `callback` when the decoder support is known.
    fn notify_decoder_support_known(&mut self, callback: Box<dyn FnOnce()>);

    /// Creates a video decoder, or returns `None`.
    fn create_video_decoder(
        &mut self,
        media_log: Option<&MediaLog>,
        request_overlay_info_cb: RequestOverlayInfoCb,
    ) -> Option<Box<dyn VideoDecoder>>;

    /// Returns the supported video decoder configs. The caller checks
    /// [`GpuVideoAcceleratorFactories::is_decoder_support_known`] first.
    fn get_supported_video_decoder_configs(&mut self) -> Option<SupportedVideoDecoderConfigs>;

    /// Returns the supported codec profiles of the video encode accelerator,
    /// or `None` if they are not known.
    fn get_video_encode_accelerator_supported_profiles(&mut self) -> Option<Vec<SupportedProfile>>;

    /// Returns true once
    /// [`GpuVideoAcceleratorFactories::get_video_encode_accelerator_supported_profiles`]
    /// is populated. It stays true.
    fn is_encoder_support_known(&mut self) -> bool;

    /// Calls `callback` when the encoder support is known.
    fn notify_encoder_support_known(&mut self, callback: Box<dyn FnOnce()>);

    /// Creates a video encode accelerator, or returns `None`.
    fn create_video_encode_accelerator(&mut self) -> Option<Box<Self::VideoEncodeAccelerator>>;

    /// Returns whether video frames are backed by mappable SharedImages.
    /// `for_media_stream` selects the WebRTC use case of media streams.
    fn should_use_mappable_shared_images_for_video_frames(&self, for_media_stream: bool) -> bool;

    /// Returns the pixel format of the hardware frames for `pixel_format`.
    fn video_frame_output_format(&mut self, pixel_format: VideoPixelFormat) -> OutputFormat;

    /// Returns a SharedImageInterface that allocates and updates shared images
    /// on any thread. It is `None` when the context could not be created or
    /// was lost.
    fn shared_image_interface(&mut self) -> Option<&dyn SharedImageInterface>;

    /// Allocates an unsafe shared memory region of `size` bytes.
    fn create_shared_memory_region(&mut self, size: usize) -> UnsafeSharedMemoryRegion;

    /// Returns the task runner that the video accelerator runs on.
    fn get_task_runner(&mut self) -> TaskQueue;

    /// Returns the raster context provider of the media, if there is one.
    fn get_media_context_provider(&mut self) -> Option<&dyn RasterContextProvider>;

    /// Returns the capabilities of the context, if there is one.
    fn context_capabilities(&mut self) -> Option<&Capabilities>;

    /// Sets the color space of the pipeline rendering.
    fn set_rendering_color_space(&mut self, color_space: &ColorSpace);

    /// Returns the color space of the pipeline rendering.
    fn rendering_color_space(&self) -> &ColorSpace;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A fake whose decoder support is known or not, as the test sets it. It
    /// counts the calls of `is_decoder_config_supported`.
    struct FakeFactories {
        support_known: bool,
        config_calls: Cell<usize>,
        answer: Supported,
        color_space: ColorSpace,
    }

    impl GpuVideoAcceleratorFactories for FakeFactories {
        type VideoEncodeAccelerator = ();

        fn is_gpu_video_decode_accelerator_enabled(&mut self) -> bool {
            false
        }

        fn is_gpu_video_encode_accelerator_enabled(&mut self) -> bool {
            false
        }

        fn get_channel_token(&mut self, cb: Box<dyn FnOnce(Option<UnguessableToken>)>) {
            cb(None);
        }

        fn get_command_buffer_route_id(&mut self) -> i32 {
            0
        }

        fn is_decoder_config_supported(&mut self, _config: &VideoDecoderConfig) -> Supported {
            self.config_calls.set(self.config_calls.get() + 1);
            self.answer
        }

        fn get_decoder_type(&mut self) -> VideoDecoderType {
            VideoDecoderType::Unknown
        }

        fn is_decoder_support_known(&mut self) -> bool {
            self.support_known
        }

        fn notify_decoder_support_known(&mut self, callback: Box<dyn FnOnce()>) {
            callback();
        }

        fn create_video_decoder(
            &mut self,
            _media_log: Option<&MediaLog>,
            _request_overlay_info_cb: RequestOverlayInfoCb,
        ) -> Option<Box<dyn VideoDecoder>> {
            None
        }

        fn get_supported_video_decoder_configs(&mut self) -> Option<SupportedVideoDecoderConfigs> {
            None
        }

        fn get_video_encode_accelerator_supported_profiles(
            &mut self,
        ) -> Option<Vec<SupportedProfile>> {
            None
        }

        fn is_encoder_support_known(&mut self) -> bool {
            false
        }

        fn notify_encoder_support_known(&mut self, _callback: Box<dyn FnOnce()>) {}

        fn create_video_encode_accelerator(&mut self) -> Option<Box<()>> {
            None
        }

        fn should_use_mappable_shared_images_for_video_frames(
            &self,
            _for_media_stream: bool,
        ) -> bool {
            false
        }

        fn video_frame_output_format(&mut self, _pixel_format: VideoPixelFormat) -> OutputFormat {
            OutputFormat::Undefined
        }

        fn shared_image_interface(&mut self) -> Option<&dyn SharedImageInterface> {
            None
        }

        fn create_shared_memory_region(&mut self, _size: usize) -> UnsafeSharedMemoryRegion {
            UnsafeSharedMemoryRegion::default()
        }

        fn get_task_runner(&mut self) -> TaskQueue {
            TaskQueue::default()
        }

        fn get_media_context_provider(&mut self) -> Option<&dyn RasterContextProvider> {
            None
        }

        fn context_capabilities(&mut self) -> Option<&Capabilities> {
            None
        }

        fn set_rendering_color_space(&mut self, color_space: &ColorSpace) {
            self.color_space = *color_space;
        }

        fn rendering_color_space(&self) -> &ColorSpace {
            &self.color_space
        }
    }

    fn fake(support_known: bool, answer: Supported) -> FakeFactories {
        FakeFactories {
            support_known,
            config_calls: Cell::new(0),
            answer,
            color_space: ColorSpace::default(),
        }
    }

    #[test]
    fn decoder_config_supported_or_unknown_is_unknown_before_support_is_known() {
        let mut factories = fake(false, Supported::True);
        let config = VideoDecoderConfig::default();
        assert_eq!(
            factories.is_decoder_config_supported_or_unknown(&config),
            Supported::Unknown
        );
        // The config is not asked for while the support is not known.
        assert_eq!(factories.config_calls.get(), 0);
    }

    #[test]
    fn decoder_config_supported_or_unknown_asks_once_support_is_known() {
        let config = VideoDecoderConfig::default();
        for answer in [Supported::False, Supported::True, Supported::Unknown] {
            let mut factories = fake(true, answer);
            assert_eq!(
                factories.is_decoder_config_supported_or_unknown(&config),
                answer
            );
            assert_eq!(factories.config_calls.get(), 1);
        }
    }

    #[test]
    fn enum_values_match_the_cpp_enum() {
        assert_eq!(Supported::False as i32, 0);
        assert_eq!(Supported::True as i32, 1);
        assert_eq!(Supported::Unknown as i32, 2);
        assert_eq!(OutputFormat::Undefined as i32, 0);
        assert_eq!(OutputFormat::Nv12 as i32, 2);
        assert_eq!(OutputFormat::Xr30 as i32, 4);
        assert_eq!(OutputFormat::Xb30 as i32, 5);
        assert_eq!(OutputFormat::P010 as i32, 8);
        assert_eq!(OutputFormat::Yv12 as i32, 9);
        assert_eq!(OUTPUT_FORMAT_MAX_VALUE, OutputFormat::Yv12);
    }
}
