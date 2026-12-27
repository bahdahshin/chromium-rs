// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer.{h,cc}`.

use std::collections::BTreeSet;
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_on_device_model_s1::sensor_reading::SensorReading;

use crate::orientation_util::compute_orientation_euler_angles_from_rotation_matrix;
use crate::platform_sensor_fusion::{FusionAlgorithm, FusionSources};

/// `base::kMeanGravityDouble` from `base/numerics/math_constants.h`.
const MEAN_GRAVITY_DOUBLE: f64 = 9.80665;

/// `ComputeRotationMatrixFromGravityAndGeomagnetic`: the rotation matrix, in
/// row-major order, or `None` when the readings cannot give one.
fn compute_rotation_matrix_from_gravity_and_geomagnetic(
    gravity_x: f64,
    gravity_y: f64,
    gravity_z: f64,
    geomagnetic_x: f64,
    geomagnetic_y: f64,
    geomagnetic_z: f64,
) -> Option<[f64; 9]> {
    let gravity_squared = gravity_x * gravity_x + gravity_y * gravity_y + gravity_z * gravity_z;
    let free_fall_gravity_squared = 0.01 * MEAN_GRAVITY_DOUBLE * MEAN_GRAVITY_DOUBLE;
    if gravity_squared < free_fall_gravity_squared {
        return None;
    }

    let mut hx = geomagnetic_y * gravity_z - geomagnetic_z * gravity_y;
    let mut hy = geomagnetic_z * gravity_x - geomagnetic_x * gravity_z;
    let mut hz = geomagnetic_x * gravity_y - geomagnetic_y * gravity_x;
    let norm_h = (hx * hx + hy * hy + hz * hz).sqrt();
    if norm_h < 0.1 {
        return None;
    }
    let inv_h = 1.0 / norm_h;
    hx *= inv_h;
    hy *= inv_h;
    hz *= inv_h;

    let inv_gravity = 1.0 / gravity_squared.sqrt();
    let gravity_x = gravity_x * inv_gravity;
    let gravity_y = gravity_y * inv_gravity;
    let gravity_z = gravity_z * inv_gravity;

    let mx = gravity_y * hz - gravity_z * hy;
    let my = gravity_z * hx - gravity_x * hz;
    let mz = gravity_x * hy - gravity_y * hx;

    Some([hx, hy, hz, mx, my, mz, gravity_x, gravity_y, gravity_z])
}

/// `ComputeAbsoluteOrientationEulerAnglesFromGravityAndGeomagnetic`. Returns
/// `(alpha, beta, gamma)` in degrees, or `None`.
fn compute_absolute_orientation_euler_angles_from_gravity_and_geomagnetic(
    gravity: [f64; 3],
    geomagnetic: [f64; 3],
) -> Option<(f64, f64, f64)> {
    let rotation_matrix = compute_rotation_matrix_from_gravity_and_geomagnetic(
        gravity[0],
        gravity[1],
        gravity[2],
        geomagnetic[0],
        geomagnetic[1],
        geomagnetic[2],
    )?;
    Some(compute_orientation_euler_angles_from_rotation_matrix(
        &rotation_matrix,
    ))
}

/// `AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer`.
pub struct AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer {
    base: PlatformSensorFusionAlgorithmBase,
    /// `fusion_sensor_`: the source readings of the fused sensor.
    sources: Option<Weak<dyn FusionSources>>,
}

impl AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer {
    /// The constructor of the C++ class: the fused type is the absolute
    /// orientation as Euler angles, and the sources are the accelerometer and
    /// the magnetometer.
    pub fn new() -> Self {
        let mut source_types = BTreeSet::new();
        source_types.insert(SensorType::ACCELEROMETER);
        source_types.insert(SensorType::MAGNETOMETER);
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES,
                source_types,
            ),
            sources: None,
        }
    }
}

impl Default for AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformSensorFusionAlgorithm
    for AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer
{
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `GetFusedDataInternal`: the angles are computed when the accelerometer
    /// changes.
    fn get_fused_data_internal(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        let Some(sources) = self.sources.as_ref().and_then(Weak::upgrade) else {
            // DCHECK(fusion_sensor_) in the C++.
            debug_assert!(false, "the algorithm has no fused sensor");
            return false;
        };
        if which_sensor_changed != SensorType::ACCELEROMETER {
            return false;
        }
        let mut gravity_reading = SensorReading::new();
        let mut geomagnetic_reading = SensorReading::new();
        if !sources.get_source_reading(SensorType::ACCELEROMETER, &mut gravity_reading)
            || !sources.get_source_reading(SensorType::MAGNETOMETER, &mut geomagnetic_reading)
        {
            return false;
        }
        let gravity = gravity_reading.xyz();
        let geomagnetic = geomagnetic_reading.xyz();
        let Some((alpha, beta, gamma)) =
            compute_absolute_orientation_euler_angles_from_gravity_and_geomagnetic(
                [*gravity.x.value(), *gravity.y.value(), *gravity.z.value()],
                [
                    *geomagnetic.x.value(),
                    *geomagnetic.y.value(),
                    *geomagnetic.z.value(),
                ],
            )
        else {
            return false;
        };
        // orientation_euler: x is beta, y is gamma and z is alpha.
        let mut euler = fused_reading.xyz();
        *euler.x.value_mut() = beta;
        *euler.y.value_mut() = gamma;
        *euler.z.value_mut() = alpha;
        fused_reading.set_xyz(euler);
        true
    }
}

impl FusionAlgorithm
    for AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer
{
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }
}
