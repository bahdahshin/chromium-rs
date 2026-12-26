// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/webrtc_video_encoder_vpx.h` and `.cc`: the VP8 and
//! VP9 encoders.
//!
//! libvpx is the trait [`Libvpx`], and the colour conversion is the trait
//! [`Libyuv`]. The logging of the C++ is left out. Both branches of
//! `SetVp8CodecParameters()` are ported: the Linux branch, and the branch for
//! ChromeOS and other systems.

use chromium_base::time::TimeDelta;
use chromium_mojom::remoting::host::mojom::webrtc_types::{DesktopRect, DesktopSize};
use gpu_command_buffer_s6::cpu_utils::get_simd_memory_alignment;
use remoting_base_s3::util::{align_rect, desktop_rect_make_ltrb};
use remoting_protocol_s1::codec::encoder_bitrate_filter::EncoderBitrateFilter;

use crate::desktop_frame::DesktopFrame;
use crate::desktop_region::{rect_height, rect_make_wh, rect_width, DesktopRegion};
use crate::libvpx::{
    Libvpx, VpxActiveMap, VpxCxPacket, VpxEncConfig, VpxImage, VpxImgFmt, VpxTimebase, VPX_CBR,
    VPX_FRAME_IS_KEY, VPX_RC_ONE_PASS,
};
use crate::libyuv::{I420Mut, Libyuv, PlaneMut};
use crate::scoped_vpx_codec::{ScopedVpxCodec, VPX_CODEC_OK};
use crate::utils::{convert_desktop_frame_region_to_yuv, get_bounding_rect};
use crate::video_encoder_active_map::VideoEncoderActiveMap;
use crate::webrtc_video_encoder::{
    get_encoder_thread_count, EncodeCallback, EncodeResult, EncodedFrame, FrameParams,
    VideoCodecType, WebrtcVideoEncoder, MAX_QUANTIZER, MIN_DIMENSION, MIN_QUANTIZER,
};

/// `WebrtcVideoEncoderVpx::kVp9MinEncoderSpeed`.
pub const VP9_MIN_ENCODER_SPEED: i32 = 5;
/// `WebrtcVideoEncoderVpx::kVp9DefaultEncoderSpeed`.
pub const VP9_DEFAULT_ENCODER_SPEED: i32 = 9;
/// `WebrtcVideoEncoderVpx::kVp9MaxEncoderSpeed`.
pub const VP9_MAX_ENCODER_SPEED: i32 = 9;
/// `WebrtcVideoEncoderVpx::kVp8DefaultEncoderSpeed`.
pub const VP8_DEFAULT_ENCODER_SPEED: i32 = 16;

/// The profile number of VP9 for I420 input.
const VP9_I420_PROFILE_NUMBER: u32 = 0;
/// The profile number of VP9 for I444 input.
const VP9_I444_PROFILE_NUMBER: u32 = 1;
/// The adaptive quantization mode for cyclic refresh.
const VP9_AQ_MODE_CYCLIC_REFRESH: i32 = 3;

/// `base::Time::kMillisecondsPerSecond`.
const MILLISECONDS_PER_SECOND: i32 = 1000;

/// `EncoderBitrateFilter::kDefaultMinimumBitrateKbps`.
const DEFAULT_MINIMUM_BITRATE_KBPS: u32 = 1000;

/// `EncoderBitrateFilter::kDefaultMinimumBitrateKbpsPerMegapixel`.
const DEFAULT_MINIMUM_BITRATE_KBPS_PER_MEGAPIXEL: i32 = 2500;

/// The size of a desktop size as `DesktopSize(d_w, d_h)`, for the image and
/// the codec configuration.
fn size_of(width: u32, height: u32) -> DesktopSize {
    DesktopSize {
        width: width as i32,
        height: height as i32,
    }
}

/// `SetCommonCodecParameters()`.
fn set_common_codec_parameters(config: &mut VpxEncConfig, size: &DesktopSize) {
    // Use a millisecond time base.
    config.g_timebase = VpxTimebase {
        num: 1,
        den: MILLISECONDS_PER_SECOND,
    };
    config.g_w = size.width as u32;
    config.g_h = size.height as u32;
    config.g_pass = VPX_RC_ONE_PASS;
    // Start emitting packets immediately.
    config.g_lag_in_frames = 0;
    // The transport is reliable, so key frames are not needed. Decoding fails
    // after 30,000 non-key frames (crbug.com/440223), so take one key frame
    // every 10,000 frames.
    config.kf_min_dist = 10000;
    config.kf_max_dist = 10000;
    // Do not drop any frames in the encoder.
    config.rc_dropframe_thresh = 0;
    // A default for the first key frame, before WebRTC sends the quantizer
    // bounds based on the network.
    config.rc_min_quantizer = MIN_QUANTIZER as u32;
    config.rc_max_quantizer = MAX_QUANTIZER as u32;
    // The bandwidth should not vary.
    config.rc_end_usage = VPX_CBR;
    config.rc_undershoot_pct = 100;
    config.rc_overshoot_pct = 15;
}

