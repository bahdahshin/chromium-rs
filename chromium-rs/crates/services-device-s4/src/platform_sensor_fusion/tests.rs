// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/platform_sensor_fusion_unittest.cc`.
//!
//! Each `TEST_P` is a function that takes `over_mojo`, the value of the
//! feature parameter, and two `#[test]` functions run it with each value.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s1::platform_sensor_configuration::PlatformSensorConfiguration;
use services_device_s1::platform_sensor_fusion_algorithm::{
    PlatformSensorFusionAlgorithm, PlatformSensorFusionAlgorithmBase,
};
use services_on_device_model_s1::generic_sensor_consts::EPSILON;
use services_on_device_model_s1::sensor_reading::{
    SensorReading, SensorReadingField, SensorReadingXYZ,
};

use super::fakes::{CreateBehavior, Core, FakeProvider, FakeSensor, MockClient};
use super::{FusionAlgorithm, FusionSources, PlatformSensorFusion};
use crate::absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer::AbsoluteOrientationEulerAnglesFusionAlgorithmUsingAccelerometerAndMagnetometer as AbsoluteOrientation;
use crate::linear_acceleration_fusion_algorithm_using_accelerometer::LinearAccelerationFusionAlgorithmUsingAccelerometer as LinearAcceleration;
use crate::platform_sensor::{
    ClientRef, PlatformSensor, PlatformSensorBase, PlatformSensorImpl, PlatformSensorProvider,
};

/// `base::Callback`-like result slot of `PlatformSensorFusion::Create`.
type CreateResult = Rc<RefCell<Option<Option<Rc<dyn PlatformSensor>>>>>;

/// The `CreateSensorCallback` that stores the result.
fn result_slot() -> (CreateResult, crate::platform_sensor::CreateSensorCallback) {
    let slot: CreateResult = Rc::new(RefCell::new(None));
    let for_callback = Rc::clone(&slot);
    (
        slot,
        Box::new(move |sensor| {
            *for_callback.borrow_mut() = Some(sensor);
        }),
    )
}

/// The sensor that the callback stored, or `None` when it was not called with
/// a sensor.
fn take_result(slot: &CreateResult) -> Option<Rc<dyn PlatformSensor>> {
    slot.borrow_mut().take().flatten()
}

fn as_dyn(sensor: &Rc<FakeSensor>) -> Rc<dyn PlatformSensor> {
    Rc::clone(sensor) as Rc<dyn PlatformSensor>
}

fn start_listening(
    core: &Core,
    owner: &dyn PlatformSensorImpl,
    client: &ClientRef,
    frequency: f64,
) -> bool {
    core.start_listening(owner, client, &PlatformSensorConfiguration::new(frequency))
}

fn stop_listening_at(
    core: &Core,
    owner: &dyn PlatformSensorImpl,
    client: &ClientRef,
    frequency: f64,
) -> bool {
    core.stop_listening_with_configuration(
        owner,
        client,
        &PlatformSensorConfiguration::new(frequency),
    )
}

fn add_client(core: &Core, client: &ClientRef) {
    core.add_client(client.clone());
}

fn remove_client(core: &Core, owner: &dyn PlatformSensorImpl, client: &ClientRef) {
    core.remove_client(owner, client);
}

/// `CheckConfigsCountForClient(sensor, client, expected_count)`.
fn check_configs_count_for_client(core: &Core, client: &ClientRef, expected_count: usize) {
    assert_eq!(core.config_count(client).unwrap_or(0), expected_count);
}

/// The reading that `set_xyz` gives with the three values.
fn reading_xyz(x: f64, y: f64, z: f64) -> SensorReading {
    let mut reading = SensorReading::new();
    reading.set_xyz(SensorReadingXYZ {
        timestamp: SensorReadingField::new(0.0),
        x: SensorReadingField::new(x),
        y: SensorReadingField::new(y),
        z: SensorReadingField::new(z),
    });
    reading
}

/// `EXPECT_DOUBLE_EQ` on each value: equal within four units in the last place.
fn assert_near(actual: [f64; 3], expected: [f64; 3]) {
    for (a, e) in actual.iter().zip(expected.iter()) {
        let tolerance = 4.0 * f64::EPSILON * a.abs().max(e.abs());
        assert!((a - e).abs() <= tolerance, "{a} != {e}");
    }
}

