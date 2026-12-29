// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/performance_class.{h,cc}`.
//!
//! The C++ keeps the classification in Local State prefs, reads the feature
//! flags and the command line globally, and records UMA histograms globally.
//! Here they are passed in. [`ClassifierEnvironment`] holds the feature list,
//! the histograms, the command line, the system memory and processor count, and
//! the browser version. The service is an `Rc<RefCell<ServiceClient>>`, which is
//! the owning form of the C++ `base::SafeRef<ServiceClient>`.
//!
//! The mojo calls of the service are the trait [`PerformanceInfoRemote`]. The
//! callbacks that the C++ binds with `base::Unretained` and weak pointers hold a
//! [`WeakPerformanceClassifier`].
//!
//! The disconnect of the service is delivered by `ServiceClient::poll_disconnects`,
//! which the event loop calls, and the delayed evaluation of
//! `ScheduleEvaluation` is posted to a [`TaskQueue`].

use chromium_base::strings::trim_ascii_whitespace;
use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::metrics::Histograms;
use chromium_base::observers::Subscription;
use chromium_base::strings::string_to_int;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker_debug::BrokerPropertyInfo;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as mojom;
use chromium_proto::components::optimization_guide::proto::on_device_base_model_metadata::OnDeviceModelPerformanceHint;
use components_optimization_guide_s1::on_device_prefs::localstate as prefs;
use components_prefs_s2::pref_service::PrefService;
use services_on_device_model_s1::cpu::is_cpu_capable;
use services_on_device_model_s1::service_client::{
    ServiceClient, ServiceDisconnectReason, ServiceRemote,
};
use services_on_device_model_s2::performance_class::{
    get_high_ram_threshold_mb, get_low_ram_threshold_mb,
};
use services_webnn_s1::on_device_model_capabilities::{
    Capabilities, CapabilityFlags, AUDIO_VRAM_MIN_MB,
};
use services_webnn_s1::on_device_model_features::{
    LOW_TIER_PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL, ON_DEVICE_MODEL_FORCE_CPU_BACKEND,
    PERFORMANCE_CLASS_LIST_FOR_IMAGE_INPUT, PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL,
};

/// The internal build of optimization guide has the VRAM rules and the
/// "Enough VRAM" property. The public build, which this port follows, does not
/// (`BUILD_WITH_INTERNAL_OPTIMIZATION_GUIDE` is false), so that code is
/// compiled but never taken.
const BUILD_WITH_INTERNAL_OPTIMIZATION_GUIDE: bool = false;

/// `BUILD_WITH_CHROME_FOR_TESTING` (`CHROME_FOR_TESTING` in the C++). This port
/// follows a build that is not Chrome for Testing, so the override in
/// [`PerformanceClassifier::new`] is compiled but never taken.
const BUILD_WITH_CHROME_FOR_TESTING: bool = false;

/// `kLogOnDeviceMetricsOnStartup`: whether the on-device service is launched
/// after a delay on startup to log metrics.
pub static LOG_ON_DEVICE_METRICS_ON_STARTUP: Feature = Feature {
    name: "LogOnDeviceMetricsOnStartup",
    enabled_by_default: false,
};

/// `kOnDeviceModelFetchPerformanceClassEveryStartup`: whether performance class
/// should be fetched each startup or just after a version update.
pub static ON_DEVICE_MODEL_FETCH_PERFORMANCE_CLASS_EVERY_STARTUP: Feature = Feature {
    name: "OnDeviceModelFetchPerformanceClassEveryStartup",
    enabled_by_default: false,
};

/// `on_device_startup_metric_delay`: the delay before logging on-device metrics
/// on startup, three minutes by default.
static ON_DEVICE_STARTUP_METRIC_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &LOG_ON_DEVICE_METRICS_ON_STARTUP,
    name: "on_device_startup_metric_delay",
    default: TimeDelta::from_minutes(3),
};

/// `kOnDeviceModelCpuImageInput`: whether image input is enabled for the CPU
/// backend.
static ON_DEVICE_MODEL_CPU_IMAGE_INPUT: Feature = Feature {
    name: "OnDeviceModelCpuImageInput",
    enabled_by_default: true,
};

/// `kOnDeviceModelCpuAudioInput`: whether audio input is enabled for the CPU
/// backend.
static ON_DEVICE_MODEL_CPU_AUDIO_INPUT: Feature = Feature {
    name: "OnDeviceModelCpuAudioInput",
    enabled_by_default: false,
};

/// `kOnDeviceModelGpuAudioInput`: whether audio input is enabled for the GPU
/// backend.
static ON_DEVICE_MODEL_GPU_AUDIO_INPUT: Feature = Feature {
    name: "OnDeviceModelGpuAudioInput",
    enabled_by_default: true,
};

/// `kOnDeviceModelAudioInputVramMin`: the VRAM needed for audio input, 6 GB.
static ON_DEVICE_MODEL_AUDIO_INPUT_VRAM_MIN: FeatureParam<i32> = FeatureParam {
    feature: &ON_DEVICE_MODEL_GPU_AUDIO_INPUT,
    name: "on_device_model_audio_input_vram_min",
    default: AUDIO_VRAM_MIN_MB,
};

