// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/svc_layers.h` and `media/gpu/svc_layers.cc`.
//!
//! `SVCLayers` decides, for each spatial and temporal layer of a scalable
//! stream, whether the frame is a key frame, which reference slots it
//! refreshes and reads, and what the VP9 or generic SVC metadata says. The
//! metadata is written through `SvcMetadata`, which holds a mutable reference
//! to either metadata type, as the C++ `std::variant` of pointers does.

use media_base_s5::video_bitrate_allocation::{
    VideoBitrateAllocation, MAX_SPATIAL_LAYERS, MAX_TEMPORAL_LAYERS,
};
use media_base_s8::svc_scalability_mode::SVCInterLayerPredMode;
use net_url_request_s2::video_encode_accelerator::{SvcGenericMetadata, Vp9Metadata};
use ui_gfx_s1::geometry::Size;
use vp9_parser::NUM_REF_FRAMES;

/// `kMaxNumUsedRefFramesEachSpatialLayer`: each spatial layer uses two slots.
const MAX_NUM_USED_REF_FRAMES_EACH_SPATIAL_LAYER: usize = 2;
/// `FrameFlags`: whether a slot is read (`REFERENCE`) or written (`UPDATE`).
const FRAME_FLAGS_NONE: u8 = 0;
const FRAME_FLAGS_REFERENCE: u8 = 1;
const FRAME_FLAGS_UPDATE: u8 = 2;
const FRAME_FLAGS_REFERENCE_AND_UPDATE: u8 = FRAME_FLAGS_REFERENCE | FRAME_FLAGS_UPDATE;

/// The metadata that `SVCLayers::get_picture_param_and_metadata` fills in: the
/// VP9 metadata or the generic SVC metadata (`std::variant<Vp9Metadata*,
/// SVCGenericMetadata*>` in C++).
#[derive(Debug)]
pub enum SvcMetadata<'a> {
    /// VP9 metadata for the encoder.
    Vp9(&'a mut Vp9Metadata),
    /// Generic SVC metadata.
    Generic(&'a mut SvcGenericMetadata),
}

/// The configuration of the layers of a frame: the references and refreshes
/// of one temporal pattern step (`FrameConfig` in C++).
#[derive(Clone, Copy, Debug)]
struct FrameConfig {
    layer_index: usize,
    buffer_flags: [u8; MAX_NUM_USED_REF_FRAMES_EACH_SPATIAL_LAYER],
    temporal_up_switch: bool,
}

impl FrameConfig {
    const fn new(layer_index: usize, first: u8, second: u8, temporal_up_switch: bool) -> Self {
        Self {
            layer_index,
            buffer_flags: [first, second],
            temporal_up_switch,
        }
    }

    /// The reference slots read by the spatial layer `spatial_idx`.
    ///
    /// SVCLayers uses 2 reference frame slots for each spatial layer, and
    /// totally uses up to 6 reference frame slots. SL0 uses the first two (0,
    /// 1) slots, SL1 uses middle two (2, 3) slots, and SL2 uses last two (4,
    /// 5) slots.
    fn get_ref_frame_indices(&self, spatial_idx: usize) -> Vec<u8> {
        self.indices_with_flag(spatial_idx, FRAME_FLAGS_REFERENCE)
    }

    /// The reference slots refreshed by the spatial layer `spatial_idx`.
    fn get_refresh_indices(&self, spatial_idx: usize) -> Vec<u8> {
        self.indices_with_flag(spatial_idx, FRAME_FLAGS_UPDATE)
    }

    fn indices_with_flag(&self, spatial_idx: usize, flag: u8) -> Vec<u8> {
        let mut indices = Vec::new();
        for (i, buffer_flags) in self.buffer_flags.iter().enumerate() {
            if buffer_flags & flag != 0 {
                // The C++ converts a `size_t` to `uint8_t` here.
                indices.push(i.wrapping_add(
                    MAX_NUM_USED_REF_FRAMES_EACH_SPATIAL_LAYER.wrapping_mul(spatial_idx),
                ) as u8);
            }
        }
        indices
    }
}

/// `GetFrameConfig`: the frame configuration of the temporal pattern for
/// `num_temporal_layers`, at `frame_num`.
///
/// # Panics
///
/// Panics if `num_temporal_layers` is not 1, 2 or 3 (the C++ `NOTREACHED`).
fn get_frame_config(num_temporal_layers: usize, frame_num: usize) -> FrameConfig {
    match num_temporal_layers {
        1 => {
            // In this case, the number of spatial layers must great than 1.
            // TL0 references and updates the 'first' buffer.
            // [TL0]---[TL0]
            FrameConfig::new(0, FRAME_FLAGS_REFERENCE_AND_UPDATE, FRAME_FLAGS_NONE, true)
        }
        2 => {
            // TL0 references and updates the 'first' buffer.
            // TL1 references 'first' buffer.
            //      [TL1]
            //     /
            // [TL0]-----[TL0]
            const TL2_PATTERN: [FrameConfig; 2] = [
                FrameConfig::new(0, FRAME_FLAGS_REFERENCE_AND_UPDATE, FRAME_FLAGS_NONE, true),
                FrameConfig::new(1, FRAME_FLAGS_REFERENCE, FRAME_FLAGS_NONE, true),
            ];
            TL2_PATTERN[frame_num % TL2_PATTERN.len()]
        }
        3 => {
            // TL0 references and updates the 'first' buffer.
            // TL1 references 'first' and updates 'second'.
            // TL2 references either 'first' or 'second' buffer.
            //    [TL2]      [TL2]
            //    _/   [TL1]--/
            //   /_______/
            // [TL0]--------------[TL0]
            const TL3_PATTERN: [FrameConfig; 4] = [
                FrameConfig::new(0, FRAME_FLAGS_REFERENCE_AND_UPDATE, FRAME_FLAGS_NONE, true),
                FrameConfig::new(2, FRAME_FLAGS_REFERENCE, FRAME_FLAGS_NONE, true),
                FrameConfig::new(1, FRAME_FLAGS_REFERENCE, FRAME_FLAGS_UPDATE, true),
                FrameConfig::new(2, FRAME_FLAGS_NONE, FRAME_FLAGS_REFERENCE, false),
            ];
            TL3_PATTERN[frame_num % TL3_PATTERN.len()]
        }
        _ => panic!("unsupported number of temporal layers: {num_temporal_layers}"),
    }
}

/// Checks that all the bitrate values in the active layers range are not zero,
/// and all the ones in non active layers range are zero.
fn validate_bitrates(
    bitrate_allocation: &VideoBitrateAllocation,
    begin_active_spatial_layer: usize,
    end_active_spatial_layer: usize,
    num_temporal_layers: usize,
) -> bool {
    for sid in 0..MAX_SPATIAL_LAYERS {
        for tid in 0..MAX_TEMPORAL_LAYERS {
            let is_active = bitrate_allocation.get_bitrate_bps(sid, tid) > 0;
            let expected_active = begin_active_spatial_layer <= sid
                && sid < end_active_spatial_layer
                && tid < num_temporal_layers;
            if is_active != expected_active {
                return false;
            }
        }
    }
    true
}

/// The active layers of an allocation: the spatial range and the number of
/// temporal layers whose bitrate is not zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveLayers {
    begin_active_spatial_layer: usize,
    end_active_spatial_layer: usize,
    num_temporal_layers: usize,
}

