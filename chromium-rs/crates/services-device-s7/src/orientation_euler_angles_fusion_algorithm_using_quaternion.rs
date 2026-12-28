// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/orientation_euler_angles_fusion_algorithm_using_quaternion.{h,cc}`.
//!
//! Sensor fusion algorithm for implementing `*_ORIENTATION_EULER_ANGLES` using
//! `*_ORIENTATION_QUATERNION`. The source reading is read through the fused
//! sensor, which is given to the algorithm by `attach_sources`.

use std::collections::BTreeSet;
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};
use services_device_s6::orientation_util::compute_orientation_euler_angles_from_rotation_matrix;
use services_on_device_model_s1::sensor_reading::SensorReading;

/// `ComputeRotationMatrixFromQuaternion`: the 3x3 rotation matrix of a
/// quaternion, row by row.
fn compute_rotation_matrix_from_quaternion(x: f64, y: f64, z: f64, w: f64) -> [f64; 9] {
    let sq_x = 2.0 * x * x;
    let sq_y = 2.0 * y * y;
    let sq_z = 2.0 * z * z;
    let x_y = 2.0 * x * y;
    let z_w = 2.0 * z * w;
    let x_z = 2.0 * x * z;
    let y_w = 2.0 * y * w;
    let y_z = 2.0 * y * z;
    let x_w = 2.0 * x * w;

    [
        1.0 - sq_y - sq_z,
        x_y - z_w,
        x_z + y_w,
        x_y + z_w,
        1.0 - sq_x - sq_z,
        y_z - x_w,
        x_z - y_w,
        y_z + x_w,
        1.0 - sq_x - sq_y,
    ]
}

/// `ComputeEulerAnglesFromQuaternion`: returns `(alpha, beta, gamma)` in
/// degrees.
fn compute_euler_angles_from_quaternion(x: f64, y: f64, z: f64, w: f64) -> (f64, f64, f64) {
    let rotation_matrix = compute_rotation_matrix_from_quaternion(x, y, z, w);
    compute_orientation_euler_angles_from_rotation_matrix(&rotation_matrix)
}

/// `GetEulerAngleFusedType`.
fn get_euler_angle_fused_type(absolute: bool) -> SensorType {
    if absolute {
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    } else {
        SensorType::RELATIVE_ORIENTATION_EULER_ANGLES
    }
}

/// `GetQuaternionSourceType`.
fn get_quaternion_source_type(absolute: bool) -> SensorType {
    if absolute {
        SensorType::ABSOLUTE_ORIENTATION_QUATERNION
    } else {
        SensorType::RELATIVE_ORIENTATION_QUATERNION
    }
}

/// `device::OrientationEulerAnglesFusionAlgorithmUsingQuaternion`.
pub struct OrientationEulerAnglesFusionAlgorithmUsingQuaternion {
    base: PlatformSensorFusionAlgorithmBase,
    /// `fusion_sensor_`: the fused sensor that reads the source readings.
    sources: Option<Weak<dyn FusionSources>>,
}

impl OrientationEulerAnglesFusionAlgorithmUsingQuaternion {
    /// `OrientationEulerAnglesFusionAlgorithmUsingQuaternion(bool absolute)`.
    pub fn new(absolute: bool) -> Self {
        let mut source_types = BTreeSet::new();
        source_types.insert(get_quaternion_source_type(absolute));
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                get_euler_angle_fused_type(absolute),
                source_types,
            ),
            sources: None,
        }
    }
}

impl PlatformSensorFusionAlgorithm for OrientationEulerAnglesFusionAlgorithmUsingQuaternion {
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `GetFusedDataInternal`. Returns false when the source reading fails.
    ///
    /// A missing fused sensor trips a debug assertion and returns false.
    fn get_fused_data_internal(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        // Transform the *_ORIENTATION_QUATERNION values to
        // *_ORIENTATION_EULER_ANGLES.
        let Some(sources) = self.sources.as_ref().and_then(Weak::upgrade) else {
            debug_assert!(false, "the algorithm has no fused sensor");
            return false;
        };

        let mut reading = SensorReading::new();
        if !sources.get_source_reading(which_sensor_changed, &mut reading) {
            return false;
        }

        let quat = reading.quat();
        let (alpha, beta, gamma) = compute_euler_angles_from_quaternion(
            *quat.x.value(),
            *quat.y.value(),
            *quat.z.value(),
            *quat.w.value(),
        );

        // The Euler angles are stored in the three-value view of the fused
        // reading: beta in x, gamma in y and alpha in z. Only the values
        // change, as in the C++, so the timestamp of the fused reading stays.
        let mut euler = fused_reading.xyz();
        *euler.x.value_mut() = beta;
        *euler.y.value_mut() = gamma;
        *euler.z.value_mut() = alpha;
        fused_reading.set_xyz(euler);
        true
    }
}

impl FusionAlgorithm for OrientationEulerAnglesFusionAlgorithmUsingQuaternion {
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::{Rc, Weak};

    use super::*;
    use services_on_device_model_s1::generic_sensor_consts::EPSILON;
    use services_on_device_model_s1::sensor_reading::{SensorReadingField, SensorReadingQuat};

