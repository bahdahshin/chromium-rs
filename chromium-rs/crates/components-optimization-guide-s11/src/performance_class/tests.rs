// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `performance_class.rs`, ported from
//! `performance_class_unittest.cc`.
//!
//! The C++ tests use `on_device_model::FakeServiceLauncher` of
//! `services/on_device_model/public/cpp/test_support/fake_service.{h,cc}`. This
//! port does not port that fake. [`FakeRemote`] answers the calls that these
//! tests make: a bound remote answers with the performance class of the settings
//! and 1024 MB of VRAM, or reports the disconnect reason of the settings. An
//! unbound remote reports a crash on each request, as the unbound mojo remote of
//! the C++ fixture does.
//!
//! The CPU check of the C++ `SetUp` uses the real machine. These tests give the
//! classifier a fixed 16 GiB and 8 processors instead, which is what
//! `IsCpuCapable` needs to be true.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::Subscription;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;
use chromium_proto::components::optimization_guide::proto::on_device_base_model_metadata::OnDeviceModelPerformanceHint;
use components_optimization_guide_s1::on_device_prefs::localstate;
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::PrefStore;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use services_on_device_model_s1::service_client::{
    ServiceClient, ServiceDisconnectReason, ServiceRemote,
};
use services_webnn_s1::on_device_model_capabilities::CapabilityFlags;
use services_webnn_s1::on_device_model_features::{
    ON_DEVICE_MODEL_CPU_BACKEND, ON_DEVICE_MODEL_FORCE_CPU_BACKEND,
};

use super::*;

/// The version that the classifier records, `version_info::GetVersionNumber()`.
const TEST_VERSION: &str = "120.0.6099.1";

/// A system with enough memory and processors for the CPU backend.
const TEST_TOTAL_MEMORY: u64 = 16 * 1024 * 1024 * 1024;
const TEST_PROCESSORS: i32 = 8;

const PERFORMANCE_CLASS_HISTOGRAM_NAME: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClass";
const TRANSITION_HISTOGRAM_PREFIX: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClassTransition.";
const STARTUP_STATE_HISTOGRAM_NAME: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClassStartupState";

/// The settings of the fake service.
#[derive(Clone, Copy, Debug, Default)]
struct FakeSettings {
    /// When set, the service disconnects with this reason instead of answering.
    service_disconnect_reason: Option<ServiceDisconnectReason>,
    /// The performance class that the service answers with.
    performance_class: Option<mojom::PerformanceClass>,
}

/// A remote of the fake service.
struct FakeRemote {
    bound: bool,
    settings: Rc<RefCell<FakeSettings>>,
    disconnect_handler: Option<Box<dyn FnMut(u32, String)>>,
}

impl FakeRemote {
    fn report_disconnect(&mut self, custom_reason: u32) {
        if let Some(handler) = self.disconnect_handler.as_mut() {
            handler(custom_reason, String::new());
        }
    }

    /// The service crashes: the disconnect reason is `kUnspecified`.
    fn crash(&mut self) {
        self.report_disconnect(ServiceDisconnectReason::Unspecified as u32);
    }
}

impl ServiceRemote for FakeRemote {
    fn is_bound(&self) -> bool {
        self.bound
    }

    fn reset_on_idle_timeout(&mut self, _timeout: Duration) {}

    fn set_disconnect_with_reason_handler(&mut self, handler: Box<dyn FnMut(u32, String)>) {
        self.disconnect_handler = Some(handler);
    }
}

impl PerformanceInfoRemote for FakeRemote {
    fn get_device_and_performance_info(
        &mut self,
        reply: Box<dyn FnOnce(mojom::DevicePerformanceInfo, mojom::DeviceInfo)>,
    ) {
        if !self.bound {
            self.crash();
            return;
        }
        let settings = *self.settings.borrow();
        if let Some(reason) = settings.service_disconnect_reason {
            self.report_disconnect(reason as u32);
            return;
        }
        let performance_class = settings
            .performance_class
            .unwrap_or(mojom::PerformanceClass::kVeryHigh);
        reply(
            mojom::DevicePerformanceInfo {
                performance_class,
                vram_mb: 1024,
            },
            mojom::DeviceInfo::default(),
        );
    }
}

