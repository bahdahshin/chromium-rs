// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/statistics_provider.h` and `.cc`.
//!
//! The C++ class `StatisticsProvider` is abstract, so it becomes the trait
//! [`StatisticsProvider`]. The constants of the header are copied from it by
//! script, with the same values.
//!
//! The C++ `GetInstance` returns the test provider when one is set, and
//! otherwise the singleton `StatisticsProviderSingleton`, which is a
//! `StatisticsProviderImpl` from `statistics_provider_impl.h`. That
//! implementation is not in this slice, so [`get_instance`] takes the default
//! provider as an argument. The test provider is per thread, as the tests run
//! on several threads.

use std::cell::Cell;

/// `StatisticsProvider::VpdStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VpdStatus {
    Unknown = 0,
    Valid = 1,
    RoInvalid = 2,
    RwInvalid = 3,
    Invalid = 4,
}

/// `StatisticsProvider::FlagValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagValue {
    Unset,
    True,
    False,
}

/// `StatisticsProvider::LoadingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadingState {
    NotStarted,
    Started,
    Finished,
}

/// `StatisticsProvider::FlagValueToBool`.
pub fn flag_value_to_bool(value: FlagValue, default_value: bool) -> bool {
    match value {
        FlagValue::Unset => default_value,
        FlagValue::True => true,
        FlagValue::False => false,
    }
}

/// The keys that [`StatisticsProvider::get_machine_id`] tries, in order. This is
/// `kMachineInfoSerialNumberKeys` in the `.cc` file.
const MACHINE_INFO_SERIAL_NUMBER_KEYS: [&str; 3] = [
    SERIAL_NUMBER_KEY,        // VPD v2+ devices (Samsung: caroline and later)
    FLEX_ID_KEY,              // Used by Reven devices
    LEGACY_SERIAL_NUMBER_KEY, // Samsung legacy
];

/// `ash::system::StatisticsProvider`. The non-const C++ methods take `&self`,
/// so an implementation keeps its state in cells.
pub trait StatisticsProvider {
    /// `StartLoadingMachineStatistics`.
    fn start_loading_machine_statistics(&self, load_oem_manifest: bool);

    /// `ScheduleOnMachineStatisticsLoaded`.
    fn schedule_on_machine_statistics_loaded(&self, callback: Box<dyn FnOnce()>);

    /// `GetMachineStatistic`.
    fn get_machine_statistic(&self, name: &str) -> Option<&str>;

    /// `GetMachineFlag`.
    fn get_machine_flag(&self, name: &str) -> FlagValue;

    /// `Shutdown`.
    fn shutdown(&self);

    /// `IsRunningOnVm`.
    fn is_running_on_vm(&self) -> bool;

    /// `IsCrosDebugMode`.
    fn is_cros_debug_mode(&self) -> bool;

    /// `GetVpdStatus`.
    fn get_vpd_status(&self) -> VpdStatus;

    /// `GetLoadingState`.
    fn get_loading_state(&self) -> LoadingState;

    /// `GetUpdatedHardwareClass`.
    fn get_updated_hardware_class(&self) -> Option<String>;

    /// `GetMachineID`: the first non-empty serial number among the keys of
    /// [`MACHINE_INFO_SERIAL_NUMBER_KEYS`].
    fn get_machine_id(&self) -> Option<&str> {
        for key in MACHINE_INFO_SERIAL_NUMBER_KEYS {
            if let Some(machine_id) = self.get_machine_statistic(key) {
                if !machine_id.is_empty() {
                    return Some(machine_id);
                }
            }
        }
        None
    }
}

thread_local! {
    /// `g_test_statistics_provider`. Per thread, so tests do not see each other.
    static TEST_PROVIDER: Cell<Option<&'static dyn StatisticsProvider>> = const { Cell::new(None) };
}

/// `StatisticsProvider::GetInstance`: the test provider when one is set on this
/// thread, otherwise `default_provider`.
pub fn get_instance(
    default_provider: &'static dyn StatisticsProvider,
) -> &'static dyn StatisticsProvider {
    TEST_PROVIDER.with(|test_provider| test_provider.get().unwrap_or(default_provider))
}

