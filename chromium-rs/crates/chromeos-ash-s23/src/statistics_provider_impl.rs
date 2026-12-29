// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/statistics_provider_impl.{h,cc}`.
//!
//! The C++ class loads the machine statistics on a background sequence and
//! watches two files for changes with `base::FilePathWatcher`. Here:
//!
//! - Loading runs on the calling thread, inside
//!   [`StatisticsProvider::start_loading_machine_statistics`], and the
//!   callbacks that wait for it run before that call returns. The C++ waits
//!   for the background load in `WaitForStatisticsLoaded`; on one thread the
//!   load has always finished when a read happens.
//! - There is no file watcher in `std`. The two watched files are checked when
//!   the statistics are read: a change of their length or modification time
//!   runs the reload that the C++ watcher callback runs. A modified VPD cache
//!   file loads the VPD again, and any change of the updated hardware class
//!   file runs its tool again.
//! - Loaded values are interned, which leaks each distinct value once, so that
//!   the `&str` that [`StatisticsProvider::get_machine_statistic`] returns can
//!   live as long as the provider. The trait fixes that signature.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use chromeos_ash_s15::statistics_provider::{
    FlagValue, LoadingState, StatisticsProvider, VpdStatus, ACTIVATE_DATE_KEY,
    ATTESTED_DEVICE_ID_KEY, BLOCK_DEV_MODE_KEY, CHECK_ENROLLMENT_KEY, CUSTOMIZATION_ID_KEY,
    DEV_SWITCH_BOOT_KEY, DISPLAY_PROFILES_KEY, DOCK_MAC_ADDRESS_KEY, ETHERNET_MAC_ADDRESS_KEY,
    FIRMWARE_TYPE_KEY, FIRMWARE_WRITE_PROTECT_CURRENT_KEY, FLEX_ID_KEY, FLEX_PRODUCT_NAME_KEY,
    FLEX_PRODUCT_VERSION_KEY, FLEX_SYS_VENDOR_KEY, HARDWARE_CLASS_KEY, INITIAL_LOCALE_KEY,
    INITIAL_TIMEZONE_KEY, IS_CROS_DEBUG_KEY, IS_CROS_DEBUG_VALUE_TRUE, IS_VM_KEY, IS_VM_VALUE_TRUE,
    KERNEL_KEY_VERSION, KEYBOARD_LAYOUT_KEY, KEYBOARD_MECHANICAL_LAYOUT_KEY,
    LEGACY_SERIAL_NUMBER_KEY, MACHINE_MODEL_NAME, MACHINE_OEM_NAME, MANUFACTURE_DATE_KEY,
    OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY, OEM_DEVICE_REQUISITION_KEY,
    OEM_IS_ENTERPRISE_MANAGED_KEY, OEM_KEYBOARD_DRIVEN_OOBE_KEY, OFFERS_COUPON_CODE_KEY,
    OFFERS_GROUP_CODE_KEY, REGION_KEY, RLZ_BRAND_CODE_KEY, RLZ_EMBARGO_END_DATE_KEY,
    SERIAL_NUMBER_KEY, SHOULD_SEND_RLZ_PING_KEY,
};
use chromeos_ash_s8::system::kiosk_oem_manifest_parser::{KioskOemManifestParser, Manifest};
use chromeos_ash_s8::system::name_value_pairs_parser::{
    NameValueMap, NameValuePairsFormat, NameValuePairsParser,
};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;
use net_socket_s2::ash_paths::{path_service, FILE_MACHINE_INFO};

use crate::process::{
    command_line_for_current_process, histograms_for_current_process, is_running_on_chromeos,
};

/// `kCrosSystemValueError`: what the crossystem tool prints for a failed read.
const CROS_SYSTEM_VALUE_ERROR: &str = "(error)";
/// `kHardwareClassValueUnknown`.
const HARDWARE_CLASS_VALUE_UNKNOWN: &str = "unknown";
/// `kDefaultActivateDateStub`: the activate date that is used off ChromeOS.
const DEFAULT_ACTIVATE_DATE_STUB: &str = "2000-01";
/// `kStatisticLoadingTimeMetricNamePrefix`.
const STATISTIC_LOADING_TIME_METRIC_NAME_PREFIX: &str = "ChromeOS.MachineStatistic.";

/// `kCrosSystemTool`.
const CROS_SYSTEM_TOOL: &str = "/usr/bin/crossystem";
/// `kRuntimeHwidTool` and `kRuntimeHwidToolArg`.
const RUNTIME_HWID_TOOL: &str = "runtime_hwid_tool";
const RUNTIME_HWID_TOOL_ARG: &str = "get";
/// `kFilteredVpdTool`.
const FILTERED_VPD_TOOL: &str = "/usr/sbin/dump_filtered_vpd";
/// `kOemManifestFilePath`.
const OEM_MANIFEST_FILE_PATH: &str = "/usr/share/oem/oobe/manifest.json";
/// `kCrosRegions`.
const CROS_REGIONS: &str = "/usr/share/misc/cros-regions.json";
/// `kVpdCacheFilePath`.
const VPD_CACHE_FILE_PATH: &str = "/run/vpd/rw.txt";
/// `kUpdatedHwClassFilePath`.
const UPDATED_HW_CLASS_FILE_PATH: &str = "/var/cache/hardware_verifier/runtime_hwid";