/// Registers the local state prefs that the classifier reads. The C++ test calls
/// `RegisterLocalStatePrefs`, which takes a `PrefRegistrySimple` that does not
/// give out its registry. These four are the ones registered there that this
/// file uses, with the same defaults.
fn register_test_local_state_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        localstate::ON_DEVICE_PERFORMANCE_CLASS,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        localstate::ON_DEVICE_PERFORMANCE_CLASS_VERSION,
        Value::String(String::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        localstate::ON_DEVICE_VRAM_MB,
        Value::String("0".to_owned()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        localstate::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID,
        Value::String(String::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// An in-memory user pref store. The `MemoryPrefStore` of `components-prefs-s2`
/// is private to that crate, so the same behaviour is written here.
#[derive(Default)]
struct MemoryUserStore {
    values: RefCell<Dict>,
}

impl PrefStore for MemoryUserStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryUserStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, _key: &str, _flags: u32) {}

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryUserStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// The local state prefs of this file, in a pref service on an in-memory store.
fn make_local_state() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register_test_local_state_prefs(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryUserStore::default())));
    factory.create(registry)
}

fn make_env(
    features: FeatureList,
    command_line: CommandLine,
    histograms: &Histograms,
) -> ClassifierEnvironment {
    ClassifierEnvironment {
        features,
        histograms: histograms.clone(),
        command_line,
        total_physical_memory: TEST_TOTAL_MEMORY,
        number_of_processors: TEST_PROCESSORS,
        version_number: TEST_VERSION.to_owned(),
    }
}

fn make_service_client(
    settings: &Rc<RefCell<FakeSettings>>,
    bound: bool,
) -> Rc<RefCell<ServiceClient<FakeRemote>>> {
    let settings = Rc::clone(settings);
    Rc::new(RefCell::new(ServiceClient::new(Box::new(move || {
        FakeRemote {
            bound,
            settings: Rc::clone(&settings),
            disconnect_handler: None,
        }
    }))))
}

/// A classifier with its own fake service, the way the C++ fixtures build one.
struct Fixture {
    local_state: Rc<PrefService>,
    histograms: Histograms,
    service_client: Rc<RefCell<ServiceClient<FakeRemote>>>,
    classifier: PerformanceClassifier<FakeRemote>,
}

impl Fixture {
    fn new(settings: FakeSettings, bound: bool) -> Self {
        let local_state = make_local_state();
        Self::with_local_state(
            local_state,
            settings,
            bound,
            FeatureList::default(),
            CommandLine::default(),
        )
    }

    fn with_local_state(
        local_state: Rc<PrefService>,
        settings: FakeSettings,
        bound: bool,
        features: FeatureList,
        command_line: CommandLine,
    ) -> Self {
        let histograms = Histograms::default();
        let settings = Rc::new(RefCell::new(settings));
        let service_client = make_service_client(&settings, bound);
        let classifier = PerformanceClassifier::new(
            Rc::clone(&local_state),
            Rc::clone(&service_client),
            make_env(features, command_line, &histograms),
        );
        Self {
            local_state,
            histograms,
            service_client,
            classifier,
        }
    }
}

fn update_class(local_state: &PrefService, class: OnDeviceModelPerformanceClass) {
    update_performance_class_pref(local_state, class, TEST_VERSION);
}

fn perf_info(class: mojom::PerformanceClass, vram_mb: u64) -> mojom::DevicePerformanceInfo {
    mojom::DevicePerformanceInfo {
        performance_class: class,
        vram_mb,
    }
}

fn device_info(vendor_id: i32, device_id: i32, driver_version: &str) -> mojom::DeviceInfo {
    mojom::DeviceInfo {
        vendor_id,
        device_id,
        driver_version: driver_version.to_owned(),
        supports_fp16: false,
        gpu_blocked_reason: None,
    }
}

/// `ExpectUniqueSample`: exactly one sample was recorded, with this value.
fn expect_unique_sample(histograms: &Histograms, name: &str, value: i64) {
    assert_eq!(histograms.samples(name), vec![value], "histogram {name}");
}

