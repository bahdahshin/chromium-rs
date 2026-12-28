// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/statistics_provider_impl_unittest.cc`.
//!
//! The tests run real tools (`/bin/sh`, `/bin/echo`, `/bin/cat`, `/bin/false`)
//! and read and write real files in a temporary directory, as the C++ tests do.
//! The C++ `ScopedChromeOSVersionInfo` and `ScopedCommandLine` are
//! [`ScopedChromeOs`] and [`ScopedCommandLine`].

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chromeos_ash_s15::statistics_provider::{
    FlagValue, LoadingState, StatisticsProvider, VpdStatus, ACTIVATE_DATE_KEY,
    CUSTOMIZATION_ID_KEY, DEV_SWITCH_BOOT_KEY, FIRMWARE_TYPE_KEY,
    FIRMWARE_WRITE_PROTECT_CURRENT_KEY, FLEX_ID_KEY, FLEX_SYS_VENDOR_KEY, HARDWARE_CLASS_KEY,
    INITIAL_LOCALE_KEY, INITIAL_TIMEZONE_KEY, IS_CROS_DEBUG_KEY, IS_VM_KEY, KERNEL_KEY_VERSION,
    KEYBOARD_LAYOUT_KEY, KEYBOARD_MECHANICAL_LAYOUT_KEY, OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY,
    OEM_DEVICE_REQUISITION_KEY, OEM_IS_ENTERPRISE_MANAGED_KEY, OEM_KEYBOARD_DRIVEN_OOBE_KEY,
    REGION_KEY, RLZ_BRAND_CODE_KEY, SERIAL_NUMBER_KEY,
};
use chromium_base::command_line::CommandLine;

use crate::process::{
    command_line_for_current_process, is_running_on_chromeos, set_command_line_for_current_process,
    set_running_on_chromeos,
};
use crate::statistics_provider_impl::{StatisticsProviderImpl, StatisticsSources, ToolCommand};

/// `kEchoCmd`: echo fakes the crossystem tool.
const ECHO_CMD: &str = "/bin/echo";
/// `kFalseCmd`: false fakes the VPD tool.
const FALSE_CMD: &str = "/bin/false";
/// `kCatCmd`: cat fakes the runtime hardware ID tool.
const CAT_CMD: &str = "/bin/cat";
/// `kMachineInfoFormat`.
const MACHINE_INFO_FORMAT: &str = "\"{key}\"=\"{value}\"\n";

/// The exit codes of the `dump_filtered_vpd` tool, `DumpVpdExitCode`.
const VPD_RO_INVALID: i32 = 1;
const VPD_RW_INVALID: i32 = 2;
const VPD_BOTH_INVALID: i32 = VPD_RO_INVALID | VPD_RW_INVALID;

/// The regions file of the region `region_value`.
const REGIONS_STATISTICS_FOR_REGION_VALUE: &str = r#"{
    "region_value": {
      "locales": ["locale_1", "locale_2", "locale_3"],
      "keyboards": ["layout_1", "layout_2", "layout_3"],
      "keyboard_mechanical_layout": "mechanical_layout",
      "time_zones": ["timezone_1", "timezone_2", "timezone_3"],
      "non_region_key": "non_region_value"
    }
  }"#;

/// Numbers the temporary files and directories of the tests.
static NEXT_TEMP_NUMBER: AtomicU64 = AtomicU64::new(0);

