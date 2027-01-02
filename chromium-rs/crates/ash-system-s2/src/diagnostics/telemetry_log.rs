// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/telemetry_log.{h,cc}`.
//!
//! The snapshot time is formatted with [`TimeFormatter`].

use std::rc::Rc;

use chromium_base::time::Clock;

use super::system_data_mojom::{
    BatteryChargeStatus, BatteryHealth, BatteryState, CpuUsage, ExternalPowerSource, MemoryUsage,
    SystemInfo,
};
use super::time_format::{get_current_date_time_with_time_zone_as_string, TimeFormatter};

const NEWLINE: &str = "\n";
const SYSTEM_INFO_SECTION_NAME: &str = "--- System Info ---";
const SYSTEM_INFO_CURRENT_TIME_TITLE: &str = "Snapshot Time: ";
const SYSTEM_INFO_BOARD_NAME_TITLE: &str = "Board Name: ";
const SYSTEM_INFO_MARKETING_NAME_TITLE: &str = "Marketing Name: ";
const SYSTEM_INFO_CPU_MODEL_NAME_TITLE: &str = "CpuModel Name: ";
const SYSTEM_INFO_TOTAL_MEMORY_TITLE: &str = "Total Memory (kib): ";
const SYSTEM_INFO_CPU_THREAD_COUNT_TITLE: &str = "Thread Count:  ";
const SYSTEM_INFO_CPU_MAX_CLOCK_SPEED_TITLE: &str = "Cpu Max Clock Speed (kHz):  ";
const SYSTEM_INFO_MILESTONE_VERSION_TITLE: &str = "Version: ";
const SYSTEM_INFO_HAS_BATTERY_TITLE: &str = "Has Battery: ";
const BATTERY_CHARGE_STATUS_SECTION_NAME: &str = "--- Battery Charge Status ---";
const BATTERY_CHARGE_STATUS_BATTERY_STATE_TITLE: &str = "Battery State: ";
const BATTERY_CHARGE_STATUS_POWER_SOURCE_TITLE: &str = "Power Source: ";
const BATTERY_CHARGE_STATUS_POWER_TIME_TITLE: &str = "Power Time: ";
const BATTERY_CHARGE_STATUS_CURRENT_NOW_TITLE: &str = "Current Now (mA): ";
const BATTERY_CHARGE_STATUS_CHARGE_NOW_TITLE: &str = "Chage Now (mAh): ";
const BATTERY_HEALTH_SECTION_NAME: &str = "--- Battery Health ---";
const BATTERY_HEALTH_CHARGE_FULL_NOW_TITLE: &str = "Charge Full Now (mAh): ";
const BATTERY_HEALTH_CHARGE_FULL_DESIGN_TITLE: &str = "Charge Full Design (mAh): ";
const BATTERY_HEALTH_CYCLE_COUNT_TITLE: &str = "Cycle Count: ";
const BATTERY_HEALTH_WEAR_PERCENTAGE_TITLE: &str = "Wear Percentage: ";
const MEMORY_USAGE_SECTION_NAME: &str = "--- Memory Usage ---";
const MEMORY_USAGE_TOTAL_MEMORY_TITLE: &str = "Total Memory (kib): ";
const MEMORY_USAGE_AVAILABLE_MEMORY_TITLE: &str = "Available Memory (kib): ";
const MEMORY_USAGE_FREE_MEMORY_TITLE: &str = "Free Memory (kib): ";
const CPU_USAGE_SECTION_NAME: &str = "--- Cpu Usage ---";
const CPU_USAGE_USER_TITLE: &str = "Usage User (%): ";
const CPU_USAGE_SYSTEM_TITLE: &str = "Usage System (%): ";
const CPU_USAGE_FREE_TITLE: &str = "Usage Free (%): ";
const CPU_USAGE_AVG_TEMP_TITLE: &str = "Avg Temp (C): ";
const CPU_USAGE_SCALING_FREQUENCY_TITLE: &str = "Current scaled frequency (kHz): ";

