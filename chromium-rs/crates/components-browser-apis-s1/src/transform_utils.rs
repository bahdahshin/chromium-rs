// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/util/transform_utils.h` and `transform_utils.cc`.
//!
//! Converts between a VR pose and a `gfx::Transform`.
//!
//! `device::mojom::VRPose` is generated from `device/vr/public/mojom/`, and no
//! crate has that type, so [`VrPose`] stands in for it with the three fields
//! these functions use.

use ui_gfx_s3::geometry::decomposed_transform::DecomposedTransform;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::transform::Transform;

/// `device::mojom::VRPose`: an optional orientation and position, and whether
/// the position is emulated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VrPose {
    /// `orientation`: `std::optional<gfx::Quaternion>`.
    pub orientation: Option<Quaternion>,
    /// `position`: `std::optional<gfx::Point3F>`.
    pub position: Option<Point3F>,
    /// `emulated_position`.
    pub emulated_position: bool,
}

/// `vr_utils::VrPoseToTransform`. Leaves out the parts of the pose that are
/// not set, so a pose with neither gives the identity.
pub fn vr_pose_to_transform(pose: &VrPose) -> Transform {
    let mut decomp = DecomposedTransform::default();
    if let Some(orientation) = &pose.orientation {
        decomp.quaternion = Quaternion::new(
            orientation.x(),
            orientation.y(),
            orientation.z(),
            orientation.w(),
        );
    }
    if let Some(position) = &pose.position {
        decomp.translate[0] = f64::from(position.x());
        decomp.translate[1] = f64::from(position.y());
        decomp.translate[2] = f64::from(position.z());
    }
    Transform::compose(&decomp)
}

/// `vr_utils::GfxTransformToVrPose`. Returns `None` (C++ `nullptr`) when the
/// transform cannot be decomposed.
pub fn gfx_transform_to_vr_pose(transform: &Transform, emulated_position: bool) -> Option<VrPose> {
    let decomp = transform.decompose()?;
    Some(VrPose {
        position: Some(Point3F::new(
            decomp.translate[0] as f32,
            decomp.translate[1] as f32,
            decomp.translate[2] as f32,
        )),
        orientation: Some(decomp.quaternion),
        emulated_position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_without_parts_is_identity() {
        let pose = VrPose::default();
        assert_eq!(vr_pose_to_transform(&pose), Transform::default());
    }

    #[test]
    fn round_trip_keeps_position_and_orientation() {
        let pose = VrPose {
            orientation: Some(Quaternion::new(0.0, 0.0, 0.0, 1.0)),
            position: Some(Point3F::new(1.0, 2.0, 3.0)),
            emulated_position: false,
        };
        let transform = vr_pose_to_transform(&pose);
        let back = gfx_transform_to_vr_pose(&transform, true).expect("decomposable");
        assert!(back.emulated_position);
        assert_eq!(back.position, Some(Point3F::new(1.0, 2.0, 3.0)));
        assert_eq!(back.orientation, Some(Quaternion::new(0.0, 0.0, 0.0, 1.0)));
    }

    #[test]
    fn position_only_pose_has_translation() {
        let pose = VrPose {
            orientation: None,
            position: Some(Point3F::new(4.0, 5.0, 6.0)),
            emulated_position: false,
        };
        let transform = vr_pose_to_transform(&pose);
        assert_eq!(transform.rc(0, 3), 4.0);
        assert_eq!(transform.rc(1, 3), 5.0);
        assert_eq!(transform.rc(2, 3), 6.0);
    }
}
