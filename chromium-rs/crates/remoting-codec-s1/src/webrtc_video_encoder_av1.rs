// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/webrtc_video_encoder_av1.h` and `.cc`: the AV1
//! encoder.
//!
//! libaom is the trait [`Libaom`], and the colour conversion is the trait
//! [`Libyuv`]. The logging of the C++ is left out.

use chromium_mojom::remoting::host::mojom::webrtc_types::{DesktopRect, DesktopSize};
use gpu_command_buffer_s6::cpu_utils::get_simd_memory_alignment;
use remoting_base_s3::util::align_rect;
use remoting_protocol_s1::codec::encoder_bitrate_filter::EncoderBitrateFilter;

use crate::desktop_frame::DesktopFrame;
use crate::desktop_region::{rect_height, rect_make_wh, rect_width, DesktopRegion};
use crate::libaom::{
    AomActiveMap, AomCodec, AomControl, AomCxPacket, AomEncConfig, AomImage, AomImgFmt,
    AomTimebase, Libaom, AOM_CBR, AOM_CODEC_OK, AOM_CONTENT_SCREEN, AOM_FRAME_IS_KEY,
    AOM_KF_DISABLED, AOM_RC_ONE_PASS, AOM_SUPERBLOCK_SIZE_64X64, AOM_USAGE_REALTIME,
};
use crate::libyuv::{I420Mut, Libyuv, PlaneMut};
use crate::utils::{convert_desktop_frame_region_to_yuv, get_bounding_rect};
use crate::video_encoder_active_map::VideoEncoderActiveMap;
use crate::webrtc_video_encoder::{
    get_encoder_thread_count, EncodeCallback, EncodeResult, EncodedFrame, FrameParams,
    VideoCodecType, WebrtcVideoEncoder, MAX_QUANTIZER, MIN_DIMENSION, MIN_QUANTIZER,
};

/// `WebrtcVideoEncoderAV1::kMinEncoderSpeed`.
pub const MIN_ENCODER_SPEED: i32 = 7;
/// `WebrtcVideoEncoderAV1::kMaxEncoderSpeed`.
pub const MAX_ENCODER_SPEED: i32 = 11;
/// `WebrtcVideoEncoderAV1::kDefaultEncoderSpeed`.
pub const DEFAULT_ENCODER_SPEED: i32 = 11;

/// `EncoderBitrateFilter::kDefaultMinimumBitrateKbps`.
const DEFAULT_MINIMUM_BITRATE_KBPS: u32 = 1000;

/// `EncoderBitrateFilter::kDefaultMinimumBitrateKbpsPerMegapixel`.
const DEFAULT_MINIMUM_BITRATE_KBPS_PER_MEGAPIXEL: i32 = 2500;

/// `base::Time::kMillisecondsPerSecond`.
const MILLISECONDS_PER_SECOND: i32 = 1000;

/// An `aom_codec_ctx_t` that is released when it is dropped or reset. It is
/// `scoped_aom_codec`, whose deleter is `DestroyAomCodecContext`.
pub struct ScopedAomCodec<C: AomCodec> {
    codec: Option<Box<C>>,
}

impl<C: AomCodec> ScopedAomCodec<C> {
    fn new(codec: Option<Box<C>>) -> Self {
        Self { codec }
    }

    fn get(&self) -> Option<&C> {
        self.codec.as_deref()
    }

    fn get_mut(&mut self) -> Option<&mut C> {
        self.codec.as_deref_mut()
    }

    /// `reset()`: destroys the codec, if there is one.
    fn reset(&mut self) {
        Self::destroy(self.codec.take());
    }

    fn set(&mut self, codec: Box<C>) {
        self.codec = Some(codec);
    }

    /// `DestroyAomCodecContext()`.
    ///
    /// # Panics
    ///
    /// Panics if the destroy call fails. This is a `DCHECK` in C++, so only
    /// debug builds check it.
    fn destroy(codec: Option<Box<C>>) {
        if let Some(mut codec) = codec {
            let ret = codec.destroy();
            debug_assert_eq!(ret, AOM_CODEC_OK, "Failed to destroy codec");
        }
    }
}

