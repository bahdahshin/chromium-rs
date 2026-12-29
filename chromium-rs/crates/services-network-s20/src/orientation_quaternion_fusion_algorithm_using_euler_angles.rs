// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/orientation_quaternion_fusion_algorithm_using_euler_angles.{h,cc}`:
//! the sensor fusion algorithm for `*_ORIENTATION_QUATERNION` that reads the
//! `*_ORIENTATION_EULER_ANGLES` of the source sensor.

use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_on_device_model_s1::sensor_reading::SensorReading;
use std::collections::BTreeSet;

use services_device_s4::platform_sensor_fusion::{FusionAlgorithm, FusionSources};

/// `ComputeQuaternionFromEulerAngles`: the quaternion `(x, y, z, w)` of the
/// Euler angles in degrees. A NaN `alpha` is taken as 0.0, since the source
/// cannot measure the rotation around the z-axis.
fn compute_quaternion_from_euler_angles(
    alpha_in_degrees: f64,
    beta_in_degrees: f64,
    gamma_in_degrees: f64,
) -> (f64, f64, f64, f64) {
    let alpha_in_degrees = if alpha_in_degrees.is_nan() {
        0.0
    } else {
        alpha_in_degrees
    };
    let alpha_in_radians = base_deg_to_rad(alpha_in_degrees);
    let beta_in_radians = base_deg_to_rad(beta_in_degrees);
    let gamma_in_radians = base_deg_to_rad(gamma_in_degrees);

    let cx = (beta_in_radians / 2.0).cos();
    let cy = (gamma_in_radians / 2.0).cos();
    let cz = (alpha_in_radians / 2.0).cos();
    let sx = (beta_in_radians / 2.0).sin();
    let sy = (gamma_in_radians / 2.0).sin();
    let sz = (alpha_in_radians / 2.0).sin();

    let x = sx * cy * cz - cx * sy * sz;
    let y = cx * sy * cz + sx * cy * sz;
    let z = cx * cy * sz + sx * sy * cz;
    let w = cx * cy * cz - sx * sy * sz;
    (x, y, z, w)
}

/// `base::DegToRad`: `deg * (pi / 180)`, in that order of the operations.
fn base_deg_to_rad(degrees: f64) -> f64 {
    degrees * (std::f64::consts::PI / 180.0)
}

/// `GetQuaternionFusedType`.
fn get_quaternion_fused_type(absolute: bool) -> SensorType {
    if absolute {
        SensorType::ABSOLUTE_ORIENTATION_QUATERNION
    } else {
        SensorType::RELATIVE_ORIENTATION_QUATERNION
    }
}

/// `GetEulerAngleSourceType`.
fn get_euler_angle_source_type(absolute: bool) -> SensorType {
    if absolute {
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    } else {
        SensorType::RELATIVE_ORIENTATION_EULER_ANGLES
    }
}

/// `OrientationQuaternionFusionAlgorithmUsingEulerAngles`.
pub struct OrientationQuaternionFusionAlgorithmUsingEulerAngles {
    base: PlatformSensorFusionAlgorithmBase,
    /// `fusion_sensor_`: the source readings of the fused sensor.
    sources: Option<Weak<dyn FusionSources>>,
}

impl OrientationQuaternionFusionAlgorithmUsingEulerAngles {
    /// The constructor of the C++ class. `absolute` chooses the absolute or the
    /// relative sensor types.
    pub fn new(absolute: bool) -> Self {
        let mut source_types = BTreeSet::new();
        source_types.insert(get_euler_angle_source_type(absolute));
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(
                get_quaternion_fused_type(absolute),
                source_types,
            ),
            sources: None,
        }
    }
}

impl PlatformSensorFusionAlgorithm for OrientationQuaternionFusionAlgorithmUsingEulerAngles {
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    /// `GetFusedDataInternal`: the Euler angles of the source are transformed
    /// to the quaternion. `z` is alpha, `x` is beta and `y` is gamma.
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
        let mut reading = SensorReading::new();
        if !sources.get_source_reading(which_sensor_changed, &mut reading) {
            return false;
        }
        let euler = reading.xyz();
        let (x, y, z, w) = compute_quaternion_from_euler_angles(
            *euler.z.value(),
            *euler.x.value(),
            *euler.y.value(),
        );
        // Only the four values change; the timestamp of the fused reading stays.
        let mut quat = fused_reading.quat();
        *quat.x.value_mut() = x;
        *quat.y.value_mut() = y;
        *quat.z.value_mut() = z;
        *quat.w.value_mut() = w;
        fused_reading.set_quat(quat);
        true
    }
}

