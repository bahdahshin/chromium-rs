// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/previous_session_info/previous_session_info.h`.
//!
//! The C++ header is an Objective-C interface for iOS (`#import <UIKit/UIKit.h>`),
//! whose implementation is not in the source tree. The two enums are ported
//! with their values. The Objective-C class is the trait
//! [`PreviousSessionInfo`], with the types of UIKit and Foundation as associated
//! types or as the Rust types with the same meaning.
//!
//! The string constants (`kPreviousSessionInfo...`, `kOSStartTime`, ...) are
//! defined in the implementation file, which is not in the source tree, so they
//! are not ported.

use std::collections::BTreeMap;

use chromium_base::time::{Time, TimeDelta};
use content_public_s3::base_stand_ins::ScopedClosureRunner;

/// `previous_session_info_constants::DeviceThermalState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceThermalState {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kNominal`.
    Nominal = 1,
    /// `kFair`.
    Fair = 2,
    /// `kSerious`.
    Serious = 3,
    /// `kCritical`.
    Critical = 4,
}

impl DeviceThermalState {
    /// `kMaxValue`, the largest state.
    pub const MAX_VALUE: Self = Self::Critical;
}

/// `previous_session_info_constants::DeviceBatteryState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceBatteryState {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kUnplugged`.
    Unplugged = 1,
    /// `kCharging`.
    Charging = 2,
    /// `kFull`.
    Full = 3,
}

impl DeviceBatteryState {
    /// `kMaxValue`, the largest state.
    pub const MAX_VALUE: Self = Self::Full;
}

/// The information about the previous session. `PreviousSessionInfo` in C++,
/// an Objective-C class whose implementation is elsewhere.
///
/// `NSInteger` is `i64`, `BOOL` is `bool`, `NSString` is `String`, `NSDate` is
/// [`Time`], `NSDictionary<NSString*, NSString*>` is a `BTreeMap`, and
/// `base::TimeDelta` is [`TimeDelta`]. The `UIApplicationState` of UIKit is the
/// associated type [`PreviousSessionInfo::ApplicationState`].
pub trait PreviousSessionInfo {
    /// `UIApplicationState`.
    type ApplicationState;

    /// `applicationState`. `None` if the state is not known.
    fn application_state(&self) -> Option<Self::ApplicationState>;
    /// `deviceBatteryLevel`.
    fn device_battery_level(&self) -> f32;
    /// `deviceBatteryState`.
    fn device_battery_state(&self) -> DeviceBatteryState;
    /// `availableDeviceStorage`.
    fn available_device_storage(&self) -> i64;
    /// `deviceThermalState`.
    fn device_thermal_state(&self) -> DeviceThermalState;
    /// `didSeeMemoryWarningShortlyBeforeTerminating`.
    fn did_see_memory_warning_shortly_before_terminating(&self) -> bool;
    /// `isFirstSessionAfterUpgrade`.
    fn is_first_session_after_upgrade(&self) -> bool;
    /// `isFirstSessionAfterLanguageChange`.
    fn is_first_session_after_language_change(&self) -> bool;
    /// `OSRestartedAfterPreviousSession`.
    fn os_restarted_after_previous_session(&self) -> bool;
    /// `OSVersion`.
    fn os_version(&self) -> String;
    /// `sessionStartTime`.
    fn session_start_time(&self) -> Time;
    /// `sessionEndTime`.
    fn session_end_time(&self) -> Time;
    /// `terminatedDuringSessionRestoration`.
    fn terminated_during_session_restoration(&self) -> bool;
    /// `reportParameters`.
    fn report_parameters(&self) -> BTreeMap<String, String>;
    /// `memoryFootprint`.
    fn memory_footprint(&self) -> i64;
    /// `applicationWillTerminateWasReceived`.
    fn application_will_terminate_was_received(&self) -> bool;
    /// `tabCount`.
    fn tab_count(&self) -> i64;
    /// `inactiveTabCount`.
    fn inactive_tab_count(&self) -> i64;
    /// `OTRTabCount`.
    fn otr_tab_count(&self) -> i64;
    /// `breadcrumbs`.
    fn breadcrumbs(&self) -> String;
    /// `warmStartCount`.
    fn warm_start_count(&self) -> i64;

    /// `beginRecordingCurrentSession`.
    fn begin_recording_current_session(&mut self);
    /// `beginRecordingFieldTrials`.
    fn begin_recording_field_trials(&mut self);
    /// `startRecordingMemoryFootprintWithInterval:`.
    fn start_recording_memory_footprint_with_interval(&mut self, interval: TimeDelta);
    /// `stopRecordingMemoryFootprint`.
    fn stop_recording_memory_footprint(&mut self);
    /// `updateSessionEndTime`.
    fn update_session_end_time(&mut self);
    /// `updateStoredBatteryLevel`.
    fn update_stored_battery_level(&mut self);
    /// `updateStoredBatteryState`.
    fn update_stored_battery_state(&mut self);
    /// `updateStoredThermalState`.
    fn update_stored_thermal_state(&mut self);
    /// `setMemoryWarningFlag`.
    fn set_memory_warning_flag(&mut self);
    /// `resetMemoryWarningFlag`.
    fn reset_memory_warning_flag(&mut self);
    /// `incrementWarmStartCount`.
    fn increment_warm_start_count(&mut self);
    /// `resetWarmStartCount`.
    fn reset_warm_start_count(&mut self);
    /// `startSessionRestoration`. The returned runner ends the restoration when
    /// it is dropped.
    fn start_session_restoration(&mut self) -> ScopedClosureRunner;
    /// `resetSessionRestorationFlag`.
    fn reset_session_restoration_flag(&mut self);
    /// `updateCurrentSessionTabCount:`.
    fn update_current_session_tab_count(&mut self, count: i64);
    /// `updateCurrentSessionInactiveTabCount:`.
    fn update_current_session_inactive_tab_count(&mut self, count: i64);
    /// `updateCurrentSessionOTRTabCount:`.
    fn update_current_session_otr_tab_count(&mut self, count: i64);
    /// `setBreadcrumbsLog:`.
    fn set_breadcrumbs_log(&mut self, breadcrumbs: String);
    /// `setReportParameterValue:forKey:`.
    fn set_report_parameter_value(&mut self, value: String, key: String);
    /// `removeReportParameterForKey:`.
    fn remove_report_parameter_for_key(&mut self, key: &str);
    /// `clearReportParameterForKey:`.
    fn clear_report_parameter_for_key(&mut self, key: &str);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermal_state_values() {
        assert_eq!(DeviceThermalState::Unknown as i32, 0);
        assert_eq!(DeviceThermalState::Nominal as i32, 1);
        assert_eq!(DeviceThermalState::Fair as i32, 2);
        assert_eq!(DeviceThermalState::Serious as i32, 3);
        assert_eq!(DeviceThermalState::Critical as i32, 4);
        assert_eq!(DeviceThermalState::MAX_VALUE, DeviceThermalState::Critical);
    }

    #[test]
    fn battery_state_values() {
        assert_eq!(DeviceBatteryState::Unknown as i32, 0);
        assert_eq!(DeviceBatteryState::Unplugged as i32, 1);
        assert_eq!(DeviceBatteryState::Charging as i32, 2);
        assert_eq!(DeviceBatteryState::Full as i32, 3);
        assert_eq!(DeviceBatteryState::MAX_VALUE, DeviceBatteryState::Full);
    }
}
