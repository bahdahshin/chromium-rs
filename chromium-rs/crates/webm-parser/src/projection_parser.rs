// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the WebM Projection element.
//!
//! Ported from media/formats/webm/webm_projection_parser.{h,cc}. The
//! `VideoRotation`, `VideoTransformation` and `VideoProjectionType` types are
//! the subset of media/base/video_transformation.h and
//! media/base/video_spatial_format.h that this parser needs.

use crate::constants::{
    ID_PROJECTION, ID_PROJECTION_POSE_ROLL, ID_PROJECTION_POSE_YAW, ID_PROJECTION_PRIVATE,
    ID_PROJECTION_TYPE, PROJECTION_TYPE_CUBEMAP, PROJECTION_TYPE_EQUIRECTANGULAR,
    PROJECTION_TYPE_MESH, PROJECTION_TYPE_RECTANGULAR,
};
use crate::parser::WebMParserClient;

/// Projection of a video frame, as derived from the Projection element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoProjectionType {
    /// Standard flat video.
    #[default]
    None,
    /// 180-degree VR video.
    Equirect180,
    /// 360-degree VR video.
    Equirect360,
}

/// Rotation in whole quarter turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoRotation {
    #[default]
    Rotate0,
    Rotate90,
    Rotate180,
    Rotate270,
}

/// A rotation followed by an optional horizontal mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoTransformation {
    /// The rotation to apply.
    pub rotation: VideoRotation,
    /// Whether the video is flipped about its vertical axis after rotating.
    pub mirrored: bool,
}

impl VideoTransformation {
    /// Creates a transformation from an exact rotation.
    pub fn new(rotation: VideoRotation, mirrored: bool) -> Self {
        Self { rotation, mirrored }
    }

    /// Creates a transformation from an angle in degrees. The angle is
    /// snapped to the nearest multiple of 90 degrees, with ties rounded toward
    /// positive infinity. A NaN angle gives no rotation.
    pub fn from_angle(degrees: f64, mirrored: bool) -> Self {
        // Floor first, then reduce modulo 360. The result is in (-360, 360).
        let bounded = (degrees.floor() % 360.0) as i32;
        // Add 360 so the value is never negative, and 45 to round ties up.
        let quarter_turns = (bounded + 360 + 45) / 90;
        let rotation = match quarter_turns % 4 {
            0 => VideoRotation::Rotate0,
            1 => VideoRotation::Rotate90,
            2 => VideoRotation::Rotate180,
            _ => VideoRotation::Rotate270,
        };
        Self { rotation, mirrored }
    }
}

/// Returns true for an angle in the closed range [-180, 180].
fn is_valid_angle(value: f64) -> bool {
    (-180.0..=180.0).contains(&value)
}

/// Reads four big-endian bytes at the start of `bytes`.
fn be_u32(bytes: &[u8]) -> Option<u32> {
    let array = <[u8; 4]>::try_from(bytes).ok()?;
    Some(u32::from_be_bytes(array))
}

/// Parser for the WebM Projection element.
///
/// Feed it the children of a Projection list through `WebMParserClient`, then
/// call `on_list_end` with `ID_PROJECTION` to validate the element and derive
/// the projection type and transformation.
#[derive(Debug, Default)]
pub struct WebMProjectionParser {
    projection_type: Option<i64>,
    projection_private: Vec<u8>,
    /// Must be in [-180, 180] when set.
    pose_yaw: Option<f64>,
    /// Must be in [-180, 180] when set.
    pose_roll: Option<f64>,
    video_projection_type: VideoProjectionType,
    video_transformation: VideoTransformation,
}