/// The name of a mojom enumerator as the C++ `operator<<` prints it.
fn battery_state_name(state: BatteryState) -> &'static str {
    match state {
        BatteryState::Charging => "kCharging",
        BatteryState::Discharging => "kDischarging",
        BatteryState::Full => "kFull",
    }
}

fn external_power_source_name(source: ExternalPowerSource) -> &'static str {
    match source {
        ExternalPowerSource::Ac => "kAc",
        ExternalPowerSource::Usb => "kUsb",
        ExternalPowerSource::Disconnected => "kDisconnected",
    }
}

/// Keeps the latest snapshot of each kind of telemetry, and writes them as text.
pub struct TelemetryLog {
    clock: Rc<dyn Clock>,
    formatter: Rc<dyn TimeFormatter>,
    latest_system_info: Option<SystemInfo>,
    latest_battery_charge_status: Option<BatteryChargeStatus>,
    latest_battery_health: Option<BatteryHealth>,
    latest_memory_usage: Option<MemoryUsage>,
    latest_cpu_usage: Option<CpuUsage>,
}

impl TelemetryLog {
    pub fn new(clock: Rc<dyn Clock>, formatter: Rc<dyn TimeFormatter>) -> Self {
        Self {
            clock,
            formatter,
            latest_system_info: None,
            latest_battery_charge_status: None,
            latest_battery_health: None,
            latest_memory_usage: None,
            latest_cpu_usage: None,
        }
    }

    pub fn update_system_info(&mut self, latest_system_info: Option<SystemInfo>) {
        self.latest_system_info = latest_system_info;
    }

    pub fn update_battery_charge_status(
        &mut self,
        latest_battery_charge_status: Option<BatteryChargeStatus>,
    ) {
        self.latest_battery_charge_status = latest_battery_charge_status;
    }

    pub fn update_battery_health(&mut self, latest_battery_health: Option<BatteryHealth>) {
        self.latest_battery_health = latest_battery_health;
    }

    pub fn update_memory_usage(&mut self, latest_memory_usage: Option<MemoryUsage>) {
        self.latest_memory_usage = latest_memory_usage;
    }

    pub fn update_cpu_usage(&mut self, latest_cpu_usage: Option<CpuUsage>) {
        self.latest_cpu_usage = latest_cpu_usage;
    }