impl FusionAlgorithm for OrientationQuaternionFusionAlgorithmUsingEulerAngles {
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use super::*;
    use services_on_device_model_s1::generic_sensor_consts::EPSILON;

    /// `euler_angles_in_degrees_test_values` of `orientation_test_data.h`:
    /// alpha, beta and gamma in degrees.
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

    /// `quaternions_test_values` of `orientation_test_data.h`: x, y, z, w.
    /// `kRootTwoOverTwo` is `sqrt(2) / 2`.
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
    /// fused sensor. The fake is kept alive here, since the algorithm holds a
    /// `Weak`.
    struct Fixture {
        algorithm: OrientationQuaternionFusionAlgorithmUsingEulerAngles,
        fake_fusion_sensor: Rc<FakeSources>,
    }

    fn fixture() -> Fixture {
        let mut algorithm = OrientationQuaternionFusionAlgorithmUsingEulerAngles::new(true);
        let fake: Rc<FakeSources> = Rc::new(FakeSources::default());
        let weak: Weak<dyn FusionSources> = Rc::downgrade(&fake) as Weak<dyn FusionSources>;
        algorithm.attach_sources(weak);
        Fixture {
            algorithm,
            fake_fusion_sensor: fake,
        }
    }

    /// The one source type of the algorithm.
    fn source_type(algorithm: &OrientationQuaternionFusionAlgorithmUsingEulerAngles) -> SensorType {
        let types = algorithm.source_types();
        assert_eq!(types.len(), 1);
        *types.iter().next().expect("one source type")
    }

    /// A reading with the Euler angles `(alpha, beta, gamma)`, in the fields
    /// `z`, `x` and `y` as the C++ test sets them.
    fn euler_reading(alpha: f64, beta: f64, gamma: f64) -> SensorReading {
        let mut reading = SensorReading::new();
        let mut euler = reading.xyz();
        *euler.z.value_mut() = alpha;
        *euler.x.value_mut() = beta;
        *euler.y.value_mut() = gamma;
        reading.set_xyz(euler);
        reading
    }

    fn check_quaternion(
        fixture: &mut Fixture,
        source: SensorType,
        reading: SensorReading,
        expected: [f64; 4],
        index: usize,
    ) {
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(source, reading, true);
        let mut fused = SensorReading::new();
        assert!(
            fixture.algorithm.get_fused_data(source, &mut fused),
            "on test value {index}"
        );
        let quat = fused.quat();
        let (x, y, z, w) = (
            *quat.x.value(),
            *quat.y.value(),
            *quat.z.value(),
            *quat.w.value(),
        );
        assert!((expected[0] - x).abs() < EPSILON, "on test value {index}");
        assert!((expected[1] - y).abs() < EPSILON, "on test value {index}");
        assert!((expected[2] - z).abs() < EPSILON, "on test value {index}");
        assert!((expected[3] - w).abs() < EPSILON, "on test value {index}");
        assert!(
            (1.0 - (x * x + y * y + z * z + w * w)).abs() < EPSILON,
            "on test value {index}"
        );
    }

    #[test]
    fn read_source_sensor_failed() {
        let mut fixture = fixture();
        let source = source_type(&fixture.algorithm);
        let reading = SensorReading::new();
        fixture
            .fake_fusion_sensor
            .set_sensor_reading(source, reading, false);
        let mut fused = SensorReading::new();
        assert!(!fixture.algorithm.get_fused_data(source, &mut fused));
    }

    #[test]
    fn check_sample_values() {
        let mut fixture = fixture();
        let source = source_type(&fixture.algorithm);
        let quaternions = quaternions_test_values();
        assert_eq!(EULER_ANGLES_IN_DEGREES_TEST_VALUES.len(), quaternions.len());

        for (i, euler) in EULER_ANGLES_IN_DEGREES_TEST_VALUES.iter().enumerate() {
            let reading = euler_reading(euler[0], euler[1], euler[2]);
            check_quaternion(&mut fixture, source, reading, quaternions[i], i);
        }

        // When alpha is NaN, it counts as 0.0. The entries whose alpha is 0.0
        // are reused, and the others are skipped.
        for (i, euler) in EULER_ANGLES_IN_DEGREES_TEST_VALUES.iter().enumerate() {
            if euler[0] != 0.0 {
                continue;
            }
            let reading = euler_reading(f64::NAN, euler[1], euler[2]);
            check_quaternion(&mut fixture, source, reading, quaternions[i], i);
        }
    }
}