/// `kOverridePerformanceClassSwitch`: the command line switch that forces a
/// performance class.
const OVERRIDE_PERFORMANCE_CLASS_SWITCH: &str = "optimization-guide-performance-class";

const PERFORMANCE_CLASS_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClass";
const PERFORMANCE_CLASS_TRANSITION_HISTOGRAM_PREFIX: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClassTransition.";
const PERFORMANCE_CLASS_STARTUP_STATE_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceModelPerformanceClassStartupState";
const DETECTED_VRAM_HISTOGRAM: &str = "OptimizationGuide.OnDeviceModel.DetectedVram";

/// `OnDeviceModelPerformanceClass`: the performance class of this device.
///
/// These values are persisted to logs and prefs. Entries should not be
/// renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OnDeviceModelPerformanceClass {
    Unknown = 0,

    // See on_device_model::mojom::PerformanceClass for explanation of these.
    Error = 1,
    VeryLow = 2,
    Low = 3,
    Medium = 4,
    High = 5,
    VeryHigh = 6,

    // The service crashed, so a valid value was not returned.
    ServiceCrash = 7,

    // GPU was blocklisted.
    GpuBlocked = 8,

    // Native library failed to load.
    FailedToLoadLibrary = 9,

    // GPU was blocked because the adapter is a software/CPU adapter.
    GpuBlockedCpuAdapter = 10,

    // Unable to configure or query the WebGPU adapter.
    GpuConfigError = 11,
}

impl OnDeviceModelPerformanceClass {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GpuConfigError;
}

/// `OnDeviceModelPerformanceClassStartupState`: the state of the cache when a
/// [`PerformanceClassifier`] is constructed. These values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OnDeviceModelPerformanceClassStartupState {
    /// Cached classification from the current browser version was reused.
    CachedReused = 0,
    /// No cached classification existed in Local State prefs (fresh profile).
    NoCachedClassification = 1,
    /// Cached classification existed, but the browser version changed.
    VersionChanged = 2,
    /// Re-evaluation was forced by
    /// `kOnDeviceModelFetchPerformanceClassEveryStartup`.
    ForceFetchEveryStartup = 3,
    /// Classification was overridden via command-line switch or Chrome for
    /// Testing.
    Overridden = 4,
}

impl OnDeviceModelPerformanceClassStartupState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Overridden;
}

impl fmt::Display for OnDeviceModelPerformanceClass {
    /// `operator<<`: the name of the class, such as `VeryLow`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => "Unknown",
            Self::Error => "Error",
            Self::VeryLow => "VeryLow",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::VeryHigh => "VeryHigh",
            Self::ServiceCrash => "ServiceCrash",
            Self::GpuBlocked => "GpuBlocked",
            Self::GpuBlockedCpuAdapter => "GpuBlockedCpuAdapter",
            Self::GpuConfigError => "GpuConfigError",
            Self::FailedToLoadLibrary => "FailedToLoadLibrary",
        })
    }
}

/// `ConvertToOnDeviceModelPerformanceClass`: converts from the mojo enum.
pub fn convert_to_on_device_model_performance_class(
    performance_class: mojom::PerformanceClass,
) -> OnDeviceModelPerformanceClass {
    match performance_class {
        mojom::PerformanceClass::kError => OnDeviceModelPerformanceClass::Error,
        mojom::PerformanceClass::kVeryLow => OnDeviceModelPerformanceClass::VeryLow,
        mojom::PerformanceClass::kLow => OnDeviceModelPerformanceClass::Low,
        mojom::PerformanceClass::kMedium => OnDeviceModelPerformanceClass::Medium,
        mojom::PerformanceClass::kHigh => OnDeviceModelPerformanceClass::High,
        mojom::PerformanceClass::kVeryHigh => OnDeviceModelPerformanceClass::VeryHigh,
        mojom::PerformanceClass::kGpuBlocked => OnDeviceModelPerformanceClass::GpuBlocked,
        mojom::PerformanceClass::kFailedToLoadLibrary => {
            OnDeviceModelPerformanceClass::FailedToLoadLibrary
        }
    }
}

/// `SyntheticTrialGroupForPerformanceClass`: the name of the synthetic trial
/// group for this performance class.
pub fn synthetic_trial_group_for_performance_class(
    performance_class: OnDeviceModelPerformanceClass,
) -> &'static str {
    match performance_class {
        OnDeviceModelPerformanceClass::Unknown => "Unknown",
        OnDeviceModelPerformanceClass::Error => "Error",
        OnDeviceModelPerformanceClass::VeryLow => "VeryLow",
        OnDeviceModelPerformanceClass::Low => "Low",
        OnDeviceModelPerformanceClass::Medium => "Medium",
        OnDeviceModelPerformanceClass::High => "High",
        OnDeviceModelPerformanceClass::VeryHigh => "VeryHigh",
        OnDeviceModelPerformanceClass::GpuBlocked => "GpuBlocked",
        OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter => "GpuBlockedCpuAdapter",
        OnDeviceModelPerformanceClass::GpuConfigError => "GpuConfigError",
        OnDeviceModelPerformanceClass::FailedToLoadLibrary => "FailedToLoadLibrary",
        OnDeviceModelPerformanceClass::ServiceCrash => "ServiceCrash",
    }
}