impl<C: AomCodec> Drop for ScopedAomCodec<C> {
    fn drop(&mut self) {
        Self::destroy(self.codec.take());
    }
}

/// The `aom_codec_control()` calls of `InitializeCodec()` that come after the
/// tile layout and the tune content, in order, with their values.
const TAIL_CONTROLS: [(AomControl, i32); 24] = [
    (AomControl::EnablePalette, 1),
    (AomControl::EnableIntrabc, 0),
    (AomControl::EnableTplModel, 0),
    (AomControl::DeltaqMode, 0),
    (AomControl::EnableOrderHint, 0),
    (AomControl::EnableObmc, 0),
    (AomControl::EnableWarpedMotion, 0),
    (AomControl::EnableGlobalMotion, 0),
    (AomControl::EnableRefFrameMvs, 0),
    (AomControl::EnableCflIntra, 0),
    (AomControl::EnableSmoothIntra, 0),
    (AomControl::EnableAngleDelta, 0),
    (AomControl::EnableFilterIntra, 0),
    (AomControl::IntraDefaultTxOnly, 1),
    (AomControl::EnableCdef, 1),
    (AomControl::NoiseSensitivity, 0),
    (AomControl::EnablePaethIntra, 0),
    (AomControl::EnableQm, 0),
    (AomControl::EnableRectPartitions, 0),
    (AomControl::EnableRestoration, 0),
    (AomControl::EnableSmoothInterintra, 0),
    (AomControl::EnableTx64, 0),
    (AomControl::MaxReferenceFrames, 3),
    (AomControl::CdfUpdateMode, 2),
];

/// `WebrtcVideoEncoderAV1`: the AV1 encoder.
pub struct WebrtcVideoEncoderAv1<A: Libaom, Y: Libyuv> {
    aom: A,
    yuv: Y,
    codec: ScopedAomCodec<A::Context>,
    config: AomEncConfig,
    last_init_target_bitrate_kbps: u32,
    image: Option<A::Image>,
    lossless_color: bool,
    av1_encoder_speed: i32,
    active_map_data: VideoEncoderActiveMap,
    active_map_rows: u32,
    active_map_cols: u32,
    use_active_map: bool,
    codec_active_map_enabled: bool,
    artificial_timestamp_ms: i64,
    bitrate_filter: EncoderBitrateFilter,
}

impl<A: Libaom, Y: Libyuv> WebrtcVideoEncoderAv1<A, Y> {
    /// `WebrtcVideoEncoderAV1()`.
    pub fn new(aom: A, yuv: Y) -> Self {
        let mut encoder = Self {
            aom,
            yuv,
            codec: ScopedAomCodec::new(None),
            config: AomEncConfig::default(),
            last_init_target_bitrate_kbps: 0,
            image: None,
            lossless_color: false,
            av1_encoder_speed: DEFAULT_ENCODER_SPEED,
            active_map_data: VideoEncoderActiveMap::new(),
            active_map_rows: 0,
            active_map_cols: 0,
            use_active_map: true,
            codec_active_map_enabled: false,
            artificial_timestamp_ms: 0,
            bitrate_filter: EncoderBitrateFilter::new(DEFAULT_MINIMUM_BITRATE_KBPS_PER_MEGAPIXEL),
        };
        encoder.configure_codec_params();
        encoder
    }

    /// The `last_init_target_bitrate_kbps_for_testing()` accessor.
    pub fn last_init_target_bitrate_kbps_for_testing(&self) -> u32 {
        self.last_init_target_bitrate_kbps
    }

    /// The `codec_active_map_enabled_for_testing()` accessor.
    pub fn codec_active_map_enabled_for_testing(&self) -> bool {
        self.codec_active_map_enabled
    }