/// A temporary directory, removed on drop. `base::ScopedTempDir`.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let number = NEXT_TEMP_NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "chromeos-ash-s23-statistics-{}-{nanos}-{number}",
            std::process::id()
        ));
        assert!(std::fs::create_dir_all(&path).is_ok());
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    /// `CreateFileInTempDir`: a new file in the directory with `content`.
    fn create_file(&self, content: &str) -> PathBuf {
        let number = NEXT_TEMP_NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = self.path.join(format!("file-{number}"));
        assert!(std::fs::write(&path, content).is_ok());
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// `ScopedChromeOSVersionInfo`: makes the device ChromeOS or not, until the
/// guard is dropped.
struct ScopedChromeOs {
    previous: bool,
}

impl ScopedChromeOs {
    fn new(running_on_chromeos: bool) -> Self {
        let previous = is_running_on_chromeos();
        set_running_on_chromeos(running_on_chromeos);
        Self { previous }
    }
}

impl Drop for ScopedChromeOs {
    fn drop(&mut self) {
        set_running_on_chromeos(self.previous);
    }
}

/// `ScopedCommandLine`: replaces the command line of the thread, until the
/// guard is dropped. The tests start from a command line with no switches.
struct ScopedCommandLine {
    previous: CommandLine,
}

impl ScopedCommandLine {
    fn new(command_line: CommandLine) -> Self {
        let previous = command_line_for_current_process();
        set_command_line_for_current_process(command_line);
        Self { previous }
    }

    fn empty() -> Self {
        Self::new(CommandLine::from_argv(["statistics_provider_impl_test"]))
    }
}

impl Drop for ScopedCommandLine {
    fn drop(&mut self) {
        set_command_line_for_current_process(self.previous.clone());
    }
}

/// `GenerateFakeVpdCommand`: a shell command that prints `contents` in the VPD
/// format and exits with `exit_status`.
fn generate_fake_vpd_command(contents: &[(&str, &str)], exit_status: i32) -> ToolCommand {
    let mut shell_arg = format!("{ECHO_CMD} '");
    for (key, value) in contents {
        shell_arg.push_str(
            &MACHINE_INFO_FORMAT
                .replace("{key}", key)
                .replace("{value}", value),
        );
    }
    shell_arg.push_str(&format!("'; exit {exit_status}"));
    ToolCommand::new(&["/bin/sh", "-c", shell_arg.as_str()])
}

/// `GenerateFakeCrossystemCommand`: a shell command that prints the value of
/// the key that it is given as its argument, and fails for other keys.
fn generate_fake_crossystem_command(contents: &[(&str, &str)]) -> ToolCommand {
    // The C++ map is sorted by key, as the BTreeMap is.
    let contents: BTreeMap<&str, &str> = contents.iter().copied().collect();
    let mut shell_arg = String::from("case \"$1\" in ");
    for (key, value) in &contents {
        shell_arg.push_str(&format!("{key}) printf '%s' '{value}';; "));
    }
    shell_arg.push_str("*) exit 1;; esac");
    ToolCommand::new(&["/bin/sh", "-c", shell_arg.as_str(), "--"])
}

/// `SourcesBuilder`: the sources of a test. The sources that a test does not
/// set are a harmless default in the temporary directory.
struct SourcesBuilder<'a> {
    temp_dir: &'a TempDir,
    sources: StatisticsSources,
}

impl<'a> SourcesBuilder<'a> {
    fn new(temp_dir: &'a TempDir) -> Self {
        Self {
            temp_dir,
            sources: StatisticsSources::default(),
        }
    }

    fn set_crossystem_tool(mut self, tool: ToolCommand) -> Self {
        self.sources.crossystem_tool = tool;
        self
    }

    fn set_vpd_tool(mut self, tool: ToolCommand) -> Self {
        self.sources.vpd_tool = tool;
        self
    }

    fn set_runtime_hwid_tool(mut self, tool: ToolCommand) -> Self {
        self.sources.runtime_hwid_tool = tool;
        self
    }

    fn set_machine_info(mut self, path: PathBuf) -> Self {
        self.sources.machine_info_filepath = path;
        self
    }

    fn set_oem_manifest(mut self, path: PathBuf) -> Self {
        self.sources.oem_manifest_filepath = path;
        self
    }

    fn set_cros_regions(mut self, path: PathBuf) -> Self {
        self.sources.cros_regions_filepath = path;
        self
    }

    fn set_vpd_cache_filepath(mut self, path: PathBuf) -> Self {
        self.sources.vpd_cache_filepath = path;
        self
    }

    fn set_updated_hw_class_filepath(mut self, path: PathBuf) -> Self {
        self.sources.updated_hw_class_filepath = path;
        self
    }

    /// `Build`: fills in the sources that are not set.
    fn build(mut self) -> StatisticsSources {
        let sources = &mut self.sources;
        if sources.crossystem_tool.program().is_empty() {
            sources.crossystem_tool = ToolCommand::new(&[FALSE_CMD]);
        }
        if sources.vpd_tool.program().is_empty() {
            sources.vpd_tool = ToolCommand::new(&[FALSE_CMD]);
        }
        if sources.runtime_hwid_tool.program().is_empty() {
            sources.runtime_hwid_tool = ToolCommand::new(&[ECHO_CMD]);
        }
        if sources.machine_info_filepath.as_os_str().is_empty() {
            sources.machine_info_filepath = self.temp_dir.create_file("");
        }
        if sources.oem_manifest_filepath.as_os_str().is_empty() {
            sources.oem_manifest_filepath = self.temp_dir.create_file("");
        }
        if sources.cros_regions_filepath.as_os_str().is_empty() {
            sources.cros_regions_filepath = self.temp_dir.create_file("");
        }
        if sources.vpd_cache_filepath.as_os_str().is_empty() {
            sources.vpd_cache_filepath = self.temp_dir.create_file("");
        }
        if sources.updated_hw_class_filepath.as_os_str().is_empty() {
            sources.updated_hw_class_filepath = self.temp_dir.create_file("");
        }
        self.sources
    }
}