/// `SyntheticTrialGroupForPerformanceHint`: the name of the synthetic trial
/// group for this performance hint. A value that is not one of the four hints
/// gives an empty name (see the crate notes).
pub fn synthetic_trial_group_for_performance_hint(
    performance_hint: OnDeviceModelPerformanceHint,
) -> &'static str {
    if performance_hint
        == OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_UNSPECIFIED
    {
        "Unspecified"
    } else if performance_hint
        == OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_HIGHEST_QUALITY
    {
        "HighestQuality"
    } else if performance_hint
        == OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE
    {
        "FastestInference"
    } else if performance_hint == OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU
    {
        "Cpu"
    } else {
        ""
    }
}

/// `IsPerformanceClassCompatible`: whether the performance class is in the
/// comma-separated allowlist. `"*"` allows every class. Entries are trimmed and
/// empty entries are skipped.
pub fn is_performance_class_compatible(
    perf_classes_string: &str,
    performance_class: OnDeviceModelPerformanceClass,
) -> bool {
    if perf_classes_string == "*" {
        return true;
    }
    let wanted = (performance_class as i32).to_string();
    perf_classes_string
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|entry| !entry.is_empty())
        .any(|entry| entry == wanted)
}

/// `PerformanceClassFromPref`: loads the performance class from the prefs. A
/// number that is not a class gives `Unknown`.
pub fn performance_class_from_pref(local_state: &PrefService) -> OnDeviceModelPerformanceClass {
    as_performance_class(local_state.get_integer(prefs::ON_DEVICE_PERFORMANCE_CLASS))
}

/// `UpdatePerformanceClassVersionPref`: stores the browser version in the prefs
/// to record that performance classification has completed for this version.
pub fn update_performance_class_version_pref(local_state: &PrefService, version_number: &str) {
    local_state.set_string(prefs::ON_DEVICE_PERFORMANCE_CLASS_VERSION, version_number);
}

/// `UpdatePerformanceClassPref`: stores the performance class in the prefs, and
/// the browser version with it.
pub fn update_performance_class_pref(
    local_state: &PrefService,
    performance_class: OnDeviceModelPerformanceClass,
    version_number: &str,
) {
    local_state.set_integer(prefs::ON_DEVICE_PERFORMANCE_CLASS, performance_class as i32);
    update_performance_class_version_pref(local_state, version_number);
}

/// `UpdateVramPref`: stores the device VRAM in the prefs.
pub fn update_vram_pref(local_state: &PrefService, vram_mb: u64) {
    local_state.set_uint64(prefs::ON_DEVICE_VRAM_MB, vram_mb);
}

/// `UpdateDeviceInfoPrefs`: stores the GPU identity in the prefs.
pub fn update_device_info_prefs(local_state: &PrefService, device_info: &mojom::DeviceInfo) {
    let gpu_id = performance_class_gpu_id(
        device_info.vendor_id,
        device_info.device_id,
        &device_info.driver_version,
    );
    local_state.set_string(prefs::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID, &gpu_id);
}

/// `ConvertToOnDeviceModelPerformanceClass` for a number from the command line
/// or the prefs: a number outside `[0, MAX_VALUE]` is `Unknown`.
fn as_performance_class(value: i32) -> OnDeviceModelPerformanceClass {
    match value {
        0 => OnDeviceModelPerformanceClass::Unknown,
        1 => OnDeviceModelPerformanceClass::Error,
        2 => OnDeviceModelPerformanceClass::VeryLow,
        3 => OnDeviceModelPerformanceClass::Low,
        4 => OnDeviceModelPerformanceClass::Medium,
        5 => OnDeviceModelPerformanceClass::High,
        6 => OnDeviceModelPerformanceClass::VeryHigh,
        7 => OnDeviceModelPerformanceClass::ServiceCrash,
        8 => OnDeviceModelPerformanceClass::GpuBlocked,
        9 => OnDeviceModelPerformanceClass::FailedToLoadLibrary,
        10 => OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter,
        11 => OnDeviceModelPerformanceClass::GpuConfigError,
        _ => OnDeviceModelPerformanceClass::Unknown,
    }
}

/// `GetPerformanceClassGPUId`: `vendor:device:driver`, with the IDs in
/// lowercase hexadecimal without a prefix.
fn performance_class_gpu_id(vendor_id: i32, device_id: i32, driver_version: &str) -> String {
    // The mojom IDs are signed, but the C++ prints uint32_t values.
    format!(
        "{:x}:{:x}:{}",
        vendor_id as u32, device_id as u32, driver_version
    )
}

/// `HasDeviceInfoChanged`: whether the GPU identity differs from the one stored.
fn has_device_info_changed(local_state: &PrefService, device_info: &mojom::DeviceInfo) -> bool {
    let gpu_id = performance_class_gpu_id(
        device_info.vendor_id,
        device_info.device_id,
        &device_info.driver_version,
    );
    local_state.get_string(prefs::ON_DEVICE_PERFORMANCE_CLASS_GPU_ID) != gpu_id
}