/// Whether this build is `BUILDFLAG(IS_LINUX)`, which picks the Linux branch of
/// `SetVp8CodecParameters()`. The C++ does not define `OS_LINUX` on ChromeOS, so
/// ChromeOS takes the other branch there. Rust cannot tell a ChromeOS build from
/// a Linux one, so this constant is `cfg!(target_os = "linux")` and a ChromeOS
/// build of this crate takes the Linux branch. See lib.rs.
const OS_LINUX_BUILD: bool = cfg!(target_os = "linux");

/// The thread limit of VP8 that the C++ applies after
/// `GetEncoderThreadCount()`. `width` is `config->g_w`. `linux_build` selects
/// the Linux branch, otherwise the branch for ChromeOS and other systems.
fn vp8_thread_limit(threads: u32, width: u32, linux_build: bool) -> u32 {
    if linux_build {
        // On Linux, too many VP8 threads has been linked to high CPU usage
        // under stress (crbug.com/1151148). Two threads are used, or four on
        // machines with 16 or more threads.
        let threshold = if threads >= 16 { 4 } else { 2 };
        threads.min(threshold)
    } else if width < 2560 {
        // Increasing the thread count on VP8 does not improve performance and
        // causes CBR overshoot and PSNR loss at 1080p, so sub-1440p widths are
        // capped at four threads.
        threads.min(4)
    } else {
        threads
    }
}

/// `SetVp8CodecParameters()`.
fn set_vp8_codec_parameters(config: &mut VpxEncConfig, size: &DesktopSize, linux_build: bool) {
    set_common_codec_parameters(config, size);
    let threads = get_encoder_thread_count(config.g_w as i32) as u32;
    config.g_threads = vp8_thread_limit(threads, config.g_w, linux_build);
    // The real-time profile, which is the one that the encoder selects.
    config.g_profile = 2;
}

/// `SetVp9CodecParameters()`.
fn set_vp9_codec_parameters(config: &mut VpxEncConfig, size: &DesktopSize, lossless_color: bool) {
    set_common_codec_parameters(config, size);
    // The thread count follows the larger dimension, so that portrait displays
    // get worker threads.
    let larger = config.g_w.max(config.g_h) as i32;
    config.g_threads = get_encoder_thread_count(larger) as u32;
    // I420 for normal source frames, I444 for lossless colour.
    config.g_profile = if lossless_color {
        VP9_I444_PROFILE_NUMBER
    } else {
        VP9_I420_PROFILE_NUMBER
    };
    config.rc_end_usage = VPX_CBR;
    // A conservative target, as there is no good bandwidth estimate yet.
    config.rc_target_bitrate = 500;
}

/// `SetVp8CodecOptions()`.
fn set_vp8_codec_options<V: Libvpx>(vpx: &V, ctx: &mut V::Context) {
    // The lowest CPU usage. This turns off sub-pixel motion search.
    let ret = vpx.control_cpu_used(ctx, VP8_DEFAULT_ENCODER_SPEED);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set CPUUSED");
    // The lowest noise sensitivity, which spends less time on motion
    // estimation.
    let ret = vpx.control_noise_sensitivity(ctx, 0);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set noise sensitivity");
}

/// `SetVp9CodecOptions()`.
fn set_vp9_codec_options<V: Libvpx>(vpx: &V, ctx: &mut V::Context, encoder_speed: i32) {
    // The VP8 control has the same name for VP9.
    let ret = vpx.control_cpu_used(ctx, encoder_speed);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set CPUUSED");
    // Row-based multi-threading, when there is more than one thread.
    let threads = vpx.context_config(ctx).g_threads;
    if threads > 1 {
        let _ = vpx.control_vp9_row_mt(ctx, 1);
    }
    // The tile columns are a log2 value.
    let log2_threads = f64::from(threads).log2() as i32;
    let _ = vpx.control_vp9_tile_columns(ctx, log2_threads);
    // The lowest noise sensitivity, as for VP8.
    let ret = vpx.control_noise_sensitivity(ctx, 0);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set noise sensitivity");
    // Tune the codec for screen content.
    let ret = vpx.control_vp9_tune_content_screen(ctx);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set screen content mode");
    // Cyclic refresh, which is a top-off for lossy encoding.
    let ret = vpx.control_vp9_aq_mode(ctx, VP9_AQ_MODE_CYCLIC_REFRESH);
    debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to set aq mode");
}