fn xyz_of(reading: &SensorReading) -> [f64; 3] {
    let xyz = reading.xyz();
    [*xyz.x.value(), *xyz.y.value(), *xyz.z.value()]
}

/// The fusion function of `CustomizableFusionAlgorithm`.
type FusionFunction = Rc<dyn Fn(&SensorReading, &mut SensorReading)>;

/// `CustomizableFusionAlgorithm`: a fusion of the accelerometer into the
/// gravity, with a fusion function that the test sets.
struct CustomizableFusionAlgorithm {
    base: PlatformSensorFusionAlgorithmBase,
    sources: Option<Weak<dyn FusionSources>>,
    fusion_function: Rc<RefCell<FusionFunction>>,
}

impl CustomizableFusionAlgorithm {
    const LOW_LEVEL_SENSOR_TYPE: SensorType = SensorType::ACCELEROMETER;
    const FUSION_SENSOR_TYPE: SensorType = SensorType::GRAVITY;

    fn new(fusion_function: Rc<RefCell<FusionFunction>>) -> Self {
        let mut source_types = std::collections::BTreeSet::new();
        source_types.insert(Self::LOW_LEVEL_SENSOR_TYPE);
        Self {
            base: PlatformSensorFusionAlgorithmBase::new(Self::FUSION_SENSOR_TYPE, source_types),
            sources: None,
            fusion_function,
        }
    }
}

impl PlatformSensorFusionAlgorithm for CustomizableFusionAlgorithm {
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase {
        &mut self.base
    }

    fn get_fused_data_internal(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        assert_eq!(which_sensor_changed, Self::LOW_LEVEL_SENSOR_TYPE);
        let sources = self
            .sources
            .as_ref()
            .and_then(Weak::upgrade)
            .expect("the algorithm has a fused sensor");
        let mut low_level_reading = SensorReading::new();
        assert!(sources.get_source_reading(Self::LOW_LEVEL_SENSOR_TYPE, &mut low_level_reading));
        let function = Rc::clone(&*self.fusion_function.borrow());
        (*function)(&low_level_reading, fused_reading);
        true
    }
}

impl FusionAlgorithm for CustomizableFusionAlgorithm {
    fn attach_sources(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }
}

/// `FusionAlgorithmCopyLowLevelValues`.
fn fusion_algorithm_copy_low_level_values(low: &SensorReading, fused: &mut SensorReading) {
    let mut xyz = fused.xyz();
    *xyz.x.value_mut() = *low.raw().values[0].value();
    *xyz.y.value_mut() = *low.raw().values[1].value();
    *xyz.z.value_mut() = *low.raw().values[2].value();
    fused.set_xyz(xyz);
}

/// `FusionAlgorithmSubtractEpsilonFromX`.
fn fusion_algorithm_subtract_epsilon_from_x(low: &SensorReading, fused: &mut SensorReading) {
    let mut xyz = fused.xyz();
    *xyz.x.value_mut() = *low.raw().values[0].value() - EPSILON;
    *xyz.y.value_mut() = *low.raw().values[1].value();
    *xyz.z.value_mut() = *low.raw().values[2].value();
    fused.set_xyz(xyz);
}

/// The state of one test: the provider, and the sensors that were created.
struct Fixture {
    provider: Rc<FakeProvider>,
    accelerometer: Option<Rc<FakeSensor>>,
    magnetometer: Option<Rc<FakeSensor>>,
}

impl Fixture {
    fn new(over_mojo: bool) -> Self {
        Self {
            provider: FakeProvider::new(over_mojo),
            accelerometer: None,
            magnetometer: None,
        }
    }

    fn create_sensor(&self, sensor_type: SensorType) -> Option<Rc<FakeSensor>> {
        let (slot, callback) = result_slot();
        self.provider.create_sensor(sensor_type, callback);
        let sensor = take_result(&slot)?;
        assert_eq!(sensor.base().sensor_type(), sensor_type);
        self.provider.last_created(sensor_type)
    }

    /// `CreateAccelerometer()`.
    fn create_accelerometer(&mut self) {
        let sensor = self
            .create_sensor(SensorType::ACCELEROMETER)
            .expect("the accelerometer is created");
        self.accelerometer = Some(sensor);
    }

