// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/sync_device_info_observer.{h,cc}`.
//!
//! Differences from the C++:
//! - The C++ `InputDelegate` is an empty trait in `components-segmentation-platform-s1`,
//!   so it cannot read the input context of the feature processor state. The
//!   [`SyncDeviceInfoObserver::process`] method takes the real
//!   `FeatureProcessorState` of `components-variations-s4` instead. The
//!   observer does not implement the `InputDelegate` trait.
//! - The device info tracker is an `Rc`, which the observer keeps alive, where
//!   C++ keeps a raw pointer. The posted tasks need a `'static` tracker.
//! - The task queue is passed to the constructor. C++ uses
//!   `SequencedTaskRunner::GetCurrentDefault()`.
//! - The C++ `CHECK_EQ` on the type of the `wait_for_device_info_in_seconds`
//!   argument of the input context is an `assert!`.
//! - Counts and OS types are keyed by the proto values of the enums, because the
//!   `syncer` enums of `components-sync-device-info-s1` have no ordering.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::strings::string_to_int;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::CustomInput;
use components_autofill_s13::device_info_tracker::{DeviceInfoTracker, DeviceInfoTrackerObserver};
use components_segmentation_platform_s1::public::input_delegate::ProcessedCallback;
use components_segmentation_platform_s1::public::types::processed_value::{
    ProcessedValue, ProcessedValueType, Tensor,
};
use components_segmentation_platform_s6::segmentation_platform::internal::stats;
use components_sync_device_info_s1::device_info::{FormFactor, OsType};
use components_variations_s4::feature_processor_state::FeatureProcessorState;

/// `kActiveDaysThresholdForMetrics`.
const ACTIVE_DAYS_THRESHOLD_FOR_METRICS: i64 = 14;
/// `kActiveDayThresholdForInputDelegate`.
const ACTIVE_DAY_THRESHOLD_FOR_INPUT_DELEGATE: i64 = 60;
/// The number of values that the tensor of this delegate has.
const TENSOR_LENGTH: usize = 10;
/// The name of the argument that sets how long to wait for device info.
const WAIT_FOR_DEVICE_INFO_ARG: &str = "wait_for_device_info_in_seconds";

/// Every `OsType` in the order of their values, as the C++ loop goes through them.
const ALL_OS_TYPES: [OsType; 9] = [
    OsType::Unknown,
    OsType::Windows,
    OsType::Mac,
    OsType::Linux,
    OsType::ChromeOsAsh,
    OsType::Android,
    OsType::Ios,
    OsType::ChromeOsLacros,
    OsType::Fuchsia,
];

/// `Age`: the time since the last update, never negative.
fn age(last_update: Time, now: Time) -> TimeDelta {
    std::cmp::max(TimeDelta::ZERO, now - last_update)
}

/// `IsDeviceActive`: true if the device was updated within the threshold, which
/// is 14 days when `active_threshold` is not set.
fn is_device_active(last_update: Time, now: Time, active_threshold: Option<TimeDelta>) -> bool {
    let active_days_threshold =
        active_threshold.unwrap_or_else(|| TimeDelta::from_days(ACTIVE_DAYS_THRESHOLD_FOR_METRICS));
    age(last_update, now) < active_days_threshold
}

/// `ConvertOsTypeToString`: the name of the OS in the histogram names.
fn convert_os_type_to_string(os_type: OsType) -> &'static str {
    match os_type {
        OsType::Windows => "Windows",
        OsType::Mac => "Mac",
        OsType::Linux => "Linux",
        OsType::Ios => "iOS",
        OsType::Android => "Android",
        OsType::ChromeOsAsh => "ChromeOsAsh",
        OsType::ChromeOsLacros => "ChromeOsLacros",
        OsType::Fuchsia => "Fuchsia",
        OsType::Unknown => "Unknown",
    }
}

/// `base::Time::Now()`: the wall clock.
fn now() -> Time {
    use std::time::{SystemTime, UNIX_EPOCH};
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch)
}

