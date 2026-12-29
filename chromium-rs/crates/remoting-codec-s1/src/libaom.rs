// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The calls of libaom that `webrtc_video_encoder_av1` makes.
//!
//! libaom is not ported. The encoder takes a type that implements [`Libaom`],
//! and the logic of the encoder is written around these calls.
//!
//! The constants below are the libaom values as the encoder uses them. They
//! were typed from the libaom headers and were not compared with the headers,
//! which are not in the source tree.

use crate::scoped_vpx_codec::VPX_CODEC_OK;

/// `AOM_CODEC_OK`: the success code of libaom calls. It is the same value as
/// `VPX_CODEC_OK`.
pub const AOM_CODEC_OK: i32 = VPX_CODEC_OK;

/// `AOM_USAGE_REALTIME`: the usage for `aom_codec_enc_config_default()`.
pub const AOM_USAGE_REALTIME: u32 = 1;

/// `AOM_RC_ONE_PASS`.
pub const AOM_RC_ONE_PASS: u32 = 0;

/// `AOM_CBR`: the rate control mode for constant bitrate.
pub const AOM_CBR: u32 = 1;

/// `AOM_KF_DISABLED`: key frames are not placed by the encoder.
pub const AOM_KF_DISABLED: u32 = 0;

/// `AOM_EFLAG_FORCE_KF`: the flag that forces a key frame.
pub const AOM_EFLAG_FORCE_KF: u32 = 1;

/// `AOM_FRAME_IS_KEY`: the flag of an encoded packet that is a key frame.
pub const AOM_FRAME_IS_KEY: u32 = 1;

/// `AOM_SUPERBLOCK_SIZE_64X64`: the superblock size that is used with more than
/// four threads.
pub const AOM_SUPERBLOCK_SIZE_64X64: i32 = 1;

/// `AOM_CONTENT_SCREEN`: the tune content for screen content.
pub const AOM_CONTENT_SCREEN: i32 = 1;

/// `aom_codec_enc_cfg_t`: the fields of the encoder configuration that the
/// port reads or sets. The default is all zeros.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AomEncConfig {
    pub g_w: u32,
    pub g_h: u32,
    pub g_threads: u32,
    pub g_profile: u32,
    pub g_input_bit_depth: u32,
    pub g_pass: u32,
    pub g_lag_in_frames: u32,
    pub g_error_resilient: u32,
    pub g_timebase: AomTimebase,
    pub kf_mode: u32,
    pub rc_max_quantizer: u32,
    pub rc_min_quantizer: u32,
    pub rc_dropframe_thresh: u32,
    pub rc_undershoot_pct: u32,
    pub rc_overshoot_pct: u32,
    pub rc_buf_initial_sz: u32,
    pub rc_buf_optimal_sz: u32,
    pub rc_buf_sz: u32,
    pub rc_end_usage: u32,
    pub rc_target_bitrate: u32,
}

/// `aom_rational_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AomTimebase {
    pub num: i32,
    pub den: i32,
}

/// `aom_img_fmt_t`: the formats that the encoder uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AomImgFmt {
    I420,
    I444,
}

/// One packet from `aom_codec_get_cx_data()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AomCxPacket {
    /// `AOM_CODEC_CX_FRAME_PKT`: the encoded bytes and the frame flags.
    Frame { buf: Vec<u8>, flags: u32 },
    /// Any other kind of packet.
    Other,
}

/// `aom_active_map_t`. A `None` map disables it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AomActiveMap<'a> {
    pub active_map: &'a [u8],
    pub rows: u32,
    pub cols: u32,
}

/// The `aom_codec_control()` IDs that the AV1 encoder sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AomControl {
    CpuUsed,
    AqMode,
    RowMt,
    SuperblockSize,
    TileColumns,
    TileRows,
    TuneContent,
    EnablePalette,
    EnableIntrabc,
    EnableTplModel,
    DeltaqMode,
    EnableOrderHint,
    EnableObmc,
    EnableWarpedMotion,
    EnableGlobalMotion,
    EnableRefFrameMvs,
    EnableCflIntra,
    EnableSmoothIntra,
    EnableAngleDelta,
    EnableFilterIntra,
    IntraDefaultTxOnly,
    EnableCdef,
    NoiseSensitivity,
    EnablePaethIntra,
    EnableQm,
    EnableRectPartitions,
    EnableRestoration,
    EnableSmoothInterintra,
    EnableTx64,
    MaxReferenceFrames,
    CdfUpdateMode,
}

/// `aom_codec_ctx_t`, which is released with [`AomCodec::destroy`].
pub trait AomCodec {
    /// `aom_codec_destroy()`. Returns `AOM_CODEC_OK` or an error code.
    fn destroy(&mut self) -> i32;
}

/// `aom_image_t`: an image that the encoder reads from.
pub trait AomImage {
    /// `d_w`.
    fn d_w(&self) -> i32;

    /// `d_h`.
    fn d_h(&self) -> i32;

    /// `fmt`.
    fn fmt(&self) -> AomImgFmt;

    /// `stride[plane]`.
    fn stride(&self, plane: usize) -> i32;

    /// `planes[0..3]`, mutably. Each plane is at least `stride * rows` bytes.
    fn planes_mut(&mut self) -> [&mut [u8]; 3];
}

/// The libaom functions that the AV1 encoder uses.
pub trait Libaom {
    /// `aom_codec_ctx_t`.
    type Context: AomCodec;

    /// `aom_image_t`.
    type Image: AomImage;

    /// `aom_codec_enc_config_default()` for AV1 with `usage`. `Err` is the error
    /// code.
    fn enc_config_default(&self, usage: u32) -> Result<AomEncConfig, i32>;

    /// `aom_codec_enc_init()`. `Err` is the error code, and no context is made.
    fn enc_init(&self, config: &AomEncConfig) -> Result<Self::Context, i32>;

    /// `aom_codec_enc_config_set()`.
    fn enc_config_set(&self, ctx: &mut Self::Context, config: &AomEncConfig) -> i32;

    /// `aom_img_alloc()`. `None` when it fails.
    fn img_alloc(&self, fmt: AomImgFmt, width: i32, height: i32, align: i32)
        -> Option<Self::Image>;

    /// `aom_codec_control(ctx, id, value)`.
    fn control(&self, ctx: &mut Self::Context, id: AomControl, value: i32) -> i32;

    /// `aom_codec_control(ctx, AOME_SET_ACTIVEMAP, map)`. `None` disables the map.
    fn control_active_map(&self, ctx: &mut Self::Context, map: Option<AomActiveMap<'_>>) -> i32;

    /// `aom_codec_control(ctx, AOME_GET_LAST_QUANTIZER_64, &q)`. Returns the error
    /// code and the quantizer.
    fn control_last_quantizer(&self, ctx: &mut Self::Context) -> (i32, i32);

    /// `aom_codec_encode()`.
    fn encode(
        &self,
        ctx: &mut Self::Context,
        image: &mut Self::Image,
        pts: i64,
        duration: i64,
        force_key_frame: bool,
    ) -> i32;

    /// `aom_codec_get_cx_data()`. `iter` starts at 0.
    fn get_cx_data(&self, ctx: &mut Self::Context, iter: &mut usize) -> Option<AomCxPacket>;
}