#[test]
fn is_performance_class_compatible_test() {
    assert!(!is_performance_class_compatible(
        "4,6",
        OnDeviceModelPerformanceClass::Error
    ));
    assert!(is_performance_class_compatible(
        "4,6",
        OnDeviceModelPerformanceClass::Medium
    ));
    assert!(!is_performance_class_compatible(
        "4,6",
        OnDeviceModelPerformanceClass::High
    ));
    assert!(is_performance_class_compatible(
        "4,6",
        OnDeviceModelPerformanceClass::VeryHigh
    ));
}

#[test]
fn update_prefs() {
    let local_state = make_local_state();

    assert_eq!(
        performance_class_from_pref(&local_state),
        OnDeviceModelPerformanceClass::Unknown
    );

    update_performance_class_pref(
        &local_state,
        OnDeviceModelPerformanceClass::Medium,
        TEST_VERSION,
    );

    assert_eq!(
        performance_class_from_pref(&local_state),
        OnDeviceModelPerformanceClass::Medium
    );
}

#[test]
fn convert_from_mojom() {
    // Converting from mojom should not be lossy.
    use mojom::PerformanceClass as Mojo;
    let inputs = [
        Mojo::kError,
        Mojo::kVeryLow,
        Mojo::kLow,
        Mojo::kMedium,
        Mojo::kHigh,
        Mojo::kVeryHigh,
        Mojo::kGpuBlocked,
        Mojo::kFailedToLoadLibrary,
    ];
    let outputs: HashSet<OnDeviceModelPerformanceClass> = inputs
        .iter()
        .map(|&value| convert_to_on_device_model_performance_class(value))
        .collect();
    assert_eq!(outputs.len(), inputs.len());
}

#[test]
fn groups_are_unique() {
    // Synthetic trial groups should be distinct.
    use OnDeviceModelPerformanceClass as C;
    let inputs = [
        C::Error,
        C::VeryLow,
        C::Low,
        C::Medium,
        C::High,
        C::VeryHigh,
        C::GpuBlocked,
        C::GpuBlockedCpuAdapter,
        C::GpuConfigError,
        C::FailedToLoadLibrary,
        C::ServiceCrash,
    ];
    let outputs: HashSet<&str> = inputs
        .iter()
        .map(|&value| synthetic_trial_group_for_performance_class(value))
        .collect();
    assert_eq!(outputs.len(), inputs.len());
}

/// The fixture of the possible hints tests: a classifier with a class set
/// through the prefs.
struct HintsFixture {
    local_state: Rc<PrefService>,
    classifier: PerformanceClassifier<FakeRemote>,
}

impl HintsFixture {
    fn new() -> Self {
        let local_state = make_local_state();
        update_class(&local_state, OnDeviceModelPerformanceClass::Unknown);
        let settings = Rc::new(RefCell::new(FakeSettings::default()));
        let histograms = Histograms::default();
        let classifier = PerformanceClassifier::new(
            Rc::clone(&local_state),
            make_service_client(&settings, false),
            make_env(FeatureList::default(), CommandLine::default(), &histograms),
        );
        Self {
            local_state,
            classifier,
        }
    }

    fn set_class(&self, class: OnDeviceModelPerformanceClass) {
        update_class(&self.local_state, class);
    }
}

#[test]
fn possible_hints_very_low_device() {
    let fixture = HintsFixture::new();
    fixture.set_class(OnDeviceModelPerformanceClass::VeryLow);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU]
    );
}

#[test]
fn possible_hints_low_device() {
    let fixture = HintsFixture::new();
    fixture.set_class(OnDeviceModelPerformanceClass::Low);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU,
        ]
    );
}

#[test]
fn possible_hints_medium_device() {
    let fixture = HintsFixture::new();
    fixture.set_class(OnDeviceModelPerformanceClass::Medium);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU,
        ]
    );
}

#[test]
fn possible_hints_high_device() {
    let fixture = HintsFixture::new();
    fixture.set_class(OnDeviceModelPerformanceClass::High);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_HIGHEST_QUALITY,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU,
        ]
    );
}

#[test]
fn possible_hints_very_high_device() {
    let fixture = HintsFixture::new();
    fixture.set_class(OnDeviceModelPerformanceClass::VeryHigh);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_HIGHEST_QUALITY,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE,
            OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU,
        ]
    );
}

#[test]
fn possible_hints_force_cpu() {
    let fixture = HintsFixture::new();
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_FORCE_CPU_BACKEND, true);
    fixture.classifier.set_features(features);
    fixture.set_class(OnDeviceModelPerformanceClass::VeryHigh);
    assert_eq!(
        fixture.classifier.get_possible_hints(),
        vec![OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU]
    );
}