/// `ProcessedValue(static_cast<float>(x))`.
fn float_value(x: f32) -> ProcessedValue {
    ProcessedValue::from_float(x)
}

/// `DeviceInfoStatus`: the state of the device info for the processing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeviceInfoStatus {
    TimeoutNotPosted,
    TimeoutPostedButNotHit,
    InfoUnavailable,
    InfoAvailable,
}

/// A callback that waits for the device info. It gets true when the info is
/// available and false when the timeout has run out.
type PendingAction = Box<dyn FnOnce(bool)>;

struct State {
    device_info_status: DeviceInfoStatus,
    /// Requests that arrived before the device info was available.
    pending_actions: VecDeque<PendingAction>,
}

/// The state that posted tasks share with the observer.
struct Shared {
    device_info_tracker: Rc<dyn DeviceInfoTracker>,
    task_queue: TaskQueue,
    state: RefCell<State>,
}

/// The observer that the device info tracker calls. It holds a weak pointer,
/// so the tracker does not keep the observer alive.
struct Registration {
    shared: Weak<Shared>,
}

impl DeviceInfoTrackerObserver for Registration {
    fn on_device_info_change(&self) {
        if let Some(shared) = self.shared.upgrade() {
            on_device_info_change(&shared);
        }
    }
}

/// `SyncDeviceInfoObserver::OnDeviceInfoChange`.
fn on_device_info_change(shared: &Rc<Shared>) {
    if !shared.device_info_tracker.is_syncing()
        || shared.state.borrow().device_info_status == DeviceInfoStatus::InfoAvailable
    {
        return;
    }
    shared.state.borrow_mut().device_info_status = DeviceInfoStatus::InfoAvailable;

    // Run any method calls that were received during initialization.
    loop {
        let next = shared.state.borrow_mut().pending_actions.pop_front();
        let Some(callback) = next else {
            break;
        };
        shared.state.borrow_mut().device_info_status = DeviceInfoStatus::InfoAvailable;
        shared.task_queue.post(move || callback(true));
    }

    // Record device count by OS types. Record 0 when there are no devices
    // associated with one OS type.
    let count_by_os_type = count_active_devices_by_os_type(
        shared,
        TimeDelta::from_days(ACTIVE_DAYS_THRESHOLD_FOR_METRICS),
    );
    for os_type in ALL_OS_TYPES {
        let count = count_by_os_type
            .get(&(os_type as i32))
            .copied()
            .unwrap_or(0);
        stats::histograms().record(
            &format!(
                "SegmentationPlatform.DeviceCountByOsType.{}",
                convert_os_type_to_string(os_type)
            ),
            i64::from(count.min(100)),
        );
    }
}

/// `CountActiveDevicesByOsType`: the count of active Chrome devices per OS. Each
/// device is one unique guid, and no deduping is applied. The keys are the
/// values of `OsType`.
fn count_active_devices_by_os_type(
    shared: &Shared,
    active_threshold: TimeDelta,
) -> BTreeMap<i32, i32> {
    let mut count_by_os_type = BTreeMap::new();
    let now = now();
    for device_info in shared.device_info_tracker.get_all_chrome_device_info() {
        if !is_device_active(
            device_info.last_updated_timestamp(),
            now,
            Some(active_threshold),
        ) {
            continue;
        }
        *count_by_os_type
            .entry(device_info.os_type() as i32)
            .or_insert(0) += 1;
    }
    count_by_os_type
}

