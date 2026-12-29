// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/scheduler_config/no_op_scheduler_configuration_manager.{h,cc}`.

use chromium_base::observers::ObserverList;
use components_safe_browsing_s10::scheduler_configuration_manager_base::{
    SchedulerConfigurationManagerBase, SchedulerConfigurationManagerObserver,
};

/// `NoOpSchedulerConfigurationManager`: a scheduler configuration manager that
/// never sends a configuration to debugd.
pub struct NoOpSchedulerConfigurationManager {
    /// `observer_list_` of the base class.
    observers: ObserverList<dyn SchedulerConfigurationManagerObserver>,
}

impl NoOpSchedulerConfigurationManager {
    /// `NoOpSchedulerConfigurationManager()`.
    pub fn new() -> Self {
        NoOpSchedulerConfigurationManager {
            observers: ObserverList::default(),
        }
    }
}

impl Default for NoOpSchedulerConfigurationManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SchedulerConfigurationManagerBase for NoOpSchedulerConfigurationManager {
    fn observers(&self) -> &ObserverList<dyn SchedulerConfigurationManagerObserver> {
        &self.observers
    }

    /// `GetLastReply`: always `(false, 0)`.
    fn get_last_reply(&self) -> Option<(bool, usize)> {
        Some((false, 0))
    }
}

/// `SchedulerConfigurationManagerBase::Create` of this file. It always returns the
/// no-op manager. The C++ `DebugDaemonClient` and `PrefService` arguments are not
/// used, so they are not taken here.
pub fn create() -> Box<dyn SchedulerConfigurationManagerBase> {
    Box::new(NoOpSchedulerConfigurationManager::new())
}
