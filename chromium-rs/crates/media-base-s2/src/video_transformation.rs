// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_transformation.h`.
//!
//! The header also declares functions that its `video_transformation.cc`
//! defines: `FromFFmpegDisplayMatrix`, the matrix and angle constructors,
//! `add`, `GetMatrix`, `ToString` and `VideoRotationToString`. That `.cc` is
//! not in the file list of this crate's slice, and no other crate ports it.
//! They are written here, because the type cannot be used without them and
//! the unit test calls them. They are not counted in `PORTED.tsv`.

use std::fmt;

/// `media::VideoRotation`. The values are the angles in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VideoRotation {
    Rotate0 = 0,
    Rotate90 = 90,
    Rotate180 = 180,
    Rotate270 = 270,
}

/// `VIDEO_ROTATION_MAX`.
pub const VIDEO_ROTATION_MAX: VideoRotation = VideoRotation::Rotate270;

impl VideoRotation {
    /// Converts a value of the C++ enum. `None` if the value is not one of
    /// 0, 90, 180 or 270.
    pub fn from_degrees(degrees: i32) -> Option<Self> {
        match degrees {
            0 => Some(Self::Rotate0),
            90 => Some(Self::Rotate90),
            180 => Some(Self::Rotate180),
            270 => Some(Self::Rotate270),
            _ => None,
        }
    }
}

/// `IsOrthogonal(VideoRotation)`: true for 90 and 270 degrees, which swap the
/// width and the height of the frame.
pub const fn is_orthogonal(rotation: VideoRotation) -> bool {
    matches!(rotation, VideoRotation::Rotate90 | VideoRotation::Rotate270)
}

/// `VideoRotationToString`.
pub fn video_rotation_to_string(rotation: VideoRotation) -> &'static str {
    match rotation {
        VideoRotation::Rotate0 => "0°",
        VideoRotation::Rotate90 => "90°",
        VideoRotation::Rotate180 => "180°",
        VideoRotation::Rotate270 => "270°",
    }
}

/// `media::VideoTransformation`: a rotation, then an optional mirror.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoTransformation {
    /// The video rotation, in 90 degree steps.
    pub rotation: VideoRotation,
    /// Whether the video is flipped about its Y axis. This happens after the
    /// rotation, since the two do not commute.
    pub mirrored: bool,
}

/// `kNoTransformation`, the identity.
pub const NO_TRANSFORMATION: VideoTransformation = VideoTransformation {
    rotation: VideoRotation::Rotate0,
    mirrored: false,
};

impl Default for VideoTransformation {
    fn default() -> Self {
        NO_TRANSFORMATION
    }
}

impl From<VideoRotation> for VideoTransformation {
    fn from(rotation: VideoRotation) -> Self {
        Self {
            rotation,
            mirrored: false,
        }
    }
}

const FIXED_ONE: i32 = 1 << 16;

/// `FixedToFloatingPoint<16>`: a 16.16 fixed-point value as a float.
fn fixed_to_floating_point(value: i64) -> f64 {
    value as f64 / f64::from(1 << 16)
}

impl VideoTransformation {
    /// `VideoTransformation(rotation, mirrored)`.
    pub const fn new(rotation: VideoRotation, mirrored: bool) -> Self {
        Self { rotation, mirrored }
    }

    /// `VideoTransformation::FromFFmpegDisplayMatrix`. Takes the 3x3 matrix in
    /// row-major order and uses its top-left 2x2 part.
    pub fn from_ffmpeg_display_matrix(matrix3x3: [i32; 9]) -> Self {
        Self::from_matrix([matrix3x3[0], matrix3x3[1], matrix3x3[3], matrix3x3[4]])
    }