/// `ReadyToFinishProcessing`: builds the tensor from the devices, or the failure
/// tensor when the device info is not available.
fn ready_to_finish_processing(
    shared: &Shared,
    input_context_args: Option<&BTreeMap<String, ProcessedValue>>,
    callback: ProcessedCallback,
    success: bool,
) {
    if !success {
        let mut inputs: Tensor = vec![float_value(0.0); TENSOR_LENGTH];
        inputs[0] = float_value(1.0); // failure.
        callback(false, inputs);
        return;
    }

    let mut active_threshold = None;
    if let Some(metadata_args) = input_context_args {
        active_threshold = Some(TimeDelta::from_days(
            ACTIVE_DAY_THRESHOLD_FOR_INPUT_DELEGATE,
        ));
        if let Some(processed_value) = metadata_args.get("active_days_limit") {
            if processed_value.r#type == ProcessedValueType::Int {
                active_threshold = Some(TimeDelta::from_days(i64::from(processed_value.int_val)));
            }
        }
    }

    // The keys are (form factor, OS type), as proto values.
    let mut device_count_by_type: BTreeMap<(i32, i32), i32> = BTreeMap::new();
    let mut total_count: i32 = 0;
    let now = now();
    for device_info in shared.device_info_tracker.get_all_device_info() {
        if shared
            .device_info_tracker
            .is_recent_local_cache_guid(device_info.guid().as_bytes())
        {
            continue;
        }
        if !is_device_active(device_info.last_updated_timestamp(), now, active_threshold) {
            continue;
        }
        let key = (
            device_info.form_factor() as i32,
            device_info.os_type() as i32,
        );
        *device_count_by_type.entry(key).or_insert(0) += 1;
        total_count += 1;
    }

    let count = |form_factor: FormFactor, os_type: OsType| -> f32 {
        device_count_by_type
            .get(&(form_factor as i32, os_type as i32))
            .copied()
            .unwrap_or(0) as f32
    };
    let mut inputs: Tensor = vec![float_value(0.0); TENSOR_LENGTH];
    inputs[0] = float_value(0.0); // success.
    inputs[1] = float_value(count(FormFactor::Phone, OsType::Android));
    inputs[2] = float_value(count(FormFactor::Tablet, OsType::Android));
    inputs[3] = float_value(count(FormFactor::Phone, OsType::Ios));
    inputs[4] = float_value(count(FormFactor::Tablet, OsType::Ios));
    inputs[5] = float_value(count(FormFactor::Desktop, OsType::Linux));
    inputs[6] = float_value(count(FormFactor::Desktop, OsType::Mac));
    inputs[7] = float_value(count(FormFactor::Desktop, OsType::Windows));
    inputs[8] = float_value(count(FormFactor::Desktop, OsType::ChromeOsLacros));
    let mut known_type_count: i32 = 0;
    for input in &inputs[1..=8] {
        known_type_count += input.float_val as i32;
    }
    inputs[9] = float_value((total_count - known_type_count) as f32);
    callback(false, inputs);
}

/// `SyncDeviceInfoObserver::OnTimeout`.
fn on_timeout(shared: &Shared) {
    if shared.state.borrow().device_info_status == DeviceInfoStatus::InfoAvailable {
        return;
    }
    shared.state.borrow_mut().device_info_status = DeviceInfoStatus::InfoUnavailable;
    loop {
        let next = shared.state.borrow_mut().pending_actions.pop_front();
        let Some(callback) = next else {
            break;
        };
        shared.task_queue.post(move || callback(false));
    }
}

/// `SyncDeviceInfoObserver`: waits for the device info of the sync service
/// before the input features are processed.
pub struct SyncDeviceInfoObserver {
    shared: Rc<Shared>,
    /// Boxed, so that the address that the tracker holds stays the same.
    registration: Box<Registration>,
}

impl SyncDeviceInfoObserver {
    /// `SyncDeviceInfoObserver::SyncDeviceInfoObserver`. Registers the observer
    /// with `device_info_tracker`, which is removed when this object is dropped.
    pub fn new(device_info_tracker: Rc<dyn DeviceInfoTracker>, task_queue: TaskQueue) -> Self {
        let shared = Rc::new(Shared {
            device_info_tracker,
            task_queue,
            state: RefCell::new(State {
                device_info_status: DeviceInfoStatus::TimeoutNotPosted,
                pending_actions: VecDeque::new(),
            }),
        });
        let registration = Box::new(Registration {
            shared: Rc::downgrade(&shared),
        });
        shared.device_info_tracker.add_observer(&*registration);
        SyncDeviceInfoObserver {
            shared,
            registration,
        }
    }

    /// `SyncDeviceInfoObserver::OnDeviceInfoChange`.
    pub fn on_device_info_change(&self) {
        on_device_info_change(&self.shared);
    }