    /// `CreateMagnetometer()`.
    fn create_magnetometer(&mut self) {
        let sensor = self
            .create_sensor(SensorType::MAGNETOMETER)
            .expect("the magnetometer is created");
        self.magnetometer = Some(sensor);
    }

    /// `CreateFusionSensor(algorithm)`: returns the fused sensor, or `None`.
    fn create_fusion_sensor(
        &self,
        algorithm: Box<dyn FusionAlgorithm>,
    ) -> Option<Rc<dyn PlatformSensor>> {
        let (slot, callback) = result_slot();
        PlatformSensorFusion::create(self.provider.as_weak(), algorithm, callback);
        take_result(&slot)
    }

    fn create_linear_acceleration_fusion_sensor(&self) -> Option<Rc<dyn PlatformSensor>> {
        self.create_fusion_sensor(Box::new(LinearAcceleration::new()))
    }

    fn create_absolute_orientation_euler_angles_fusion_sensor(
        &self,
    ) -> Option<Rc<dyn PlatformSensor>> {
        self.create_fusion_sensor(Box::new(AbsoluteOrientation::new()))
    }

    fn accelerometer(&self) -> Rc<FakeSensor> {
        Rc::clone(
            self.accelerometer
                .as_ref()
                .expect("the accelerometer exists"),
        )
    }

    fn magnetometer(&self) -> Rc<FakeSensor> {
        Rc::clone(self.magnetometer.as_ref().expect("the magnetometer exists"))
    }

    fn fused_core(&self) -> Rc<Core> {
        self.provider
            .last_fused_core()
            .expect("a fused sensor was made")
    }
}

// The following code tests creating a fusion sensor that needs one source
// sensor.

fn source_sensor_already_exists(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    fixture.create_accelerometer();
    // Now the source sensor already exists.
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_some());
    let fusion = fixture.create_linear_acceleration_fusion_sensor();
    let fusion = fusion.expect("the fusion sensor is created");
    assert_eq!(fusion.base().sensor_type(), SensorType::LINEAR_ACCELERATION);
}

fn source_sensor_works_separately(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    fixture.create_accelerometer();
    let accelerometer = fixture.accelerometer();
    assert!(!accelerometer.core().is_active_for_testing());

    let client = MockClient::new();
    let client_ref: ClientRef = client.as_client_ref();
    add_client(accelerometer.core(), &client_ref);
    assert!(start_listening(
        accelerometer.core(),
        &*accelerometer,
        &client_ref,
        10.0
    ));
    assert!(accelerometer.core().is_active_for_testing());

    let fusion = fixture
        .create_linear_acceleration_fusion_sensor()
        .expect("the fusion sensor is created");
    let fused = fixture.fused_core();
    assert_eq!(fusion.base().sensor_type(), SensorType::LINEAR_ACCELERATION);
    assert!(!fused.is_active_for_testing());

    add_client(&fused, &client_ref);
    assert!(start_listening(&fused, &*fusion, &client_ref, 10.0));
    assert!(fused.is_active_for_testing());

    assert!(stop_listening_at(&fused, &*fusion, &client_ref, 10.0));
    assert!(!fused.is_active_for_testing());
    // The client still listens to the accelerometer.
    assert!(accelerometer.core().is_active_for_testing());

    remove_client(accelerometer.core(), &*accelerometer, &client_ref);
    assert!(!accelerometer.core().is_active_for_testing());

    remove_client(&fused, &*fusion, &client_ref);
}

fn source_sensor_does_not_keep_outdated_configs(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    fixture.create_accelerometer();
    let accelerometer = fixture.accelerometer();
    let fusion = fixture
        .create_linear_acceleration_fusion_sensor()
        .expect("the fusion sensor is created");
    let fused = fixture.fused_core();
    assert_eq!(fusion.base().sensor_type(), SensorType::LINEAR_ACCELERATION);

    let client = MockClient::new_for(&fusion);
    let client_ref = client.as_client_ref();
    assert!(start_listening(&fused, &*fusion, &client_ref, 10.0));
    assert!(start_listening(&fused, &*fusion, &client_ref, 20.0));
    assert!(start_listening(&fused, &*fusion, &client_ref, 30.0));
    assert_eq!(fused.config_map_size(), 1);
    assert_eq!(accelerometer.core().config_map_size(), 1);
    check_configs_count_for_client(&fused, &client_ref, 3);

    // Fusion sensor is a client for its sources, however it must keep only one
    // active configuration for them at a time.
    let fusion_as_client = accelerometer.core().config_clients();
    assert_eq!(fusion_as_client.len(), 1);
    let fusion_client = &fusion_as_client[0];
    check_configs_count_for_client(accelerometer.core(), fusion_client, 1);

    assert!(stop_listening_at(&fused, &*fusion, &client_ref, 30.0));
    assert!(stop_listening_at(&fused, &*fusion, &client_ref, 20.0));
    check_configs_count_for_client(&fused, &client_ref, 1);
    check_configs_count_for_client(accelerometer.core(), fusion_client, 1);

    assert!(stop_listening_at(&fused, &*fusion, &client_ref, 10.0));
    check_configs_count_for_client(&fused, &client_ref, 0);
    check_configs_count_for_client(accelerometer.core(), fusion_client, 0);
}

