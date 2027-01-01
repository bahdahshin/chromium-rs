// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/devtools_agent_host_observer.h` and `.cc`.

use crate::devtools_agent_host::DevToolsAgentHost;

/// `base::TerminationStatus` from `base/process/kill.h`, for the Linux and
/// ChromeOS builds. `ProcessWasKilledByOom` exists only on ChromeOS. The
/// discriminants are the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerminationStatus {
    /// `TERMINATION_STATUS_NORMAL_TERMINATION`.
    NormalTermination = 0,
    /// `TERMINATION_STATUS_ABNORMAL_TERMINATION`.
    AbnormalTermination = 1,
    /// `TERMINATION_STATUS_PROCESS_WAS_KILLED`.
    ProcessWasKilled = 2,
    /// `TERMINATION_STATUS_PROCESS_CRASHED`.
    ProcessCrashed = 3,
    /// `TERMINATION_STATUS_STILL_RUNNING`.
    StillRunning = 4,
    /// `TERMINATION_STATUS_PROCESS_WAS_KILLED_BY_OOM`, ChromeOS only.
    ProcessWasKilledByOom = 5,
    /// `TERMINATION_STATUS_LAUNCH_FAILED`.
    LaunchFailed = 7,
    /// `TERMINATION_STATUS_OOM`.
    Oom = 8,
    /// `TERMINATION_STATUS_EVICTED_FOR_MEMORY`.
    EvictedForMemory = 10,
}

/// `content::DevToolsAgentHostObserver`: is told about changes in the
/// `DevToolsAgentHost` instances.
pub trait DevToolsAgentHostObserver {
    /// `DevToolsAgentHostObserver::ShouldForceDevToolsAgentHostCreation`: if
    /// true, an agent host is created, and reported, for every possible
    /// DevTools target. Defaults to false.
    fn should_force_dev_tools_agent_host_creation(&self) -> bool {
        false
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostCreated`: the agent host
    /// was created and is ready to be used.
    fn dev_tools_agent_host_created(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostNavigated`.
    fn dev_tools_agent_host_navigated(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostProcessChanged`: the
    /// process of the inspected target changed.
    fn dev_tools_agent_host_process_changed(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostAttached`: a client
    /// attached to the agent host.
    fn dev_tools_agent_host_attached(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostDetached`: a client
    /// detached from the agent host.
    fn dev_tools_agent_host_detached(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostCrashed`.
    fn dev_tools_agent_host_crashed(
        &self,
        agent_host: &dyn DevToolsAgentHost,
        status: TerminationStatus,
    ) {
        let _ = (agent_host, status);
    }

    /// `DevToolsAgentHostObserver::DevToolsAgentHostDestroyed`.
    fn dev_tools_agent_host_destroyed(&self, agent_host: &dyn DevToolsAgentHost) {
        let _ = agent_host;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Observer;

    impl DevToolsAgentHostObserver for Observer {}

    #[test]
    fn default_does_not_force_creation() {
        assert!(!Observer.should_force_dev_tools_agent_host_creation());
    }

    #[test]
    fn termination_statuses_have_the_cpp_values() {
        assert_eq!(TerminationStatus::NormalTermination as i32, 0);
        assert_eq!(TerminationStatus::ProcessWasKilledByOom as i32, 5);
        assert_eq!(TerminationStatus::LaunchFailed as i32, 7);
        assert_eq!(TerminationStatus::Oom as i32, 8);
        assert_eq!(TerminationStatus::EvictedForMemory as i32, 10);
    }

    #[test]
    fn termination_statuses_are_distinct() {
        assert_ne!(
            TerminationStatus::ProcessCrashed,
            TerminationStatus::ProcessWasKilled
        );
        assert_ne!(
            TerminationStatus::Oom,
            TerminationStatus::ProcessWasKilledByOom
        );
    }
}