/// The fixture of the capabilities tests.
fn capabilities_fixture() -> HintsFixture {
    HintsFixture::new()
}

#[test]
fn supports_audio_input_gpu_capable_high_vram() {
    let fixture = capabilities_fixture();
    fixture.set_class(OnDeviceModelPerformanceClass::High);
    update_vram_pref(&fixture.local_state, 6144);
    assert!(fixture.classifier.supports_audio_input());
}

#[test]
fn supports_audio_input_gpu_capable_low_vram() {
    let fixture = capabilities_fixture();
    fixture.set_class(OnDeviceModelPerformanceClass::High);
    update_vram_pref(&fixture.local_state, 5000);
    assert!(!fixture.classifier.supports_audio_input());
}

#[test]
fn get_possible_on_device_capabilities_thinking_capable_device() {
    let fixture = capabilities_fixture();
    fixture.set_class(OnDeviceModelPerformanceClass::High);
    assert!(fixture
        .classifier
        .get_possible_on_device_capabilities()
        .contains(&CapabilityFlags::Thinking));
}

#[test]
fn get_possible_on_device_capabilities_thinking_incapable_device() {
    let fixture = capabilities_fixture();
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_CPU_BACKEND, false);
    fixture.classifier.set_features(features);
    fixture.set_class(OnDeviceModelPerformanceClass::VeryLow);
    assert!(!fixture
        .classifier
        .get_possible_on_device_capabilities()
        .contains(&CapabilityFlags::Thinking));
}

#[test]
fn on_device_and_performance_info_significant_change() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    // Set initial performance class.
    update_class(prefs, OnDeviceModelPerformanceClass::Low);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    // Error is always significant.
    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kError, 1024),
        device_info(0x1234, 0x5678, "1.0.0"),
    );

    // Should update prefs due to significant performance change.
    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::Error
    );
}

#[test]
fn on_device_and_performance_info_device_info_changed() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    // Set initial performance class and device info.
    update_class(prefs, OnDeviceModelPerformanceClass::Medium);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    // Same class but different device info.
    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kMedium, 1024),
        device_info(0xABCD, 0x5678, "1.0.0"),
    );

    // Should update prefs due to device info change.
    assert_eq!(
        prefs.get_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID),
        "abcd:5678:1.0.0"
    );
}

#[test]
fn on_device_and_performance_info_insignificant_change() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    // Set initial performance class in VeryLow-VeryHigh range.
    update_class(prefs, OnDeviceModelPerformanceClass::VeryHigh);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    // A downgrade to medium, typically when the user is now on battery power.
    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kMedium, 1024),
        device_info(0x1234, 0x5678, "1.0.0"),
    );
    // Performance class should remain unchanged.
    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::VeryHigh
    );
}

#[test]
fn on_device_and_performance_info_suppressed_downgrade_updates_version() {
    // A suppressed run-to-run downgrade should still advance the stored browser
    // version so that classification is not re-run on every startup.
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::VeryHigh);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));
    prefs.set_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_VERSION, "0.0.0.0");

    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kMedium, 1024),
        device_info(0x1234, 0x5678, "1.0.0"),
    );

    // The downgrade is suppressed, so the performance class is unchanged.
    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::VeryHigh
    );
    // The version pref is advanced to the current browser version regardless.
    assert_eq!(
        prefs.get_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_VERSION),
        TEST_VERSION
    );
    // Histograms still record the newly evaluated class and transition.
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::Medium as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        &format!("{TRANSITION_HISTOGRAM_PREFIX}VeryHigh"),
        OnDeviceModelPerformanceClass::Medium as i64,
    );
}

#[test]
fn ensure_performance_class_available_service_crash() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    update_class(&fixture.local_state, OnDeviceModelPerformanceClass::Medium);
    let done = Rc::new(Cell::new(false));
    let done_for_callback = Rc::clone(&done);
    fixture
        .classifier
        .ensure_performance_class_available(Box::new(move || done_for_callback.set(true)));
    // The unbound service reports its crash, which is delivered by the event
    // loop.
    fixture.service_client.borrow_mut().poll_disconnects();

    assert!(done.get());
    assert_eq!(
        performance_class_from_pref(&fixture.local_state),
        OnDeviceModelPerformanceClass::ServiceCrash
    );
}