/// Fills the spatial layers range and the number of temporal layers whose
/// bitrate is not zero. Returns `None` if the allocation is invalid.
///
/// The active spatial layer does not have to start with the bottom one, but
/// the active temporal layer must start with the bottom one. In other words,
/// if the spatial layer `spatial_index` is active, then
/// `get_bitrate_bps(spatial_index, 0)` must not be zero.
fn validate_and_get_active_layers(
    bitrate_allocation: &VideoBitrateAllocation,
) -> Option<ActiveLayers> {
    if bitrate_allocation.get_sum_bps() == 0 {
        return None;
    }

    let mut begin_active_spatial_layer = 0;
    let mut end_active_spatial_layer = 0;
    let mut num_temporal_layers = 0;

    for sid in 0..MAX_SPATIAL_LAYERS {
        if bitrate_allocation.get_bitrate_bps(sid, 0) != 0 {
            begin_active_spatial_layer = sid;
            break;
        }
    }
    for sid in (begin_active_spatial_layer..MAX_SPATIAL_LAYERS).rev() {
        if bitrate_allocation.get_bitrate_bps(sid, 0) != 0 {
            end_active_spatial_layer = sid + 1;
            break;
        }
    }

    if end_active_spatial_layer == 0 {
        return None;
    }

    // This assumes the number of temporal layers are the same in all the
    // spatial layers.
    for tid in (0..MAX_TEMPORAL_LAYERS).rev() {
        if bitrate_allocation.get_bitrate_bps(begin_active_spatial_layer, tid) != 0 {
            num_temporal_layers = tid + 1;
            break;
        }
    }

    if !validate_bitrates(
        bitrate_allocation,
        begin_active_spatial_layer,
        end_active_spatial_layer,
        num_temporal_layers,
    ) {
        return None;
    }
    Some(ActiveLayers {
        begin_active_spatial_layer,
        end_active_spatial_layer,
        num_temporal_layers,
    })
}

/// `CHECK`-style conversion to `uint8_t` (`base::checked_cast`).
///
/// # Panics
///
/// Panics if `value` does not fit in a `u8`.
fn checked_cast_u8(value: usize) -> u8 {
    match u8::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("{value} does not fit in uint8_t"),
    }
}

/// The configuration of an `SVCLayers`. It cannot be changed after creation.
/// If the active spatial layers or the number of temporal layers change, a
/// client creates a new `SVCLayers` with the new `Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The resolutions in spatial layers. This includes resolutions in
    /// inactive layers.
    pub spatial_layer_resolutions: Vec<Size>,
    /// The first active spatial layer index.
    pub begin_active_layer: usize,
    /// The last active spatial layer index plus one.
    pub end_active_layer: usize,
    /// The number of temporal layers.
    pub num_temporal_layers: usize,
    /// The active spatial layer resolutions, that is
    /// `spatial_layer_resolutions[begin_active_layer..end_active_layer]`.
    pub active_spatial_layer_resolutions: Vec<Size>,
    /// The inter-layer prediction mode.
    pub inter_layer_pred: SVCInterLayerPredMode,
}

impl Config {
    /// Creates a configuration. The active resolutions are copied from
    /// `spatial_layer_resolutions[begin_active_layer..end_active_layer]`.
    ///
    /// # Panics
    ///
    /// Panics if `begin_active_layer` is greater than `end_active_layer`, or
    /// `end_active_layer` is greater than the number of spatial layers.
    pub fn new(
        spatial_layer_resolutions: Vec<Size>,
        begin_active_layer: usize,
        end_active_layer: usize,
        num_temporal_layers: usize,
        inter_layer_pred: SVCInterLayerPredMode,
    ) -> Self {
        assert!(begin_active_layer <= end_active_layer);
        assert!(end_active_layer <= spatial_layer_resolutions.len());
        let active_spatial_layer_resolutions =
            spatial_layer_resolutions[begin_active_layer..end_active_layer].to_vec();
        Self {
            spatial_layer_resolutions,
            begin_active_layer,
            end_active_layer,
            num_temporal_layers,
            active_spatial_layer_resolutions,
            inter_layer_pred,
        }
    }
}