/// `LoadStatistics`: schedules a callback, starts the load, and checks that the
/// callback ran.
fn load_statistics(provider: &StatisticsProviderImpl, load_oem_manifest: bool) {
    let loaded = Rc::new(Cell::new(false));
    let loaded_for_callback = Rc::clone(&loaded);
    provider.schedule_on_machine_statistics_loaded(Box::new(move || {
        loaded_for_callback.set(true);
    }));
    provider.start_loading_machine_statistics(load_oem_manifest);
    assert!(loaded.get(), "the loaded callback did not run");
}

#[test]
fn loads_statistics_from_crossystem_tool() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_crossystem = generate_fake_crossystem_command(&[
        (DEV_SWITCH_BOOT_KEY, "0"),
        (FIRMWARE_TYPE_KEY, "normal"),
        ("hwid", "TEST_HWID 1234"),
        ("inside_vm", "1"),
        ("cros_debug", "(error)"),
        (KERNEL_KEY_VERSION, "0x00010001"),
        ("unrequested_key", "unrequested_value"),
    ]);

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_crossystem_tool(fake_crossystem)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(
        provider.get_machine_statistic(DEV_SWITCH_BOOT_KEY),
        Some("0")
    );
    assert_eq!(
        provider.get_machine_statistic(FIRMWARE_TYPE_KEY),
        Some("normal")
    );
    assert_eq!(
        provider.get_machine_statistic(HARDWARE_CLASS_KEY),
        Some("TEST_HWID 1234")
    );
    assert_eq!(provider.get_machine_statistic(IS_VM_KEY), Some("1"));
    assert_eq!(provider.get_machine_statistic(IS_CROS_DEBUG_KEY), None);
    assert_eq!(
        provider.get_machine_statistic(KERNEL_KEY_VERSION),
        Some("0x00010001")
    );
    assert_eq!(provider.get_machine_statistic("unrequested_key"), None);
}

// Tests that crossystem values containing newlines or unrequested keys (such as
// fwid) cannot inject or poison other statistics.
#[test]
fn does_not_allow_crossystem_to_poison_other_statistics() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    let fake_crossystem = generate_fake_crossystem_command(&[
        ("fwid", "x\nmainfw_type=nonchrome\nserial_number=poisoned"),
        ("hwid", "x\nmainfw_type=nonchrome"),
        (FIRMWARE_TYPE_KEY, "normal"),
        (SERIAL_NUMBER_KEY, "crossystem_serial"),
        (RLZ_BRAND_CODE_KEY, "crossystem_brand"),
    ]);

    let machine_info_statistics = MACHINE_INFO_FORMAT
        .replace("{key}", SERIAL_NUMBER_KEY)
        .replace("{value}", "valid_serial")
        + &MACHINE_INFO_FORMAT
            .replace("{key}", RLZ_BRAND_CODE_KEY)
            .replace("{value}", "ABCD");

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_crossystem_tool(fake_crossystem)
        .set_machine_info(temp_dir.create_file(&machine_info_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(FIRMWARE_TYPE_KEY),
        Some("normal")
    );
    assert_eq!(
        provider.get_machine_statistic(HARDWARE_CLASS_KEY),
        Some("unknown")
    );
    assert_eq!(
        provider.get_machine_statistic(SERIAL_NUMBER_KEY),
        Some("valid_serial")
    );
    assert_eq!(
        provider.get_machine_statistic(RLZ_BRAND_CODE_KEY),
        Some("ABCD")
    );
    assert_eq!(provider.get_machine_statistic("fwid"), None);
}

// Tests that provider has special handling for the firmware write protect key
// loaded from crossystem tool.
#[test]
fn loads_firmware_write_protect_current_key_from_other_source_than_crossystem_tool() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    // Setup provider's sources.
    let fake_crossystem = generate_fake_crossystem_command(&[(
        FIRMWARE_WRITE_PROTECT_CURRENT_KEY,
        "crossystem_value",
    )]);

    let machine_info_statistics = MACHINE_INFO_FORMAT
        .replace("{key}", FIRMWARE_WRITE_PROTECT_CURRENT_KEY)
        .replace("{value}", "machine_info_value");

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_crossystem_tool(fake_crossystem)
        .set_machine_info(temp_dir.create_file(&machine_info_statistics))
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(
        provider.get_machine_statistic(FIRMWARE_WRITE_PROTECT_CURRENT_KEY),
        Some("machine_info_value")
    );
}