/// `WebrtcVideoEncoderVpx`: a VP8 or VP9 encoder.
pub struct WebrtcVideoEncoderVpx<V: Libvpx, Y: Libyuv> {
    vpx: V,
    yuv: Y,
    use_vp9: bool,
    lossless_color: bool,
    vp9_encoder_speed: i32,
    codec: ScopedVpxCodec<V::Context>,
    config: VpxEncConfig,
    image: Option<V::Image>,
    active_map_data: VideoEncoderActiveMap,
    /// The size of the active map, as `vpx_active_map_t` has it.
    active_map_rows: u32,
    active_map_cols: u32,
    codec_active_map_enabled: bool,
    use_active_map: bool,
    artificial_timestamp: TimeDelta,
    bitrate_filter: EncoderBitrateFilter,
}

impl<V: Libvpx, Y: Libyuv> WebrtcVideoEncoderVpx<V, Y> {
    /// The constructor. `config` starts with its time base unset, so that it is
    /// not used before it is configured.
    fn new(vpx: V, yuv: Y, use_vp9: bool) -> Self {
        let mut encoder = Self {
            vpx,
            yuv,
            use_vp9,
            lossless_color: false,
            vp9_encoder_speed: -1,
            codec: ScopedVpxCodec::new(None),
            config: VpxEncConfig::default(),
            image: None,
            active_map_data: VideoEncoderActiveMap::new(),
            active_map_rows: 0,
            active_map_cols: 0,
            codec_active_map_enabled: false,
            use_active_map: true,
            artificial_timestamp: TimeDelta::default(),
            bitrate_filter: EncoderBitrateFilter::new(DEFAULT_MINIMUM_BITRATE_KBPS_PER_MEGAPIXEL),
        };
        if use_vp9 {
            encoder.set_encoder_speed(VP9_DEFAULT_ENCODER_SPEED);
        }
        encoder
    }

    /// `Configure()`: makes or re-configures the codec and the image for
    /// `size`.
    ///
    /// # Panics
    ///
    /// Panics if libvpx fails to set up or re-configure the codec, as the C++
    /// `CHECK`s do.
    fn configure(&mut self, size: DesktopSize, params: &FrameParams) {
        debug_assert!(self.use_vp9 || !self.lossless_color);

        // Tear down the image if it does not match the new size.
        let image_size = self.image.as_ref().map(|image| DesktopSize {
            width: image.d_w(),
            height: image.d_h(),
        });
        if image_size.is_some_and(|image_size| image_size != size) {
            self.image = None;
        }

        // Tear down the codec if it was set up for another size.
        let codec_config = self.codec.get().map(|codec| self.vpx.context_config(codec));
        if let Some(codec_config) = codec_config {
            if size_of(codec_config.g_w, codec_config.g_h) != size {
                self.codec.reset(None);
            }
        }

        if self.use_active_map {
            self.active_map_data.initialize(&size);
            self.active_map_rows = self.active_map_data.height();
            self.active_map_cols = self.active_map_data.width();
            self.codec_active_map_enabled = false;
        }

        // The default configuration, customised for the codec. When libvpx does
        // not give one, the C++ keeps the old configuration (its check is a
        // DCHECK), and so does this port.
        match self.vpx.enc_config_default(self.use_vp9) {
            Ok(config) => self.config = config,
            Err(ret) => {
                debug_assert_eq!(ret, VPX_CODEC_OK, "Failed to fetch default configuration")
            }
        }
        if self.use_vp9 {
            set_vp9_codec_parameters(&mut self.config, &size, self.lossless_color);
        } else {
            set_vp8_codec_parameters(&mut self.config, &size, OS_LINUX_BUILD);
        }

        self.config.rc_target_bitrate = DEFAULT_MINIMUM_BITRATE_KBPS;
        if params.bitrate_kbps >= 0 {
            self.bitrate_filter
                .set_bandwidth_estimate_kbps(params.bitrate_kbps);
            self.config.rc_target_bitrate = self.bitrate_filter.target_bitrate_kbps() as u32;
        }
        if params.vpx_min_quantizer >= 0 {
            self.config.rc_min_quantizer = params.vpx_min_quantizer as u32;
        }
        if params.vpx_max_quantizer >= 0 {
            self.config.rc_max_quantizer = params.vpx_max_quantizer as u32;
        }

        // Set up the codec, or re-configure it.
        if self.codec.get().is_none() {
            let (ctx, ret) = self.vpx.enc_init(self.use_vp9, &self.config);
            self.codec.reset(Some(Box::new(ctx)));
            assert_eq!(ret, VPX_CODEC_OK, "Failed to initialize codec");
        } else if let Some(codec) = self.codec.get_mut() {
            let ret = self.vpx.enc_config_set(codec, &self.config);
            assert_eq!(ret, VPX_CODEC_OK, "Failed to reconfigure codec");
        }

        // Further settings, now that the codec is set up.
        if let Some(codec) = self.codec.get_mut() {
            if self.use_vp9 {
                set_vp9_codec_options(&self.vpx, codec, self.vp9_encoder_speed);
            } else {
                set_vp8_codec_options(&self.vpx, codec);
            }
        }
    }