/// The parameters used for encoding the current frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureParam {
    /// Whether the frame is a key frame.
    pub key_frame: bool,
    /// The size of the frame.
    pub frame_size: Size,
    /// The reference slots that the frame refreshes, one bit each.
    pub refresh_frame_flags: u8,
    /// The reference slots that the frame reads.
    pub reference_frame_indices: Vec<u8>,
}

/// Manages the spatial and temporal layers of a scalable VP9 or H.264 stream.
#[derive(Clone, Debug)]
pub struct SVCLayers {
    config: Config,
    /// The spatial layer of the next frame, an index into the active layers.
    spatial_idx: usize,
    /// The frame number since the last frame containing keyframe. It is
    /// incremented after `post_encode` on the top spatial index.
    frame_num: usize,
    /// The `frame_num` of reference frames. This is used to compute `p_diff`.
    /// It starts at zero; the C++ leaves it uninitialized.
    frame_num_ref_frames: [usize; NUM_REF_FRAMES],
}

impl SVCLayers {
    /// The most temporal layers that the SVC pattern uses.
    pub const MAX_TEMPORAL_LAYERS: usize = 3;
    /// The most spatial layers that the SVC pattern uses.
    pub const MAX_SPATIAL_LAYERS: usize = 3;

    /// Creates the layers for `config`.
    pub fn new(config: Config) -> Self {
        Self {
            config,
            spatial_idx: 0,
            frame_num: 0,
            frame_num_ref_frames: [0; NUM_REF_FRAMES],
        }
    }

    /// Returns whether the bitrate allocation needs new layers. The first
    /// value is false when the allocation is invalid, or when it asks for more
    /// spatial layers than the configuration has. The second value is the new
    /// layers when the active layers or the number of temporal layers change,
    /// and `None` otherwise.
    ///
    /// When the active spatial layers do not start with the bottom one, the
    /// bitrates of the allocation are moved down, so that they start with zero.
    ///
    /// # Panics
    ///
    /// Panics if a bitrate of an active layer that is moved is zero (the C++
    /// `CHECK_NE`).
    pub fn recreate_svc_layers_if_needed(
        &self,
        bitrate_allocation: &mut VideoBitrateAllocation,
    ) -> (bool, Option<Box<SVCLayers>>) {
        let Some(active) = validate_and_get_active_layers(bitrate_allocation) else {
            // Invalid active layer. See `validate_and_get_active_layers`.
            return (false, None);
        };
        let ActiveLayers {
            begin_active_spatial_layer,
            end_active_spatial_layer,
            num_temporal_layers,
        } = active;

        let old_config = self.config();
        if end_active_spatial_layer > old_config.spatial_layer_resolutions.len()
            || end_active_spatial_layer - begin_active_spatial_layer
                > old_config.spatial_layer_resolutions.len()
        {
            return (false, None);
        }

        // Change VideoBitrateAllocation so that the active spatial layers start
        // with 0. This is necessary for the software rate controller.
        if begin_active_spatial_layer > 0 {
            for sid in begin_active_spatial_layer..end_active_spatial_layer {
                for tid in 0..num_temporal_layers {
                    let bitrate = bitrate_allocation.get_bitrate_bps(sid, tid);
                    assert_ne!(bitrate, 0);
                    // The return value is not used, as in the C++.
                    let _ = bitrate_allocation.set_bitrate(
                        sid - begin_active_spatial_layer,
                        tid,
                        bitrate,
                    );
                    let _ = bitrate_allocation.set_bitrate(sid, tid, 0);
                }
            }
        }

        // Only updating the number of temporal layers does not have to force a
        // key frame. But the C++ produces one in that case too, to keep the
        // code simple, since such updates are rare.
        if old_config.begin_active_layer != begin_active_spatial_layer
            || old_config.end_active_layer != end_active_spatial_layer
            || old_config.num_temporal_layers != num_temporal_layers
        {
            let svc_layers = SVCLayers::new(Config::new(
                old_config.spatial_layer_resolutions.clone(),
                begin_active_spatial_layer,
                end_active_spatial_layer,
                num_temporal_layers,
                old_config.inter_layer_pred,
            ));
            return (true, Some(Box::new(svc_layers)));
        }

        (true, None)
    }

    /// Returns whether the current frame shall be encoded as a key frame. The
    /// result stays the same until `reset` or `post_encode` is called.
    ///
    /// # Panics
    ///
    /// Panics if the frame is not the first one of a key picture and the
    /// inter-layer prediction is not `Off`, and the active layers are more than
    /// one (the C++ `CHECK`).
    pub fn is_key_frame(&self) -> bool {
        if self.frame_num != 0 {
            return false;
        }
        if self.config.inter_layer_pred == SVCInterLayerPredMode::OnKeyPic {
            return self.spatial_idx == 0;
        }

        assert!(
            self.config.active_spatial_layer_resolutions.len() == 1
                || self.config.inter_layer_pred == SVCInterLayerPredMode::Off
        );
        true
    }

    /// Gets the `PictureParam` for the current frame and fills the metadata.
    ///
    /// The metadata for the generic SVC spec has `follow_svc_spec` set, since
    /// `SVCLayers` follows the WebRTC SVC spec, so it does not use the
    /// reference and refresh flags of the generic metadata.
    pub fn get_picture_param_and_metadata(
        &self,
        picture_param: &mut PictureParam,
        mut metadata: SvcMetadata<'_>,
    ) {
        picture_param.frame_size = self.config.active_spatial_layer_resolutions[self.spatial_idx];

        if let SvcMetadata::Generic(svc_metadata) = &mut metadata {
            svc_metadata.follow_svc_spec = true;
        }

        if self.frame_num == 0 {
            self.fill_metadata_for_first_frame(
                &mut metadata,
                &mut picture_param.key_frame,
                &mut picture_param.refresh_frame_flags,
                &mut picture_param.reference_frame_indices,
            );
            return;
        }

        picture_param.key_frame = false;
        self.fill_metadata_for_non_first_frame(
            &mut metadata,
            &mut picture_param.refresh_frame_flags,
            &mut picture_param.reference_frame_indices,
        );
    }