// Tests that provider has special handling for the firmware write protect key
// loaded from crossystem tool.
#[test]
fn loads_firmware_write_protect_current_key_from_crossystem_tool_if_no_other_source_has_it() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    // Setup provider's sources.
    let fake_crossystem = generate_fake_crossystem_command(&[(
        FIRMWARE_WRITE_PROTECT_CURRENT_KEY,
        "crossystem_value",
    )]);

    let machine_info_statistics = MACHINE_INFO_FORMAT
        .replace("{key}", "machine_info_completely_different_key")
        .replace("{value}", "machine_info_value");

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_crossystem_tool(fake_crossystem)
        .set_machine_info(temp_dir.create_file(&machine_info_statistics))
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(
        provider.get_machine_statistic(FIRMWARE_WRITE_PROTECT_CURRENT_KEY),
        Some("crossystem_value")
    );
}

// Tests that StatisticsProvider skips crossystem tool in non-ChromeOS test
// environment.
#[test]
fn does_not_load_statistics_from_crossystem_tool_if_not_running_chromeos() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(!is_running_on_chromeos());

    // Setup provider's sources.
    let fake_crossystem = generate_fake_crossystem_command(&[
        (DEV_SWITCH_BOOT_KEY, "1"),
        (FIRMWARE_TYPE_KEY, "normal"),
    ]);

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_crossystem_tool(fake_crossystem)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(provider.get_machine_statistic(DEV_SWITCH_BOOT_KEY), None);
    assert_eq!(provider.get_machine_statistic(FIRMWARE_TYPE_KEY), None);
}

// Test that the provider loads allowlisted statistics from machine info file
// if they have correct format, and ignores malformed or unknown keys.
#[test]
fn loads_statistics_from_machine_info_file() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    // Setup provider's sources.
    let machine_info_statistics = [
        MACHINE_INFO_FORMAT
            .replace("{key}", SERIAL_NUMBER_KEY)
            .replace("{value}", "machine_info_value_1"),
        MACHINE_INFO_FORMAT
            .replace("{key}", CUSTOMIZATION_ID_KEY)
            .replace("{value}", "machine_info_value_2"),
        "flex_id = machine_info_malformed_value_3\n".to_owned(),
        "flex_sys_vendor : \"machine_info_malformed_value_4\"\n".to_owned(),
        MACHINE_INFO_FORMAT
            .replace("{key}", RLZ_BRAND_CODE_KEY)
            .replace("{value}", "machine_info_value_5"),
        MACHINE_INFO_FORMAT
            .replace("{key}", "unrequested_key")
            .replace("{value}", "unrequested_value"),
    ]
    .concat();

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_machine_info(temp_dir.create_file(&machine_info_statistics))
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(
        provider.get_machine_statistic(SERIAL_NUMBER_KEY),
        Some("machine_info_value_1")
    );
    assert_eq!(
        provider.get_machine_statistic(CUSTOMIZATION_ID_KEY),
        Some("machine_info_value_2")
    );
    assert_eq!(provider.get_machine_statistic(FLEX_ID_KEY), None);
    assert_eq!(provider.get_machine_statistic(FLEX_SYS_VENDOR_KEY), None);
    assert_eq!(
        provider.get_machine_statistic(RLZ_BRAND_CODE_KEY),
        Some("machine_info_value_5")
    );
    assert_eq!(provider.get_machine_statistic("unrequested_key"), None);
}

// Tests that StatisticsProvider generates stub statistics file for machine info
// in in non-ChromeOS test environment.
#[test]
fn generates_stub_machine_info_file_if_not_running_chromeos() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(!is_running_on_chromeos());

    // Setup provider's sources.
    let machine_info_filepath = temp_dir.path().join("machine_info");
    assert!(!machine_info_filepath.exists());

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_machine_info(machine_info_filepath.clone())
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources.clone());
    load_statistics(&provider, false);

    // Check statistics.
    let initial_machine_id = provider.get_machine_id().map(str::to_owned);
    assert!(initial_machine_id
        .as_deref()
        .is_some_and(|id| !id.is_empty()));

    // Check stub file exists.
    assert!(machine_info_filepath.exists());

    // Check fresh provider.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Expect the same statistic as initial.
    assert_eq!(
        provider.get_machine_id().map(str::to_owned),
        initial_machine_id
    );
}