/// `kHardwareClassCrosSystemKey`: the crossystem key of the hardware class.
const HARDWARE_CLASS_CROS_SYSTEM_KEY: &str = "hwid";
/// `kIsVmCrosSystemKey`.
const IS_VM_CROS_SYSTEM_KEY: &str = "inside_vm";
/// `kIsCrosDebugCrosSystemKey`.
const IS_CROS_DEBUG_CROS_SYSTEM_KEY: &str = "cros_debug";

/// `kKeyboardsPath`, `kLocalesPath`, `kTimeZonesPath` and
/// `kKeyboardMechanicalLayoutPath`: the keys of a region in the regions file.
const KEYBOARDS_PATH: &str = "keyboards";
const LOCALES_PATH: &str = "locales";
const TIME_ZONES_PATH: &str = "time_zones";
const KEYBOARD_MECHANICAL_LAYOUT_PATH: &str = "keyboard_mechanical_layout";

/// The exit codes of the VPD tool, `DumpVpdExitCodes`.
const DUMP_VPD_EXIT_VALID: i32 = 0;
const DUMP_VPD_EXIT_RO_INVALID: i32 = 1;
const DUMP_VPD_EXIT_RW_INVALID: i32 = 2;
const DUMP_VPD_EXIT_BOTH_INVALID: i32 = DUMP_VPD_EXIT_RO_INVALID | DUMP_VPD_EXIT_RW_INVALID;

/// A command that a source runs: the program and its arguments, as they are
/// given to the process. This is the argument list of `base::CommandLine`, kept
/// as it was given, because `base::CommandLine` splits the arguments that look
/// like switches (`-c`) from the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolCommand {
    argv: Vec<String>,
}

impl ToolCommand {
    /// A command with the program and its arguments. An empty `argv` is the
    /// `base::CommandLine::NO_PROGRAM` of C++.
    pub fn new(argv: &[&str]) -> Self {
        Self {
            argv: argv.iter().map(|argument| (*argument).to_owned()).collect(),
        }
    }

    /// `CommandLine::GetProgram`. Empty when there is no program.
    pub fn program(&self) -> &str {
        self.argv.first().map_or("", String::as_str)
    }

    /// `CommandLine::AppendArg`.
    pub fn append_arg(&mut self, argument: &str) {
        self.argv.push(argument.to_owned());
    }

    /// The program and its arguments, as they are run.
    pub fn argv(&self) -> &[String] {
        &self.argv
    }
}

/// `base::GetAppOutputWithExitCode`: runs the command and returns its standard
/// output and exit code. None when the command cannot run, or when it does not
/// exit normally (it is killed by a signal). The standard error goes to the null
/// device, as in C++.
///
/// Output that is not UTF-8 is replaced with U+FFFD, since the statistics are
/// strings.
fn get_app_output_with_exit_code(command: &ToolCommand) -> Option<(String, i32)> {
    let (program, arguments) = command.argv().split_first()?;
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let exit_code = output.status.code()?;
    Some((
        String::from_utf8_lossy(&output.stdout).into_owned(),
        exit_code,
    ))
}

/// `base::GetAppOutput`: the output of a command that exits with code 0.
fn get_app_output(command: &ToolCommand) -> Option<String> {
    match get_app_output_with_exit_code(command) {
        Some((output, 0)) => Some(output),
        _ => None,
    }
}

/// The modification time and length of a file. None when there is no file.
type FileStamp = Option<(SystemTime, u64)>;

fn file_stamp(path: &Path) -> FileStamp {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// `base::Time::Now()` as milliseconds since the Unix epoch.
fn now_in_milliseconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

thread_local! {
    /// The strings that the statistics hold. Equal values share one allocation.
    static INTERNED_VALUES: RefCell<BTreeSet<&'static str>> =
        const { RefCell::new(BTreeSet::new()) };
}

/// Returns a `'static` copy of `value`. Each distinct value is kept for the rest
/// of the thread's life; see the module documentation.
fn intern(value: &str) -> &'static str {
    INTERNED_VALUES.with(|values| {
        let mut values = values.borrow_mut();
        if let Some(existing) = values.get(value) {
            return *existing;
        }
        let leaked: &'static str = Box::leak(value.to_owned().into_boxed_str());
        values.insert(leaked);
        leaked
    })
}