#[test]
fn on_device_and_performance_info_same_device_upgrade() {
    // Same device, moving from a lower to a higher class. An upgrade is always
    // significant, so the performance class should be updated.
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::Low);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kHigh, 1024),
        device_info(0x1234, 0x5678, "1.0.0"),
    );

    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::High
    );
}

#[test]
fn on_device_and_performance_info_device_changed_upgrade() {
    // Device info changed and moving from a lower to a higher class. The changed
    // device info alone forces an update.
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::Low);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kHigh, 1024),
        device_info(0xABCD, 0x5678, "1.0.0"),
    );

    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::High
    );
    assert_eq!(
        prefs.get_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID),
        "abcd:5678:1.0.0"
    );
}

#[test]
fn on_device_and_performance_info_device_changed_downgrade() {
    // Device info changed and moving from a higher to a lower class. A downgrade
    // on the same device would be suppressed as run-to-run variation, but a
    // genuine device change must still be recorded.
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::High);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    fixture.classifier.on_device_and_performance_info(
        perf_info(mojom::PerformanceClass::kLow, 1024),
        device_info(0xABCD, 0x5678, "1.0.0"),
    );

    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::Low
    );
}

/// The disconnect reasons of the service, and the class and transition each one
/// gives for a cached class.
#[test]
fn ensure_performance_class_available_preserves_service_disconnect_reasons() {
    use OnDeviceModelPerformanceClass as C;
    struct TestCase {
        initial_cached_class: C,
        expected_transition_suffix: &'static str,
        disconnect_reason: ServiceDisconnectReason,
        expected_class: C,
    }
    let test_cases = [
        TestCase {
            initial_cached_class: C::Unknown,
            expected_transition_suffix: "Unknown",
            disconnect_reason: ServiceDisconnectReason::GpuBlocked,
            expected_class: C::GpuBlocked,
        },
        TestCase {
            initial_cached_class: C::Medium,
            expected_transition_suffix: "Medium",
            disconnect_reason: ServiceDisconnectReason::GpuBlockedCpuAdapter,
            expected_class: C::GpuBlockedCpuAdapter,
        },
        TestCase {
            initial_cached_class: C::Low,
            expected_transition_suffix: "Low",
            disconnect_reason: ServiceDisconnectReason::GpuConfigError,
            expected_class: C::GpuConfigError,
        },
        TestCase {
            initial_cached_class: C::High,
            expected_transition_suffix: "High",
            disconnect_reason: ServiceDisconnectReason::FailedToLoadLibrary,
            expected_class: C::FailedToLoadLibrary,
        },
        TestCase {
            initial_cached_class: C::VeryHigh,
            expected_transition_suffix: "VeryHigh",
            disconnect_reason: ServiceDisconnectReason::Unspecified,
            expected_class: C::ServiceCrash,
        },
    ];

    for test_case in test_cases {
        let local_prefs = make_local_state();
        if test_case.initial_cached_class != C::Unknown {
            update_class(&local_prefs, test_case.initial_cached_class);
            local_prefs.set_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_VERSION, "0.0.0.0");
        }
        let settings = FakeSettings {
            service_disconnect_reason: Some(test_case.disconnect_reason),
            performance_class: None,
        };
        let fixture = Fixture::with_local_state(
            Rc::clone(&local_prefs),
            settings,
            true,
            FeatureList::default(),
            CommandLine::default(),
        );
        let done = Rc::new(Cell::new(false));
        let done_for_callback = Rc::clone(&done);
        fixture
            .classifier
            .ensure_performance_class_available(Box::new(move || done_for_callback.set(true)));
        fixture.service_client.borrow_mut().poll_disconnects();

        assert!(done.get(), "{}", test_case.expected_transition_suffix);
        assert_eq!(
            fixture.classifier.get_performance_class(),
            test_case.expected_class
        );
        assert_eq!(
            performance_class_from_pref(&local_prefs),
            test_case.expected_class
        );
        expect_unique_sample(
            &fixture.histograms,
            PERFORMANCE_CLASS_HISTOGRAM_NAME,
            test_case.expected_class as i64,
        );
        expect_unique_sample(
            &fixture.histograms,
            &format!(
                "{TRANSITION_HISTOGRAM_PREFIX}{}",
                test_case.expected_transition_suffix
            ),
            test_case.expected_class as i64,
        );
    }
}