// Test that the provider loads statistics from VPD tool.
#[test]
fn loads_vpd_statistics() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    // Setup provider's sources.
    let fake_vpd_command = generate_fake_vpd_command(
        &[
            ("region", "nz"),
            ("ActivateDate", "2000-11"),
            ("unrequested_key", "unrequested_value"),
        ],
        0,
    );

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Check statistics.
    assert_eq!(provider.get_machine_statistic("region"), Some("nz"));
    assert_eq!(
        provider.get_machine_statistic("ActivateDate"),
        Some("2000-11")
    );
    assert_eq!(provider.get_machine_statistic("unrequested_key"), None);

    // Check VPD status.
    assert_eq!(provider.get_vpd_status(), VpdStatus::Valid);
}

// Test that the provider records correct status when all VPD contents are
// missing.
#[test]
fn records_error_if_vpd_file_is_missing() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    // Setup provider's sources.
    let fake_vpd_command = generate_fake_vpd_command(&[], VPD_BOTH_INVALID);

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Expect invalid VPD status because all VPD is missing.
    assert_eq!(provider.get_vpd_status(), VpdStatus::Invalid);
}

// Tests that StatisticsProvider generates stub statistics for VPD in a
// non-ChromeOS test environment.
#[test]
fn generates_stub_vpd_if_not_running_chromeos() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(!is_running_on_chromeos());

    let testing_sources = SourcesBuilder::new(&temp_dir).build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources.clone());
    load_statistics(&provider, false);

    // Check statistics.
    let initial_activate_date = provider
        .get_machine_statistic(ACTIVATE_DATE_KEY)
        .map(str::to_owned);
    assert!(initial_activate_date.is_some());

    // Expect invalid VPD status because we're not ChromeOS.
    assert_eq!(provider.get_vpd_status(), VpdStatus::Invalid);

    // Check fresh provider.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    // Expect the same statistic as initial.
    assert_eq!(
        provider
            .get_machine_statistic(ACTIVATE_DATE_KEY)
            .map(str::to_owned),
        initial_activate_date
    );

    // Still expect invalid VPD status.
    assert_eq!(provider.get_vpd_status(), VpdStatus::Invalid);
}

// Test that the provider returns correct VPD status with missing RO VPD.
#[test]
fn returns_invalid_ro_vpd_status() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    // Setup provider's sources.
    let fake_vpd_command =
        generate_fake_vpd_command(&[("ActivateDate", "2000-11")], VPD_RO_INVALID);

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    assert_eq!(provider.get_vpd_status(), VpdStatus::Unknown);
    load_statistics(&provider, false);

    // Check VPD status.
    assert_eq!(provider.get_vpd_status(), VpdStatus::RoInvalid);
}

// Test that the provider returns correct VPD status with missing RW VPD.
#[test]
fn returns_invalid_rw_vpd() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    // Setup provider's sources.
    let fake_vpd_command = generate_fake_vpd_command(&[("region", "nz")], VPD_RW_INVALID);

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .build();

    // Load statistics.
    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    assert_eq!(provider.get_vpd_status(), VpdStatus::Unknown);
    load_statistics(&provider, false);

    // Check VPD status.
    assert_eq!(provider.get_vpd_status(), VpdStatus::RwInvalid);
}

#[test]
fn loads_vpd_on_vpd_change() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let vpd_cache_filepath = temp_dir.create_file("");

    // Setup provider's sources without activate date.
    let fake_vpd_command = generate_fake_vpd_command(&[("region", "nz")], 0);
    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_vpd_cache_filepath(vpd_cache_filepath.clone())
        .build();

    // Load statistics.
    let mut provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(provider.get_machine_statistic("ActivateDate"), None);

    // Activate date recorded by VPD.
    provider.sources_mut().vpd_tool =
        generate_fake_vpd_command(&[("region", "nz"), ("ActivateDate", "2000-11")], 0);
    assert!(std::fs::write(&vpd_cache_filepath, "ActivateDate=\"2000-11\"\n").is_ok());

    // The watched file has changed, so the VPD is read again when it is asked
    // for.
    assert_eq!(
        provider.get_machine_statistic("ActivateDate"),
        Some("2000-11")
    );
}

