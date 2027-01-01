// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The status and the actionable tab observers of the performance detection
//! manager (`performance_manager::user_tuning::PerformanceDetectionManager`).
//! The manager itself is implemented in other files, so only its enums and
//! observer interfaces are ported here.

/// The kinds of resource that the health is measured for. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResourceType {
    Memory = 0,
    Cpu = 1,
    Network = 2,
}

impl ResourceType {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::Memory;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Network;
}

/// The health of a resource. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HealthLevel {
    Healthy = 0,
    Degraded = 1,
    Unhealthy = 2,
}

impl HealthLevel {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::Healthy;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Unhealthy;
}

/// Observes the health status of a resource. Called immediately with the
/// current status when the observer is added, then again on changes.
pub trait StatusObserver {
    fn on_status_changed(
        &self,
        _resource_type: ResourceType,
        _health_level: HealthLevel,
        _actionable: bool,
    ) {
    }
}

/// Observes the list of actionable tabs of a resource. `P` is the page context
/// of the tabs. Called immediately with the current list when the observer is
/// added, then again on changes.
pub trait ActionableTabsObserver<P> {
    fn on_actionable_tab_list_changed(&self, _resource_type: ResourceType, _tabs: Vec<P>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Recorder(RefCell<Vec<(ResourceType, HealthLevel, bool)>>);

    impl StatusObserver for Recorder {
        fn on_status_changed(
            &self,
            resource_type: ResourceType,
            health_level: HealthLevel,
            actionable: bool,
        ) {
            self.0
                .borrow_mut()
                .push((resource_type, health_level, actionable));
        }
    }

    struct Ignoring;

    impl ActionableTabsObserver<u32> for Ignoring {}

    #[test]
    fn enum_values_are_the_persisted_values() {
        assert_eq!(ResourceType::Cpu as u8, 1);
        assert_eq!(ResourceType::MAX_VALUE, ResourceType::Network);
        assert_eq!(HealthLevel::Degraded as u8, 1);
        assert_eq!(HealthLevel::MAX_VALUE, HealthLevel::Unhealthy);
        assert!(ResourceType::Memory < ResourceType::Network);
    }

    #[test]
    fn status_observer_receives_the_change() {
        let recorder = Recorder(RefCell::new(Vec::new()));
        recorder.on_status_changed(ResourceType::Memory, HealthLevel::Unhealthy, true);
        assert_eq!(
            *recorder.0.borrow(),
            vec![(ResourceType::Memory, HealthLevel::Unhealthy, true)]
        );
    }

    #[test]
    fn actionable_tabs_default_does_nothing() {
        Ignoring.on_actionable_tab_list_changed(ResourceType::Cpu, vec![1, 2]);
    }
}