    /// `UpdateConfig()`: applies the bitrate and quantizer of `params` to a
    /// codec that is already set up.
    fn update_config(&mut self, params: &FrameParams) {
        // The configuration is not set up yet.
        if self.config.g_timebase.den == 0 {
            return;
        }
        let mut changed = false;
        if params.bitrate_kbps >= 0 {
            self.bitrate_filter
                .set_bandwidth_estimate_kbps(params.bitrate_kbps);
            let target = self.bitrate_filter.target_bitrate_kbps() as u32;
            if self.config.rc_target_bitrate != target {
                self.config.rc_target_bitrate = target;
                changed = true;
            }
        }
        if params.vpx_min_quantizer >= 0
            && self.config.rc_min_quantizer != params.vpx_min_quantizer as u32
        {
            self.config.rc_min_quantizer = params.vpx_min_quantizer as u32;
            changed = true;
        }
        if params.vpx_max_quantizer >= 0
            && self.config.rc_max_quantizer != params.vpx_max_quantizer as u32
        {
            self.config.rc_max_quantizer = params.vpx_max_quantizer as u32;
            changed = true;
        }
        if !changed {
            return;
        }
        if let Some(codec) = self.codec.get_mut() {
            let ret = self.vpx.enc_config_set(codec, &self.config);
            assert_eq!(ret, VPX_CODEC_OK, "Unable to set encoder config");
        }
    }

    /// `PrepareImage()`: converts the updated part of `frame` to YUV in the
    /// image, and sets `updated_region` to the part that was converted.
    ///
    /// # Panics
    ///
    /// Panics if libvpx cannot allocate the image.
    fn prepare_image(
        &mut self,
        frame: Option<&dyn DesktopFrame>,
        updated_region: &mut DesktopRegion,
    ) {
        *updated_region = DesktopRegion::new();
        let Some(frame) = frame else {
            return;
        };
        if let Some(image) = self.image.as_ref() {
            // Each rect is padded, because the loop filters of libvpx spread
            // changes by up to 8 pixels for VP9 and 3 for VP8. Then its edges
            // are aligned to even values by `align_rect`, which the conversion
            // needs.
            let padding = if self.use_vp9 { 8 } else { 3 };
            for rect in frame.updated_region().iter() {
                let padded = desktop_rect_make_ltrb(
                    rect.left - padding,
                    rect.top - padding,
                    rect.right + padding,
                    rect.bottom + padding,
                );
                updated_region.add_rect(&align_rect(&padded));
            }
            // Clip to the image, which is not always a whole number of blocks.
            updated_region.intersect_with_rect(&rect_make_wh(image.d_w(), image.d_h()));
        } else {
            let fmt = if self.lossless_color {
                VpxImgFmt::I444
            } else {
                VpxImgFmt::I420
            };
            let size = frame.size();
            self.image =
                self.vpx
                    .img_alloc(fmt, size.width, size.height, get_simd_memory_alignment());
            let Some(image) = self.image.as_ref() else {
                panic!("vpx_img_alloc failed");
            };
            updated_region.add_rect(&rect_make_wh(image.d_w(), image.d_h()));
        }

        let Some(image) = self.image.as_mut() else {
            return;
        };
        let is_i444 = image.fmt() == VpxImgFmt::I444;
        let y_rows = image.d_h().max(0) as usize;
        let uv_rows = if is_i444 { y_rows } else { y_rows.div_ceil(2) };
        let y_stride = image.stride(0).max(0) as usize;
        let u_stride = image.stride(1).max(0) as usize;
        let v_stride = image.stride(2).max(0) as usize;
        let [y_plane, u_plane, v_plane] = image.planes_mut();
        let mut dst = I420Mut {
            y: PlaneMut {
                data: &mut y_plane[..y_stride * y_rows],
                stride: y_stride,
            },
            u: PlaneMut {
                data: &mut u_plane[..u_stride * uv_rows],
                stride: u_stride,
            },
            v: PlaneMut {
                data: &mut v_plane[..v_stride * uv_rows],
                stride: v_stride,
            },
        };
        convert_desktop_frame_region_to_yuv(&self.yuv, frame, updated_region, is_i444, &mut dst);
    }