    /// `ConfigureCodecParams()`: the default configuration for realtime use.
    /// When libaom cannot give a default, the configuration stays zero.
    fn configure_codec_params(&mut self) {
        let mut config = match self.aom.enc_config_default(AOM_USAGE_REALTIME) {
            Ok(config) => config,
            Err(_) => return,
        };
        config.g_profile = 0;
        config.g_w = 0;
        config.g_h = 0;
        config.g_threads = 0;
        config.g_input_bit_depth = 8;
        config.g_pass = AOM_RC_ONE_PASS;
        config.g_lag_in_frames = 0;
        config.g_error_resilient = 0;
        config.g_timebase = AomTimebase {
            num: 1,
            den: MILLISECONDS_PER_SECOND,
        };
        config.kf_mode = AOM_KF_DISABLED;
        config.rc_max_quantizer = MAX_QUANTIZER as u32;
        config.rc_min_quantizer = MIN_QUANTIZER as u32;
        config.rc_dropframe_thresh = 0;
        config.rc_undershoot_pct = 50;
        config.rc_overshoot_pct = 50;
        config.rc_buf_initial_sz = 600;
        config.rc_buf_optimal_sz = 600;
        config.rc_buf_sz = 1000;
        config.rc_end_usage = AOM_CBR;
        config.rc_target_bitrate = DEFAULT_MINIMUM_BITRATE_KBPS;
        self.config = config;
    }

    /// Applies one `aom_codec_control()` call and checks its result, as the
    /// `DCHECK_EQ` after it does in C++.
    fn control(aom: &A, ctx: &mut A::Context, id: AomControl, value: i32) {
        let ret = aom.control(ctx, id, value);
        debug_assert_eq!(ret, AOM_CODEC_OK, "Failed to set {id:?}");
    }

    /// `InitializeCodec()`: makes a codec for `size`. Returns `false` when
    /// libaom fails to initialise it.
    fn initialize_codec(&mut self, size: &DesktopSize) -> bool {
        self.config.g_w = size.width as u32;
        self.config.g_h = size.height as u32;
        self.config.g_threads =
            get_encoder_thread_count(self.config.g_w.max(self.config.g_h) as i32) as u32;
        self.config.g_profile = if self.lossless_color { 1 } else { 0 };

        let mut ctx = match self.aom.enc_init(&self.config) {
            Ok(ctx) => ctx,
            Err(_) => return false,
        };
        let aom = &self.aom;
        self.last_init_target_bitrate_kbps = self.config.rc_target_bitrate;
        self.codec_active_map_enabled = false;
        if self.use_active_map {
            self.active_map_data.initialize(size);
            self.active_map_rows = self.active_map_data.height();
            self.active_map_cols = self.active_map_data.width();
        }

        Self::control(aom, &mut ctx, AomControl::CpuUsed, self.av1_encoder_speed);
        Self::control(aom, &mut ctx, AomControl::AqMode, 3);
        if self.config.g_threads > 1 {
            Self::control(aom, &mut ctx, AomControl::RowMt, 1);
            if self.config.g_threads > 4 {
                Self::control(
                    aom,
                    &mut ctx,
                    AomControl::SuperblockSize,
                    AOM_SUPERBLOCK_SIZE_64X64,
                );
            }
        }
        // The tile layout: square when the frame is wide, and columns first
        // when it is tall.
        let log2_threads = f64::from(self.config.g_threads).log2() as i32;
        let mut log2_cols = (log2_threads + 1) / 2;
        let mut log2_rows = log2_threads - log2_cols;
        if size.height > size.width {
            std::mem::swap(&mut log2_cols, &mut log2_rows);
        }
        Self::control(aom, &mut ctx, AomControl::TileColumns, log2_cols);
        Self::control(aom, &mut ctx, AomControl::TileRows, log2_rows);
        Self::control(aom, &mut ctx, AomControl::TuneContent, AOM_CONTENT_SCREEN);
        for (id, value) in TAIL_CONTROLS.iter() {
            Self::control(aom, &mut ctx, *id, *value);
        }
        self.codec.set(Box::new(ctx));
        true
    }