    /// `SyncDeviceInfoObserver::Process`. Runs `callback` with the tensor of
    /// the device counts, now or after the device info arrives or the timeout
    /// runs out.
    pub fn process(
        &self,
        input: &CustomInput,
        feature_processor_state: &FeatureProcessorState,
        callback: ProcessedCallback,
    ) {
        let input_context = feature_processor_state.input_context();

        // An argument of the API input wins over the one of the model.
        let wait_from_input: Option<i32> = input_context
            .as_ref()
            .and_then(|context| context.metadata_args.get(WAIT_FOR_DEVICE_INFO_ARG))
            .map(|processed_value| {
                assert_eq!(processed_value.r#type, ProcessedValueType::Int);
                processed_value.int_val
            });
        let wait_for_device_info_in_seconds: i32 = if let Some(wait) = wait_from_input {
            wait
        } else if let Some(text) = input.additional_args.get(WAIT_FOR_DEVICE_INFO_ARG) {
            // A value that is not an int means no wait.
            string_to_int::<i32>(text).unwrap_or(0)
        } else {
            0
        };

        let status = self.shared.state.borrow().device_info_status;
        if wait_for_device_info_in_seconds > 0
            && (status == DeviceInfoStatus::TimeoutNotPosted
                || status == DeviceInfoStatus::TimeoutPostedButNotHit)
        {
            let weak = Rc::downgrade(&self.shared);
            // C++ binds the input too, but `ReadyToFinishProcessing` does not use it.
            let input_context_args = input_context.clone();
            self.shared
                .state
                .borrow_mut()
                .pending_actions
                .push_back(Box::new(move |success| {
                    if let Some(shared) = weak.upgrade() {
                        ready_to_finish_processing(
                            &shared,
                            input_context_args
                                .as_ref()
                                .map(|context| &context.metadata_args),
                            callback,
                            success,
                        );
                    }
                    // Without the observer the callback is dropped, as the
                    // C++ weak pointer cancels it.
                }));
            if status == DeviceInfoStatus::TimeoutNotPosted {
                self.shared.state.borrow_mut().device_info_status =
                    DeviceInfoStatus::TimeoutPostedButNotHit;
                let weak = Rc::downgrade(&self.shared);
                self.shared.task_queue.post_delayed(
                    TimeDelta::from_secs(i64::from(wait_for_device_info_in_seconds)),
                    move || {
                        if let Some(shared) = weak.upgrade() {
                            on_timeout(&shared);
                        }
                    },
                );
            }
        } else {
            ready_to_finish_processing(
                &self.shared,
                input_context.as_ref().map(|context| &context.metadata_args),
                callback,
                status == DeviceInfoStatus::InfoAvailable,
            );
        }
    }
}

impl Drop for SyncDeviceInfoObserver {
    fn drop(&mut self) {
        self.shared
            .device_info_tracker
            .remove_observer(&*self.registration);
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `sync_device_info_observer_unittest.cc`, with the fakes of
    //! `components/sync_device_info/fake_device_info_tracker.cc` and
    //! `test_device_info_builder.cc` ported below.
    //!
    //! The C++ fake calls its observers from `Add()`. The fake here keeps no
    //! observer, because the tracker trait only borrows them. Each test calls
    //! [`SyncDeviceInfoObserver::on_device_info_change`] after it adds a device,
    //! which is what `Add()` does in C++.
    //!
    //! The fake keeps each device for the rest of the test process (`Box::leak`),
    //! because the trait returns references to the devices.

    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet, HashMap};

    use components_history_s1::input_context::InputContext;
    use components_segmentation_platform_s1::public::types::processed_value::ProcessedValueType;
    use components_sync_device_info_s1::device_info::{
        DeviceInfo, DeviceType, GlicExperimentalTriggeringState, SendTabReceivingType,
    };
    use components_variations_s4::feature_processor_state::FeatureProcessorState;

    use super::*;