fn all_source_sensors_stopped_on_single_source_failure(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    fixture.create_accelerometer();
    assert!(fixture.accelerometer.is_some());
    fixture.create_magnetometer();
    // Magnetometer will be started after Accelerometer for the given sensor
    // fusion algorithm.
    fixture.magnetometer().set_start_sensor_result(false);

    let fusion = fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(
        fusion.base().sensor_type(),
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    );
    let fused = fixture.fused_core();
    let client = MockClient::new_for(&fusion);
    let client_ref = client.as_client_ref();
    assert!(!start_listening(&fused, &*fusion, &client_ref, 10.0));
    assert!(!fused.is_active_for_testing());
    assert!(!fixture.accelerometer().core().is_active_for_testing());
    assert!(!fixture.magnetometer().core().is_active_for_testing());
}

fn source_sensor_needs_to_be_created(over_mojo: bool) {
    let fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    let fusion = fixture
        .create_linear_acceleration_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(fusion.base().sensor_type(), SensorType::LINEAR_ACCELERATION);
}

fn source_sensor_is_not_available(over_mojo: bool) {
    let fixture = Fixture::new(over_mojo);
    // Accelerometer is not available.
    fixture
        .provider
        .set_create_behavior(SensorType::ACCELEROMETER, CreateBehavior::NotAvailable);
    assert!(fixture.create_linear_acceleration_fusion_sensor().is_none());
}

// The following code tests creating a fusion sensor that needs two source
// sensors.

fn both_source_sensors_already_exist(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    fixture.create_accelerometer();
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_some());
    assert!(fixture
        .provider
        .get_sensor(SensorType::MAGNETOMETER)
        .is_none());
    fixture.create_magnetometer();
    assert!(fixture
        .provider
        .get_sensor(SensorType::MAGNETOMETER)
        .is_some());
    let fusion = fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(
        fusion.base().sensor_type(),
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    );
}

fn both_source_sensors_need_to_be_created(over_mojo: bool) {
    let fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    assert!(fixture
        .provider
        .get_sensor(SensorType::MAGNETOMETER)
        .is_none());
    let fusion = fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(
        fusion.base().sensor_type(),
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    );
}

fn both_source_sensors_are_not_available(over_mojo: bool) {
    let fixture = Fixture::new(over_mojo);
    // Failure.
    fixture
        .provider
        .set_default_create_behavior(CreateBehavior::NotAvailable);
    assert!(fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .is_none());
}

fn one_source_sensor_already_exists_the_other_source_sensor_needs_to_be_created(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    fixture.create_accelerometer();
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_some());
    assert!(fixture
        .provider
        .get_sensor(SensorType::MAGNETOMETER)
        .is_none());
    let fusion = fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(
        fusion.base().sensor_type(),
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    );
}

fn one_source_sensor_already_exists_the_other_source_sensor_is_not_available(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    fixture.create_accelerometer();
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_some());
    // Magnetometer is not available.
    fixture
        .provider
        .set_create_behavior(SensorType::MAGNETOMETER, CreateBehavior::NotAvailable);
    assert!(fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .is_none());
}

fn one_source_sensor_needs_to_be_created_the_other_source_sensor_is_not_available(over_mojo: bool) {
    let fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    // Magnetometer is not available.
    fixture
        .provider
        .set_create_behavior(SensorType::MAGNETOMETER, CreateBehavior::NotAvailable);
    assert!(fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .is_none());
}

