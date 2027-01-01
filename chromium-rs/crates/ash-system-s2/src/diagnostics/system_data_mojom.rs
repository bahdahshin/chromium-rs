// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `ash/webui/diagnostics_ui/mojom/system_data_provider.mojom`
//! that the telemetry log reads. No crate ports that mojom, so these are plain
//! Rust types with the same fields.

/// `mojom::DeviceCapabilities`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub has_battery: bool,
}

/// `mojom::VersionInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionInfo {
    pub milestone_version: String,
    pub full_version_string: String,
}

/// `mojom::SystemInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub board_name: String,
    pub marketing_name: String,
    pub cpu_model_name: String,
    pub total_memory_kib: u32,
    pub cpu_threads_count: u16,
    pub cpu_max_clock_speed_khz: u32,
    pub version_info: VersionInfo,
    pub device_capabilities: DeviceCapabilities,
}

/// `mojom::BatteryState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryState {
    Charging,
    Discharging,
    Full,
}

/// `mojom::ExternalPowerSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalPowerSource {
    Ac,
    Usb,
    Disconnected,
}

/// `mojom::BatteryChargeStatus`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryChargeStatus {
    /// A localized time duration. Empty if the time is unreliable.
    pub power_time: String,
    pub current_now_milliamps: i32,
    pub charge_now_milliamp_hours: u32,
    pub battery_state: BatteryState,
    pub power_adapter_status: ExternalPowerSource,
}

/// `mojom::BatteryHealth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatteryHealth {
    pub charge_full_now_milliamp_hours: i32,
    pub charge_full_design_milliamp_hours: i32,
    pub cycle_count: i32,
    pub battery_wear_percentage: i8,
}

/// `mojom::MemoryUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryUsage {
    pub total_memory_kib: u32,
    pub available_memory_kib: u32,
    pub free_memory_kib: u32,
}

/// `mojom::CpuUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuUsage {
    pub percent_usage_user: u8,
    pub percent_usage_system: u8,
    pub percent_usage_free: u8,
    pub average_cpu_temp_celsius: u16,
    pub scaling_current_frequency_khz: u32,
}