    /// `FakeDeviceInfoTracker`.
    #[derive(Default)]
    struct FakeDeviceInfoTracker {
        devices: RefCell<Vec<&'static DeviceInfo>>,
        local_device_cache_guid: RefCell<Option<String>>,
        observer_count: Cell<usize>,
    }

    impl FakeDeviceInfoTracker {
        /// `FakeDeviceInfoTracker::Add`, without the notification.
        fn add(&self, device: DeviceInfo) {
            self.devices.borrow_mut().push(Box::leak(Box::new(device)));
        }

        /// `FakeDeviceInfoTracker::SetLocalCacheGuid`.
        fn set_local_cache_guid(&self, cache_guid: &str) {
            assert!(
                self.get_chrome_device_info(cache_guid.as_bytes()).is_some(),
                "the cache guid must be a device of the tracker"
            );
            *self.local_device_cache_guid.borrow_mut() = Some(cache_guid.to_owned());
        }
    }

    /// `syncer::IsIgsaSyncUserAgent`.
    fn is_igsa_sync_user_agent(sync_user_agent: &str) -> bool {
        sync_user_agent.starts_with("iGSA")
    }

    impl DeviceInfoTracker for FakeDeviceInfoTracker {
        fn is_syncing(&self) -> bool {
            !self.devices.borrow().is_empty()
        }

        fn get_chrome_device_info(&self, client_id: &[u8]) -> Option<&DeviceInfo> {
            self.get_all_chrome_device_info()
                .into_iter()
                .find(|device| device.guid().as_bytes() == client_id)
        }

        fn get_all_device_info(&self) -> Vec<&DeviceInfo> {
            self.devices.borrow().clone()
        }

        fn get_all_chrome_device_info(&self) -> Vec<&DeviceInfo> {
            self.devices
                .borrow()
                .iter()
                .copied()
                .filter(|device| {
                    !device.chrome_version().is_empty()
                        && !is_igsa_sync_user_agent(device.sync_user_agent())
                })
                .collect()
        }

        fn add_observer(&self, _observer: &dyn DeviceInfoTrackerObserver) {
            self.observer_count.set(self.observer_count.get() + 1);
        }

        fn remove_observer(&self, _observer: &dyn DeviceInfoTrackerObserver) {
            self.observer_count.set(self.observer_count.get() - 1);
        }

        fn count_active_devices_by_type(&self) -> HashMap<FormFactor, i32> {
            panic!("CountActiveDevicesByType is not used by the observer under test")
        }

        fn force_pulse_for_test(&self) {
            panic!("ForcePulseForTest is NOTREACHED in the C++ fake")
        }

        fn is_recent_local_cache_guid(&self, cache_guid: &[u8]) -> bool {
            let local = self.local_device_cache_guid.borrow();
            local.as_deref().unwrap_or("").as_bytes() == cache_guid
        }
    }

    /// `TestDeviceInfoBuilder` with its defaults. The fields that the observer
    /// does not read have the values of the empty types, and the device type
    /// of the OS types that it does not name is `Other`.
    fn device_info(guid: &str, os_type: OsType, last_updated: Time) -> DeviceInfo {
        let (device_type, form_factor) = match os_type {
            OsType::Windows => (DeviceType::Windows, FormFactor::Desktop),
            OsType::Mac => (DeviceType::Mac, FormFactor::Desktop),
            OsType::Linux => (DeviceType::Linux, FormFactor::Desktop),
            OsType::ChromeOsAsh | OsType::ChromeOsLacros => {
                (DeviceType::ChromeOs, FormFactor::Desktop)
            }
            OsType::Android | OsType::Ios => (DeviceType::Phone, FormFactor::Phone),
            OsType::Fuchsia | OsType::Unknown => (DeviceType::Other, FormFactor::Unknown),
        };
        DeviceInfo::new(
            guid,
            "client_name",
            "chrome_version",
            "sync_user_agent",
            device_type,
            os_type,
            form_factor,
            "signin_scoped_device_id",
            "manufacturer",
            "model",
            None,
            "",
            last_updated,
            TimeDelta::from_days(1),
            SendTabReceivingType::default(),
            None,
            None,
            "",
            Default::default(),
            None,
            false,
            &Default::default(),
            GlicExperimentalTriggeringState::default(),
            None,
            BTreeSet::new(),
            None,
            None,
            None,
        )
    }