impl WebMProjectionParser {
    /// Creates a parser with no values set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all values and derived results.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Checks the required fields for the projection type that was read.
    ///
    /// ProjectionType is required. ProjectionPrivate must be absent for
    /// rectangular video. It must be 16 or 20 bytes for equirectangular video,
    /// and must be present for cubemap and mesh video. Pose angles are optional
    /// because they default to 0.
    pub fn validate(&self) -> bool {
        let Some(projection_type) = self.projection_type else {
            return false;
        };
        let private_len = self.projection_private.len();
        match projection_type {
            PROJECTION_TYPE_RECTANGULAR => private_len == 0,
            // 16 bytes of raw bounds, or 20 bytes with an ISOBMFF FullBox header.
            PROJECTION_TYPE_EQUIRECTANGULAR => private_len == 16 || private_len == 20,
            PROJECTION_TYPE_CUBEMAP | PROJECTION_TYPE_MESH => private_len != 0,
            _ => false,
        }
    }

    /// Returns the projection type derived by the last successful list end.
    pub fn projection_type(&self) -> VideoProjectionType {
        self.video_projection_type
    }

    /// Returns the transformation derived by the last successful list end.
    pub fn video_transformation(&self) -> VideoTransformation {
        self.video_transformation
    }

    /// Derives the projection type from the bounds in ProjectionPrivate. The
    /// result is `None` if the bounds are missing, which `validate` prevents.
    fn equirectangular_projection(&self) -> Option<VideoProjectionType> {
        // Skip the 4 bytes of an ISOBMFF FullBox header if they are present.
        let offset = if self.projection_private.len() == 20 {
            4
        } else {
            0
        };
        let bounds = self.projection_private.get(offset..offset + 16)?;
        // Equirectangular bounds are 0.32 fixed-point values. A 180-degree video
        // has about 25% (0x40000000) cropped from each of the left and right
        // sides. The threshold of 0x30000000 (18.75%) separates 180-degree video
        // from slightly cropped 360-degree video.
        const EQUIRECT_180_THRESHOLD: u32 = 0x3000_0000;
        let left = be_u32(bounds.get(8..12)?)?;
        let right = be_u32(bounds.get(12..16)?)?;
        if left >= EQUIRECT_180_THRESHOLD && right >= EQUIRECT_180_THRESHOLD {
            Some(VideoProjectionType::Equirect180)
        } else {
            Some(VideoProjectionType::Equirect360)
        }
    }
}

impl WebMParserClient for WebMProjectionParser {
    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        if id != ID_PROJECTION_TYPE {
            return false;
        }
        if self.projection_type.is_some() {
            return false;
        }
        if !(PROJECTION_TYPE_RECTANGULAR..=PROJECTION_TYPE_MESH).contains(&value) {
            return false;
        }
        self.projection_type = Some(value);
        true
    }

    fn on_float(&mut self, id: u32, value: f64) -> bool {
        let (slot, valid) = match id {
            ID_PROJECTION_POSE_YAW => (&mut self.pose_yaw, is_valid_angle(value)),
            ID_PROJECTION_POSE_ROLL => (&mut self.pose_roll, is_valid_angle(value)),
            _ => return false,
        };
        if slot.is_some() || !valid {
            return false;
        }
        *slot = Some(value);
        true
    }

    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        if id != ID_PROJECTION_PRIVATE {
            return false;
        }
        if !self.projection_private.is_empty() {
            return false;
        }
        self.projection_private = data.to_vec();
        true
    }

    fn on_list_end(&mut self, id: u32) -> bool {
        if id != ID_PROJECTION {
            return true;
        }
        if !self.validate() {
            return false;
        }

        self.video_projection_type =
            if self.projection_type == Some(PROJECTION_TYPE_EQUIRECTANGULAR) {
                match self.equirectangular_projection() {
                    Some(projection) => projection,
                    None => return false,
                }
            } else {
                VideoProjectionType::None
            };

        // Yaw near +/-180 degrees means the video is mirrored. The threshold is
        // one degree.
        const YAW_MIRROR_THRESHOLD: f64 = 1.0;
        let yaw = self.pose_yaw.unwrap_or(0.0);
        let roll = self.pose_roll.unwrap_or(0.0);
        let mirrored = (yaw.abs() - 180.0).abs() < YAW_MIRROR_THRESHOLD;
        self.video_transformation = VideoTransformation::from_angle(roll, mirrored);
        true
    }
}
