// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls of libvpx that `webrtc_video_encoder_vpx` makes.
//!
//! libvpx is not ported. The encoder takes a type that implements [`Libvpx`],
//! and the logic of the encoder is written around these calls.
//!
//! The constants below are the libvpx values as the encoder uses them. They
//! were typed from the libvpx headers and were not compared with the headers,
//! which are not in the source tree.

use crate::scoped_vpx_codec::VpxCodec;

/// `VPX_RC_ONE_PASS`: the `g_pass` value for one-pass encoding.
pub const VPX_RC_ONE_PASS: u32 = 0;

/// `VPX_CBR`: the `rc_end_usage` value for constant bitrate.
pub const VPX_CBR: u32 = 1;

/// `VPX_EFLAG_FORCE_KF`: the flag that forces a key frame.
pub const VPX_EFLAG_FORCE_KF: u32 = 1;

/// `VPX_FRAME_IS_KEY`: the flag of an encoded packet that is a key frame.
pub const VPX_FRAME_IS_KEY: u32 = 1;

/// `vpx_codec_enc_cfg_t`: the fields of the encoder configuration that the
/// port reads or sets. The default is all zeros, as a config that was never
/// fetched from libvpx. Its `g_timebase.den` is zero until it is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VpxEncConfig {
    pub g_timebase: VpxTimebase,
    pub g_w: u32,
    pub g_h: u32,
    pub g_pass: u32,
    pub g_lag_in_frames: u32,
    pub kf_min_dist: u32,
    pub kf_max_dist: u32,
    pub rc_dropframe_thresh: u32,
    pub rc_min_quantizer: u32,
    pub rc_max_quantizer: u32,
    pub rc_end_usage: u32,
    pub rc_undershoot_pct: u32,
    pub rc_overshoot_pct: u32,
    pub g_threads: u32,
    pub g_profile: u32,
    pub rc_target_bitrate: u32,
}

/// `vpx_rational_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VpxTimebase {
    pub num: i32,
    pub den: i32,
}

/// `vpx_img_fmt_t`: the formats that the encoder uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VpxImgFmt {
    I420,
    I444,
}

/// One packet from `vpx_codec_get_cx_data()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VpxCxPacket {
    /// `VPX_CODEC_CX_FRAME_PKT`: the encoded bytes and the frame flags.
    Frame { buf: Vec<u8>, flags: u32 },
    /// Any other kind of packet.
    Other,
}

/// `vpx_active_map_t`: one flag per macro block. A `None` map disables it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VpxActiveMap<'a> {
    pub active_map: &'a [u8],
    pub rows: u32,
    pub cols: u32,
}

/// `vpx_image_t`: an image that the encoder reads from.
pub trait VpxImage {
    /// `d_w`.
    fn d_w(&self) -> i32;

    /// `d_h`.
    fn d_h(&self) -> i32;

    /// `fmt`.
    fn fmt(&self) -> VpxImgFmt;

    /// `stride[plane]`.
    fn stride(&self, plane: usize) -> i32;

    /// `planes[0..3]`, mutably. Each plane is at least `stride * rows` bytes.
    fn planes_mut(&mut self) -> [&mut [u8]; 3];
}

/// The libvpx functions that the VP8 and VP9 encoders use.
pub trait Libvpx {
    /// `vpx_codec_ctx_t`, which is released with `destroy()`.
    type Context: VpxCodec;

    /// `vpx_image_t`.
    type Image: VpxImage;

    /// `vpx_codec_enc_config_default()` for VP9 or VP8. `Err` is the error code.
    fn enc_config_default(&self, use_vp9: bool) -> Result<VpxEncConfig, i32>;

    /// `vpx_codec_enc_init()`. Returns the new context and the error code.
    fn enc_init(&self, use_vp9: bool, config: &VpxEncConfig) -> (Self::Context, i32);

    /// `vpx_codec_enc_config_set()`.
    fn enc_config_set(&self, ctx: &mut Self::Context, config: &VpxEncConfig) -> i32;

    /// `ctx->config.enc`: the configuration that the context was set up with.
    fn context_config(&self, ctx: &Self::Context) -> VpxEncConfig;

    /// `vpx_img_alloc()`. `None` when it fails.
    fn img_alloc(&self, fmt: VpxImgFmt, width: i32, height: i32, align: i32)
        -> Option<Self::Image>;

    /// `vpx_codec_control(ctx, VP8E_SET_CPUUSED, speed)`.
    fn control_cpu_used(&self, ctx: &mut Self::Context, speed: i32) -> i32;

    /// `vpx_codec_control(ctx, VP8E_SET_NOISE_SENSITIVITY, level)`.
    fn control_noise_sensitivity(&self, ctx: &mut Self::Context, level: i32) -> i32;

    /// `vpx_codec_control(ctx, VP9E_SET_ROW_MT, enable)`.
    fn control_vp9_row_mt(&self, ctx: &mut Self::Context, enable: i32) -> i32;

    /// `vpx_codec_control(ctx, VP9E_SET_TILE_COLUMNS, log2_columns)`.
    fn control_vp9_tile_columns(&self, ctx: &mut Self::Context, log2_columns: i32) -> i32;

    /// `vpx_codec_control(ctx, VP9E_SET_TUNE_CONTENT, VP9E_CONTENT_SCREEN)`.
    fn control_vp9_tune_content_screen(&self, ctx: &mut Self::Context) -> i32;

    /// `vpx_codec_control(ctx, VP9E_SET_AQ_MODE, mode)`.
    fn control_vp9_aq_mode(&self, ctx: &mut Self::Context, mode: i32) -> i32;

    /// `vpx_codec_control(ctx, VP8E_SET_ACTIVEMAP, map)`. `None` disables the map.
    fn control_active_map(&self, ctx: &mut Self::Context, map: Option<VpxActiveMap<'_>>) -> i32;

    /// `vpx_codec_control(ctx, VP8E_GET_LAST_QUANTIZER_64, &q)`. Returns the
    /// error code and the quantizer.
    fn control_last_quantizer(&self, ctx: &mut Self::Context) -> (i32, i32);

    /// `vpx_codec_encode()` with `VPX_DL_REALTIME`.
    fn encode(
        &self,
        ctx: &mut Self::Context,
        image: &mut Self::Image,
        pts: i64,
        duration: i64,
        force_key_frame: bool,
    ) -> i32;

    /// `vpx_codec_get_cx_data()`. `iter` is the iterator that libvpx keeps for
    /// the packets of one encode call, and it starts at 0.
    fn get_cx_data(&self, ctx: &mut Self::Context, iter: &mut usize) -> Option<VpxCxPacket>;
}