    /// Resets the current spatial layer stream. This can be called before
    /// encoding the SVC frame.
    ///
    /// # Panics
    ///
    /// Panics if the current spatial layer is not the first one (the C++
    /// `CHECK_EQ`).
    pub fn reset(&mut self) {
        assert_eq!(self.spatial_idx, 0);
        self.frame_num = 0;
        self.frame_num_ref_frames = [0; NUM_REF_FRAMES];
    }

    /// Moves to the next frame by changing `spatial_idx` and `frame_num`, and
    /// updates `frame_num_ref_frames` by `refresh_frame_flags`.
    pub fn post_encode(&mut self, refresh_frame_flags: u8) {
        for i in 0..NUM_REF_FRAMES {
            if (u32::from(refresh_frame_flags) >> i) & 1 == 1 {
                self.frame_num_ref_frames[i] = self.frame_num;
            }
        }

        self.spatial_idx += 1;
        if self.spatial_idx == self.config.active_spatial_layer_resolutions.len() {
            self.spatial_idx = 0;
            self.frame_num += 1;
        }
    }

    /// The currently used configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The spatial index of the current frame.
    pub fn spatial_idx(&self) -> usize {
        self.spatial_idx
    }

    /// The frame number of the current frame.
    pub fn frame_num(&self) -> usize {
        self.frame_num
    }

    /// Fills the metadata for the first frame, i.e. `frame_num` = 0.
    ///
    /// # Panics
    ///
    /// Panics if `frame_num` is not zero (the C++ `CHECK_EQ`).
    fn fill_metadata_for_first_frame(
        &self,
        metadata: &mut SvcMetadata<'_>,
        key_frame: &mut bool,
        refresh_frame_flags: &mut u8,
        reference_frame_indices: &mut Vec<u8>,
    ) {
        assert_eq!(self.frame_num, 0);

        // Taking L3Tx as example, the refresh indices and the reference frame
        // indices are as follows.
        //
        // kOnKeyPic       | refresh_indices          | reference_frame_indices |
        //   L0 (keyframe) | {0, 1, 2, 3, 4, 5, 6, 7} | {}                      |
        //   L1            | {2}                      | {0}                     |
        //   L2            | {4}                      | {2}                     |
        //
        // KOff
        //   L0 (keyframe) | {0, 1, 2, 3, 4, 5, 6, 7} | {}                      |
        //   L1 (keyframe) | {2}                      | {}                      |
        //   L2 (keyframe) | {4}                      | {}                      |
        if self.spatial_idx == 0 {
            *key_frame = true;
            *refresh_frame_flags = 0xff;
            *reference_frame_indices = Vec::new();
        } else {
            *key_frame = self.config.inter_layer_pred == SVCInterLayerPredMode::Off;
            // The C++ shifts an int and stores it in a uint8_t: a shift of
            // eight or more gives zero in the stored value.
            let shift = self.spatial_idx * MAX_NUM_USED_REF_FRAMES_EACH_SPATIAL_LAYER;
            *refresh_frame_flags = 1u32
                .checked_shl(u32::try_from(shift).unwrap_or(u32::MAX))
                .unwrap_or(0) as u8;
            *reference_frame_indices = Vec::new();
            if self.config.inter_layer_pred == SVCInterLayerPredMode::OnKeyPic {
                reference_frame_indices.push(checked_cast_u8(
                    (self.spatial_idx - 1) * MAX_NUM_USED_REF_FRAMES_EACH_SPATIAL_LAYER,
                ));
            }
        }

        match metadata {
            SvcMetadata::Generic(svc_metadata) => {
                svc_metadata.temporal_idx = 0;
                svc_metadata.spatial_idx = self.spatial_idx as u8;
            }
            SvcMetadata::Vp9(vp9_metadata) => {
                // Since this is the first frame, there is no reference frame in
                // the same spatial layer.
                vp9_metadata.inter_pic_predicted = false;
                // The first frame is TL0 and references no frame.
                vp9_metadata.temporal_up_switch = true;

                vp9_metadata.end_of_picture = self.is_last_spatial_layer();

                if self.config.inter_layer_pred == SVCInterLayerPredMode::OnKeyPic {
                    vp9_metadata.referenced_by_upper_spatial_layers = !vp9_metadata.end_of_picture;
                    vp9_metadata.reference_lower_spatial_layers = self.spatial_idx != 0;
                } else {
                    vp9_metadata.referenced_by_upper_spatial_layers = false;
                    vp9_metadata.reference_lower_spatial_layers = false;
                }

                vp9_metadata.temporal_idx = 0;
                vp9_metadata.spatial_idx = self.spatial_idx as u8;

                if *key_frame {
                    vp9_metadata.spatial_layer_resolutions =
                        self.config.active_spatial_layer_resolutions.clone();
                    vp9_metadata.begin_active_spatial_layer_index =
                        checked_cast_u8(self.config.begin_active_layer);
                    vp9_metadata.end_active_spatial_layer_index =
                        checked_cast_u8(self.config.end_active_layer);
                }
            }
        }
    }