    /// `UpdateConfig()`.
    fn update_config(&mut self, params: &FrameParams) {
        let mut changed = false;
        if params.bitrate_kbps >= 0 {
            self.bitrate_filter
                .set_bandwidth_estimate_kbps(params.bitrate_kbps);
        }
        let target_bitrate = self.bitrate_filter.target_bitrate_kbps() as u32;
        if self.config.rc_target_bitrate != target_bitrate {
            self.config.rc_target_bitrate = target_bitrate;
            changed = true;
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
            let ret = self.aom.enc_config_set(codec, &self.config);
            assert_eq!(ret, AOM_CODEC_OK, "Unable to set encoder config");
        }
    }

    /// `PrepareImage()`: converts the updated part of `frame` into the image.
    /// `updated_region` is set to the converted part.
    ///
    /// # Panics
    ///
    /// Panics if libaom cannot allocate the image.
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
            debug_assert_eq!(frame.size().width, image.d_w());
            debug_assert_eq!(frame.size().height, image.d_h());
            for rect in frame.updated_region().iter() {
                updated_region.add_rect(&align_rect(&rect));
            }
            updated_region.intersect_with_rect(&rect_make_wh(image.d_w(), image.d_h()));
        } else {
            let fmt = if self.lossless_color {
                AomImgFmt::I444
            } else {
                AomImgFmt::I420
            };
            let size = frame.size();
            self.image =
                self.aom
                    .img_alloc(fmt, size.width, size.height, get_simd_memory_alignment());
            let Some(image) = self.image.as_ref() else {
                panic!("aom_img_alloc failed");
            };
            updated_region.add_rect(&rect_make_wh(image.d_w(), image.d_h()));
        }

        let Some(image) = self.image.as_mut() else {
            return;
        };
        let is_i444 = image.fmt() == AomImgFmt::I444;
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

    /// Turns the codec's active map off, when it is on.
    fn disable_codec_active_map(&mut self) {
        if !self.codec_active_map_enabled {
            return;
        }
        let empty_map = None;
        let Some(codec) = self.codec.get_mut() else {
            return;
        };
        let ret = self.aom.control_active_map(codec, empty_map);
        if ret == AOM_CODEC_OK {
            self.codec_active_map_enabled = false;
        }
    }
}

impl<A: Libaom, Y: Libyuv> WebrtcVideoEncoder for WebrtcVideoEncoderAv1<A, Y> {
    fn set_lossless_color(&mut self, want_lossless: bool) {
        if want_lossless != self.lossless_color {
            self.lossless_color = want_lossless;
            self.codec.reset();
        }
    }

    fn set_use_active_map(&mut self, use_active_map: bool) {
        if use_active_map != self.use_active_map {
            self.use_active_map = use_active_map;
            self.codec.reset();
        }
    }