// Test that the provider loads correct statistics OEM file if they
// have correct format.
#[test]
fn loads_oem_manifest() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let oem_manifest_statistics = r#"{
    "device_requisition": "device_requisition_value",
    "not_oem_statistic_key": "not_oem_statistic_value",
    "enterprise_managed": true,
    "can_exit_enrollment": true,
    "keyboard_driven_oobe": true,
    "not_oem_flag_key": true
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_oem_manifest(temp_dir.create_file(oem_manifest_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources.clone());
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(OEM_DEVICE_REQUISITION_KEY),
        None
    );
    assert_eq!(
        provider.get_machine_statistic("not_oem_statistic_key"),
        None
    );
    for oem_flag in [
        OEM_IS_ENTERPRISE_MANAGED_KEY,
        OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY,
        OEM_KEYBOARD_DRIVEN_OOBE_KEY,
    ] {
        assert_eq!(provider.get_machine_flag(oem_flag), FlagValue::Unset);
    }
    assert_eq!(
        provider.get_machine_flag("not_oem_flag_key"),
        FlagValue::Unset
    );

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, true);

    assert_eq!(
        provider.get_machine_statistic(OEM_DEVICE_REQUISITION_KEY),
        Some("device_requisition_value")
    );
    assert_eq!(
        provider.get_machine_statistic("not_oem_statistic_key"),
        None
    );
    for oem_flag in [
        OEM_IS_ENTERPRISE_MANAGED_KEY,
        OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY,
        OEM_KEYBOARD_DRIVEN_OOBE_KEY,
    ] {
        assert_eq!(provider.get_machine_flag(oem_flag), FlagValue::True);
    }
    assert_eq!(
        provider.get_machine_flag("not_oem_flag_key"),
        FlagValue::Unset
    );
}

#[test]
fn loads_oem_manifest_from_command_line() {
    let _chromeos = ScopedChromeOs::new(true);
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let oem_manifest_statistics = r#"{
    "device_requisition": "device_requisition_value",
    "not_oem_statistic_key": "not_oem_statistic_value",
    "enterprise_managed": true,
    "can_exit_enrollment": true,
    "keyboard_driven_oobe": true,
    "not_oem_flag_key": true
  }"#;
    let oem_manifest_command_line_statistics = r#"{
    "device_requisition": "device_requisition_command_line_value",
    "not_oem_statistic_key": "not_oem_statistic_value",
    "enterprise_managed": false,
    "can_exit_enrollment": false,
    "keyboard_driven_oobe": false,
    "not_oem_flag_key": true
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_oem_manifest(temp_dir.create_file(oem_manifest_statistics))
        .build();

    let oem_manifest_filepath_for_commandline =
        temp_dir.create_file(oem_manifest_command_line_statistics);
    let mut command_line = CommandLine::from_argv(["statistics_provider_impl_test"]);
    command_line.append_switch(
        ash_constants_s1::ash_switches::APP_OEM_MANIFEST_FILE,
        &oem_manifest_filepath_for_commandline.to_string_lossy(),
    );
    let _command_line = ScopedCommandLine::new(command_line);

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, true);

    assert_eq!(
        provider.get_machine_statistic(OEM_DEVICE_REQUISITION_KEY),
        Some("device_requisition_command_line_value")
    );
    assert_eq!(
        provider.get_machine_statistic("not_oem_statistic_key"),
        None
    );
    for oem_flag in [
        OEM_IS_ENTERPRISE_MANAGED_KEY,
        OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY,
        OEM_KEYBOARD_DRIVEN_OOBE_KEY,
    ] {
        assert_eq!(provider.get_machine_flag(oem_flag), FlagValue::False);
    }
    assert_eq!(
        provider.get_machine_flag("not_oem_flag_key"),
        FlagValue::Unset
    );
}

#[test]
fn does_not_load_oem_manifest_if_not_running_chromeos() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(!is_running_on_chromeos());

    let oem_manifest_statistics = r#"{
    "device_requisition": "device_requisition_value",
    "enterprise_managed": true,
    "can_exit_enrollment": true,
    "keyboard_driven_oobe": true,
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_oem_manifest(temp_dir.create_file(oem_manifest_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, true);

    assert_eq!(
        provider.get_machine_statistic(OEM_DEVICE_REQUISITION_KEY),
        None
    );
    for oem_flag in [
        OEM_IS_ENTERPRISE_MANAGED_KEY,
        OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY,
        OEM_KEYBOARD_DRIVEN_OOBE_KEY,
    ] {
        assert_eq!(provider.get_machine_flag(oem_flag), FlagValue::Unset);
    }
}