    /// `SetCodecActiveMap()`: turns the active map of libvpx on or off.
    fn set_codec_active_map(&mut self, enable: bool) {
        if !enable && !self.codec_active_map_enabled {
            return;
        }
        let map = enable.then(|| VpxActiveMap {
            active_map: self.active_map_data.as_span(),
            rows: self.active_map_rows,
            cols: self.active_map_cols,
        });
        let Some(codec) = self.codec.get_mut() else {
            return;
        };
        let ret = self.vpx.control_active_map(codec, map);
        if ret == VPX_CODEC_OK {
            self.codec_active_map_enabled = enable;
        }
    }
}

impl<V: Libvpx, Y: Libyuv> WebrtcVideoEncoder for WebrtcVideoEncoderVpx<V, Y> {
    fn set_lossless_color(&mut self, want_lossless: bool) {
        if !self.use_vp9 {
            return;
        }
        if want_lossless != self.lossless_color {
            self.lossless_color = want_lossless;
            // The codec is set up again on the next frame.
            self.codec.reset(None);
        }
    }

    fn set_encoder_speed(&mut self, encoder_speed: i32) {
        if !self.use_vp9 {
            return;
        }
        let clamped_speed = encoder_speed.clamp(VP9_MIN_ENCODER_SPEED, VP9_MAX_ENCODER_SPEED);
        if self.vp9_encoder_speed != clamped_speed {
            self.vp9_encoder_speed = clamped_speed;
            self.codec.reset(None);
        }
    }