/// `StatisticsProvider::SetTestProvider`. `None` clears the test provider.
pub fn set_test_provider(test_provider: Option<&'static dyn StatisticsProvider>) {
    TEST_PROVIDER.with(|cell| cell.set(test_provider));
}

// Constants of `statistics_provider.h`, copied by script from the header.
/// `ash::system::kActivateDateKey`.
pub const ACTIVATE_DATE_KEY: &str = "ActivateDate";
/// `ash::system::kBlockDevModeKey`.
pub const BLOCK_DEV_MODE_KEY: &str = "block_devmode";
/// `ash::system::kCheckEnrollmentKey`.
pub const CHECK_ENROLLMENT_KEY: &str = "check_enrollment";
/// `ash::system::kShouldSendRlzPingKey`.
pub const SHOULD_SEND_RLZ_PING_KEY: &str = "should_send_rlz_ping";
/// `ash::system::kShouldSendRlzPingValueFalse`.
pub const SHOULD_SEND_RLZ_PING_VALUE_FALSE: &str = "0";
/// `ash::system::kShouldSendRlzPingValueTrue`.
pub const SHOULD_SEND_RLZ_PING_VALUE_TRUE: &str = "1";
/// `ash::system::kRlzEmbargoEndDateKey`.
pub const RLZ_EMBARGO_END_DATE_KEY: &str = "rlz_embargo_end_date";
/// `ash::system::kCustomizationIdKey`.
pub const CUSTOMIZATION_ID_KEY: &str = "customization_id";
/// `ash::system::kDevSwitchBootKey`.
pub const DEV_SWITCH_BOOT_KEY: &str = "devsw_boot";
/// `ash::system::kDevSwitchBootValueDev`.
pub const DEV_SWITCH_BOOT_VALUE_DEV: &str = "1";
/// `ash::system::kDevSwitchBootValueVerified`.
pub const DEV_SWITCH_BOOT_VALUE_VERIFIED: &str = "0";
/// `ash::system::kDockMacAddressKey`.
pub const DOCK_MAC_ADDRESS_KEY: &str = "dock_mac";
/// `ash::system::kEthernetMacAddressKey`.
pub const ETHERNET_MAC_ADDRESS_KEY: &str = "ethernet_mac0";
/// `ash::system::kFirmwareWriteProtectCurrentKey`.
pub const FIRMWARE_WRITE_PROTECT_CURRENT_KEY: &str = "wpsw_cur";
/// `ash::system::kFirmwareWriteProtectCurrentValueOn`.
pub const FIRMWARE_WRITE_PROTECT_CURRENT_VALUE_ON: &str = "1";
/// `ash::system::kFirmwareWriteProtectCurrentValueOff`.
pub const FIRMWARE_WRITE_PROTECT_CURRENT_VALUE_OFF: &str = "0";
/// `ash::system::kFirmwareTypeKey`.
pub const FIRMWARE_TYPE_KEY: &str = "mainfw_type";
/// `ash::system::kFirmwareTypeValueDeveloper`.
pub const FIRMWARE_TYPE_VALUE_DEVELOPER: &str = "developer";
/// `ash::system::kFirmwareTypeValueNonchrome`.
pub const FIRMWARE_TYPE_VALUE_NONCHROME: &str = "nonchrome";
/// `ash::system::kFirmwareTypeValueNormal`.
pub const FIRMWARE_TYPE_VALUE_NORMAL: &str = "normal";
/// `ash::system::kHardwareClassKey`.
pub const HARDWARE_CLASS_KEY: &str = "hardware_class";
/// `ash::system::kIsVmKey`.
pub const IS_VM_KEY: &str = "is_vm";
/// `ash::system::kIsVmValueFalse`.
pub const IS_VM_VALUE_FALSE: &str = "0";
/// `ash::system::kIsVmValueTrue`.
pub const IS_VM_VALUE_TRUE: &str = "1";
/// `ash::system::kIsCrosDebugKey`.
pub const IS_CROS_DEBUG_KEY: &str = "is_cros_debug";
/// `ash::system::kIsCrosDebugValueFalse`.
pub const IS_CROS_DEBUG_VALUE_FALSE: &str = "0";
/// `ash::system::kIsCrosDebugValueTrue`.
pub const IS_CROS_DEBUG_VALUE_TRUE: &str = "1";
/// `ash::system::kKernelKeyVersion`.
pub const KERNEL_KEY_VERSION: &str = "tpm_kernver";
/// `ash::system::kManufactureDateKey`.
pub const MANUFACTURE_DATE_KEY: &str = "mfg_date";
/// `ash::system::kOemCanExitEnterpriseEnrollmentKey`.
pub const OEM_CAN_EXIT_ENTERPRISE_ENROLLMENT_KEY: &str = "oem_can_exit_enrollment";
/// `ash::system::kOemDeviceRequisitionKey`.
pub const OEM_DEVICE_REQUISITION_KEY: &str = "oem_device_requisition";
/// `ash::system::kOemIsEnterpriseManagedKey`.
pub const OEM_IS_ENTERPRISE_MANAGED_KEY: &str = "oem_enterprise_managed";
/// `ash::system::kOemKeyboardDrivenOobeKey`.
pub const OEM_KEYBOARD_DRIVEN_OOBE_KEY: &str = "oem_keyboard_driven_oobe";
/// `ash::system::kOffersCouponCodeKey`.
pub const OFFERS_COUPON_CODE_KEY: &str = "ubind_attribute";
/// `ash::system::kOffersGroupCodeKey`.
pub const OFFERS_GROUP_CODE_KEY: &str = "gbind_attribute";
/// `ash::system::kRlzBrandCodeKey`.
pub const RLZ_BRAND_CODE_KEY: &str = "rlz_brand_code";
/// `ash::system::kRegionKey`.
pub const REGION_KEY: &str = "region";
/// `ash::system::kInitialLocaleKey`.
pub const INITIAL_LOCALE_KEY: &str = "initial_locale";
/// `ash::system::kInitialTimezoneKey`.
pub const INITIAL_TIMEZONE_KEY: &str = "initial_timezone";
/// `ash::system::kKeyboardLayoutKey`.
pub const KEYBOARD_LAYOUT_KEY: &str = "keyboard_layout";
/// `ash::system::kKeyboardMechanicalLayoutKey`.
pub const KEYBOARD_MECHANICAL_LAYOUT_KEY: &str = "keyboard_mechanical_layout";
/// `ash::system::kAttestedDeviceIdKey`.
pub const ATTESTED_DEVICE_ID_KEY: &str = "attested_device_id";
/// `ash::system::kLegacySerialNumberKey`.
pub const LEGACY_SERIAL_NUMBER_KEY: &str = "Product_S/N";
/// `ash::system::kSerialNumberKey`.
pub const SERIAL_NUMBER_KEY: &str = "serial_number";
/// `ash::system::kFlexIdKey`.
pub const FLEX_ID_KEY: &str = "flex_id";
/// `ash::system::kFlexSysVendorKey`.
pub const FLEX_SYS_VENDOR_KEY: &str = "flex_sys_vendor";
/// `ash::system::kFlexProductNameKey`.
pub const FLEX_PRODUCT_NAME_KEY: &str = "flex_product_name";
/// `ash::system::kFlexProductVersionKey`.
pub const FLEX_PRODUCT_VERSION_KEY: &str = "flex_product_version";
/// `ash::system::kDisplayProfilesKey`.
pub const DISPLAY_PROFILES_KEY: &str = "display_profiles";
/// `ash::system::kMachineModelName`.
pub const MACHINE_MODEL_NAME: &str = "model_name";
/// `ash::system::kMachineOemName`.
pub const MACHINE_OEM_NAME: &str = "oem_name";