    /// `VideoTransformation(base::span<const int32_t, 4>)`. The matrix is
    /// `[cos, -sin, sin, cos]` in 16.16 fixed point. Matrices that are not
    /// one of the 8 valid ones give rotation 0 and no mirror.
    pub fn from_matrix(matrix: [i32; 4]) -> Self {
        // Promote to 64 bits, so that abs(i32::MIN) does not overflow.
        let m64 = matrix.map(i64::from);

        if m64[0].abs() != m64[3].abs() || m64[1].abs() != m64[2].abs() {
            return NO_TRANSFORMATION;
        }

        let mut angle = rad_to_deg(fixed_to_floating_point(m64[0]).acos());
        let check_angle = rad_to_deg(fixed_to_floating_point(m64[1]).asin());
        let mut offset = (angle.abs() - check_angle.abs()).abs();
        while offset >= 180.0 {
            offset -= 180.0;
        }

        if offset > 1e-3 {
            return NO_TRANSFORMATION;
        }

        // A rotation about the X axis is a 180 degree rotation and a Y axis
        // rotation.
        let mut mirrored = false;
        if m64[0] != m64[3] && m64[0] != 0 {
            mirrored = !mirrored;
            angle += 180.0;
        }

        if m64[1] == m64[3] && m64[1] != 0 {
            mirrored = !mirrored;
        }
        // The same, with the cosines of opposite sign, is mirrored.
        if m64[0] == -m64[3] && matrix[1] == 0 {
            mirrored = true;
        }
        if m64[1] == m64[2] && matrix[0] == 0 {
            mirrored = true;
        }

        while angle < 0.0 {
            angle += 360.0;
        }
        while angle >= 360.0 {
            angle -= 360.0;
        }

        // 16 bits of fraction give 6 decimal places in cos. Four decimal
        // places of the angle are enough, and do not depend on the platform.
        if (angle - 0.0).abs() < 1e-4 {
            Self::new(VideoRotation::Rotate0, mirrored)
        } else if (angle - 180.0).abs() < 1e-4 {
            Self::new(VideoRotation::Rotate180, mirrored)
        } else if (angle - 90.0).abs() < 1e-4 {
            let rotation = if check_angle > 0.0 {
                VideoRotation::Rotate90
            } else {
                VideoRotation::Rotate270
            };
            Self::new(rotation, mirrored)
        } else {
            NO_TRANSFORMATION
        }
    }

    /// `VideoTransformation(double rotation, bool mirrored)`. The rotation is
    /// snapped to the nearest multiple of 90 degrees, with ties toward
    /// positive infinity. A NaN or infinite rotation gives rotation 0.
    pub fn from_angle(rotation: f64, mirrored: bool) -> Self {
        // `bounded_rotation` is an integer in (-360, 360).
        let bounded_rotation = rotation.floor() % 360.0;

        // Add 360 to make it non-negative, and 45 to round up. This is in [0, 8].
        let quarter_turns = (bounded_rotation as i32 + 360 + 45) / 90;

        let snapped_rotation = (quarter_turns % 4) * 90;
        Self::new(
            VideoRotation::from_degrees(snapped_rotation).unwrap_or(VideoRotation::Rotate0),
            mirrored,
        )
    }

    /// `VideoTransformation::add`: the result of rotating by `self` and then
    /// mirroring according to `delta`. If `self` is mirrored, the delta's
    /// rotation is subtracted.
    // The name is the C++ name. The method is not the `Add` operator.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, delta: VideoTransformation) -> Self {
        let base_rotation = self.rotation as i32;
        let delta_rotation = delta.rotation as i32;
        if self.mirrored {
            let combined = (base_rotation + (360 - delta_rotation)) % 360;
            Self::new(rotation_from_i32(combined), !delta.mirrored)
        } else {
            let combined = (base_rotation + delta_rotation) % 360;
            Self::new(rotation_from_i32(combined), delta.mirrored)
        }
    }

    /// `VideoTransformation::GetMatrix`: the matrix for the rotation and the
    /// mirror, in 16.16 fixed point.
    pub fn get_matrix(&self) -> [i32; 4] {
        let m = if self.mirrored { -1 } else { 1 };
        match self.rotation {
            VideoRotation::Rotate0 => [FIXED_ONE * m, 0, 0, FIXED_ONE],
            VideoRotation::Rotate90 => [0, FIXED_ONE, -FIXED_ONE * m, 0],
            VideoRotation::Rotate180 => [-FIXED_ONE * m, 0, 0, -FIXED_ONE],
            VideoRotation::Rotate270 => [0, -FIXED_ONE, m * FIXED_ONE, 0],
        }
    }

    /// `VideoTransformation::IsOrthogonal`: true for 90 and 270 degrees.
    pub fn is_orthogonal(&self) -> bool {
        is_orthogonal(self.rotation)
    }
}

fn rotation_from_i32(degrees: i32) -> VideoRotation {
    VideoRotation::from_degrees(degrees).unwrap_or(VideoRotation::Rotate0)
}

/// `VideoTransformation::ToString`, as `Display`.
impl fmt::Display for VideoTransformation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Rotation: {}, is mirrored: {}",
            video_rotation_to_string(self.rotation),
            if self.mirrored { "true" } else { "false" }
        )
    }
}

/// `base::RadToDeg`, which multiplies by `180 / pi`.
fn rad_to_deg(radians: f64) -> f64 {
    radians * (180.0 / std::f64::consts::PI)
}