    fn encode(
        &mut self,
        frame: Option<Box<dyn DesktopFrame>>,
        params: &FrameParams,
        done: EncodeCallback,
    ) {
        if let Some(frame) = frame.as_deref() {
            let size = frame.size();
            self.bitrate_filter.set_frame_size(size.width, size.height);
        }
        let previous_frame_size = match self.image.as_ref() {
            Some(image) => DesktopSize {
                width: image.d_w(),
                height: image.d_h(),
            },
            None => DesktopSize::default(),
        };
        let frame_size = match frame.as_deref() {
            Some(frame) => frame.size(),
            None => previous_frame_size.clone(),
        };

        // Nothing is sent until the first frame that is not empty.
        if frame_size.width <= 0 || frame_size.height <= 0 {
            done(EncodeResult::Succeeded, None);
            return;
        }
        debug_assert!(frame_size.width >= MIN_DIMENSION);
        debug_assert!(frame_size.height >= MIN_DIMENSION);

        if self.codec.get().is_none() || frame_size != previous_frame_size {
            self.configure(frame_size.clone(), params);
        }
        self.update_config(params);

        let mut updated_region = DesktopRegion::new();
        self.prepare_image(frame.as_deref(), &mut updated_region);

        if self.use_active_map {
            // The key frame uses the full map. Top-off frames keep the map
            // that the key frame set, unless `clear_active_map` is set.
            if params.key_frame {
                self.active_map_data.set_full();
                self.codec_active_map_enabled = false;
            } else {
                if params.clear_active_map {
                    self.active_map_data.clear();
                }
                self.active_map_data.update(&updated_region);
                let all_blocks_active =
                    self.active_map_data.active_blocks() == self.active_map_data.total_blocks();
                let bypass_active_map = self.use_vp9 && all_blocks_active;
                self.set_codec_active_map(!bypass_active_map);
            }
        }

        let duration_ms = params.duration.in_millis();
        debug_assert!(duration_ms > 0);
        let pts = self.artificial_timestamp.in_millis();
        let force_key_frame = params.key_frame;
        let (Some(codec), Some(image)) = (self.codec.get_mut(), self.image.as_mut()) else {
            panic!("the codec and the image are set up before encoding");
        };
        let ret = self
            .vpx
            .encode(codec, image, pts, duration_ms, force_key_frame);
        self.artificial_timestamp += params.duration;
        if ret != VPX_CODEC_OK {
            // A more exact error type would be better.
            done(EncodeResult::UnknownError, None);
            return;
        }

        // Read the encoded data.
        let mut encoded_frame = Box::new(EncodedFrame::default());
        encoded_frame.dimensions = frame_size.clone();
        encoded_frame.codec = if self.use_vp9 {
            VideoCodecType::Vp9
        } else {
            VideoCodecType::Vp8
        };
        encoded_frame.profile = self.config.g_profile as i32;
        if params.key_frame {
            encoded_frame.encoded_rect_width = frame_size.width;
            encoded_frame.encoded_rect_height = frame_size.height;
        } else {
            let bounding_rectangle: DesktopRect = get_bounding_rect(&updated_region);
            encoded_frame.encoded_rect_width = rect_width(&bounding_rectangle);
            encoded_frame.encoded_rect_height = rect_height(&bounding_rectangle);
        }
        let Some(codec) = self.codec.get_mut() else {
            panic!("the codec is set up before reading the output");
        };
        let mut iter = 0usize;
        let (buf, flags) = loop {
            if let Some(VpxCxPacket::Frame { buf, flags }) = self.vpx.get_cx_data(codec, &mut iter)
            {
                break (buf, flags);
            }
        };
        encoded_frame.data = Some(buf);
        encoded_frame.key_frame = flags & VPX_FRAME_IS_KEY != 0;
        let (ret, quantizer) = self.vpx.control_last_quantizer(codec);
        assert_eq!(ret, VPX_CODEC_OK, "Failed to get the last quantizer");
        encoded_frame.quantizer = quantizer;

        done(EncodeResult::Succeeded, Some(encoded_frame));
    }
}

/// `WebrtcVideoEncoderVpx::CreateForVP8()`.
pub fn create_for_vp8<V, Y>(vpx: V, yuv: Y) -> Box<dyn WebrtcVideoEncoder>
where
    V: Libvpx + 'static,
    Y: Libyuv + 'static,
{
    Box::new(WebrtcVideoEncoderVpx::new(vpx, yuv, false))
}

/// `WebrtcVideoEncoderVpx::CreateForVP9()`.
pub fn create_for_vp9<V, Y>(vpx: V, yuv: Y) -> Box<dyn WebrtcVideoEncoder>
where
    V: Libvpx + 'static,
    Y: Libyuv + 'static,
{
    Box::new(WebrtcVideoEncoderVpx::new(vpx, yuv, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vp8_linux_branch_limits_threads_to_two_or_four() {
        assert_eq!(vp8_thread_limit(1, 1920, true), 1);
        assert_eq!(vp8_thread_limit(8, 1920, true), 2);
        assert_eq!(vp8_thread_limit(15, 3840, true), 2);
        assert_eq!(vp8_thread_limit(16, 3840, true), 4);
        assert_eq!(vp8_thread_limit(32, 7680, true), 4);
    }

    #[test]
    fn vp8_other_branch_caps_sub_1440p_widths_at_four_threads() {
        assert_eq!(vp8_thread_limit(2, 1920, false), 2);
        assert_eq!(vp8_thread_limit(8, 1920, false), 4);
        assert_eq!(vp8_thread_limit(32, 2559, false), 4);
        assert_eq!(vp8_thread_limit(8, 2560, false), 8);
        assert_eq!(vp8_thread_limit(32, 3840, false), 32);
    }

    #[test]
    fn set_vp8_codec_parameters_sets_the_real_time_profile() {
        let mut config = VpxEncConfig::default();
        set_vp8_codec_parameters(
            &mut config,
            &DesktopSize {
                width: 1920,
                height: 1080,
            },
            OS_LINUX_BUILD,
        );
        assert_eq!(config.g_profile, 2);
        assert_eq!(config.g_w, 1920);
        assert_eq!(config.g_h, 1080);
        assert!(config.g_threads >= 1);
    }
}