    fn local_device(guid: &str, os_type: OsType) -> DeviceInfo {
        device_info(guid, os_type, now())
    }

    /// `HistogramTester::ExpectUniqueSample`.
    fn expect_unique_sample(name: &str, sample: i64) {
        assert_eq!(stats::histograms().samples(name), vec![sample], "{name}");
    }

    /// `AddDevice`: adds the devices and notifies the observer, as `Add()` does.
    fn add_devices(
        tracker: &FakeDeviceInfoTracker,
        observer: &SyncDeviceInfoObserver,
        devices: Vec<DeviceInfo>,
    ) {
        for device in devices {
            tracker.add(device);
        }
        observer.on_device_info_change();
    }

    fn input_context(wait: Option<i32>) -> Rc<InputContext> {
        let mut metadata_args = BTreeMap::new();
        metadata_args.insert("active_days_limit".to_owned(), ProcessedValue::from(14));
        if let Some(wait) = wait {
            metadata_args.insert(
                "wait_for_device_info_in_seconds".to_owned(),
                ProcessedValue::from(wait),
            );
        }
        Rc::new(InputContext { metadata_args })
    }

    fn sync_input(wait: Option<&str>) -> CustomInput {
        let mut additional_args = BTreeMap::new();
        if let Some(wait) = wait {
            additional_args.insert(WAIT_FOR_DEVICE_INFO_ARG.to_owned(), wait.to_owned());
        }
        CustomInput {
            tensor_length: Some(10),
            name: Some("SyncDeviceInfo".to_owned()),
            additional_args,
            ..Default::default()
        }
    }

    type Results = Rc<RefCell<Vec<(bool, Tensor)>>>;

    /// `OnProcessFinishedCallback` as a callback that records its result.
    fn recording_callback() -> (Results, ProcessedCallback) {
        let results: Results = Rc::new(RefCell::new(Vec::new()));
        let recorded = results.clone();
        let callback: ProcessedCallback = Box::new(move |error, tensor| {
            recorded.borrow_mut().push((error, tensor));
        });
        (results, callback)
    }

    /// Checks that exactly one result came back, with the error flag and the
    /// ten float values of the C++ test.
    fn expect_result(results: &Results, expected_error: bool, expected: [f32; 10]) {
        let results = results.borrow();
        assert_eq!(results.len(), 1, "the callback runs once");
        let (error, tensor) = &results[0];
        assert_eq!(*error, expected_error);
        assert_eq!(tensor.len(), 10);
        for (index, value) in tensor.iter().enumerate() {
            assert_eq!(value.r#type, ProcessedValueType::Float);
            assert_eq!(value.float_val, expected[index], "index {index}");
        }
    }

    const FAILURE: [f32; 10] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    const ONE_LINUX_DESKTOP: [f32; 10] = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];

    struct Fixture {
        tracker: Rc<FakeDeviceInfoTracker>,
        observer: SyncDeviceInfoObserver,
        task_queue: TaskQueue,
    }

    impl Fixture {
        fn new() -> Self {
            let tracker = Rc::new(FakeDeviceInfoTracker::default());
            let task_queue = TaskQueue::default();
            let observer = SyncDeviceInfoObserver::new(tracker.clone(), task_queue.clone());
            Fixture {
                tracker,
                observer,
                task_queue,
            }
        }

        fn add(&self, devices: Vec<DeviceInfo>) {
            add_devices(&self.tracker, &self.observer, devices);
        }
    }

    #[test]
    fn on_device_info_change_local_device() {
        let fixture = Fixture::new();
        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Linux", 1);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Windows", 0);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Mac", 0);
    }