/// `StatisticsProviderImpl::StatisticsSources`: where the statistics come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatisticsSources {
    /// The command that dumps the filtered VPD key and value pairs, or a fake.
    pub vpd_tool: ToolCommand,
    /// The command that reads the crossystem values, or a fake (`echo`).
    pub crossystem_tool: ToolCommand,
    /// The command that prints the updated hardware class.
    pub runtime_hwid_tool: ToolCommand,
    pub machine_info_filepath: PathBuf,
    pub oem_manifest_filepath: PathBuf,
    pub cros_regions_filepath: PathBuf,
    pub vpd_cache_filepath: PathBuf,
    pub updated_hw_class_filepath: PathBuf,
}

/// The sources of the device. `StatisticsProviderImpl()`.
fn create_default_sources() -> StatisticsSources {
    StatisticsSources {
        crossystem_tool: ToolCommand::new(&[CROS_SYSTEM_TOOL]),
        vpd_tool: ToolCommand::new(&[FILTERED_VPD_TOOL]),
        machine_info_filepath: get_file_path_ignore_failure(FILE_MACHINE_INFO),
        runtime_hwid_tool: ToolCommand::new(&[RUNTIME_HWID_TOOL, RUNTIME_HWID_TOOL_ARG]),
        oem_manifest_filepath: PathBuf::from(OEM_MANIFEST_FILE_PATH),
        cros_regions_filepath: PathBuf::from(CROS_REGIONS),
        vpd_cache_filepath: PathBuf::from(VPD_CACHE_FILE_PATH),
        updated_hw_class_filepath: PathBuf::from(UPDATED_HW_CLASS_FILE_PATH),
    }
}

/// `GetFilePathIgnoreFailure`: the path of a key, or an empty path.
fn get_file_path_ignore_failure(key: i32) -> PathBuf {
    path_service::get(key).unwrap_or_default()
}

/// `HasOemPrefix`. The C++ uses it only in `VLOG` calls, which are left out
/// here; the function is kept with the same behaviour.
pub fn has_oem_prefix(name: &str) -> bool {
    name.get(..4) == Some("oem_")
}

/// `GetFirstListValueAsString` and `JoinListValuesToString` of the regional
/// data. The list values are looked up in `region_dict` by `key`.
fn join_list_values_to_string(region_dict: &BTreeMap<String, Value>, key: &str) -> Option<String> {
    let Some(Value::List(list)) = region_dict.get(key) else {
        return None;
    };
    let mut buffer = String::new();
    for (index, value) in list.iter().enumerate() {
        let Value::String(text) = value else {
            return None;
        };
        if index > 0 {
            buffer.push(',');
        }
        buffer.push_str(text);
    }
    Some(buffer)
}