    fn set_encoder_speed(&mut self, encoder_speed: i32) {
        let clamped_speed = encoder_speed.clamp(MIN_ENCODER_SPEED, MAX_ENCODER_SPEED);
        if self.av1_encoder_speed != clamped_speed {
            self.av1_encoder_speed = clamped_speed;
            self.codec.reset();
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
        if frame_size.width <= 0 || frame_size.height <= 0 {
            done(EncodeResult::Succeeded, None);
            return;
        }
        debug_assert!(frame_size.width >= MIN_DIMENSION);
        debug_assert!(frame_size.height >= MIN_DIMENSION);

        if self.codec.get().is_none() || frame_size != previous_frame_size {
            self.image = None;
            self.codec.reset();
        }
        self.update_config(params);
        if self.codec.get().is_none() && !self.initialize_codec(&frame_size) {
            done(EncodeResult::UnknownError, None);
            return;
        }

        let mut updated_region = DesktopRegion::new();
        self.prepare_image(frame.as_deref(), &mut updated_region);

        if self.use_active_map {
            if params.key_frame {
                self.active_map_data.set_full();
                self.disable_codec_active_map();
            } else {
                if params.clear_active_map {
                    self.active_map_data.clear();
                }
                self.active_map_data.update(&updated_region);
                let active_blocks = self.active_map_data.active_blocks();
                let total_blocks = self.active_map_data.total_blocks();
                if active_blocks * 4 > total_blocks || active_blocks * 40 < total_blocks {
                    self.disable_codec_active_map();
                } else if let Some(codec) = self.codec.get_mut() {
                    let map = AomActiveMap {
                        active_map: self.active_map_data.as_span(),
                        rows: self.active_map_rows,
                        cols: self.active_map_cols,
                    };
                    let ret = self.aom.control_active_map(codec, Some(map));
                    if ret == AOM_CODEC_OK {
                        self.codec_active_map_enabled = true;
                    }
                }
            }
        }

        let duration_ms = params.duration.in_millis();
        debug_assert!(duration_ms > 0);
        let pts = self.artificial_timestamp_ms;
        let (Some(codec), Some(image)) = (self.codec.get_mut(), self.image.as_mut()) else {
            panic!("the codec and the image are set up before encoding");
        };
        let ret = self
            .aom
            .encode(codec, image, pts, duration_ms, params.key_frame);
        self.artificial_timestamp_ms += duration_ms;
        if ret != AOM_CODEC_OK {
            done(EncodeResult::UnknownError, None);
            return;
        }

        let mut encoded_frame = Box::new(EncodedFrame::default());
        encoded_frame.dimensions = frame_size.clone();
        encoded_frame.codec = VideoCodecType::Av1;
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
            if let Some(AomCxPacket::Frame { buf, flags }) = self.aom.get_cx_data(codec, &mut iter)
            {
                break (buf, flags);
            }
        };
        encoded_frame.data = Some(buf);
        encoded_frame.key_frame = flags & AOM_FRAME_IS_KEY != 0;
        let (ret, quantizer) = self.aom.control_last_quantizer(codec);
        assert_eq!(ret, AOM_CODEC_OK, "Failed to get the last quantizer");
        encoded_frame.quantizer = quantizer;

        done(EncodeResult::Succeeded, Some(encoded_frame));
    }
}

