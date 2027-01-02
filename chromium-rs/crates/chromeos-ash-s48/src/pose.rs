// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/public/mojom/pose.{h,cc}`.

use ui_gfx_s3::geometry::decomposed_transform::DecomposedTransform;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::transform::Transform;

/// `device::Pose`: a rigid transform, kept as a position and an orientation,
/// and as the matrix that carries the other coordinate system to this one.
#[derive(Clone, Debug)]
pub struct Pose {
    position: Point3F,
    orientation: Quaternion,
    /// Transformation that can be used to switch from the coordinate system
    /// represented by this pose to the other coordinate system (the one
    /// relative to which this pose is expressed).
    other_from_this: Transform,
}

impl Default for Pose {
    /// `Pose() = default`: the origin, with the identity orientation and the
    /// identity transform.
    fn default() -> Self {
        Self {
            position: Point3F::default(),
            orientation: Quaternion::default(),
            other_from_this: Transform::default(),
        }
    }
}

impl Pose {
    /// `explicit Pose(const gfx::Point3F& position, const gfx::Quaternion& orientation)`.
    pub fn new(position: Point3F, orientation: Quaternion) -> Self {
        let decomposed_pose = DecomposedTransform {
            translate: [
                f64::from(position.x()),
                f64::from(position.y()),
                f64::from(position.z()),
            ],
            quaternion: orientation,
            ..DecomposedTransform::default()
        };
        Self {
            position,
            orientation,
            other_from_this: Transform::compose(&decomposed_pose),
        }
    }

    /// `Pose::Create`: creates a pose by decomposing `other_from_this`. The
    /// matrix is assumed to be a rigid transformation, so only its orientation
    /// and translation affect the result. Returns `None` if the matrix cannot be
    /// decomposed.
    pub fn create(other_from_this: &Transform) -> Option<Pose> {
        let decomposed = other_from_this.decompose()?;
        Some(Pose::new(
            Point3F::new(
                decomposed.translate[0] as f32,
                decomposed.translate[1] as f32,
                decomposed.translate[2] as f32,
            ),
            decomposed.quaternion,
        ))
    }

    /// The position.
    pub fn position(&self) -> &Point3F {
        &self.position
    }

    /// The orientation.
    pub fn orientation(&self) -> &Quaternion {
        &self.orientation
    }

    /// `ToTransform()`: the underlying matrix representation of the pose.
    pub fn to_transform(&self) -> &Transform {
        &self.other_from_this
    }

    /// `ToString()`: the position, then the orientation.
    pub fn to_string_cc(&self) -> String {
        format!(
            "Position={} Orientation={}",
            self.position.to_string_cc(),
            self.orientation.to_string_cc()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_origin() {
        let pose = Pose::default();
        assert_eq!(Point3F::default(), *pose.position());
        assert_eq!(Quaternion::default(), *pose.orientation());
        assert_eq!(Transform::default(), *pose.to_transform());
    }

    #[test]
    fn create_round_trips_position_and_orientation() {
        let position = Point3F::new(1.0, 2.0, 3.0);
        let orientation = Quaternion::from_axis_angle(0.0, 1.0, 0.0, 0.5);
        let pose = Pose::new(position, orientation);
        let created = Pose::create(pose.to_transform()).unwrap();
        assert_eq!(position, *created.position());
        assert_eq!(
            orientation.to_string_cc(),
            created.orientation().to_string_cc()
        );
    }

    #[test]
    fn to_string_has_position_and_orientation() {
        let pose = Pose::new(Point3F::new(0.0, 0.0, 0.0), Quaternion::default());
        let text = pose.to_string_cc();
        assert!(text.starts_with("Position="));
        assert!(text.contains(" Orientation="));
    }
}