    /// Fills the metadata for the second and later frames, i.e. `frame_num`
    /// is not zero.
    ///
    /// # Panics
    ///
    /// Panics if `frame_num` is zero (the C++ `CHECK_NE`).
    fn fill_metadata_for_non_first_frame(
        &self,
        metadata: &mut SvcMetadata<'_>,
        refresh_frame_flags: &mut u8,
        reference_frame_indices: &mut Vec<u8>,
    ) {
        assert_ne!(self.frame_num, 0);

        let frame_config = get_frame_config(self.config.num_temporal_layers, self.frame_num);
        *refresh_frame_flags = 0;
        for i in frame_config.get_refresh_indices(self.spatial_idx) {
            // A shift of 32 or more gives zero.
            *refresh_frame_flags |= 1u32.checked_shl(u32::from(i)).unwrap_or(0) as u8;
        }

        *reference_frame_indices = frame_config.get_ref_frame_indices(self.spatial_idx);

        match metadata {
            SvcMetadata::Generic(svc_metadata) => {
                svc_metadata.temporal_idx = frame_config.layer_index as u8;
                svc_metadata.spatial_idx = self.spatial_idx as u8;
            }
            SvcMetadata::Vp9(vp9_metadata) => {
                vp9_metadata.inter_pic_predicted = !reference_frame_indices.is_empty();
                vp9_metadata.temporal_up_switch = frame_config.temporal_up_switch;

                // No reference between spatial layers in kOnKeyPic (frame_num
                // != 0) and kOff.
                vp9_metadata.referenced_by_upper_spatial_layers = false;
                vp9_metadata.reference_lower_spatial_layers = false;

                vp9_metadata.end_of_picture = self.is_last_spatial_layer();

                vp9_metadata.temporal_idx = frame_config.layer_index as u8;
                vp9_metadata.spatial_idx = self.spatial_idx as u8;

                for &i in reference_frame_indices.iter() {
                    let ref_frame_num = self.frame_num_ref_frames[usize::from(i)];
                    // The C++ subtraction wraps, and the checked cast then
                    // fails. The wrapping subtraction does the same here.
                    let p_diff = checked_cast_u8(self.frame_num.wrapping_sub(ref_frame_num));
                    vp9_metadata.p_diffs.push(p_diff);
                }
            }
        }
    }