/// `WebrtcVideoEncoderAV1()`, as a boxed encoder.
pub fn create_av1_encoder<A, Y>(aom: A, yuv: Y) -> Box<dyn WebrtcVideoEncoder>
where
    A: Libaom + 'static,
    Y: Libyuv + 'static,
{
    Box::new(WebrtcVideoEncoderAv1::new(aom, yuv))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_frame::{DesktopFrame, FourCc, FOURCC_ARGB};
    use crate::desktop_region::rect_make_wh;
    use crate::libaom::AomCxPacket;
    use crate::libyuv::{Nv12Mut, PlaneRef, YuvRef};
    use crate::webrtc_video_encoder::{EncodeResult, EncodedFrame, FrameParams, MAX_QUANTIZER};
    use chromium_base::time::TimeDelta;
    use remoting_base_s3::util::desktop_rect_make_ltrb;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The libaom calls of the tests. The encoder's own state is what the tests
    /// check, so every call succeeds and the encoded packet is one byte.
    struct FakeAom;

    struct FakeAomContext {
        force_key_frame: bool,
    }

    impl AomCodec for FakeAomContext {
        fn destroy(&mut self) -> i32 {
            AOM_CODEC_OK
        }
    }

    struct FakeAomImage {
        d_w: i32,
        d_h: i32,
        fmt: AomImgFmt,
        strides: [i32; 3],
        planes: [Vec<u8>; 3],
    }

    impl AomImage for FakeAomImage {
        fn d_w(&self) -> i32 {
            self.d_w
        }

        fn d_h(&self) -> i32 {
            self.d_h
        }

        fn fmt(&self) -> AomImgFmt {
            self.fmt
        }

        fn stride(&self, plane: usize) -> i32 {
            self.strides[plane]
        }

        fn planes_mut(&mut self) -> [&mut [u8]; 3] {
            let [y, u, v] = &mut self.planes;
            [y.as_mut_slice(), u.as_mut_slice(), v.as_mut_slice()]
        }
    }

    impl Libaom for FakeAom {
        type Context = FakeAomContext;
        type Image = FakeAomImage;

        fn enc_config_default(&self, _usage: u32) -> Result<AomEncConfig, i32> {
            Ok(AomEncConfig::default())
        }

        fn enc_init(&self, _config: &AomEncConfig) -> Result<FakeAomContext, i32> {
            Ok(FakeAomContext {
                force_key_frame: false,
            })
        }

        fn enc_config_set(&self, _ctx: &mut FakeAomContext, _config: &AomEncConfig) -> i32 {
            AOM_CODEC_OK
        }

        fn img_alloc(
            &self,
            fmt: AomImgFmt,
            width: i32,
            height: i32,
            _align: i32,
        ) -> Option<FakeAomImage> {
            let (w, h) = (width as usize, height as usize);
            let uv_w = w.div_ceil(2);
            let uv_h = h.div_ceil(2);
            let (uv_stride, uv_rows) = match fmt {
                AomImgFmt::I420 => (uv_w, uv_h),
                AomImgFmt::I444 => (w, h),
            };
            Some(FakeAomImage {
                d_w: width,
                d_h: height,
                fmt,
                strides: [width, uv_stride as i32, uv_stride as i32],
                planes: [
                    vec![0; w * h],
                    vec![0; uv_stride * uv_rows],
                    vec![0; uv_stride * uv_rows],
                ],
            })
        }

        fn control(&self, _ctx: &mut FakeAomContext, _id: AomControl, _value: i32) -> i32 {
            AOM_CODEC_OK
        }

        fn control_active_map(
            &self,
            _ctx: &mut FakeAomContext,
            _map: Option<AomActiveMap<'_>>,
        ) -> i32 {
            AOM_CODEC_OK
        }

        fn control_last_quantizer(&self, _ctx: &mut FakeAomContext) -> (i32, i32) {
            (AOM_CODEC_OK, 0)
        }

        fn encode(
            &self,
            ctx: &mut FakeAomContext,
            _image: &mut FakeAomImage,
            _pts: i64,
            _duration: i64,
            force_key_frame: bool,
        ) -> i32 {
            ctx.force_key_frame = force_key_frame;
            AOM_CODEC_OK
        }

        fn get_cx_data(&self, ctx: &mut FakeAomContext, iter: &mut usize) -> Option<AomCxPacket> {
            if *iter != 0 {
                return None;
            }
            *iter = 1;
            let flags = if ctx.force_key_frame {
                AOM_FRAME_IS_KEY
            } else {
                0
            };
            Some(AomCxPacket::Frame {
                buf: vec![0],
                flags,
            })
        }
    }

    /// The colour conversions of the tests do nothing, because the tests check
    /// the active map and the bitrate and not the pixels.
    struct NoOpYuv;

    impl Libyuv for NoOpYuv {
        fn argb_to_i420(
            &self,
            _src: PlaneRef<'_>,
            _dst: I420Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn argb_to_i444(
            &self,
            _src: PlaneRef<'_>,
            _dst: I420Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn argb_to_nv12(
            &self,
            _src: PlaneRef<'_>,
            _dst: Nv12Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn i420_to_argb(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn i420_to_abgr(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn i444_to_argb(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }

        fn i444_to_abgr(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
        }
    }

    /// A frame that owns its pixels, with an updated region.
    struct TestFrame {
        size: DesktopSize,
        updated: DesktopRegion,
        data: Vec<u8>,
    }

    impl TestFrame {
        fn new(width: i32, height: i32, updated: DesktopRegion) -> Self {
            let bytes = (width as usize) * (height as usize) * 4;
            Self {
                size: DesktopSize { width, height },
                updated,
                data: vec![0; bytes],
            }
        }
    }

    impl DesktopFrame for TestFrame {
        fn size(&self) -> DesktopSize {
            self.size.clone()
        }

        fn stride(&self) -> i32 {
            self.size.width * 4
        }

        fn pixel_format(&self) -> FourCc {
            FOURCC_ARGB
        }

        fn updated_region(&self) -> &DesktopRegion {
            &self.updated
        }

        fn data(&self) -> Option<&[u8]> {
            Some(&self.data)
        }

        fn data_mut(&mut self) -> Option<&mut [u8]> {
            Some(&mut self.data)
        }
    }

    fn rect_xywh(x: i32, y: i32, width: i32, height: i32) -> DesktopRect {
        desktop_rect_make_ltrb(x, y, x + width, y + height)
    }

    fn region_of(rects: &[DesktopRect]) -> DesktopRegion {
        let mut region = DesktopRegion::new();
        for rect in rects {
            region.add_rect(rect);
        }
        region
    }

    fn make_params(bitrate_kbps: i32, key_frame: bool, clear_active_map: bool) -> FrameParams {
        FrameParams {
            bitrate_kbps,
            duration: TimeDelta::from_millis(33),
            clear_active_map,
            key_frame,
            fps: 30,
            vpx_min_quantizer: MIN_QUANTIZER,
            vpx_max_quantizer: MAX_QUANTIZER,
            ..FrameParams::default()
        }
    }

    type Outcome = (EncodeResult, Option<Box<EncodedFrame>>);

    /// Encodes one frame and returns what the callback received.
    fn encode_frame(
        encoder: &mut WebrtcVideoEncoderAv1<FakeAom, NoOpYuv>,
        width: i32,
        height: i32,
        updated_region: DesktopRegion,
        params: &FrameParams,
    ) -> Outcome {
        let outcome: Rc<RefCell<Option<Outcome>>> = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        let frame: Box<dyn DesktopFrame> = Box::new(TestFrame::new(width, height, updated_region));
        encoder.encode(
            Some(frame),
            params,
            Box::new(move |result, encoded| {
                *sink.borrow_mut() = Some((result, encoded));
            }),
        );
        let taken = outcome.borrow_mut().take();
        taken.expect("the encoder calls the callback")
    }

    /// Encodes a 320x320 frame, checks that it succeeded and that the key
    /// frame flag is the one that was asked for.
    fn encode_and_expect_success(
        encoder: &mut WebrtcVideoEncoderAv1<FakeAom, NoOpYuv>,
        updated_region: &DesktopRegion,
        key_frame: bool,
        clear_active_map: bool,
    ) {
        let params = make_params(2000, key_frame, clear_active_map);
        let (result, encoded) = encode_frame(
            encoder,
            FRAME_SIZE,
            FRAME_SIZE,
            updated_region.clone(),
            &params,
        );
        assert_eq!(result, EncodeResult::Succeeded);
        let encoded = encoded.expect("a frame is encoded");
        assert_eq!(encoded.key_frame, key_frame);
    }

    const FRAME_SIZE: i32 = 320;

    fn full_region() -> DesktopRegion {
        region_of(&[rect_make_wh(FRAME_SIZE, FRAME_SIZE)])
    }

    fn new_encoder() -> WebrtcVideoEncoderAv1<FakeAom, NoOpYuv> {
        WebrtcVideoEncoderAv1::new(FakeAom, NoOpYuv)
    }

    #[test]
    fn applies_target_bitrate_on_initial_encode() {
        let mut encoder = new_encoder();
        let (result, encoded) = encode_frame(
            &mut encoder,
            320,
            320,
            full_region(),
            &make_params(4000, true, true),
        );
        assert_eq!(result, EncodeResult::Succeeded);
        assert!(encoded.is_some());
        assert_eq!(encoder.last_init_target_bitrate_kbps_for_testing(), 4000);

        let (result, encoded) = encode_frame(
            &mut encoder,
            320,
            320,
            full_region(),
            &make_params(10000, false, true),
        );
        assert_eq!(result, EncodeResult::Succeeded);
        assert!(encoded.is_some());
        assert_eq!(encoder.last_init_target_bitrate_kbps_for_testing(), 4000);
    }

    #[test]
    fn applies_minimum_bitrate_on_resize() {
        let mut encoder = new_encoder();
        let (_, encoded) = encode_frame(
            &mut encoder,
            320,
            320,
            full_region(),
            &make_params(1000, true, true),
        );
        assert!(encoded.is_some());
        assert_eq!(encoder.last_init_target_bitrate_kbps_for_testing(), 1000);

        let (result, encoded) = encode_frame(
            &mut encoder,
            1000,
            1000,
            region_of(&[rect_make_wh(1000, 1000)]),
            &make_params(1000, true, true),
        );
        assert_eq!(result, EncodeResult::Succeeded);
        let encoded = encoded.expect("a frame is encoded");
        assert_eq!(encoded.dimensions.width, 1000);
        assert_eq!(encoded.dimensions.height, 1000);
        assert_eq!(encoder.last_init_target_bitrate_kbps_for_testing(), 2500);
    }

    #[test]
    fn active_map_disabled_on_keyframes() {
        let mut encoder = new_encoder();
        encode_and_expect_success(&mut encoder, &full_region(), true, true);
        assert!(!encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(&mut encoder, &DesktopRegion::new(), false, false);
        assert!(!encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 320, 32)]),
            false,
            true,
        );
        assert!(encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(&mut encoder, &full_region(), true, false);
        assert!(!encoder.codec_active_map_enabled_for_testing());
    }

    #[test]
    fn active_map_lower_coverage_boundary() {
        let mut encoder = new_encoder();
        encode_and_expect_success(&mut encoder, &full_region(), true, true);

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 144, 16)]),
            false,
            true,
        );
        assert!(!encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 160, 16)]),
            false,
            true,
        );
        assert!(encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 144, 16)]),
            false,
            true,
        );
        assert!(!encoder.codec_active_map_enabled_for_testing());
    }

    #[test]
    fn active_map_upper_coverage_boundary() {
        let mut encoder = new_encoder();
        encode_and_expect_success(&mut encoder, &full_region(), true, true);

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 320, 80)]),
            false,
            true,
        );
        assert!(encoder.codec_active_map_enabled_for_testing());

        let mut over_upper_bound_region = DesktopRegion::new();
        over_upper_bound_region.add_rect(&rect_xywh(0, 0, 320, 80));
        over_upper_bound_region.add_rect(&rect_xywh(0, 80, 16, 16));
        encode_and_expect_success(&mut encoder, &over_upper_bound_region, false, true);
        assert!(!encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 320, 80)]),
            false,
            true,
        );
        assert!(encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(&mut encoder, &full_region(), false, true);
        assert!(!encoder.codec_active_map_enabled_for_testing());
    }

    #[test]
    fn active_map_preserved_on_empty_top_off_delta_frame() {
        let mut encoder = new_encoder();
        encode_and_expect_success(&mut encoder, &full_region(), true, true);

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 160, 16)]),
            false,
            true,
        );
        assert!(encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(&mut encoder, &DesktopRegion::new(), false, false);
        assert!(encoder.codec_active_map_enabled_for_testing());
    }

    #[test]
    fn set_use_active_map_false_keeps_map_disabled() {
        let mut encoder = new_encoder();
        encoder.set_use_active_map(false);
        encode_and_expect_success(&mut encoder, &full_region(), true, true);
        assert!(!encoder.codec_active_map_enabled_for_testing());

        encode_and_expect_success(
            &mut encoder,
            &region_of(&[rect_xywh(0, 0, 320, 32)]),
            false,
            true,
        );
        assert!(!encoder.codec_active_map_enabled_for_testing());
    }
}