#[test]
fn loads_regions_file() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_vpd_command = generate_fake_vpd_command(&[(REGION_KEY, "region_value")], 0);

    let regions_statistics = REGIONS_STATISTICS_FOR_REGION_VALUE;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_cros_regions(temp_dir.create_file(regions_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(REGION_KEY),
        Some("region_value")
    );
    assert_eq!(
        provider.get_machine_statistic(INITIAL_LOCALE_KEY),
        Some("locale_1,locale_2,locale_3")
    );
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_LAYOUT_KEY),
        Some("layout_1,layout_2,layout_3")
    );
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_MECHANICAL_LAYOUT_KEY),
        Some("mechanical_layout")
    );
    assert_eq!(
        provider.get_machine_statistic(INITIAL_TIMEZONE_KEY),
        Some("timezone_1")
    );
    assert_eq!(provider.get_machine_statistic("non_region_key"), None);
}

#[test]
fn sets_region_from_command_line() {
    let _chromeos = ScopedChromeOs::new(true);
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_vpd_command = generate_fake_vpd_command(
        &[
            (REGION_KEY, "region_value"),
            (INITIAL_LOCALE_KEY, "vpd_locale"),
            (KEYBOARD_LAYOUT_KEY, "vpd_layout"),
            (INITIAL_TIMEZONE_KEY, "vpd_timezone"),
            (SERIAL_NUMBER_KEY, "vpd_serial_number"),
        ],
        0,
    );

    let regions_statistics = r#"{
    "region_switch": {
      "locales": ["locale_1", "locale_2", "locale_3"],
      "keyboards": ["layout_1", "layout_2", "layout_3"],
      "keyboard_mechanical_layout": "mechanical_layout",
      "time_zones": ["timezone_1", "timezone_2", "timezone_3"],
      "non_region_key": "non_region_value"
    }
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_cros_regions(temp_dir.create_file(regions_statistics))
        .build();

    let mut command_line = CommandLine::from_argv(["statistics_provider_impl_test"]);
    command_line.append_switch(ash_constants_s1::ash_switches::CROS_REGION, "region_switch");
    let _command_line = ScopedCommandLine::new(command_line);

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(REGION_KEY),
        Some("region_switch")
    );
    assert_eq!(
        provider.get_machine_statistic(INITIAL_LOCALE_KEY),
        Some("locale_1,locale_2,locale_3")
    );
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_LAYOUT_KEY),
        Some("layout_1,layout_2,layout_3")
    );
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_MECHANICAL_LAYOUT_KEY),
        Some("mechanical_layout")
    );
    assert_eq!(
        provider.get_machine_statistic(INITIAL_TIMEZONE_KEY),
        Some("timezone_1")
    );
    assert_eq!(
        provider.get_machine_statistic(SERIAL_NUMBER_KEY),
        Some("vpd_serial_number")
    );
    assert_eq!(provider.get_machine_statistic("non_region_key"), None);
}

#[test]
fn does_not_load_regions_file_when_file_is_missing() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_vpd_command = generate_fake_vpd_command(&[(REGION_KEY, "region_value")], 0);

    let non_existing_regions_filepath = temp_dir.path().join("vpd_does_not_exist");
    assert!(!non_existing_regions_filepath.exists());

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_cros_regions(non_existing_regions_filepath)
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(REGION_KEY),
        Some("region_value")
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_LOCALE_KEY), None);
    assert_eq!(provider.get_machine_statistic(KEYBOARD_LAYOUT_KEY), None);
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_MECHANICAL_LAYOUT_KEY),
        None
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_TIMEZONE_KEY), None);
}

#[test]
fn does_not_load_regions_file_when_file_is_malformed() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_vpd_command = generate_fake_vpd_command(&[(REGION_KEY, "region_value")], 0);

    let regions_statistics = r#"{
    "region_value": ["list", "is", "not", "a" "dictionary"]
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_cros_regions(temp_dir.create_file(regions_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(REGION_KEY),
        Some("region_value")
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_LOCALE_KEY), None);
    assert_eq!(provider.get_machine_statistic(KEYBOARD_LAYOUT_KEY), None);
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_MECHANICAL_LAYOUT_KEY),
        None
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_TIMEZONE_KEY), None);
}