    #[test]
    fn on_device_info_change_different_guids() {
        let fixture = Fixture::new();
        fixture.add(vec![
            local_device("local_device", OsType::Linux),
            local_device("local_device_2", OsType::Linux),
        ]);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Linux", 2);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Windows", 0);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Mac", 0);
    }

    #[test]
    fn on_device_info_change_different_os() {
        let fixture = Fixture::new();
        fixture.add(vec![
            local_device("local_device", OsType::Linux),
            local_device("local_device_2", OsType::Mac),
        ]);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Linux", 1);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Mac", 1);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Windows", 0);
    }

    #[test]
    fn on_device_info_change_inactive_device() {
        let fixture = Fixture::new();
        fixture.add(vec![
            local_device("local_device", OsType::Linux),
            device_info(
                "local_device_2",
                OsType::Mac,
                now() - TimeDelta::from_days(20),
            ),
        ]);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Linux", 1);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Mac", 0);
        expect_unique_sample("SegmentationPlatform.DeviceCountByOsType.Windows", 0);
    }

    #[test]
    fn adding_device_before_process() {
        let fixture = Fixture::new();
        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        // Should not be included in the count.
        fixture.add(vec![local_device("current", OsType::Linux)]);
        fixture.tracker.set_local_cache_guid("current");

        let mut state = FeatureProcessorState::new();
        state.set_input_context_for_testing(Some(input_context(None)));
        let (results, callback) = recording_callback();
        fixture
            .observer
            .process(&sync_input(Some("2")), &state, callback);
        expect_result(&results, false, ONE_LINUX_DESKTOP);
    }

    #[test]
    fn process_with_timeout_and_adding_device_without_wait() {
        let fixture = Fixture::new();
        let mut state = FeatureProcessorState::new();
        state.set_input_context_for_testing(Some(input_context(Some(2))));
        let (results, callback) = recording_callback();
        fixture
            .observer
            .process(&sync_input(None), &state, callback);
        assert!(
            results.borrow().is_empty(),
            "the processing waits for the device info"
        );

        // Adding a device triggers OnDeviceInfoChange().
        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        fixture.task_queue.run_until_idle();
        expect_result(&results, false, ONE_LINUX_DESKTOP);
    }

    #[test]
    fn process_with_no_timeout() {
        let fixture = Fixture::new();
        let mut state = FeatureProcessorState::new();
        state.set_input_context_for_testing(Some(input_context(None)));
        let (results, callback) = recording_callback();
        // The failure flag is set.
        fixture
            .observer
            .process(&sync_input(Some("0")), &state, callback);
        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        fixture.task_queue.run_until_idle();
        expect_result(&results, false, FAILURE);
    }

    #[test]
    fn process_with_not_integer_timeout() {
        let fixture = Fixture::new();
        let mut state = FeatureProcessorState::new();
        state.set_input_context_for_testing(Some(input_context(None)));
        let (results, callback) = recording_callback();
        // The failure flag is set.
        fixture
            .observer
            .process(&sync_input(Some("true")), &state, callback);
        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        fixture.task_queue.run_until_idle();
        expect_result(&results, false, FAILURE);
    }

    #[test]
    fn process_with_timeout_before_adding_device() {
        let fixture = Fixture::new();
        let mut state = FeatureProcessorState::new();
        state.set_input_context_for_testing(Some(input_context(None)));
        let (results, callback) = recording_callback();
        fixture
            .observer
            .process(&sync_input(Some("2")), &state, callback);
        fixture.task_queue.fast_forward_by(TimeDelta::from_secs(2));
        fixture.task_queue.run_until_idle();
        // The failure flag is set.
        expect_result(&results, false, FAILURE);

        fixture.add(vec![local_device("local_device", OsType::Linux)]);
        fixture.task_queue.run_until_idle();
        assert_eq!(results.borrow().len(), 1, "the callback runs once");
    }

    #[test]
    fn registration_is_removed_on_drop() {
        let tracker = Rc::new(FakeDeviceInfoTracker::default());
        let observer = SyncDeviceInfoObserver::new(tracker.clone(), TaskQueue::default());
        assert_eq!(tracker.observer_count.get(), 1);
        drop(observer);
        assert_eq!(tracker.observer_count.get(), 0);
    }
}