fn fusion_sensor_maximum_supported_frequency_is_the_maximum_of_its_source_sensors(over_mojo: bool) {
    let mut fixture = Fixture::new(over_mojo);
    assert!(fixture
        .provider
        .get_sensor(SensorType::ACCELEROMETER)
        .is_none());
    fixture.create_accelerometer();
    fixture
        .accelerometer()
        .set_maximum_supported_frequency(30.0);
    assert!(fixture
        .provider
        .get_sensor(SensorType::MAGNETOMETER)
        .is_none());
    fixture.create_magnetometer();
    fixture.magnetometer().set_maximum_supported_frequency(20.0);

    let fusion = fixture
        .create_absolute_orientation_euler_angles_fusion_sensor()
        .expect("the fusion sensor is created");
    assert_eq!(
        fusion.base().sensor_type(),
        SensorType::ABSOLUTE_ORIENTATION_EULER_ANGLES
    );
    assert_eq!(fusion.maximum_supported_frequency(), 30.0);

    let fused = fixture.fused_core();
    let client = MockClient::new_for(&fusion);
    let client_ref = client.as_client_ref();
    assert!(start_listening(&fused, &*fusion, &client_ref, 30.0));
}

fn fusion_is_significantly_different(over_mojo: bool) {
    // Due to inaccuracy of calculations between doubles, difference between two
    // input values has to be bigger than the threshold value used in
    // significantly different check.
    let fixture = Fixture::new(over_mojo);
    let algorithm = LinearAcceleration::new();
    let threshold = algorithm.threshold();
    let fusion = fixture
        .create_fusion_sensor(Box::new(algorithm))
        .expect("the fusion sensor is created");
    let fusion_type = fusion.base().sensor_type();

    let value_to_flip_threshold = threshold + EPSILON;
    let value_not_to_flip_threshold = threshold - EPSILON;

    // Made up test values.
    let reading1 = reading_xyz(0.1, 0.5, 10.0);
    let mut reading2 = reading_xyz(0.1, 0.5, 10.0);

    // Compared values are same.
    // reading1: 0.1, 0.5, 10.0
    // reading2: 0.1, 0.5, 10.0
    assert!(!fusion.is_significantly_different(&reading1, &reading2, fusion_type));

    // Compared values do not significantly differ from each other.
    // reading1: 0.1, 0.5, 10.0
    // reading2: 0.1, 0.5, 10.00001
    let mut xyz = reading2.xyz();
    *xyz.z.value_mut() += value_not_to_flip_threshold;
    reading2.set_xyz(xyz);
    assert!(!fusion.is_significantly_different(&reading1, &reading2, fusion_type));

    // Compared values significantly differ from each other.
    // reading1: 0.1, 0.5, 10.0
    // reading2: 0.1, 0.5, 10.11001
    let mut xyz = reading2.xyz();
    *xyz.z.value_mut() += value_to_flip_threshold;
    reading2.set_xyz(xyz);
    assert!(fusion.is_significantly_different(&reading1, &reading2, fusion_type));
}