/// `IsSignificantPerformanceChange`. A change between VeryLow and VeryHigh can
/// come from the device being plugged in or on battery power, so a downgrade
/// within that range is not significant.
fn is_significant_performance_change(
    current_class: OnDeviceModelPerformanceClass,
    performance_class: OnDeviceModelPerformanceClass,
) -> bool {
    // For performance class change between VeryLow and VeryHigh, there can be
    // run to run variability depending on whether the device is plugged in or
    // is on battery power. Consider these changes alone as insignificant.
    // Windows Copilot+ laptops with Qualcomm GPUs exhibit this behavior.
    let in_range = |class: OnDeviceModelPerformanceClass| {
        class >= OnDeviceModelPerformanceClass::VeryLow
            && class <= OnDeviceModelPerformanceClass::VeryHigh
    };
    !(in_range(performance_class) && in_range(current_class) && performance_class <= current_class)
}

/// `PerformanceClassFromDisconnectReason`.
fn performance_class_from_disconnect_reason(
    reason: ServiceDisconnectReason,
) -> OnDeviceModelPerformanceClass {
    match reason {
        ServiceDisconnectReason::GpuBlocked => OnDeviceModelPerformanceClass::GpuBlocked,
        ServiceDisconnectReason::GpuBlockedCpuAdapter => {
            OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter
        }
        ServiceDisconnectReason::GpuConfigError => OnDeviceModelPerformanceClass::GpuConfigError,
        ServiceDisconnectReason::FailedToLoadLibrary => {
            OnDeviceModelPerformanceClass::FailedToLoadLibrary
        }
        ServiceDisconnectReason::Unspecified => OnDeviceModelPerformanceClass::ServiceCrash,
    }
}

/// `PerformanceClassFromDeviceInfo`: the class of a device from the performance
/// info, unless the GPU is blocked.
fn performance_class_from_device_info(
    perf_info: &mojom::DevicePerformanceInfo,
    device_info: &mojom::DeviceInfo,
) -> OnDeviceModelPerformanceClass {
    match device_info
        .gpu_blocked_reason
        .unwrap_or(mojom::GpuBlockedReason::kNotBlocked)
    {
        mojom::GpuBlockedReason::kBlocklisted => OnDeviceModelPerformanceClass::GpuBlocked,
        mojom::GpuBlockedReason::kBlocklistedForCpuAdapter => {
            OnDeviceModelPerformanceClass::GpuBlockedCpuAdapter
        }
        mojom::GpuBlockedReason::kGpuConfigError => OnDeviceModelPerformanceClass::GpuConfigError,
        mojom::GpuBlockedReason::kNotBlocked => {
            convert_to_on_device_model_performance_class(perf_info.performance_class)
        }
    }
}

/// `RecordPerformanceClassHistograms`: the class, and the transition from the
/// cached class.
fn record_performance_class_histograms(
    histograms: &Histograms,
    cached_class: OnDeviceModelPerformanceClass,
    performance_class: OnDeviceModelPerformanceClass,
) {
    histograms.record(PERFORMANCE_CLASS_HISTOGRAM, performance_class as i64);
    histograms.record(
        &format!(
            "{}{}",
            PERFORMANCE_CLASS_TRANSITION_HISTOGRAM_PREFIX,
            synthetic_trial_group_for_performance_class(cached_class)
        ),
        performance_class as i64,
    );
}

/// `GetStartupState`: why the classification is or is not reused.
fn get_startup_state(
    local_state: &PrefService,
    override_class: OnDeviceModelPerformanceClass,
    features: &FeatureList,
    version_number: &str,
) -> OnDeviceModelPerformanceClassStartupState {
    use OnDeviceModelPerformanceClassStartupState as State;
    if override_class != OnDeviceModelPerformanceClass::Unknown {
        return State::Overridden;
    }
    if features.is_enabled(&ON_DEVICE_MODEL_FETCH_PERFORMANCE_CLASS_EVERY_STARTUP) {
        return State::ForceFetchEveryStartup;
    }
    let cached_version = local_state.get_string(prefs::ON_DEVICE_PERFORMANCE_CLASS_VERSION);
    if cached_version == version_number {
        return State::CachedReused;
    }
    if performance_class_from_pref(local_state) == OnDeviceModelPerformanceClass::Unknown
        && cached_version.is_empty()
    {
        return State::NoCachedClassification;
    }
    State::VersionChanged
}

/// `GetPerformanceClassSwitch`: the class forced by the command line, or
/// `Unknown` when the switch is absent or is not a number.
fn performance_class_switch(command_line: &CommandLine) -> OnDeviceModelPerformanceClass {
    if !command_line.has_switch(OVERRIDE_PERFORMANCE_CLASS_SWITCH) {
        return OnDeviceModelPerformanceClass::Unknown;
    }
    match string_to_int::<i32>(command_line.switch_value(OVERRIDE_PERFORMANCE_CLASS_SWITCH)) {
        Some(value) => as_performance_class(value),
        None => OnDeviceModelPerformanceClass::Unknown,
    }
}