/// Other subscribers of the service get the disconnect too, and the classifier
/// still records its class.
///
/// The C++ test also has the other subscriber reconnect the service from its
/// callback. The Rust `ServiceClient` runs its callbacks while it is borrowed
/// mutably, so that call cannot be made here. The rest of the test is ported.
#[test]
fn ensure_performance_class_available_disconnect_notifies_all_subscribers() {
    let local_prefs = make_local_state();
    let settings = FakeSettings {
        service_disconnect_reason: Some(ServiceDisconnectReason::GpuBlocked),
        performance_class: None,
    };
    let fixture = Fixture::with_local_state(
        Rc::clone(&local_prefs),
        settings,
        true,
        FeatureList::default(),
        CommandLine::default(),
    );

    let other_reason: Rc<Cell<Option<ServiceDisconnectReason>>> = Rc::new(Cell::new(None));
    let other_reason_for_callback = Rc::clone(&other_reason);
    let _other_subscription: Subscription = fixture
        .service_client
        .borrow()
        .add_on_disconnect_callback(move |reason| {
            other_reason_for_callback.set(Some(*reason));
        });

    let done = Rc::new(Cell::new(false));
    let done_for_callback = Rc::clone(&done);
    fixture
        .classifier
        .ensure_performance_class_available(Box::new(move || done_for_callback.set(true)));
    fixture.service_client.borrow_mut().poll_disconnects();

    assert!(done.get());
    assert_eq!(
        other_reason.get(),
        Some(ServiceDisconnectReason::GpuBlocked)
    );
    assert_eq!(
        fixture.classifier.get_performance_class(),
        OnDeviceModelPerformanceClass::GpuBlocked
    );
    assert_eq!(
        performance_class_from_pref(&local_prefs),
        OnDeviceModelPerformanceClass::GpuBlocked
    );
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::GpuBlocked as i64,
    );
}

#[test]
fn ensure_performance_class_available_clears_subscription_after_reply() {
    let local_prefs = make_local_state();
    let settings = FakeSettings {
        service_disconnect_reason: None,
        performance_class: Some(mojom::PerformanceClass::kHigh),
    };
    let fixture = Fixture::with_local_state(
        Rc::clone(&local_prefs),
        settings,
        true,
        FeatureList::default(),
        CommandLine::default(),
    );
    let done = Rc::new(Cell::new(false));
    let done_for_callback = Rc::clone(&done);
    fixture
        .classifier
        .ensure_performance_class_available(Box::new(move || done_for_callback.set(true)));

    // The service answers at once, so the class is complete.
    assert!(done.get());
    assert_eq!(
        fixture.classifier.get_performance_class(),
        OnDeviceModelPerformanceClass::High
    );
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::High as i64,
    );

    // A subsequent disconnect after classification completes must not overwrite
    // the performance class or emit another histogram sample.
    let disconnect_reason: Rc<Cell<Option<ServiceDisconnectReason>>> = Rc::new(Cell::new(None));
    let disconnect_reason_for_callback = Rc::clone(&disconnect_reason);
    let _subscription: Subscription =
        fixture
            .service_client
            .borrow()
            .add_on_disconnect_callback(move |reason| {
                disconnect_reason_for_callback.set(Some(*reason));
            });
    fixture.service_client.borrow_mut().get().crash();
    fixture.service_client.borrow_mut().poll_disconnects();
    assert_eq!(
        disconnect_reason.get(),
        Some(ServiceDisconnectReason::Unspecified)
    );

    assert_eq!(
        fixture.classifier.get_performance_class(),
        OnDeviceModelPerformanceClass::High
    );
    assert_eq!(
        performance_class_from_pref(&local_prefs),
        OnDeviceModelPerformanceClass::High
    );
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::High as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        &format!("{TRANSITION_HISTOGRAM_PREFIX}Unknown"),
        OnDeviceModelPerformanceClass::High as i64,
    );
}