    /// Returns the telemetry log as a string. Sections that have never been
    /// updated are left out.
    pub fn get_contents(&self) -> String {
        let mut output = String::new();
        if let Some(info) = &self.latest_system_info {
            output.push_str(&format!(
                "{SYSTEM_INFO_SECTION_NAME}{NEWLINE}{SYSTEM_INFO_CURRENT_TIME_TITLE}{}{NEWLINE}\
                 {SYSTEM_INFO_BOARD_NAME_TITLE}{}{NEWLINE}{SYSTEM_INFO_MARKETING_NAME_TITLE}{}{NEWLINE}\
                 {SYSTEM_INFO_CPU_MODEL_NAME_TITLE}{}{NEWLINE}{SYSTEM_INFO_TOTAL_MEMORY_TITLE}{}{NEWLINE}\
                 {SYSTEM_INFO_CPU_THREAD_COUNT_TITLE}{}{NEWLINE}\
                 {SYSTEM_INFO_CPU_MAX_CLOCK_SPEED_TITLE}{}{NEWLINE}\
                 {SYSTEM_INFO_MILESTONE_VERSION_TITLE}{}{NEWLINE}{SYSTEM_INFO_HAS_BATTERY_TITLE}{}{NEWLINE}{NEWLINE}",
                get_current_date_time_with_time_zone_as_string(self.clock.as_ref(), self.formatter.as_ref()),
                info.board_name,
                info.marketing_name,
                info.cpu_model_name,
                info.total_memory_kib,
                info.cpu_threads_count,
                info.cpu_max_clock_speed_khz,
                info.version_info.full_version_string,
                if info.device_capabilities.has_battery { "true" } else { "false" },
            ));
        }
        if let Some(status) = &self.latest_battery_charge_status {
            output.push_str(&format!(
                "{BATTERY_CHARGE_STATUS_SECTION_NAME}{NEWLINE}\
                 {BATTERY_CHARGE_STATUS_BATTERY_STATE_TITLE}{}{NEWLINE}\
                 {BATTERY_CHARGE_STATUS_POWER_SOURCE_TITLE}{}{NEWLINE}\
                 {BATTERY_CHARGE_STATUS_POWER_TIME_TITLE}{}{NEWLINE}\
                 {BATTERY_CHARGE_STATUS_CURRENT_NOW_TITLE}{}{NEWLINE}\
                 {BATTERY_CHARGE_STATUS_CHARGE_NOW_TITLE}{}{NEWLINE}{NEWLINE}",
                battery_state_name(status.battery_state),
                external_power_source_name(status.power_adapter_status),
                status.power_time,
                status.current_now_milliamps,
                status.charge_now_milliamp_hours,
            ));
        }
        if let Some(health) = &self.latest_battery_health {
            output.push_str(&format!(
                "{BATTERY_HEALTH_SECTION_NAME}{NEWLINE}\
                 {BATTERY_HEALTH_CHARGE_FULL_NOW_TITLE}{}{NEWLINE}\
                 {BATTERY_HEALTH_CHARGE_FULL_DESIGN_TITLE}{}{NEWLINE}\
                 {BATTERY_HEALTH_CYCLE_COUNT_TITLE}{}{NEWLINE}\
                 {BATTERY_HEALTH_WEAR_PERCENTAGE_TITLE}{}{NEWLINE}{NEWLINE}",
                health.charge_full_now_milliamp_hours,
                health.charge_full_design_milliamp_hours,
                health.cycle_count,
                health.battery_wear_percentage,
            ));
        }
        if let Some(memory) = &self.latest_memory_usage {
            output.push_str(&format!(
                "{MEMORY_USAGE_SECTION_NAME}{NEWLINE}{MEMORY_USAGE_TOTAL_MEMORY_TITLE}{}{NEWLINE}\
                 {MEMORY_USAGE_AVAILABLE_MEMORY_TITLE}{}{NEWLINE}\
                 {MEMORY_USAGE_FREE_MEMORY_TITLE}{}{NEWLINE}{NEWLINE}",
                memory.total_memory_kib, memory.available_memory_kib, memory.free_memory_kib,
            ));
        }
        if let Some(cpu) = &self.latest_cpu_usage {
            output.push_str(&format!(
                "{CPU_USAGE_SECTION_NAME}{NEWLINE}{CPU_USAGE_USER_TITLE}{}{NEWLINE}\
                 {CPU_USAGE_SYSTEM_TITLE}{}{NEWLINE}{CPU_USAGE_FREE_TITLE}{}{NEWLINE}\
                 {CPU_USAGE_AVG_TEMP_TITLE}{}{NEWLINE}\
                 {CPU_USAGE_SCALING_FREQUENCY_TITLE}{}{NEWLINE}{NEWLINE}",
                cpu.percent_usage_user,
                cpu.percent_usage_system,
                cpu.percent_usage_free,
                cpu.average_cpu_temp_celsius,
                cpu.scaling_current_frequency_khz,
            ));
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TestClock;

    use super::*;
    use crate::diagnostics::log_test_helpers::{get_log_lines, FixedTimeFormatter};
    use crate::diagnostics::system_data_mojom::{DeviceCapabilities, VersionInfo};

    fn create_system_info() -> SystemInfo {
        SystemInfo {
            board_name: "board_name".to_string(),
            marketing_name: "marketing_name".to_string(),
            cpu_model_name: "cpu_model".to_string(),
            total_memory_kib: 1234,
            cpu_threads_count: 5678,
            cpu_max_clock_speed_khz: 91011,
            version_info: VersionInfo {
                milestone_version: "M99".to_string(),
                full_version_string: "M99.1234.5.6".to_string(),
            },
            device_capabilities: DeviceCapabilities { has_battery: true },
        }
    }

    fn new_log() -> TelemetryLog {
        TelemetryLog::new(Rc::new(TestClock::default()), Rc::new(FixedTimeFormatter))
    }

    #[test]
    fn detailed_log_contents() {
        let mut log = new_log();
        log.update_system_info(Some(create_system_info()));
        let log_lines = get_log_lines(&log.get_contents());
        // One title line and 9 content lines.
        assert_eq!(log_lines.len(), 10);
        assert!(log_lines[1].starts_with("Snapshot Time: "));
        assert!(log_lines[1].len() > "Snapshot Time: ".len());
        assert_eq!(log_lines[2], "Board Name: board_name");
        assert_eq!(log_lines[3], "Marketing Name: marketing_name");
        assert_eq!(log_lines[4], "CpuModel Name: cpu_model");
        assert_eq!(log_lines[5], "Total Memory (kib): 1234");
        assert_eq!(log_lines[6], "Thread Count:  5678");
        assert_eq!(log_lines[7], "Cpu Max Clock Speed (kHz):  91011");
        assert_eq!(log_lines[8], "Version: M99.1234.5.6");
        assert_eq!(log_lines[9], "Has Battery: true");
    }

    #[test]
    fn change_contents() {
        let mut log = new_log();
        let mut info = create_system_info();
        log.update_system_info(Some(info.clone()));
        info.board_name = "new board_name".to_string();
        log.update_system_info(Some(info));
        let log_lines = get_log_lines(&log.get_contents());
        assert_eq!(log_lines[2], "Board Name: new board_name");
    }

    #[test]
    fn cpu_usage_uint8() {
        let mut log = new_log();
        log.update_system_info(Some(create_system_info()));
        log.update_cpu_usage(Some(CpuUsage {
            percent_usage_user: 10,
            percent_usage_system: 20,
            percent_usage_free: 80,
            average_cpu_temp_celsius: 31,
            scaling_current_frequency_khz: 500,
        }));
        let log_lines = get_log_lines(&log.get_contents());
        assert_eq!(log_lines[11], "Usage User (%): 10");
        assert_eq!(log_lines[12], "Usage System (%): 20");
        assert_eq!(log_lines[13], "Usage Free (%): 80");
    }

    #[test]
    fn battery_and_memory_sections() {
        let mut log = new_log();
        log.update_battery_charge_status(Some(BatteryChargeStatus {
            power_time: "2 hours".to_string(),
            current_now_milliamps: -120,
            charge_now_milliamp_hours: 3000,
            battery_state: BatteryState::Discharging,
            power_adapter_status: ExternalPowerSource::Disconnected,
        }));
        log.update_battery_health(Some(BatteryHealth {
            charge_full_now_milliamp_hours: 4000,
            charge_full_design_milliamp_hours: 4100,
            cycle_count: 42,
            battery_wear_percentage: 3,
        }));
        log.update_memory_usage(Some(MemoryUsage {
            total_memory_kib: 8,
            available_memory_kib: 6,
            free_memory_kib: 4,
        }));
        let log_lines = get_log_lines(&log.get_contents());
        assert_eq!(
            log_lines,
            [
                "--- Battery Charge Status ---",
                "Battery State: kDischarging",
                "Power Source: kDisconnected",
                "Power Time: 2 hours",
                "Current Now (mA): -120",
                "Chage Now (mAh): 3000",
                "--- Battery Health ---",
                "Charge Full Now (mAh): 4000",
                "Charge Full Design (mAh): 4100",
                "Cycle Count: 42",
                "Wear Percentage: 3",
                "--- Memory Usage ---",
                "Total Memory (kib): 8",
                "Available Memory (kib): 6",
                "Free Memory (kib): 4",
            ]
        );
    }
}