/// A string feature parameter. `FeatureParam` in this port only reads types
/// with a `ParamValue`, so the string lists are read here, with the same rule:
/// no value, or an empty value, gives the default.
fn string_feature_param(features: &FeatureList, param: &FeatureParam<&'static str>) -> String {
    match features.param(param.feature, param.name) {
        None | Some("") => param.default.to_owned(),
        Some(value) => value.to_owned(),
    }
}

/// `GetMinimumVramRequired`. Compiled only in the internal build, see
/// [`BUILD_WITH_INTERNAL_OPTIMIZATION_GUIDE`].
fn get_minimum_vram_required(features: &FeatureList) -> u64 {
    let perf_classes_string =
        string_feature_param(features, &PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL);
    if is_performance_class_compatible(&perf_classes_string, OnDeviceModelPerformanceClass::VeryLow)
    {
        0
    } else if is_performance_class_compatible(
        &perf_classes_string,
        OnDeviceModelPerformanceClass::Low,
    ) || is_performance_class_compatible(
        &perf_classes_string,
        OnDeviceModelPerformanceClass::Medium,
    ) {
        get_low_ram_threshold_mb(features)
    } else {
        get_high_ram_threshold_mb(features)
    }
}

/// `GetOnDeviceStartupMetricDelay`: the delay before logging on-device metrics.
pub fn get_on_device_startup_metric_delay(features: &FeatureList) -> TimeDelta {
    ON_DEVICE_STARTUP_METRIC_DELAY.get(features)
}

/// The inputs that the classifier reads from its environment. The C++ reads
/// the feature flags, the command line, the system info and the version from
/// globals.
#[derive(Clone)]
pub struct ClassifierEnvironment {
    /// The feature flags. The C++ reads them from the process globally.
    pub features: FeatureList,
    /// Where the UMA histograms are recorded.
    pub histograms: Histograms,
    /// The process command line, for the performance class override.
    pub command_line: CommandLine,
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`.
    pub total_physical_memory: u64,
    /// `base::SysInfo::NumberOfProcessors()`.
    pub number_of_processors: i32,
    /// `version_info::GetVersionNumber()`, for example `"120.0.6099.1"`.
    pub version_number: String,
}

/// The calls of the on-device model service that the classifier makes, on top
/// of the [`ServiceRemote`] calls that the service client makes.
pub trait PerformanceInfoRemote: ServiceRemote {
    /// `OnDeviceModelService::GetDeviceAndPerformanceInfo`. `reply` runs with the
    /// two values when the service answers. If the service disconnects first,
    /// `reply` is dropped and the disconnect is reported to the service client.
    fn get_device_and_performance_info(
        &mut self,
        reply: Box<dyn FnOnce(mojom::DevicePerformanceInfo, mojom::DeviceInfo)>,
    );
}

/// `PerformanceClassifier::PerformanceClassState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PerformanceClassState {
    NotStarted,
    Computing,
    Complete,
}

/// The state of a [`PerformanceClassifier`], shared with its callbacks.
struct Inner<R: PerformanceInfoRemote> {
    local_state: Rc<PrefService>,
    service_client: Rc<RefCell<ServiceClient<R>>>,
    env: ClassifierEnvironment,
    /// Active only while computing performance class.
    service_disconnect_subscription: Option<Subscription>,
    performance_class_state: PerformanceClassState,
    /// Callbacks waiting for performance class to finish computing.
    performance_class_callbacks: Vec<Box<dyn FnOnce()>>,
}

/// `PerformanceClassifier`: computes the performance class at most once, and
/// allows observation of its availability.
///
/// The methods that need the class say so: they give a stale value, or panic,
/// when it is not available.
pub struct PerformanceClassifier<R: PerformanceInfoRemote + 'static> {
    inner: Rc<RefCell<Inner<R>>>,
}

/// `base::WeakPtr<PerformanceClassifier>`. It gives the classifier back while
/// the classifier is alive.
pub struct WeakPerformanceClassifier<R: PerformanceInfoRemote + 'static> {
    inner: Weak<RefCell<Inner<R>>>,
}

impl<R: PerformanceInfoRemote + 'static> Clone for WeakPerformanceClassifier<R> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<R: PerformanceInfoRemote + 'static> WeakPerformanceClassifier<R> {
    /// The classifier, if it is still alive.
    pub fn upgrade(&self) -> Option<PerformanceClassifier<R>> {
        self.inner
            .upgrade()
            .map(|inner| PerformanceClassifier { inner })
    }
}

impl<R: PerformanceInfoRemote + 'static> Clone for PerformanceClassifier<R> {
    /// Another handle to the same classifier. The C++ hands out a `SafeRef`,
    /// which does not own the object; this handle does.
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