#[test]
fn on_device_and_performance_info_blocked_device_info_reasons() {
    use mojom::GpuBlockedReason as Reason;
    struct TestCase {
        gpu_blocked_reason: Reason,
        expected_class: OnDeviceModelPerformanceClass,
    }
    let test_cases = [
        TestCase {
            gpu_blocked_reason: Reason::kBlocklisted,
            expected_class: OnDeviceModelPerformanceClass::GpuBlocked,
        },
        TestCase {
            gpu_blocked_reason: Reason::kBlocklistedForCpuAdapter,
            expected_class: OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter,
        },
        TestCase {
            gpu_blocked_reason: Reason::kGpuConfigError,
            expected_class: OnDeviceModelPerformanceClass::GpuConfigError,
        },
    ];

    for test_case in test_cases {
        // A fresh classifier for each case, so that the histograms are per case.
        let fixture = Fixture::new(FakeSettings::default(), false);
        let prefs = &fixture.local_state;
        update_class(prefs, OnDeviceModelPerformanceClass::Unknown);
        update_device_info_prefs(prefs, &mojom::DeviceInfo::default());

        let mut info = device_info(0x1414, 0x008c, "10.0.22621.1");
        info.gpu_blocked_reason = Some(test_case.gpu_blocked_reason);
        fixture.classifier.on_device_and_performance_info(
            perf_info(mojom::PerformanceClass::kGpuBlocked, 0),
            info,
        );

        assert_eq!(performance_class_from_pref(prefs), test_case.expected_class);
        assert!(!fixture.classifier.is_device_gpu_capable());
        assert_eq!(
            prefs.get_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID),
            "1414:8c:10.0.22621.1"
        );
        expect_unique_sample(
            &fixture.histograms,
            PERFORMANCE_CLASS_HISTOGRAM_NAME,
            test_case.expected_class as i64,
        );
        expect_unique_sample(
            &fixture.histograms,
            &format!("{TRANSITION_HISTOGRAM_PREFIX}Unknown"),
            test_case.expected_class as i64,
        );
    }
}

#[test]
fn on_device_and_performance_info_same_gpu_blocked_cpu_adapter_not_suppressed() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::High);
    update_device_info_prefs(prefs, &device_info(0x1414, 0x008c, "10.0.22621.1"));

    let mut info = device_info(0x1414, 0x008c, "10.0.22621.1");
    info.gpu_blocked_reason = Some(mojom::GpuBlockedReason::kBlocklistedForCpuAdapter);
    fixture
        .classifier
        .on_device_and_performance_info(perf_info(mojom::PerformanceClass::kGpuBlocked, 0), info);

    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter
    );
    assert!(!fixture.classifier.is_device_gpu_capable());
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        &format!("{TRANSITION_HISTOGRAM_PREFIX}High"),
        OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter as i64,
    );
}

#[test]
fn on_device_and_performance_info_explicit_not_blocked_records_transition() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let prefs = &fixture.local_state;
    update_class(prefs, OnDeviceModelPerformanceClass::Low);
    update_device_info_prefs(prefs, &device_info(0x1234, 0x5678, "1.0.0"));

    let mut info = device_info(0x1234, 0x5678, "1.0.0");
    info.supports_fp16 = true;
    info.gpu_blocked_reason = Some(mojom::GpuBlockedReason::kNotBlocked);
    fixture
        .classifier
        .on_device_and_performance_info(perf_info(mojom::PerformanceClass::kHigh, 4096), info);

    assert_eq!(
        performance_class_from_pref(prefs),
        OnDeviceModelPerformanceClass::High
    );
    expect_unique_sample(
        &fixture.histograms,
        PERFORMANCE_CLASS_HISTOGRAM_NAME,
        OnDeviceModelPerformanceClass::High as i64,
    );
    expect_unique_sample(
        &fixture.histograms,
        &format!("{TRANSITION_HISTOGRAM_PREFIX}Low"),
        OnDeviceModelPerformanceClass::High as i64,
    );
}

fn startup_state_of(fixture: &Fixture) -> i64 {
    let samples = fixture.histograms.samples(STARTUP_STATE_HISTOGRAM_NAME);
    assert_eq!(samples.len(), 1, "one startup state sample");
    samples[0]
}