    /// Whether the current spatial layer is the last active one.
    fn is_last_spatial_layer(&self) -> bool {
        self.config
            .active_spatial_layer_resolutions
            .len()
            .checked_sub(1)
            == Some(self.spatial_idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_ENCODE_WIDTH: i32 = 1280;
    const DEFAULT_ENCODE_HEIGHT: i32 = 720;
    const SPATIAL_LAYER_RESOLUTION_DENOM: [i32; 3] = [4, 2, 1];

    fn get_default_svc_resolution(spatial_index: usize) -> Size {
        let denom = SPATIAL_LAYER_RESOLUTION_DENOM[spatial_index];
        Size::new(DEFAULT_ENCODE_WIDTH / denom, DEFAULT_ENCODE_HEIGHT / denom)
    }

    fn get_default_svc_resolutions(num_spatial_layers: usize) -> Vec<Size> {
        (0..num_spatial_layers)
            .map(get_default_svc_resolution)
            .collect()
    }

    fn get_default_svc_layers_to_config(
        num_spatial_layers: usize,
        num_temporal_layers: usize,
        inter_layer_pred: SVCInterLayerPredMode,
    ) -> Config {
        let resolutions = get_default_svc_resolutions(num_spatial_layers);
        let end = resolutions.len();
        Config::new(resolutions, 0, end, num_temporal_layers, inter_layer_pred)
    }

    fn get_temporal_index(num_temporal_layers: usize, frame_num: usize) -> u8 {
        const TEMPORAL_INDICES: [[u8; 4]; 3] = [[0, 0, 0, 0], [0, 1, 0, 1], [0, 2, 1, 2]];
        assert!((1..=3).contains(&num_temporal_layers));
        TEMPORAL_INDICES[num_temporal_layers - 1][frame_num % 4]
    }

    /// A reference slot: the frame number and the metadata of the frame that
    /// refreshed it.
    #[derive(Clone)]
    struct Vp9RefFrame {
        frame_num: usize,
        metadata: Vp9Metadata,
    }

    fn verify_vp9_reference_frame(
        metadata: &Vp9Metadata,
        frame_num: usize,
        ref_frame: &Vp9RefFrame,
        inter_layer_pred: SVCInterLayerPredMode,
    ) {
        let ref_metadata = &ref_frame.metadata;
        let ref_spatial_index = ref_metadata.spatial_idx;

        // In key picture, upper spatial layers must refer the lower spatial
        // layer. Or referenced frames must be in the same spatial layer.
        if frame_num == 0 && inter_layer_pred == SVCInterLayerPredMode::OnKeyPic {
            assert_eq!(ref_spatial_index, metadata.spatial_idx - 1);
            assert!(metadata.p_diffs.is_empty());
        } else {
            assert_eq!(ref_spatial_index, metadata.spatial_idx);
            let expected_p_diffs = vec![u8::try_from(frame_num - ref_frame.frame_num).unwrap()];
            assert_eq!(metadata.p_diffs, expected_p_diffs);
        }

        let ref_temporal_index = ref_metadata.temporal_idx;
        assert!(ref_temporal_index <= metadata.temporal_idx);
        assert_eq!(metadata.temporal_up_switch, ref_metadata.temporal_idx == 0);
    }

    fn verify_vp9_kscv_frame(
        picture_param: &PictureParam,
        metadata: &Vp9Metadata,
        ref_frames: &[Option<Vp9RefFrame>; NUM_REF_FRAMES],
        frame_num: usize,
        num_spatial_layers: usize,
        expected_begin_active_layer: usize,
        expected_end_active_layer: usize,
    ) {
        let temporal_index = metadata.temporal_idx;
        let spatial_index = metadata.spatial_idx;

        assert_eq!(
            picture_param.key_frame,
            frame_num == 0 && spatial_index == 0
        );
        assert_eq!(
            metadata.end_of_picture,
            usize::from(spatial_index) == num_spatial_layers - 1
        );

        if picture_param.key_frame {
            assert_eq!(spatial_index, 0);
            assert_eq!(temporal_index, 0);
            assert!(!metadata.inter_pic_predicted);
            assert!(metadata.temporal_up_switch);
            assert_eq!(
                metadata.referenced_by_upper_spatial_layers,
                num_spatial_layers > 1
            );
            assert!(!metadata.reference_lower_spatial_layers);
            assert_eq!(
                metadata.spatial_layer_resolutions,
                get_default_svc_resolutions(num_spatial_layers)
            );
            assert_eq!(
                usize::from(metadata.begin_active_spatial_layer_index),
                expected_begin_active_layer
            );
            assert_eq!(
                usize::from(metadata.end_active_spatial_layer_index),
                expected_end_active_layer
            );
            assert!(metadata.p_diffs.is_empty());
            assert_eq!(
                picture_param.frame_size,
                get_default_svc_resolution(usize::from(spatial_index))
            );
            assert_eq!(picture_param.refresh_frame_flags, 0xff);
            assert!(picture_param.reference_frame_indices.is_empty());
            return;
        }

        assert_eq!(
            picture_param.frame_size,
            get_default_svc_resolution(usize::from(spatial_index))
        );
        // Six slots at most in the reference pool are used in spatial/temporal
        // layer encoding. Additionally, a non-keyframe must reference some
        // frames. `ref_frames_used` is {true, false, false}: a frame in a key
        // picture references one lower spatial layer, and otherwise the frame
        // references only one frame in the same spatial layer.
        assert_eq!(u32::from(picture_param.refresh_frame_flags) & !0b11_1111, 0);
        assert_eq!(picture_param.reference_frame_indices.len(), 1);
        assert_eq!(metadata.inter_pic_predicted, !metadata.p_diffs.is_empty());
        assert_eq!(metadata.inter_pic_predicted, frame_num != 0);
        if frame_num == 0 {
            assert!(metadata.reference_lower_spatial_layers);
            assert_eq!(
                metadata.referenced_by_upper_spatial_layers,
                usize::from(spatial_index) + 1 != num_spatial_layers
            );
        } else {
            assert!(!metadata.referenced_by_upper_spatial_layers);
            assert!(!metadata.reference_lower_spatial_layers);
        }
        assert!(metadata.spatial_layer_resolutions.is_empty());

        // Check that the current frame doesn't reference upper layer frames.
        let ref_frame = ref_frames[usize::from(picture_param.reference_frame_indices[0])]
            .as_ref()
            .unwrap();
        verify_vp9_reference_frame(
            metadata,
            frame_num,
            ref_frame,
            SVCInterLayerPredMode::OnKeyPic,
        );
    }

    fn verify_vp9_smode_frame(
        picture_param: &PictureParam,
        metadata: &Vp9Metadata,
        ref_frames: &[Option<Vp9RefFrame>; NUM_REF_FRAMES],
        frame_num: usize,
        num_spatial_layers: usize,
        expected_begin_active_layer: usize,
        expected_end_active_layer: usize,
    ) {
        let temporal_index = metadata.temporal_idx;
        let spatial_index = metadata.spatial_idx;

        assert_eq!(picture_param.key_frame, frame_num == 0);
        assert_eq!(
            metadata.end_of_picture,
            usize::from(spatial_index) == num_spatial_layers - 1
        );

        if picture_param.key_frame {
            assert_eq!(temporal_index, 0);
            assert!(!metadata.inter_pic_predicted);
            assert!(metadata.temporal_up_switch);
            assert!(!metadata.referenced_by_upper_spatial_layers);
            assert!(!metadata.reference_lower_spatial_layers);
            assert_eq!(
                metadata.spatial_layer_resolutions,
                get_default_svc_resolutions(num_spatial_layers)
            );
            assert_eq!(
                usize::from(metadata.begin_active_spatial_layer_index),
                expected_begin_active_layer
            );
            assert_eq!(
                usize::from(metadata.end_active_spatial_layer_index),
                expected_end_active_layer
            );
            assert!(metadata.p_diffs.is_empty());
            assert_eq!(
                picture_param.frame_size,
                get_default_svc_resolution(usize::from(spatial_index))
            );
            if spatial_index == 0 {
                assert_eq!(picture_param.refresh_frame_flags, 0xff);
            } else {
                assert_eq!(
                    u32::from(picture_param.refresh_frame_flags),
                    0x1u32 << (usize::from(spatial_index) * 2)
                );
            }
            assert!(picture_param.reference_frame_indices.is_empty());
            return;
        }

        assert_eq!(
            picture_param.frame_size,
            get_default_svc_resolution(usize::from(spatial_index))
        );
        assert_eq!(u32::from(picture_param.refresh_frame_flags) & !0b11_1111, 0);
        assert_eq!(picture_param.reference_frame_indices.len(), 1);
        assert!(metadata.inter_pic_predicted);
        assert!(!metadata.referenced_by_upper_spatial_layers);
        assert!(!metadata.reference_lower_spatial_layers);
        assert!(metadata.spatial_layer_resolutions.is_empty());

        // Check that the current frame doesn't reference upper layer frames.
        let ref_frame = ref_frames[usize::from(picture_param.reference_frame_indices[0])]
            .as_ref()
            .unwrap();
        verify_vp9_reference_frame(metadata, frame_num, ref_frame, SVCInterLayerPredMode::Off);
    }

    /// Supports both the kSVC and the S-mode SVC frame verification.
    fn verify_av1_svc_frame(
        picture_param: &PictureParam,
        metadata: &SvcGenericMetadata,
        ref_frames: &[Option<SvcGenericMetadata>; NUM_REF_FRAMES],
        frame_num: usize,
        inter_layer_pred: SVCInterLayerPredMode,
    ) {
        let temporal_index = metadata.temporal_idx;
        let spatial_index = metadata.spatial_idx;

        let s_mode = inter_layer_pred == SVCInterLayerPredMode::Off;
        if s_mode {
            assert_eq!(picture_param.key_frame, frame_num == 0);
        } else {
            assert_eq!(
                picture_param.key_frame,
                frame_num == 0 && spatial_index == 0
            );
        }

        if picture_param.key_frame {
            assert_eq!(temporal_index, 0);
            assert_eq!(
                picture_param.frame_size,
                get_default_svc_resolution(usize::from(spatial_index))
            );
            assert!(picture_param.reference_frame_indices.is_empty());
            if s_mode && spatial_index != 0 {
                assert_eq!(
                    u32::from(picture_param.refresh_frame_flags),
                    0x1u32 << (usize::from(spatial_index) * 2)
                );
            } else {
                assert_eq!(picture_param.refresh_frame_flags, 0xff);
            }
            return;
        }

        assert_eq!(
            picture_param.frame_size,
            get_default_svc_resolution(usize::from(spatial_index))
        );
        assert_eq!(u32::from(picture_param.refresh_frame_flags) & !0b11_1111, 0);
        assert_eq!(picture_param.reference_frame_indices.len(), 1);

        // Verify the reference frame.
        let ref_metadata = ref_frames[usize::from(picture_param.reference_frame_indices[0])]
            .as_ref()
            .unwrap();
        let ref_spatial_index = ref_metadata.spatial_idx;

        // In key picture, upper spatial layers must refer the lower spatial
        // layer. Or referenced frames must be in the same spatial layer.
        if !s_mode && frame_num == 0 {
            assert_eq!(ref_spatial_index, metadata.spatial_idx - 1);
        } else {
            assert_eq!(ref_spatial_index, metadata.spatial_idx);
        }

        assert!(ref_metadata.temporal_idx <= metadata.temporal_idx);
    }

    /// The (spatial layers, temporal layers, inter-layer prediction) cases of
    /// `SVCLayersTest`.
    const CASES: [(usize, usize, SVCInterLayerPredMode); 18] = [
        (1, 2, SVCInterLayerPredMode::Off),
        (1, 3, SVCInterLayerPredMode::Off),
        (1, 2, SVCInterLayerPredMode::On),
        (1, 3, SVCInterLayerPredMode::On),
        (1, 2, SVCInterLayerPredMode::OnKeyPic),
        (1, 3, SVCInterLayerPredMode::OnKeyPic),
        (2, 1, SVCInterLayerPredMode::OnKeyPic),
        (2, 2, SVCInterLayerPredMode::OnKeyPic),
        (2, 3, SVCInterLayerPredMode::OnKeyPic),
        (3, 1, SVCInterLayerPredMode::OnKeyPic),
        (3, 2, SVCInterLayerPredMode::OnKeyPic),
        (3, 3, SVCInterLayerPredMode::OnKeyPic),
        (2, 1, SVCInterLayerPredMode::Off),
        (2, 2, SVCInterLayerPredMode::Off),
        (2, 3, SVCInterLayerPredMode::Off),
        (3, 1, SVCInterLayerPredMode::Off),
        (3, 2, SVCInterLayerPredMode::Off),
        (3, 3, SVCInterLayerPredMode::Off),
    ];

    /// Whether the frame is a key frame for the spatial layer `sid`.
    fn expected_key_frame(
        inter_layer_pred: SVCInterLayerPredMode,
        frame_num: usize,
        sid: usize,
    ) -> bool {
        if frame_num != 0 {
            return false;
        }
        if inter_layer_pred == SVCInterLayerPredMode::OnKeyPic {
            sid == 0
        } else {
            true
        }
    }

    #[test]
    fn verify_vp9_metadata() {
        const NUM_FRAMES_TO_ENCODE: usize = 100;
        const KEY_FRAME_INTERVAL: usize = 17;
        for (num_spatial_layers, num_temporal_layers, inter_layer_pred_mode) in CASES {
            let config = get_default_svc_layers_to_config(
                num_spatial_layers,
                num_temporal_layers,
                inter_layer_pred_mode,
            );
            let mut svc_layers = SVCLayers::new(config.clone());
            let mut ref_frames: [Option<Vp9RefFrame>; NUM_REF_FRAMES] = Default::default();

            for i in 0..NUM_FRAMES_TO_ENCODE {
                if i % KEY_FRAME_INTERVAL == 0 {
                    svc_layers.reset();
                }
                for sid in 0..num_spatial_layers {
                    let frame_num = svc_layers.frame_num();
                    let key_frame = expected_key_frame(inter_layer_pred_mode, frame_num, sid);
                    assert_eq!(svc_layers.is_key_frame(), key_frame);

                    let mut picture_param = PictureParam::default();
                    let mut metadata = Vp9Metadata::default();
                    svc_layers.get_picture_param_and_metadata(
                        &mut picture_param,
                        SvcMetadata::Vp9(&mut metadata),
                    );
                    assert_eq!(svc_layers.spatial_idx(), usize::from(metadata.spatial_idx));
                    assert_eq!(svc_layers.spatial_idx(), sid);
                    assert_eq!(
                        get_temporal_index(num_temporal_layers, frame_num),
                        metadata.temporal_idx
                    );

                    let num_spatial = config.active_spatial_layer_resolutions.len();
                    if inter_layer_pred_mode == SVCInterLayerPredMode::OnKeyPic {
                        verify_vp9_kscv_frame(
                            &picture_param,
                            &metadata,
                            &ref_frames,
                            frame_num,
                            num_spatial,
                            config.begin_active_layer,
                            config.end_active_layer,
                        );
                    } else {
                        verify_vp9_smode_frame(
                            &picture_param,
                            &metadata,
                            &ref_frames,
                            frame_num,
                            num_spatial,
                            config.begin_active_layer,
                            config.end_active_layer,
                        );
                    }

                    for (j, slot) in ref_frames.iter_mut().enumerate() {
                        if (u32::from(picture_param.refresh_frame_flags) >> j) & 1 == 1 {
                            *slot = Some(Vp9RefFrame {
                                frame_num,
                                metadata: metadata.clone(),
                            });
                        }
                    }
                    svc_layers.post_encode(picture_param.refresh_frame_flags);
                }
            }
        }
    }

    #[test]
    fn verify_vp9_metadata_multiple_times() {
        const NUM_FRAMES_TO_ENCODE: usize = 100;
        const KEY_FRAME_INTERVAL: usize = 17;
        const REACQUIRE_INTERVAL: usize = 23;
        for (num_spatial_layers, num_temporal_layers, inter_layer_pred_mode) in CASES {
            let config = get_default_svc_layers_to_config(
                num_spatial_layers,
                num_temporal_layers,
                inter_layer_pred_mode,
            );
            let mut svc_layers = SVCLayers::new(config.clone());
            let mut ref_frames: [Option<Vp9RefFrame>; NUM_REF_FRAMES] = Default::default();
            let mut frame_count = 0usize;

            for i in 0..NUM_FRAMES_TO_ENCODE {
                if i % KEY_FRAME_INTERVAL == 0 {
                    svc_layers.reset();
                }
                for sid in 0..num_spatial_layers {
                    let reacquire = !frame_count.is_multiple_of(REACQUIRE_INTERVAL);
                    frame_count += 1;
                    let call_get_times = 1 + usize::from(reacquire);
                    for j in 0..call_get_times {
                        let frame_num = svc_layers.frame_num();
                        let key_frame = expected_key_frame(inter_layer_pred_mode, frame_num, sid);
                        assert_eq!(svc_layers.is_key_frame(), key_frame);

                        let mut picture_param = PictureParam::default();
                        let mut metadata = Vp9Metadata::default();
                        svc_layers.get_picture_param_and_metadata(
                            &mut picture_param,
                            SvcMetadata::Vp9(&mut metadata),
                        );
                        assert_eq!(svc_layers.spatial_idx(), usize::from(metadata.spatial_idx));
                        assert_eq!(svc_layers.spatial_idx(), sid);
                        assert_eq!(
                            get_temporal_index(num_temporal_layers, frame_num),
                            metadata.temporal_idx
                        );

                        let num_spatial = config.active_spatial_layer_resolutions.len();
                        if inter_layer_pred_mode == SVCInterLayerPredMode::OnKeyPic {
                            verify_vp9_kscv_frame(
                                &picture_param,
                                &metadata,
                                &ref_frames,
                                frame_num,
                                num_spatial,
                                config.begin_active_layer,
                                config.end_active_layer,
                            );
                        } else {
                            verify_vp9_smode_frame(
                                &picture_param,
                                &metadata,
                                &ref_frames,
                                frame_num,
                                num_spatial,
                                config.begin_active_layer,
                                config.end_active_layer,
                            );
                        }

                        if j == call_get_times - 1 {
                            for (k, slot) in ref_frames.iter_mut().enumerate() {
                                if (u32::from(picture_param.refresh_frame_flags) >> k) & 1 == 1 {
                                    *slot = Some(Vp9RefFrame {
                                        frame_num,
                                        metadata: metadata.clone(),
                                    });
                                }
                            }
                            svc_layers.post_encode(picture_param.refresh_frame_flags);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn verify_av1_svc_generic_metadata() {
        const NUM_FRAMES_TO_ENCODE: usize = 100;
        const KEY_FRAME_INTERVAL: usize = 17;
        for (num_spatial_layers, num_temporal_layers, inter_layer_pred_mode) in CASES {
            let config = get_default_svc_layers_to_config(
                num_spatial_layers,
                num_temporal_layers,
                inter_layer_pred_mode,
            );
            let mut svc_layers = SVCLayers::new(config);
            let mut ref_frames: [Option<SvcGenericMetadata>; NUM_REF_FRAMES] = Default::default();

            for i in 0..NUM_FRAMES_TO_ENCODE {
                if i % KEY_FRAME_INTERVAL == 0 {
                    svc_layers.reset();
                }
                for sid in 0..num_spatial_layers {
                    let frame_num = svc_layers.frame_num();
                    let key_frame = expected_key_frame(inter_layer_pred_mode, frame_num, sid);
                    assert_eq!(svc_layers.is_key_frame(), key_frame);

                    let mut picture_param = PictureParam::default();
                    let mut metadata = SvcGenericMetadata {
                        follow_svc_spec: false,
                        temporal_idx: 0,
                        spatial_idx: 0,
                        reference_flags: None,
                        refresh_flags: None,
                    };
                    svc_layers.get_picture_param_and_metadata(
                        &mut picture_param,
                        SvcMetadata::Generic(&mut metadata),
                    );
                    assert_eq!(svc_layers.spatial_idx(), usize::from(metadata.spatial_idx));
                    assert_eq!(svc_layers.spatial_idx(), sid);
                    assert_eq!(
                        get_temporal_index(num_temporal_layers, frame_num),
                        metadata.temporal_idx
                    );

                    verify_av1_svc_frame(
                        &picture_param,
                        &metadata,
                        &ref_frames,
                        frame_num,
                        inter_layer_pred_mode,
                    );

                    for (j, slot) in ref_frames.iter_mut().enumerate() {
                        if (u32::from(picture_param.refresh_frame_flags) >> j) & 1 == 1 {
                            *slot = Some(metadata);
                        }
                    }
                    svc_layers.post_encode(picture_param.refresh_frame_flags);
                }
            }
        }
    }
}