impl<R: PerformanceInfoRemote + 'static> PerformanceClassifier<R> {
    /// `PerformanceClassifier(PrefService*, SafeRef<ServiceClient>)`. The
    /// startup state is recorded, and the class is taken from the cache when the
    /// cache is valid.
    pub fn new(
        local_state: Rc<PrefService>,
        service_client: Rc<RefCell<ServiceClient<R>>>,
        env: ClassifierEnvironment,
    ) -> Self {
        let mut override_class = performance_class_switch(&env.command_line);
        if BUILD_WITH_CHROME_FOR_TESTING && override_class == OnDeviceModelPerformanceClass::Unknown
        {
            // In CfT, the performance class is taken as the most generic value.
            override_class = OnDeviceModelPerformanceClass::GpuBlocked;
        }
        let startup_state = get_startup_state(
            &local_state,
            override_class,
            &env.features,
            &env.version_number,
        );
        env.histograms.record(
            PERFORMANCE_CLASS_STARTUP_STATE_HISTOGRAM,
            startup_state as i64,
        );
        let mut performance_class_state = PerformanceClassState::NotStarted;
        if startup_state == OnDeviceModelPerformanceClassStartupState::Overridden {
            update_performance_class_pref(&local_state, override_class, &env.version_number);
            update_device_info_prefs(&local_state, &mojom::DeviceInfo::default());
            performance_class_state = PerformanceClassState::Complete;
        } else if startup_state == OnDeviceModelPerformanceClassStartupState::CachedReused {
            performance_class_state = PerformanceClassState::Complete;
        }
        Self {
            inner: Rc::new(RefCell::new(Inner {
                local_state,
                service_client,
                env,
                service_disconnect_subscription: None,
                performance_class_state,
                performance_class_callbacks: Vec::new(),
            })),
        }
    }

    /// `GetWeakPtr`: a weak handle to this classifier.
    pub fn weak_ptr(&self) -> WeakPerformanceClassifier<R> {
        WeakPerformanceClassifier {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// `GetSafeRef`: a handle to this classifier that does not keep it alive.
    /// A `base::SafeRef` is never null and is a fatal error when it is used
    /// after the object is destroyed. Here the handle is the same weak handle as
    /// [`Self::weak_ptr`]: [`WeakPerformanceClassifier::upgrade`] gives the
    /// classifier while it is alive, and `None` after that.
    pub fn get_safe_ref(&self) -> WeakPerformanceClassifier<R> {
        self.weak_ptr()
    }

    /// Replaces the feature flags. The C++ tests change them with a
    /// `ScopedFeatureList`, which is global there.
    pub fn set_features(&self, features: FeatureList) {
        self.inner.borrow_mut().env.features = features;
    }

    /// `ScheduleEvaluation`: calls [`Self::ensure_performance_class_available`]
    /// after the startup metric delay, on `task_queue`.
    pub fn schedule_evaluation(&self, task_queue: &TaskQueue) {
        let delay = get_on_device_startup_metric_delay(&self.inner.borrow().env.features);
        let weak = self.weak_ptr();
        let _ = task_queue.post_delayed(delay, move || {
            if let Some(classifier) = weak.upgrade() {
                classifier.ensure_performance_class_available(Box::new(|| {}));
            }
        });
    }

    /// `EnsurePerformanceClassAvailable`: makes sure the class will be up to date
    /// and available when `complete` runs. It asks the service only when the
    /// class has not been started.
    pub fn ensure_performance_class_available(&self, complete: Box<dyn FnOnce()>) {
        if self.listen_for_performance_class_available(complete) {
            return;
        }
        {
            let mut inner = self.inner.borrow_mut();
            if inner.performance_class_state != PerformanceClassState::NotStarted {
                return;
            }
            inner.performance_class_state = PerformanceClassState::Computing;
        }

        let service_client = Rc::clone(&self.inner.borrow().service_client);
        let weak_for_disconnect = self.weak_ptr();
        let subscription = service_client
            .borrow()
            .add_on_disconnect_callback(move |reason| {
                if let Some(classifier) = weak_for_disconnect.upgrade() {
                    classifier.on_service_disconnected(*reason);
                }
            });
        self.inner.borrow_mut().service_disconnect_subscription = Some(subscription);

        let weak_for_reply = self.weak_ptr();
        service_client
            .borrow_mut()
            .get()
            .get_device_and_performance_info(Box::new(move |perf_info, device_info| {
                if let Some(classifier) = weak_for_reply.upgrade() {
                    classifier.on_device_and_performance_info(perf_info, device_info);
                }
            }));
    }

    /// `ListenForPerformanceClassAvailable`: runs `available` once the class is
    /// available. Returns true when it already was, and then `available` has run.
    pub fn listen_for_performance_class_available(&self, available: Box<dyn FnOnce()>) -> bool {
        if self.is_performance_class_available() {
            available();
            return true;
        }
        self.inner
            .borrow_mut()
            .performance_class_callbacks
            .push(available);
        false
    }

    /// `IsPerformanceClassAvailable`: whether the class has been determined.
    pub fn is_performance_class_available(&self) -> bool {
        self.inner.borrow().performance_class_state == PerformanceClassState::Complete
    }

    /// `GetPerformanceClass`: the latest performance class.
    ///
    /// # Panics
    ///
    /// Panics when the class is not available yet, as the C++ `CHECK` does.
    pub fn get_performance_class(&self) -> OnDeviceModelPerformanceClass {
        assert!(
            self.is_performance_class_available(),
            "the performance class is not available yet"
        );
        let inner = self.inner.borrow();
        performance_class_from_pref(&inner.local_state)
    }

    /// `IsDeviceGPUCapable`: whether this device can run a GPU foundational model.
    pub fn is_device_gpu_capable(&self) -> bool {
        let perf_classes = {
            let inner = self.inner.borrow();
            string_feature_param(
                &inner.env.features,
                &PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL,
            )
        };
        is_performance_class_compatible(&perf_classes, self.get_performance_class())
    }

    /// `IsDeviceCapable`: whether this device can run any foundational model.
    pub fn is_device_capable(&self) -> bool {
        if self.is_device_gpu_capable() {
            return true;
        }
        let inner = self.inner.borrow();
        is_cpu_capable(
            &inner.env.features,
            inner.env.total_physical_memory,
            inner.env.number_of_processors,
        )
    }

    /// `IsLowTierDevice`: whether this is determined to be a low tier device.
    pub fn is_low_tier_device(&self) -> bool {
        let perf_classes = {
            let inner = self.inner.borrow();
            string_feature_param(
                &inner.env.features,
                &LOW_TIER_PERFORMANCE_CLASS_LIST_FOR_ON_DEVICE_MODEL,
            )
        };
        is_performance_class_compatible(&perf_classes, self.get_performance_class())
    }

    /// `SupportsImageInput`: whether the device supports image input.
    pub fn supports_image_input(&self) -> bool {
        let image_classes = {
            let inner = self.inner.borrow();
            string_feature_param(&inner.env.features, &PERFORMANCE_CLASS_LIST_FOR_IMAGE_INPUT)
        };
        let gpu_image = self.is_device_gpu_capable()
            && is_performance_class_compatible(&image_classes, self.get_performance_class());
        if gpu_image {
            return true;
        }
        self.is_device_capable()
            && self
                .inner
                .borrow()
                .env
                .features
                .is_enabled(&ON_DEVICE_MODEL_CPU_IMAGE_INPUT)
    }

    /// `SupportsAudioInput`: whether the device supports audio input.
    pub fn supports_audio_input(&self) -> bool {
        // Check if the device is GPU capable and has enough VRAM.
        let gpu_capable = self.is_device_gpu_capable();
        let inner = self.inner.borrow();
        if gpu_capable
            && inner
                .env
                .features
                .is_enabled(&ON_DEVICE_MODEL_GPU_AUDIO_INPUT)
        {
            let vram_mb = inner.local_state.get_uint64(prefs::ON_DEVICE_VRAM_MB);
            let minimum = ON_DEVICE_MODEL_AUDIO_INPUT_VRAM_MIN.get(&inner.env.features);
            return vram_mb >= minimum as u64;
        }

        // Check if the device is CPU capable and the feature is enabled.
        is_cpu_capable(
            &inner.env.features,
            inner.env.total_physical_memory,
            inner.env.number_of_processors,
        ) && inner
            .env
            .features
            .is_enabled(&ON_DEVICE_MODEL_CPU_AUDIO_INPUT)
    }

    /// `GetPossibleHints`: the performance hints this device supports, highest
    /// priority first.
    pub fn get_possible_hints(&self) -> Vec<OnDeviceModelPerformanceHint> {
        let force_cpu_backend = self
            .inner
            .borrow()
            .env
            .features
            .is_enabled(&ON_DEVICE_MODEL_FORCE_CPU_BACKEND);
        let mut hints = Vec::new();
        if self.is_device_gpu_capable() && !force_cpu_backend {
            // Best option is highest quality for GPU device that is not low tier.
            if !self.is_low_tier_device() {
                hints.push(
                    OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_HIGHEST_QUALITY,
                );
            }
            // Other GPU capable devices get fastest inference.
            hints.push(
                OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_FASTEST_INFERENCE,
            );
        }
        if self.cpu_capable() {
            // Last option is CPU if the device is capable but not GPU capable.
            hints.push(OnDeviceModelPerformanceHint::ON_DEVICE_MODEL_PERFORMANCE_HINT_CPU);
        }
        hints
    }

    /// `on_device_model::IsCpuCapable()` for this device.
    fn cpu_capable(&self) -> bool {
        let inner = self.inner.borrow();
        is_cpu_capable(
            &inner.env.features,
            inner.env.total_physical_memory,
            inner.env.number_of_processors,
        )
    }

    /// `GetPossibleOnDeviceCapabilities`: the capabilities of this device.
    pub fn get_possible_on_device_capabilities(&self) -> Capabilities {
        let mut capabilities = Capabilities::new();
        if self.supports_image_input() {
            capabilities.insert(CapabilityFlags::ImageInput);
        }
        if self.supports_audio_input() {
            capabilities.insert(CapabilityFlags::AudioInput);
        }
        if self.is_device_capable() {
            capabilities.insert(CapabilityFlags::Thinking);
        }
        capabilities
    }

    /// `GetBrokerProperties`: the properties that the model broker debug page
    /// shows for this classifier.
    pub fn get_broker_properties(&self) -> Vec<BrokerPropertyInfo> {
        let mut props = Vec::new();
        if !self.is_performance_class_available() {
            props.push(BrokerPropertyInfo {
                description: "Performance Class".to_owned(),
                value: "Not available yet".to_owned(),
            });
            return props;
        }
        props.push(BrokerPropertyInfo {
            description: "Performance Class".to_owned(),
            value: self.get_performance_class().to_string(),
        });
        props.push(BrokerPropertyInfo {
            description: "Device Capable".to_owned(),
            value: self.is_device_capable().to_string(),
        });

        if BUILD_WITH_INTERNAL_OPTIMIZATION_GUIDE {
            let (vram_mb, required_vram) = {
                let inner = self.inner.borrow();
                (
                    inner.local_state.get_uint64(prefs::ON_DEVICE_VRAM_MB),
                    get_minimum_vram_required(&inner.env.features),
                )
            };
            let enough_vram = vram_mb >= required_vram;
            props.push(BrokerPropertyInfo {
                description: "Enough VRAM".to_owned(),
                value: format!(
                    "{} ({} MiB actual, {} MiB required)",
                    if enough_vram { "true" } else { "false" },
                    vram_mb,
                    required_vram
                ),
            });
        }

        let capabilities = self.get_possible_on_device_capabilities();
        let mut capabilities_strings: Vec<&str> = Vec::new();
        if capabilities.contains(&CapabilityFlags::ImageInput) {
            capabilities_strings.push("Image");
        }
        if capabilities.contains(&CapabilityFlags::AudioInput) {
            capabilities_strings.push("Audio");
        }
        if capabilities.contains(&CapabilityFlags::ToolUse) {
            capabilities_strings.push("ToolUse");
        }
        if capabilities.contains(&CapabilityFlags::Thinking) {
            capabilities_strings.push("Thinking");
        }
        props.push(BrokerPropertyInfo {
            description: "Possible Capabilities".to_owned(),
            value: capabilities_strings.join(", "),
        });

        props
    }

    /// `GetDeviceVramMb`: the device VRAM in MB, saved in local state.
    pub fn get_device_vram_mb(&self) -> u64 {
        let inner = self.inner.borrow();
        inner.local_state.get_uint64(prefs::ON_DEVICE_VRAM_MB)
    }

    /// Ends the computing state: sets the class as complete and runs the
    /// callbacks that were waiting. The borrow of the state ends before any
    /// callback runs.
    fn complete_and_notify(&self) {
        let callbacks = {
            let mut inner = self.inner.borrow_mut();
            inner.performance_class_state = PerformanceClassState::Complete;
            std::mem::take(&mut inner.performance_class_callbacks)
        };
        for callback in callbacks {
            callback();
        }
    }

    /// `OnServiceDisconnected`: the service went away before it answered, so the
    /// class is the one for the disconnect reason.
    fn on_service_disconnected(&self, reason: ServiceDisconnectReason) {
        // The subscription is dropped outside the borrow of the state.
        let subscription = self
            .inner
            .borrow_mut()
            .service_disconnect_subscription
            .take();
        drop(subscription);

        let (local_state, histograms, version_number) = {
            let inner = self.inner.borrow();
            (
                Rc::clone(&inner.local_state),
                inner.env.histograms.clone(),
                inner.env.version_number.clone(),
            )
        };
        let cached_class = performance_class_from_pref(&local_state);
        let disconnect_class = performance_class_from_disconnect_reason(reason);
        record_performance_class_histograms(&histograms, cached_class, disconnect_class);
        update_performance_class_pref(&local_state, disconnect_class, &version_number);
        self.complete_and_notify();
    }

    /// `OnDeviceAndPerformanceInfo`: the service answered. The class is stored
    /// unless a downgrade on the same device is treated as run-to-run variation.
    /// Public for testing, as in the C++.
    pub fn on_device_and_performance_info(
        &self,
        perf_info: mojom::DevicePerformanceInfo,
        device_info: mojom::DeviceInfo,
    ) {
        // The subscription is dropped outside the borrow of the state.
        let subscription = self
            .inner
            .borrow_mut()
            .service_disconnect_subscription
            .take();
        drop(subscription);

        let (local_state, histograms, version_number) = {
            let inner = self.inner.borrow();
            (
                Rc::clone(&inner.local_state),
                inner.env.histograms.clone(),
                inner.env.version_number.clone(),
            )
        };
        let cached_class = performance_class_from_pref(&local_state);
        let performance_class = performance_class_from_device_info(&perf_info, &device_info);
        record_performance_class_histograms(&histograms, cached_class, performance_class);
        histograms.record(
            DETECTED_VRAM_HISTOGRAM,
            i64::try_from(perf_info.vram_mb).unwrap_or(i64::MAX),
        );
        update_vram_pref(&local_state, perf_info.vram_mb);

        if has_device_info_changed(&local_state, &device_info)
            || is_significant_performance_change(cached_class, performance_class)
        {
            update_performance_class_pref(&local_state, performance_class, &version_number);
            update_device_info_prefs(&local_state, &device_info);
        } else {
            // Even when suppressing a run-to-run downgrade, record the browser
            // version we classified for so classification isn't re-run on every
            // startup.
            update_performance_class_version_pref(&local_state, &version_number);
        }
        self.complete_and_notify();
    }
}

#[cfg(test)]
mod tests;