#[test]
fn startup_state_no_cached_classification() {
    let local_state = make_local_state();
    let fixture = Fixture::with_local_state(
        local_state,
        FakeSettings::default(),
        false,
        FeatureList::default(),
        CommandLine::default(),
    );
    assert!(!fixture.classifier.is_performance_class_available());
    assert_eq!(
        startup_state_of(&fixture),
        OnDeviceModelPerformanceClassStartupState::NoCachedClassification as i64
    );
}

#[test]
fn startup_state_cached_reused() {
    let local_state = make_local_state();
    update_class(&local_state, OnDeviceModelPerformanceClass::High);
    let fixture = Fixture::with_local_state(
        local_state,
        FakeSettings::default(),
        false,
        FeatureList::default(),
        CommandLine::default(),
    );
    assert!(fixture.classifier.is_performance_class_available());
    assert_eq!(
        startup_state_of(&fixture),
        OnDeviceModelPerformanceClassStartupState::CachedReused as i64
    );
}

#[test]
fn startup_state_version_changed() {
    let local_state = make_local_state();
    update_class(&local_state, OnDeviceModelPerformanceClass::High);
    local_state.set_string(localstate::ON_DEVICE_PERFORMANCE_CLASS_VERSION, "0.0.0.0");
    let fixture = Fixture::with_local_state(
        local_state,
        FakeSettings::default(),
        false,
        FeatureList::default(),
        CommandLine::default(),
    );
    assert!(!fixture.classifier.is_performance_class_available());
    assert_eq!(
        startup_state_of(&fixture),
        OnDeviceModelPerformanceClassStartupState::VersionChanged as i64
    );
}

#[test]
fn startup_state_force_fetch_every_startup() {
    let local_state = make_local_state();
    update_class(&local_state, OnDeviceModelPerformanceClass::High);
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_FETCH_PERFORMANCE_CLASS_EVERY_STARTUP, true);
    let fixture = Fixture::with_local_state(
        local_state,
        FakeSettings::default(),
        false,
        features,
        CommandLine::default(),
    );
    assert!(!fixture.classifier.is_performance_class_available());
    assert_eq!(
        startup_state_of(&fixture),
        OnDeviceModelPerformanceClassStartupState::ForceFetchEveryStartup as i64
    );
}

#[test]
fn startup_state_overridden() {
    let local_state = make_local_state();
    let mut command_line = CommandLine::default();
    command_line.append_switch("optimization-guide-performance-class", "5");
    let fixture = Fixture::with_local_state(
        local_state,
        FakeSettings::default(),
        false,
        FeatureList::default(),
        command_line,
    );
    assert!(fixture.classifier.is_performance_class_available());
    assert_eq!(
        fixture.classifier.get_performance_class(),
        OnDeviceModelPerformanceClass::High
    );
    assert_eq!(
        startup_state_of(&fixture),
        OnDeviceModelPerformanceClassStartupState::Overridden as i64
    );
}

#[test]
fn feature_flag_names_match_the_cpp() {
    assert_eq!(
        LOG_ON_DEVICE_METRICS_ON_STARTUP.name,
        "LogOnDeviceMetricsOnStartup"
    );
    assert_eq!(
        ON_DEVICE_MODEL_FETCH_PERFORMANCE_CLASS_EVERY_STARTUP.name,
        "OnDeviceModelFetchPerformanceClassEveryStartup"
    );
    assert_eq!(
        get_on_device_startup_metric_delay(&FeatureList::default()),
        TimeDelta::from_minutes(3)
    );
}

#[test]
fn get_safe_ref_gives_the_classifier_only_while_it_is_alive() {
    let fixture = Fixture::new(FakeSettings::default(), false);
    let safe_ref = fixture.classifier.get_safe_ref();
    assert!(safe_ref
        .upgrade()
        .is_some_and(|classifier| !classifier.is_performance_class_available()));
    drop(fixture);
    assert!(safe_ref.upgrade().is_none());
}

#[test]
fn schedule_evaluation_waits_for_the_startup_metric_delay() {
    use chromium_base::task::TaskQueue;
    let fixture = Fixture::new(FakeSettings::default(), false);
    let queue = TaskQueue::default();
    fixture.classifier.schedule_evaluation(&queue);
    assert_eq!(queue.pending_count(), 1);
    queue.fast_forward_by(TimeDelta::from_minutes(3));
    queue.run_until_idle();
    assert!(!fixture.classifier.is_performance_class_available());
}