#[test]
fn does_not_load_regions_file_when_region_key_is_missing() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let fake_vpd_command = generate_fake_vpd_command(&[(REGION_KEY, "region_value")], 0);

    let regions_statistics = r#"{
    "different_region_value": {
      "locales": ["locale_1", "locale_2", "locale_3"],
      "keyboards": ["layout_1", "layout_2", "layout_3"],
      "keyboard_mechanical_layout": "mechanical_layout",
      "time_zones": ["timezone_1", "timezone_2", "timezone_3"],
      "non_region_key": "non_region_value"
    }
  }"#;

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_vpd_tool(fake_vpd_command)
        .set_cros_regions(temp_dir.create_file(regions_statistics))
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_machine_statistic(REGION_KEY),
        Some("region_value")
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_LOCALE_KEY), None);
    assert_eq!(provider.get_machine_statistic(KEYBOARD_LAYOUT_KEY), None);
    assert_eq!(
        provider.get_machine_statistic(KEYBOARD_MECHANICAL_LAYOUT_KEY),
        None
    );
    assert_eq!(provider.get_machine_statistic(INITIAL_TIMEZONE_KEY), None);
}

#[test]
fn loads_updated_hardware_class_on_updated_hardware_class_change() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(is_running_on_chromeos());

    let updated_hw_class_filepath = temp_dir.create_file("");
    let updated_hw_class_content_path = temp_dir.create_file("RUNTIME HWID");
    let content_path = updated_hw_class_content_path.to_string_lossy().into_owned();

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_runtime_hwid_tool(ToolCommand::new(&[CAT_CMD, content_path.as_str()]))
        .set_updated_hw_class_filepath(updated_hw_class_filepath.clone())
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(
        provider.get_updated_hardware_class().as_deref(),
        Some("RUNTIME HWID")
    );

    assert!(std::fs::write(&updated_hw_class_content_path, "NEW RUNTIME HWID").is_ok());
    assert!(std::fs::write(&updated_hw_class_filepath, "New file content").is_ok());

    assert_eq!(
        provider.get_updated_hardware_class().as_deref(),
        Some("NEW RUNTIME HWID")
    );
}

#[test]
fn does_not_load_updated_hardware_class_if_not_running_chromeos() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();
    assert!(!is_running_on_chromeos());

    let updated_hw_class_filepath = temp_dir.create_file("");
    let updated_hw_class_content_path = temp_dir.create_file("RUNTIME HWID");
    let content_path = updated_hw_class_content_path.to_string_lossy().into_owned();

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_runtime_hwid_tool(ToolCommand::new(&[CAT_CMD, content_path.as_str()]))
        .set_updated_hw_class_filepath(updated_hw_class_filepath)
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);

    assert_eq!(provider.get_updated_hardware_class(), None);
}

// The C++ watcher runs the tool on every event of the file, also when the file
// is removed. The class is then the output of the tool again.
#[test]
fn reruns_updated_hardware_class_tool_when_its_file_is_removed() {
    let _chromeos = ScopedChromeOs::new(true);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    let updated_hw_class_filepath = temp_dir.create_file("");
    let updated_hw_class_content_path = temp_dir.create_file("RUNTIME HWID");
    let content_path = updated_hw_class_content_path.to_string_lossy().into_owned();

    let testing_sources = SourcesBuilder::new(&temp_dir)
        .set_runtime_hwid_tool(ToolCommand::new(&[CAT_CMD, content_path.as_str()]))
        .set_updated_hw_class_filepath(updated_hw_class_filepath.clone())
        .build();

    let provider = StatisticsProviderImpl::create_provider_for_testing(testing_sources);
    load_statistics(&provider, false);
    assert_eq!(
        provider.get_updated_hardware_class().as_deref(),
        Some("RUNTIME HWID")
    );

    assert!(std::fs::write(&updated_hw_class_content_path, "AFTER REMOVAL").is_ok());
    assert!(std::fs::remove_file(&updated_hw_class_filepath).is_ok());

    assert_eq!(
        provider.get_updated_hardware_class().as_deref(),
        Some("AFTER REMOVAL")
    );
}

#[test]
fn loading_state_is_finished_after_the_load() {
    let _chromeos = ScopedChromeOs::new(false);
    let _command_line = ScopedCommandLine::empty();
    let temp_dir = TempDir::new();

    let provider =
        StatisticsProviderImpl::create_provider_for_testing(SourcesBuilder::new(&temp_dir).build());
    assert_eq!(provider.get_loading_state(), LoadingState::NotStarted);
    load_statistics(&provider, false);
    assert_eq!(provider.get_loading_state(), LoadingState::Finished);
}