    /// The values of `orientation_test_data.h`: alpha, beta, gamma in degrees.
    const EULER_ANGLES_IN_DEGREES_TEST_VALUES: [[f64; 3]; 24] = [
        [0.0, -180.0, -90.0],
        [0.0, -180.0, 0.0],
        [0.0, -90.0, 0.0],
        [0.0, 0.0, -90.0],
        [0.0, 0.0, 0.0],
        [0.0, 90.0, 0.0],
        [90.0, -180.0, -90.0],
        [90.0, -180.0, 0.0],
        [90.0, -90.0, 0.0],
        [90.0, 0.0, -90.0],
        [90.0, 0.0, 0.0],
        [90.0, 90.0, 0.0],
        [180.0, -180.0, -90.0],
        [180.0, -180.0, 0.0],
        [180.0, -90.0, 0.0],
        [180.0, 0.0, -90.0],
        [180.0, 0.0, 0.0],
        [180.0, 90.0, 0.0],
        [270.0, -180.0, -90.0],
        [270.0, -180.0, 0.0],
        [270.0, -90.0, 0.0],
        [270.0, 0.0, -90.0],
        [270.0, 0.0, 0.0],
        [270.0, 90.0, 0.0],
    ];

    /// The quaternions of `orientation_test_data.h`: x, y, z, w.
    fn quaternions_test_values() -> [[f64; 4]; 24] {
        let r = std::f64::consts::SQRT_2 / 2.0;
        [
            [-r, 0.0, r, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [-r, 0.0, 0.0, r],
            [0.0, -r, 0.0, r],
            [0.0, 0.0, 0.0, 1.0],
            [r, 0.0, 0.0, r],
            [-0.5, -0.5, 0.5, -0.5],
            [-r, -r, 0.0, 0.0],
            [-0.5, -0.5, 0.5, 0.5],
            [0.5, -0.5, 0.5, 0.5],
            [0.0, 0.0, r, r],
            [0.5, 0.5, 0.5, 0.5],
            [0.0, -r, 0.0, -r],
            [0.0, -1.0, 0.0, 0.0],
            [0.0, -r, r, 0.0],
            [r, 0.0, r, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, r, r, 0.0],
            [0.5, -0.5, -0.5, -0.5],
            [r, -r, 0.0, 0.0],
            [0.5, -0.5, 0.5, -0.5],
            [0.5, 0.5, 0.5, -0.5],
            [0.0, 0.0, r, -r],
            [-0.5, 0.5, 0.5, -0.5],
        ]
    }

    /// `FakePlatformSensorFusion`: the source readings that the test sets.
    #[derive(Default)]
    struct FakeSources {
        readings: RefCell<BTreeMap<SensorType, (SensorReading, bool)>>,
    }

    impl FakeSources {
        /// `SetSensorReading`.
        fn set_sensor_reading(
            &self,
            sensor_type: SensorType,
            reading: SensorReading,
            success: bool,
        ) {
            self.readings
                .borrow_mut()
                .insert(sensor_type, (reading, success));
        }
    }

    impl FusionSources for FakeSources {
        /// `GetSourceReading`: copies the stored reading when it is valid.
        fn get_source_reading(&self, sensor_type: SensorType, result: &mut SensorReading) -> bool {
            match self.readings.borrow().get(&sensor_type) {
                Some((reading, success)) => {
                    *result = *reading;
                    *success
                }
                None => false,
            }
        }
    }

    /// The fixture of the C++ test: an absolute algorithm attached to a fake
    /// fused sensor.
    struct Fixture {
        algorithm: OrientationEulerAnglesFusionAlgorithmUsingQuaternion,
        fake_fusion_sensor: Rc<FakeSources>,
        // Keeps the fake alive: the algorithm holds a Weak.
    }

    fn fixture() -> Fixture {
        let mut algorithm = OrientationEulerAnglesFusionAlgorithmUsingQuaternion::new(true);
        let fake: Rc<FakeSources> = Rc::new(FakeSources::default());
        let weak: Weak<dyn FusionSources> = Rc::downgrade(&fake) as Weak<dyn FusionSources>;
        algorithm.attach_sources(weak);
        Fixture {
            algorithm,
            fake_fusion_sensor: fake,
        }
    }

    #[test]
    fn read_source_sensor_failed() {
        let mut f = fixture();
        assert_eq!(f.algorithm.source_types().len(), 1);
        let source_type = *f.algorithm.source_types().iter().next().unwrap();
        let reading = SensorReading::new();
        let mut fused_reading = SensorReading::new();
        f.fake_fusion_sensor
            .set_sensor_reading(source_type, reading, false);
        assert!(!f.algorithm.get_fused_data(source_type, &mut fused_reading));
    }

    #[test]
    fn check_sample_values() {
        let mut f = fixture();
        let quaternions = quaternions_test_values();
        assert_eq!(quaternions.len(), EULER_ANGLES_IN_DEGREES_TEST_VALUES.len());
        assert_eq!(f.algorithm.source_types().len(), 1);
        let source_type = *f.algorithm.source_types().iter().next().unwrap();
        let mut fused_reading = SensorReading::new();

        for (i, q) in quaternions.iter().enumerate() {
            let mut reading = SensorReading::new();
            reading.set_quat(SensorReadingQuat {
                timestamp: SensorReadingField::new(0.0),
                x: SensorReadingField::new(q[0]),
                y: SensorReadingField::new(q[1]),
                z: SensorReadingField::new(q[2]),
                w: SensorReadingField::new(q[3]),
            });
            f.fake_fusion_sensor
                .set_sensor_reading(source_type, reading, true);
            assert!(f.algorithm.get_fused_data(source_type, &mut fused_reading));

            let expected = EULER_ANGLES_IN_DEGREES_TEST_VALUES[i];
            let euler = fused_reading.xyz();
            assert!(
                (expected[0] - *euler.z.value()).abs() < EPSILON,
                "on test value {i}"
            );
            assert!(
                (expected[1] - *euler.x.value()).abs() < EPSILON,
                "on test value {i}"
            );
            assert!(
                (expected[2] - *euler.y.value()).abs() < EPSILON,
                "on test value {i}"
            );
        }
    }
}
