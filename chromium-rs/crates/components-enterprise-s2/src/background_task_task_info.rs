// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/background_task_scheduler/task_info.{h,cc}`.

use super::background_task_task_ids::TaskIds;

/// `background_task::PeriodicInfo`. The default is all zeros and `false`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PeriodicInfo {
    /// `interval_ms`.
    pub interval_ms: i64,
    /// `flex_ms`.
    pub flex_ms: i64,
    /// `expires_after_window_end_time`.
    pub expires_after_window_end_time: bool,
}

/// `background_task::OneOffInfo`. The default is all zeros and `false`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OneOffInfo {
    /// `window_start_time_ms`.
    pub window_start_time_ms: i64,
    /// `window_end_time_ms`.
    pub window_end_time_ms: i64,
    /// `expires_after_window_end_time`.
    pub expires_after_window_end_time: bool,
}

/// `background_task::TaskInfo::NetworkType`. Its Java counterpart is generated
/// from the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum NetworkType {
    /// No requirements for network connectivity. The default.
    #[default]
    None = 0,
    /// Requires network connectivity.
    Any = 1,
    /// Requires network connectivity that is unmetered.
    Unmetered = 2,
}

/// `background_task::TaskInfo`. A task has either periodic or one-off timing,
/// as the constructors of the C++ class set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskInfo {
    /// `task_id`.
    pub task_id: TaskIds,
    /// `network_type`.
    pub network_type: NetworkType,
    /// `requires_charging`.
    pub requires_charging: bool,
    /// `is_persisted`.
    pub is_persisted: bool,
    /// `update_current`.
    pub update_current: bool,
    /// `extras`: the bytes of the extras, as a `std::string` holds them.
    pub extras: Vec<u8>,
    /// `periodic_info`.
    pub periodic_info: Option<PeriodicInfo>,
    /// `one_off_info`.
    pub one_off_info: Option<OneOffInfo>,
}

impl TaskInfo {
    /// `TaskInfo(TaskIds task_id, const PeriodicInfo& timing_info)`.
    pub fn with_periodic(task_id: TaskIds, timing_info: PeriodicInfo) -> Self {
        Self {
            periodic_info: Some(timing_info),
            ..Self::base(task_id)
        }
    }

    /// `TaskInfo(TaskIds task_id, const OneOffInfo& timing_info)`.
    pub fn with_one_off(task_id: TaskIds, timing_info: OneOffInfo) -> Self {
        Self {
            one_off_info: Some(timing_info),
            ..Self::base(task_id)
        }
    }

    /// The fields that the C++ class gives their default values.
    fn base(task_id: TaskIds) -> Self {
        Self {
            task_id,
            network_type: NetworkType::None,
            requires_charging: false,
            is_persisted: false,
            update_current: false,
            extras: Vec::new(),
            periodic_info: None,
            one_off_info: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_info_defaults() {
        let info = PeriodicInfo::default();
        assert_eq!(0, info.interval_ms);
        assert_eq!(0, info.flex_ms);
        assert!(!info.expires_after_window_end_time);
    }

    #[test]
    fn one_off_info_defaults() {
        let info = OneOffInfo::default();
        assert_eq!(0, info.window_start_time_ms);
        assert_eq!(0, info.window_end_time_ms);
        assert!(!info.expires_after_window_end_time);
    }

    #[test]
    fn network_type_values() {
        assert_eq!(0, NetworkType::None as i32);
        assert_eq!(1, NetworkType::Any as i32);
        assert_eq!(2, NetworkType::Unmetered as i32);
        assert_eq!(NetworkType::None, NetworkType::default());
    }

    #[test]
    fn periodic_task_sets_only_periodic_timing() {
        let timing = PeriodicInfo {
            interval_ms: 1000,
            flex_ms: 50,
            expires_after_window_end_time: true,
        };
        let task = TaskInfo::with_periodic(TaskIds::Test, timing);
        assert_eq!(TaskIds::Test, task.task_id);
        assert_eq!(Some(timing), task.periodic_info);
        assert_eq!(None, task.one_off_info);
        assert_eq!(NetworkType::None, task.network_type);
        assert!(!task.requires_charging);
        assert!(!task.is_persisted);
        assert!(!task.update_current);
        assert!(task.extras.is_empty());
    }

    #[test]
    fn one_off_task_sets_only_one_off_timing() {
        let timing = OneOffInfo {
            window_start_time_ms: 10,
            window_end_time_ms: 20,
            expires_after_window_end_time: false,
        };
        let task = TaskInfo::with_one_off(TaskIds::GcmBackgroundTaskJobId, timing);
        assert_eq!(None, task.periodic_info);
        assert_eq!(Some(timing), task.one_off_info);
    }
}