fn on_sensor_reading_changed(over_mojo: bool) {
    // Accelerometer is selected as low-level sensor.
    let mut fixture = Fixture::new(over_mojo);
    fixture.create_accelerometer();
    let accelerometer = fixture.accelerometer();
    accelerometer.set_start_sensor_result(true);
    let client_low_level = MockClient::new_for(&as_dyn(&accelerometer));

    let initial: FusionFunction = Rc::new(fusion_algorithm_copy_low_level_values);
    let fusion_function: Rc<RefCell<FusionFunction>> = Rc::new(RefCell::new(initial));
    let algorithm = CustomizableFusionAlgorithm::new(Rc::clone(&fusion_function));
    let threshold = algorithm.threshold();
    let fusion = fixture
        .create_fusion_sensor(Box::new(algorithm))
        .expect("the fusion sensor is created");
    let fused = fixture.fused_core();
    assert_eq!(
        fusion.base().sensor_type(),
        CustomizableFusionAlgorithm::FUSION_SENSOR_TYPE
    );

    let client_fusion = MockClient::new_for(&fusion);
    let client_fusion_ref = client_fusion.as_client_ref();
    assert!(start_listening(&fused, &*fusion, &client_fusion_ref, 10.0));

    // Made up test values.
    let test_value_x = 0.6;
    let test_value_y = 0.9;
    let test_value_z = 1.1;
    let value_to_flip_threshold = threshold + EPSILON;
    let value_to_flip_threshold_rounded = threshold;

    struct Step {
        low_input: [f64; 3],
        low_expected: [f64; 3],
        low_event: bool,
        fusion_input: [f64; 3],
        fusion_expected: [f64; 3],
        fusion_event: bool,
        function: fn(&SensorReading, &mut SensorReading),
    }
    let steps = [
        // Test set 1
        // Triggers low-level and fusion reading as initial sensor values are zero.
        Step {
            low_input: [test_value_x, test_value_y, test_value_z],
            low_expected: [test_value_x, test_value_y, test_value_z],
            low_event: true,
            fusion_input: [test_value_x, test_value_y, test_value_z],
            fusion_expected: [test_value_x, test_value_y, test_value_z],
            fusion_event: true,
            function: fusion_algorithm_copy_low_level_values,
        },
        // Test set 2
        // Doesn't trigger low-level reading event as rounded value is same as
        // earlier. Because of that fusion sensor event is not either triggered.
        Step {
            low_input: [test_value_x + EPSILON, test_value_y, test_value_z],
            low_expected: [test_value_x, test_value_y, test_value_z],
            low_event: false,
            fusion_input: [test_value_x, test_value_y, test_value_z],
            fusion_expected: [test_value_x, test_value_y, test_value_z],
            fusion_event: false,
            function: fusion_algorithm_subtract_epsilon_from_x,
        },
        // Test set 3
        // In current code as fusion sensor values are rounded before the
        // significance check, the difference between values must be much bigger
        // than the threshold value.
        Step {
            low_input: [
                test_value_x + value_to_flip_threshold,
                test_value_y,
                test_value_z,
            ],
            low_expected: [
                test_value_x + value_to_flip_threshold_rounded,
                test_value_y,
                test_value_z,
            ],
            low_event: true,
            fusion_input: [
                test_value_x + value_to_flip_threshold,
                test_value_y,
                test_value_z,
            ],
            fusion_expected: [
                test_value_x + value_to_flip_threshold_rounded,
                test_value_y,
                test_value_z,
            ],
            fusion_event: true,
            function: fusion_algorithm_copy_low_level_values,
        },
    ];

    for step in steps {
        let function: FusionFunction = Rc::new(step.function);
        *fusion_function.borrow_mut() = function;

        // First add low-level sensor readings. The clients record the events
        // at once, so the events of the step are the new entries.
        let low_before = client_low_level.changed.borrow().len();
        let fusion_before = client_fusion.changed.borrow().len();
        let reading = reading_xyz(step.low_input[0], step.low_input[1], step.low_input[2]);
        accelerometer.add_new_reading(&reading);
        let low_events = client_low_level.changed.borrow().len() - low_before;
        let fusion_events = client_fusion.changed.borrow().len() - fusion_before;
        assert_eq!(low_events, usize::from(step.low_event));
        assert_eq!(fusion_events, usize::from(step.fusion_event));

        // Once new values are added, we can check that low-level sensors and
        // fusion sensor have correct values.
        // Check rounded low-level sensor values.
        let mut out = SensorReading::new();
        assert!(accelerometer.core().get_latest_reading(&mut out));
        assert_near(xyz_of(&out), step.low_expected);
        // Check raw low-level sensor values.
        assert!(accelerometer.core().get_latest_raw_reading(&mut out));
        assert_eq!(xyz_of(&out), step.low_input);
        // Check rounded fusion sensor values.
        assert!(fused.get_latest_reading(&mut out));
        assert_near(xyz_of(&out), step.fusion_expected);
        // Check raw fusion sensor values.
        assert!(fused.get_latest_raw_reading(&mut out));
        assert_eq!(xyz_of(&out), step.fusion_input);
    }
}