fn get_first_list_value_as_string(
    region_dict: &BTreeMap<String, Value>,
    key: &str,
) -> Option<String> {
    let Some(Value::List(list)) = region_dict.get(key) else {
        return None;
    };
    match list.first() {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn get_keyboard_layout_from_regional_data(region_dict: &BTreeMap<String, Value>) -> Option<String> {
    join_list_values_to_string(region_dict, KEYBOARDS_PATH)
}

fn get_keyboard_mechanical_layout_from_regional_data(
    region_dict: &BTreeMap<String, Value>,
) -> Option<String> {
    match region_dict.get(KEYBOARD_MECHANICAL_LAYOUT_PATH) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn get_initial_timezone_from_regional_data(
    region_dict: &BTreeMap<String, Value>,
) -> Option<String> {
    get_first_list_value_as_string(region_dict, TIME_ZONES_PATH)
}

fn get_initial_locale_from_regional_data(region_dict: &BTreeMap<String, Value>) -> Option<String> {
    join_list_values_to_string(region_dict, LOCALES_PATH)
}

/// The region keys and the functions that extract them, in the C++ order.
type RegionExtractor = fn(&BTreeMap<String, Value>) -> Option<String>;

const REGION_KEYS_TO_EXTRACTORS: [(&str, RegionExtractor); 4] = [
    (INITIAL_LOCALE_KEY, get_initial_locale_from_regional_data),
    (KEYBOARD_LAYOUT_KEY, get_keyboard_layout_from_regional_data),
    (
        KEYBOARD_MECHANICAL_LAYOUT_KEY,
        get_keyboard_mechanical_layout_from_regional_data,
    ),
    (
        INITIAL_TIMEZONE_KEY,
        get_initial_timezone_from_regional_data,
    ),
];

/// `AddAllowedStatistics`: moves the pairs whose keys are allowed into
/// `machine_info`, and keeps the values that are already there.
fn add_allowed_statistics(
    parsed_pairs: NameValueMap,
    allowed_keys: &[&str],
    machine_info: &mut BTreeMap<String, String>,
) {
    for (key, value) in parsed_pairs {
        if !allowed_keys.contains(&key.as_str()) {
            continue;
        }
        machine_info.entry(key).or_insert(value);
    }
}

/// `GetMachineStatistic`'s name to the variant of `MachineStatistic` in
/// `tools/metrics/histograms/metadata/chromeos/histograms.xml`. The unknown
/// names are their own variant.
fn statistic_name_to_machine_statistic_variant(statistic_name: &str) -> &str {
    match statistic_name {
        ACTIVATE_DATE_KEY => "ActivateDate",
        BLOCK_DEV_MODE_KEY => "BlockDevmode",
        CHECK_ENROLLMENT_KEY => "CheckEnrollment",
        SHOULD_SEND_RLZ_PING_KEY => "ShouldSendRlzPing",
        RLZ_EMBARGO_END_DATE_KEY => "RlzEmbargoEndDate",
        CUSTOMIZATION_ID_KEY => "CustomizationId",
        DEV_SWITCH_BOOT_KEY => "DevswBoot",
        DOCK_MAC_ADDRESS_KEY => "DockMac",
        ETHERNET_MAC_ADDRESS_KEY => "EthernetMac",
        FIRMWARE_WRITE_PROTECT_CURRENT_KEY => "WpswCur",
        FIRMWARE_TYPE_KEY => "MainfwType",
        HARDWARE_CLASS_KEY => "HardwareClass",
        IS_VM_KEY => "IsVm",
        IS_CROS_DEBUG_KEY => "IsCrosDebug",
        MACHINE_MODEL_NAME => "ModelName",
        MACHINE_OEM_NAME => "OemName",
        MANUFACTURE_DATE_KEY => "MfgDate",
        OFFERS_COUPON_CODE_KEY => "UbindAttribute",
        OFFERS_GROUP_CODE_KEY => "GbindAttribute",
        RLZ_BRAND_CODE_KEY => "RlzBrandCode",
        REGION_KEY => "Region",
        SERIAL_NUMBER_KEY => "SerialNumber",
        FLEX_ID_KEY => "FlexId",
        FLEX_SYS_VENDOR_KEY => "FlexSysVendor",
        FLEX_PRODUCT_NAME_KEY => "FlexProductName",
        FLEX_PRODUCT_VERSION_KEY => "FlexProductVersion",
        LEGACY_SERIAL_NUMBER_KEY => "LegacySerialNumber",
        INITIAL_LOCALE_KEY => "InitialLocale",
        INITIAL_TIMEZONE_KEY => "InitialTimezone",
        KEYBOARD_LAYOUT_KEY => "KeyboardLayout",
        KEYBOARD_MECHANICAL_LAYOUT_KEY => "KeyboardMechanicalLayout",
        ATTESTED_DEVICE_ID_KEY => "AttestedDeviceId",
        DISPLAY_PROFILES_KEY => "DisplayProfiles",
        OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY => "OemCanExitEnrollment",
        OEM_DEVICE_REQUISITION_KEY => "OemDeviceRequisition",
        OEM_IS_ENTERPRISE_MANAGED_KEY => "OemEnterpriseManaged",
        OEM_KEYBOARD_DRIVEN_OOBE_KEY => "OemKeyboardDrivenOobe",
        _ => statistic_name,
    }
}

/// `RecordStatisticsRequestLoadingTimeMetric`.
fn record_statistics_request_loading_time_metric(statistic_name: &str, loading_time: TimeDelta) {
    let metric_name = format!(
        "{}{}.LoadingTime",
        STATISTIC_LOADING_TIME_METRIC_NAME_PREFIX,
        statistic_name_to_machine_statistic_variant(statistic_name)
    );
    // UmaHistogramTimes records milliseconds.
    histograms_for_current_process().record(&metric_name, loading_time.in_millis());
}

/// `StatisticsProviderImpl`: the machine statistics of the device.
pub struct StatisticsProviderImpl {
    sources: StatisticsSources,
    loading_state: Cell<LoadingState>,
    /// `machine_info_`. Values are interned, see the module documentation.
    machine_info: RefCell<BTreeMap<String, &'static str>>,
    machine_flags: RefCell<BTreeMap<String, bool>>,
    /// `region_info_`: the statistics of the region file.
    region_info: RefCell<BTreeMap<String, &'static str>>,
    cancelled: Cell<bool>,
    oem_manifest_loaded: Cell<bool>,
    vpd_status: Cell<VpdStatus>,
    updated_hardware_class: RefCell<String>,
    /// `statistics_loaded_`: set when loading has finished.
    statistics_loaded: Cell<bool>,
    /// `statistics_loaded_callbacks_`: run once loading has finished.
    statistics_loaded_callbacks: RefCell<Vec<Box<dyn FnOnce()>>>,
    /// The state of the VPD cache file, when the VPD change watch is on.
    vpd_cache_stamp: RefCell<Option<FileStamp>>,
    /// The state of the updated hardware class file, when its watch is on.
    updated_hw_class_stamp: RefCell<Option<FileStamp>>,
}

impl StatisticsProviderImpl {
    /// `StatisticsProviderImpl()`: a provider with the default source paths.
    pub fn new() -> Self {
        Self::with_sources(create_default_sources())
    }

    /// `CreateProviderForTesting`: a provider with `testing_sources`.
    pub fn create_provider_for_testing(testing_sources: StatisticsSources) -> Self {
        Self::with_sources(testing_sources)
    }

    /// The sources of the provider. Tests change them before they load.
    pub fn sources_mut(&mut self) -> &mut StatisticsSources {
        &mut self.sources
    }

    fn with_sources(sources: StatisticsSources) -> Self {
        let mut provider = Self {
            sources,
            loading_state: Cell::new(LoadingState::NotStarted),
            machine_info: RefCell::new(BTreeMap::new()),
            machine_flags: RefCell::new(BTreeMap::new()),
            region_info: RefCell::new(BTreeMap::new()),
            cancelled: Cell::new(false),
            oem_manifest_loaded: Cell::new(false),
            vpd_status: Cell::new(VpdStatus::Unknown),
            updated_hardware_class: RefCell::new(String::new()),
            statistics_loaded: Cell::new(false),
            statistics_loaded_callbacks: RefCell::new(Vec::new()),
            vpd_cache_stamp: RefCell::new(None),
            updated_hw_class_stamp: RefCell::new(None),
        };
        if is_running_on_chromeos() {
            // `StartVpdWatcher` and `BackgroundFilePathWatcher::Create`: the
            // files are watched from now on.
            *provider.vpd_cache_stamp.get_mut() =
                Some(file_stamp(&provider.sources.vpd_cache_filepath));
            *provider.updated_hw_class_stamp.get_mut() =
                Some(file_stamp(&provider.sources.updated_hw_class_filepath));
        }
        provider
    }

    /// `HasLoadingStarted`.
    fn has_loading_started(&self) -> bool {
        self.loading_state.get() != LoadingState::NotStarted
    }

    /// `SignalStatisticsLoaded`: runs the callbacks that waited for the load.
    fn signal_statistics_loaded(&self) {
        self.statistics_loaded.set(true);
        let callbacks = std::mem::take(&mut *self.statistics_loaded_callbacks.borrow_mut());
        for callback in callbacks {
            callback();
        }
    }

    /// `WaitForStatisticsLoaded`. The load runs on this thread and has always
    /// finished before a read, so the C++ timeout `kLoadTimeout` is not needed.
    /// Returns false when the statistics are not loaded.
    fn wait_for_statistics_loaded(&self, statistic_name: &str) -> bool {
        assert!(
            self.has_loading_started(),
            "statistics were read before the load was started"
        );
        // The C++ records the time that it waited, which is zero here.
        record_statistics_request_loading_time_metric(statistic_name, TimeDelta::ZERO);
        self.statistics_loaded.get()
    }

    /// `LoadMachineStatistics`: runs the whole load.
    fn load_machine_statistics(&self, load_oem_manifest: bool) {
        if self.cancelled.get() {
            return;
        }

        self.load_machine_info_file();
        self.load_vpd();
        self.load_crossystem_tool();

        // The hardware class key is always present. It is "unknown" when it
        // could not be read.
        {
            let mut machine_info = self.machine_info.borrow_mut();
            let missing = match machine_info.get(HARDWARE_CLASS_KEY) {
                None => true,
                Some(value) => value.is_empty(),
            };
            if missing {
                machine_info.insert(
                    HARDWARE_CLASS_KEY.to_owned(),
                    intern(HARDWARE_CLASS_VALUE_UNKNOWN),
                );
            }
        }

        if is_running_on_chromeos() {
            // Run the tool once to get the initial value.
            let updated_hardware_class =
                get_command_output(&self.sources.runtime_hwid_tool).unwrap_or_default();
            self.set_updated_hardware_class(updated_hardware_class);
        }

        if load_oem_manifest {
            // If the app OEM manifest switch is given, load the OEM manifest
            // from its file.
            let command_line = command_line_for_current_process();
            if command_line.has_switch(ash_constants_s1::ash_switches::APP_OEM_MANIFEST_FILE) {
                let file = PathBuf::from(
                    command_line
                        .switch_value(ash_constants_s1::ash_switches::APP_OEM_MANIFEST_FILE),
                );
                self.load_oem_manifest_from_file(&file);
            } else if is_running_on_chromeos() {
                let file = self.sources.oem_manifest_filepath.clone();
                self.load_oem_manifest_from_file(&file);
            }
        }

        // Set the region from the command line if it is present.
        let command_line = command_line_for_current_process();
        if command_line.has_switch(ash_constants_s1::ash_switches::CROS_REGION) {
            let region = command_line
                .switch_value(ash_constants_s1::ash_switches::CROS_REGION)
                .to_owned();
            self.machine_info
                .borrow_mut()
                .insert(REGION_KEY.to_owned(), intern(&region));
        }

        let region = self
            .machine_info
            .borrow()
            .get(REGION_KEY)
            .copied()
            .unwrap_or("")
            .to_owned();
        self.load_regions_file(&self.sources.cros_regions_filepath.clone(), &region);

        self.loading_state.set(LoadingState::Finished);
        self.signal_statistics_loaded();
    }

    /// `LoadCrossystemTool`.
    fn load_crossystem_tool(&self) {
        if !is_running_on_chromeos() {
            return;
        }
        if !Path::new(self.sources.crossystem_tool.program()).exists() {
            return;
        }

        // The crossystem key and the statistics key of each value. The list is
        // the intersection of the parameters used in calls to
        // `GetMachineStatistic` and the keys of `crossystem.c`.
        const KEY_PAIRS: [(&str, &str); 7] = [
            (DEV_SWITCH_BOOT_KEY, DEV_SWITCH_BOOT_KEY),
            (FIRMWARE_TYPE_KEY, FIRMWARE_TYPE_KEY),
            (KERNEL_KEY_VERSION, KERNEL_KEY_VERSION),
            (
                FIRMWARE_WRITE_PROTECT_CURRENT_KEY,
                FIRMWARE_WRITE_PROTECT_CURRENT_KEY,
            ),
            (HARDWARE_CLASS_CROS_SYSTEM_KEY, HARDWARE_CLASS_KEY),
            (IS_VM_CROS_SYSTEM_KEY, IS_VM_KEY),
            (IS_CROS_DEBUG_CROS_SYSTEM_KEY, IS_CROS_DEBUG_KEY),
        ];

        for (crossystem_key, statistics_key) in KEY_PAIRS {
            if self.machine_info.borrow().contains_key(statistics_key) {
                continue;
            }
            let Some(value) = self.get_crossystem_value(crossystem_key) else {
                continue;
            };
            self.machine_info
                .borrow_mut()
                .insert(statistics_key.to_owned(), intern(&value));
        }
    }

    /// `GetCrossystemValue`: runs the crossystem tool with `key`, and returns
    /// the trimmed value when it is a single line.
    fn get_crossystem_value(&self, key: &str) -> Option<String> {
        let mut command = self.sources.crossystem_tool.clone();
        command.append_arg(key);
        let output = get_app_output(&command)?;
        let trimmed = trim_ascii_whitespace(&output);
        if trimmed.is_empty() || trimmed == CROS_SYSTEM_VALUE_ERROR {
            return None;
        }
        if trimmed.contains(['\r', '\n']) {
            return None;
        }
        Some(trimmed.to_owned())
    }

    /// `LoadMachineInfoFile`.
    fn load_machine_info_file(&self) {
        let path = self.sources.machine_info_filepath.clone();
        if !path.exists() {
            if is_running_on_chromeos() {
                // This is unexpected: the file is written on UI start.
                return;
            }
            // Use the time to make a unique stub serial, which is kept on disk
            // so that it stays the same across restarts.
            let stub_contents = format!("\"serial_number\"=\"stub_{}\"\n", now_in_milliseconds());
            let _ = std::fs::write(&path, stub_contents);
        }

        // The keys of the machine info file that are used. This is the
        // intersection of the parameters used in calls to
        // `GetMachineStatistic` and the keys written by `write-machine-info`.
        const MACHINE_INFO_KEYS: [&str; 8] = [
            CUSTOMIZATION_ID_KEY,
            FIRMWARE_WRITE_PROTECT_CURRENT_KEY,
            FLEX_ID_KEY,
            FLEX_PRODUCT_NAME_KEY,
            FLEX_PRODUCT_VERSION_KEY,
            FLEX_SYS_VENDOR_KEY,
            RLZ_BRAND_CODE_KEY,
            SERIAL_NUMBER_KEY,
        ];

        // The machine info file may be missing: it is written only for OOBE
        // and enterprise enrollment.
        let mut parsed_pairs = NameValueMap::new();
        NameValuePairsParser::new(&mut parsed_pairs)
            .parse_name_value_pairs_from_file(&path, NameValuePairsFormat::MachineInfo);
        let mut machine_info = self.machine_info_snapshot();
        add_allowed_statistics(parsed_pairs, &MACHINE_INFO_KEYS, &mut machine_info);
        self.store_machine_info(machine_info);
    }

    /// `LoadVpd`.
    fn load_vpd(&self) {
        if !is_running_on_chromeos() {
            self.machine_info.borrow_mut().insert(
                ACTIVATE_DATE_KEY.to_owned(),
                intern(DEFAULT_ACTIVATE_DATE_STUB),
            );
            self.vpd_status.set(VpdStatus::Invalid);
            return;
        }

        let Some((output, exit_code)) = get_app_output_with_exit_code(&self.sources.vpd_tool)
        else {
            self.vpd_status.set(VpdStatus::Invalid);
            return;
        };

        let mut parsed_pairs = NameValueMap::new();
        let parsed = NameValuePairsParser::new(&mut parsed_pairs)
            .parse_name_value_pairs_from_string(&output, NameValuePairsFormat::VpdDump);
        if !parsed {
            self.vpd_status.set(VpdStatus::Invalid);
            return;
        }

        // The keys of the VPD dump that are used. This is the intersection of
        // the parameters used in calls to `GetMachineStatistic` and the keys
        // dumped by `dump_filtered_vpd`. `dock_mac`, `ethernet_mac0`, `mfg_date`
        // and `keyboard_mechanical_layout` are not dumped by the tool.
        const VPD_KEYS: [&str; 20] = [
            ACTIVATE_DATE_KEY,
            ATTESTED_DEVICE_ID_KEY,
            BLOCK_DEV_MODE_KEY,
            CHECK_ENROLLMENT_KEY,
            CUSTOMIZATION_ID_KEY,
            DISPLAY_PROFILES_KEY,
            INITIAL_LOCALE_KEY,
            INITIAL_TIMEZONE_KEY,
            KEYBOARD_LAYOUT_KEY,
            LEGACY_SERIAL_NUMBER_KEY,
            MACHINE_MODEL_NAME,
            MACHINE_OEM_NAME,
            OEM_DEVICE_REQUISITION_KEY,
            OFFERS_COUPON_CODE_KEY,
            OFFERS_GROUP_CODE_KEY,
            REGION_KEY,
            RLZ_BRAND_CODE_KEY,
            RLZ_EMBARGO_END_DATE_KEY,
            SERIAL_NUMBER_KEY,
            SHOULD_SEND_RLZ_PING_KEY,
        ];
        let mut machine_info = self.machine_info_snapshot();
        add_allowed_statistics(parsed_pairs, &VPD_KEYS, &mut machine_info);
        self.store_machine_info(machine_info);

        let status = match exit_code {
            DUMP_VPD_EXIT_VALID => VpdStatus::Valid,
            DUMP_VPD_EXIT_RO_INVALID => VpdStatus::RoInvalid,
            DUMP_VPD_EXIT_RW_INVALID => VpdStatus::RwInvalid,
            DUMP_VPD_EXIT_BOTH_INVALID => VpdStatus::Invalid,
            _ => VpdStatus::Invalid,
        };
        self.vpd_status.set(status);
    }

    /// `LoadOemManifestFromFile`.
    fn load_oem_manifest_from_file(&self, file: &Path) {
        // Called from the load, which checks the cancellation again.
        if self.cancelled.get() {
            return;
        }

        let mut oem_manifest = Manifest::default();
        if !KioskOemManifestParser::load(file, &mut oem_manifest) {
            return;
        }
        self.machine_info.borrow_mut().insert(
            OEM_DEVICE_REQUISITION_KEY.to_owned(),
            intern(&oem_manifest.device_requisition),
        );
        {
            let mut flags = self.machine_flags.borrow_mut();
            flags.insert(
                OEM_IS_ENTERPRISE_MANAGED_KEY.to_owned(),
                oem_manifest.enterprise_managed,
            );
            flags.insert(
                OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY.to_owned(),
                oem_manifest.can_exit_enrollment,
            );
            flags.insert(
                OEM_KEYBOARD_DRIVEN_OOBE_KEY.to_owned(),
                oem_manifest.keyboard_driven_oobe,
            );
        }
        self.oem_manifest_loaded.set(true);
    }

    /// `LoadRegionsFile`: the regional data of `region` from the regions file.
    fn load_regions_file(&self, filename: &Path, region: &str) {
        let Ok(text) = std::fs::read_to_string(filename) else {
            return;
        };
        let Some(json_value) = Value::from_json(&text) else {
            return;
        };
        let Value::Dict(regions) = json_value else {
            return;
        };
        let Some(Value::Dict(region_dict)) = regions.get(region) else {
            return;
        };

        // Extract the region keys from the dictionary with their extractors.
        let mut region_info = self.region_info.borrow_mut();
        for (key, extractor) in REGION_KEYS_TO_EXTRACTORS {
            if let Some(region_statistic) = extractor(region_dict) {
                region_info.insert(key.to_owned(), intern(&region_statistic));
            }
        }
    }

    /// `GetRegionalInformation`.
    fn get_regional_information(&self, name: &str) -> Option<&'static str> {
        if !self.machine_info.borrow().contains_key(REGION_KEY) {
            return None;
        }
        self.region_info.borrow().get(name).copied()
    }

    /// The machine info as owned strings, for the loaders that merge into it.
    fn machine_info_snapshot(&self) -> BTreeMap<String, String> {
        self.machine_info
            .borrow()
            .iter()
            .map(|(key, value)| (key.clone(), (*value).to_owned()))
            .collect()
    }

    /// Stores what a loader merged into the machine info.
    fn store_machine_info(&self, machine_info: BTreeMap<String, String>) {
        let mut stored = self.machine_info.borrow_mut();
        for (key, value) in machine_info {
            stored.insert(key, intern(&value));
        }
    }

    /// `SetUpdatedHardwareClass`.
    fn set_updated_hardware_class(&self, updated_hardware_class: String) {
        *self.updated_hardware_class.borrow_mut() = updated_hardware_class;
    }

    /// The VPD watch: when the VPD cache file has changed, the VPD is loaded
    /// again, as `OnVpdChange` does. Nothing happens after `Shutdown`.
    fn poll_vpd_change(&self) {
        if self.cancelled.get() {
            return;
        }
        let Some(previous) = *self.vpd_cache_stamp.borrow() else {
            return;
        };
        let current = file_stamp(&self.sources.vpd_cache_filepath);
        if current == previous {
            return;
        }
        *self.vpd_cache_stamp.borrow_mut() = Some(current);
        // The C++ callback loads the VPD only when the file was modified: a
        // file that was created or removed is ignored.
        if previous.is_some() && current.is_some() {
            self.load_vpd();
        }
    }

    /// The updated hardware class watch: when its file has changed, the tool
    /// runs again and its output is the new class. The C++ watcher runs the
    /// tool on every event, also when the file is removed.
    fn poll_updated_hw_class_change(&self) {
        if self.cancelled.get() {
            return;
        }
        let Some(previous) = *self.updated_hw_class_stamp.borrow() else {
            return;
        };
        let current = file_stamp(&self.sources.updated_hw_class_filepath);
        if current == previous {
            return;
        }
        *self.updated_hw_class_stamp.borrow_mut() = Some(current);
        let output = get_command_output(&self.sources.runtime_hwid_tool).unwrap_or_default();
        self.set_updated_hardware_class(output);
    }
}

/// `GetCommandOutput`: the output of a command that exits cleanly.
fn get_command_output(command: &ToolCommand) -> Option<String> {
    get_app_output(command)
}

impl Default for StatisticsProviderImpl {
    fn default() -> Self {
        Self::new()
    }
}

impl StatisticsProvider for StatisticsProviderImpl {
    fn start_loading_machine_statistics(&self, load_oem_manifest: bool) {
        assert!(
            !self.has_loading_started(),
            "machine statistics are loaded twice"
        );
        self.loading_state.set(LoadingState::Started);
        self.load_machine_statistics(load_oem_manifest);
    }

    fn schedule_on_machine_statistics_loaded(&self, callback: Box<dyn FnOnce()>) {
        if self.statistics_loaded.get() {
            // The C++ posts the callback to the current sequence. Here the
            // statistics are loaded, so it runs now.
            callback();
            return;
        }
        self.statistics_loaded_callbacks.borrow_mut().push(callback);
    }

    fn get_machine_statistic(&self, name: &str) -> Option<&str> {
        self.poll_vpd_change();
        if !self.wait_for_statistics_loaded(name) {
            return None;
        }

        // A region given on the command line overrides every other source.
        if command_line_for_current_process()
            .has_switch(ash_constants_s1::ash_switches::CROS_REGION)
        {
            if let Some(region_result) = self.get_regional_information(name) {
                return Some(region_result);
            }
        }

        if let Some(value) = self.machine_info.borrow().get(name).copied() {
            return Some(value);
        }

        self.get_regional_information(name)
    }

    fn get_machine_flag(&self, name: &str) -> FlagValue {
        if !self.wait_for_statistics_loaded(name) {
            return FlagValue::Unset;
        }
        match self.machine_flags.borrow().get(name) {
            Some(true) => FlagValue::True,
            Some(false) => FlagValue::False,
            None => FlagValue::Unset,
        }
    }

    fn shutdown(&self) {
        // Cancel any pending loads, and stop watching the files.
        self.cancelled.set(true);
        *self.vpd_cache_stamp.borrow_mut() = None;
        *self.updated_hw_class_stamp.borrow_mut() = None;
    }

    fn is_running_on_vm(&self) -> bool {
        if !is_running_on_chromeos() {
            return false;
        }
        self.get_machine_statistic(IS_VM_KEY) == Some(IS_VM_VALUE_TRUE)
    }

    fn is_cros_debug_mode(&self) -> bool {
        if !is_running_on_chromeos() {
            return false;
        }
        self.get_machine_statistic(IS_CROS_DEBUG_KEY) == Some(IS_CROS_DEBUG_VALUE_TRUE)
    }

    fn get_vpd_status(&self) -> VpdStatus {
        self.poll_vpd_change();
        self.vpd_status.get()
    }

    fn get_loading_state(&self) -> LoadingState {
        self.loading_state.get()
    }

    fn get_updated_hardware_class(&self) -> Option<String> {
        self.poll_updated_hw_class_change();
        let updated_hardware_class = self.updated_hardware_class.borrow();
        if updated_hardware_class.is_empty() {
            return None;
        }
        Some(updated_hardware_class.clone())
    }
}