fn provider_destroyed_while_creating_fused_sensor(over_mojo: bool) {
    // In a real PlatformSensorProvider implementation, creating the sensor is an
    // asynchronous task. Delay invoking the callback to simulate that behavior.
    let provider = FakeProvider::new(over_mojo);
    provider.set_default_create_behavior(CreateBehavior::Defer);

    let (create_slot, callback) = result_slot();
    PlatformSensorFusion::create(
        provider.as_weak(),
        Box::new(LinearAcceleration::new()),
        callback,
    );
    let finish_create_sensor = provider
        .take_deferred(SensorType::ACCELEROMETER)
        .expect("the sensor creation is deferred");
    assert!(create_slot.borrow().is_none());

    // Reset the sensor provider before the fused sensor is created and check
    // that the CreateSensor callback is invoked with nullptr.
    drop(provider);
    assert!(matches!(&*create_slot.borrow(), Some(None)));

    // Run the delayed callback. Nothing should happen since the provider is
    // already destroyed.
    let sensor: Rc<dyn PlatformSensor> =
        Rc::new(FakeSensor::new(SensorType::ACCELEROMETER, over_mojo));
    finish_create_sensor(Some(sensor));
    assert!(matches!(&*create_slot.borrow(), Some(None)));
}

/// The `TEST_P` functions, each run with both values of the feature parameter.
mod feature_params {
    #[test]
    fn source_sensor_already_exists() {
        super::source_sensor_already_exists(false);
        super::source_sensor_already_exists(true);
    }

    #[test]
    fn source_sensor_works_separately() {
        super::source_sensor_works_separately(false);
        super::source_sensor_works_separately(true);
    }

    #[test]
    fn source_sensor_does_not_keep_outdated_configs() {
        super::source_sensor_does_not_keep_outdated_configs(false);
        super::source_sensor_does_not_keep_outdated_configs(true);
    }

    #[test]
    fn all_source_sensors_stopped_on_single_source_failure() {
        super::all_source_sensors_stopped_on_single_source_failure(false);
        super::all_source_sensors_stopped_on_single_source_failure(true);
    }

    #[test]
    fn source_sensor_needs_to_be_created() {
        super::source_sensor_needs_to_be_created(false);
        super::source_sensor_needs_to_be_created(true);
    }

    #[test]
    fn source_sensor_is_not_available() {
        super::source_sensor_is_not_available(false);
        super::source_sensor_is_not_available(true);
    }

    #[test]
    fn both_source_sensors_already_exist() {
        super::both_source_sensors_already_exist(false);
        super::both_source_sensors_already_exist(true);
    }

    #[test]
    fn both_source_sensors_need_to_be_created() {
        super::both_source_sensors_need_to_be_created(false);
        super::both_source_sensors_need_to_be_created(true);
    }

    #[test]
    fn both_source_sensors_are_not_available() {
        super::both_source_sensors_are_not_available(false);
        super::both_source_sensors_are_not_available(true);
    }

    #[test]
    fn one_source_sensor_already_exists_the_other_source_sensor_needs_to_be_created() {
        super::one_source_sensor_already_exists_the_other_source_sensor_needs_to_be_created(false);
        super::one_source_sensor_already_exists_the_other_source_sensor_needs_to_be_created(true);
    }

    #[test]
    fn one_source_sensor_already_exists_the_other_source_sensor_is_not_available() {
        super::one_source_sensor_already_exists_the_other_source_sensor_is_not_available(false);
        super::one_source_sensor_already_exists_the_other_source_sensor_is_not_available(true);
    }

    #[test]
    fn one_source_sensor_needs_to_be_created_the_other_source_sensor_is_not_available() {
        super::one_source_sensor_needs_to_be_created_the_other_source_sensor_is_not_available(
            false,
        );
        super::one_source_sensor_needs_to_be_created_the_other_source_sensor_is_not_available(true);
    }

    #[test]
    fn fusion_sensor_maximum_supported_frequency_is_the_maximum_of_its_source_sensors() {
        super::fusion_sensor_maximum_supported_frequency_is_the_maximum_of_its_source_sensors(
            false,
        );
        super::fusion_sensor_maximum_supported_frequency_is_the_maximum_of_its_source_sensors(true);
    }

    #[test]
    fn fusion_is_significantly_different() {
        super::fusion_is_significantly_different(false);
        super::fusion_is_significantly_different(true);
    }

    #[test]
    fn on_sensor_reading_changed() {
        super::on_sensor_reading_changed(false);
        super::on_sensor_reading_changed(true);
    }

    #[test]
    fn provider_destroyed_while_creating_fused_sensor() {
        super::provider_destroyed_while_creating_fused_sensor(false);
        super::provider_destroyed_while_creating_fused_sensor(true);
    }
}
