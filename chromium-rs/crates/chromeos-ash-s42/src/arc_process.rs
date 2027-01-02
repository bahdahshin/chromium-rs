// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/process/arc_process.{h,cc}`.
//!
//! [`ProcessState`] is the `arc.mojom.ProcessState` enum of `process.mojom`.
//! The ARC mojom types are not in `chromium-mojom`, so the enum is written
//! here with the values of that file. The `R_*` reserved aliases are not
//! ported.

use std::cmp::Reverse;
use std::fmt;

/// Process state, as ordered by ARC's activity manager. The discriminants
/// match `process.mojom`; the derived order is the numeric order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ProcessState {
    Unknown = -1,
    Persistent = 0,
    PersistentUi = 1,
    Top = 2,
    ForegroundService = 3,
    BoundForegroundService = 4,
    ImportantForeground = 5,
    ImportantBackground = 6,
    TransientBackground = 7,
    Backup = 8,
    Service = 9,
    Receiver = 10,
    TopSleeping = 11,
    HeavyWeight = 12,
    Home = 13,
    LastActivity = 14,
    CachedActivity = 15,
    CachedActivityClient = 16,
    CachedRecent = 17,
    CachedEmpty = 18,
    Nonexistent = 19,
}

impl fmt::Display for ProcessState {
    /// Writes the numeric value, as the C++ `operator<<` of the enum does.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as i32)
    }
}

/// The Android app running in ARC, as the activity manager reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArcProcess {
    nspid: i32,
    pid: i32,
    process_name: String,
    process_state: ProcessState,
    /// If the Android app is the focused window.
    is_focused: bool,
    /// Milliseconds since Android boot, from the activity manager.
    last_activity_time: i64,
    packages: Vec<String>,
}

impl ArcProcess {
    /// Creates a process with no packages.
    pub fn new(
        nspid: i32,
        pid: i32,
        process_name: &str,
        process_state: ProcessState,
        is_focused: bool,
        last_activity_time: i64,
    ) -> Self {
        Self {
            nspid,
            pid,
            process_name: process_name.to_owned(),
            process_state,
            is_focused,
            last_activity_time,
            packages: Vec::new(),
        }
    }

    /// The pid in the ARC namespace.
    pub fn nspid(&self) -> i32 {
        self.nspid
    }

    /// The pid on the host.
    pub fn pid(&self) -> i32 {
        self.pid
    }

    /// The process name.
    pub fn process_name(&self) -> &str {
        &self.process_name
    }

    /// The process state.
    pub fn process_state(&self) -> ProcessState {
        self.process_state
    }

    /// Whether the app is the focused window.
    pub fn is_focused(&self) -> bool {
        self.is_focused
    }

    /// Milliseconds since Android boot of the last activity.
    pub fn last_activity_time(&self) -> i64 {
        self.last_activity_time
    }

    /// The packages of the process.
    pub fn packages(&self) -> &[String] {
        &self.packages
    }

    /// The packages of the process, for changes.
    pub fn packages_mut(&mut self) -> &mut Vec<String> {
        &mut self.packages
    }

    /// Sets the process state.
    pub fn set_process_state(&mut self, process_state: ProcessState) {
        self.process_state = process_state;
    }

    /// Returns true if the process is important and should be protected more
    /// from OOM kills than other processes.
    pub fn is_important(&self) -> bool {
        is_important_state(self.process_state)
            || self.is_arc_protected()
            || self.is_gms_core_protected()
    }

    /// Returns true if it is a persistent process and should have a lower
    /// oom_score_adj.
    pub fn is_persistent(&self) -> bool {
        // Protect PERSISTENT, PERSISTENT_UI, our HOME and a custom set of ARC
        // processes, since they should have lower priority to be killed.
        is_persistent_state(self.process_state)
            || self.is_arc_protected()
            || self.is_gms_core_protected()
    }

    /// Returns true if the process is cached or empty and should have a higher
    /// oom_score_adj to be killed earlier.
    pub fn is_cached(&self) -> bool {
        is_cached_state(self.process_state)
    }

    /// Returns true if the process is in the background but should have a
    /// lower oom_score_adj.
    pub fn is_background_protected(&self) -> bool {
        is_protected_background_state(self.process_state)
    }

    /// Returns true if this is an ARC protected process which is not killed.
    fn is_arc_protected(&self) -> bool {
        self.process_name == "com.google.android.apps.work.clouddpc.arc"
    }

    /// Returns true if this is a key GMS Core or related service which is not
    /// killed.
    fn is_gms_core_protected(&self) -> bool {
        matches!(
            self.process_name.as_str(),
            "com.google.process.gservices"
                | "com.google.android.gms"
                | "com.google.android.gms.persistent"
                | "com.google.android.gms.unstable"
        )
    }
}

impl PartialOrd for ArcProcess {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ArcProcess {
    /// Sorts by descending importance: first by state, then by the most recent
    /// activity. The C++ compares `-last_activity_time`; `Reverse` gives the
    /// same order without negating `i64::MIN`.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.process_state, Reverse(self.last_activity_time))
            .cmp(&(other.process_state, Reverse(other.last_activity_time)))
    }
}

impl fmt::Display for ArcProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "process_name: {}, pid: {}, process_state: {}, is_focused: {}, last_activity_time: {}, packages: {}",
            self.process_name,
            self.pid,
            self.process_state,
            // `std::ostream` writes a bool as 1 or 0 without boolalpha.
            u8::from(self.is_focused),
            self.last_activity_time,
            self.packages.join(",")
        )
    }
}

fn is_important_state(state: ProcessState) -> bool {
    matches!(
        state,
        ProcessState::ImportantForeground
            | ProcessState::BoundForegroundService
            | ProcessState::ForegroundService
            | ProcessState::Top
            | ProcessState::PersistentUi
            | ProcessState::Persistent
    )
}

fn is_persistent_state(state: ProcessState) -> bool {
    matches!(state, ProcessState::PersistentUi | ProcessState::Persistent)
}

fn is_protected_background_state(state: ProcessState) -> bool {
    matches!(
        state,
        ProcessState::Top
            | ProcessState::ForegroundService
            | ProcessState::BoundForegroundService
            | ProcessState::ImportantForeground
            | ProcessState::ImportantBackground
    )
}

fn is_cached_state(state: ProcessState) -> bool {
    matches!(
        state,
        ProcessState::CachedActivityClient
            | ProcessState::CachedRecent
            | ProcessState::CachedEmpty
            | ProcessState::Nonexistent
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_from_pattern(pattern: &ArcProcess, process_name: &str) -> ArcProcess {
        ArcProcess::new(
            pattern.nspid(),
            pattern.pid(),
            process_name,
            pattern.process_state(),
            pattern.is_focused(),
            pattern.last_activity_time(),
        )
    }

    #[test]
    fn test_sorting() {
        const NOW: i64 = 1_234_567_890;
        let mut processes = [
            ArcProcess::new(0, 0, "process 0", ProcessState::Persistent, false, NOW + 1),
            ArcProcess::new(1, 1, "process 1", ProcessState::Persistent, false, NOW),
            ArcProcess::new(2, 2, "process 2", ProcessState::LastActivity, false, NOW),
            ArcProcess::new(
                3,
                3,
                "process 3",
                ProcessState::LastActivity,
                false,
                NOW + 1,
            ),
            ArcProcess::new(4, 4, "process 4", ProcessState::CachedEmpty, false, NOW + 1),
            ArcProcess::new(5, 5, "process 5", ProcessState::CachedEmpty, false, NOW),
        ];
        processes.sort();
        let pids: Vec<i32> = processes.iter().map(ArcProcess::pid).collect();
        // 0 has the more recent last_activity_time; likewise 3 and 4.
        assert_eq!(pids, vec![0, 1, 3, 2, 4, 5]);
    }

    #[test]
    fn test_is_important() {
        let p = |state, focused| ArcProcess::new(0, 0, "process", state, focused, 0);
        // Processes up to IMPORTANT_FOREGROUND are considered important.
        assert!(p(ProcessState::Persistent, false).is_important());
        assert!(p(ProcessState::PersistentUi, false).is_important());
        assert!(p(ProcessState::Top, true).is_important());
        assert!(p(ProcessState::Top, false).is_important());
        assert!(p(ProcessState::BoundForegroundService, false).is_important());
        assert!(p(ProcessState::ForegroundService, false).is_important());
        assert!(!p(ProcessState::TopSleeping, false).is_important());
        assert!(p(ProcessState::ImportantForeground, false).is_important());
        // Others are not important.
        assert!(!p(ProcessState::ImportantBackground, false).is_important());
        assert!(!p(ProcessState::Backup, false).is_important());
        assert!(!p(ProcessState::HeavyWeight, false).is_important());
        assert!(!p(ProcessState::Service, false).is_important());
        assert!(!p(ProcessState::Receiver, false).is_important());
        assert!(!p(ProcessState::Home, false).is_important());
        assert!(!p(ProcessState::LastActivity, false).is_important());
        assert!(!p(ProcessState::CachedActivity, false).is_important());
        assert!(!p(ProcessState::CachedActivityClient, false).is_important());
        assert!(!p(ProcessState::CachedEmpty, false).is_important());
        // Custom ARC protected processes.
        assert!(ArcProcess::new(
            0,
            0,
            "com.google.android.apps.work.clouddpc.arc",
            ProcessState::Service,
            false,
            0
        )
        .is_important());
    }

    #[test]
    fn test_is_persistent() {
        let p = |state, focused| ArcProcess::new(0, 0, "process", state, focused, 0);
        // PERSISTENT* processes are persistent and should have lower oom_score_adj.
        assert!(p(ProcessState::Persistent, false).is_persistent());
        assert!(p(ProcessState::PersistentUi, false).is_persistent());
        // Both TOP+focused and TOP apps are not persistent.
        assert!(!p(ProcessState::Top, true).is_persistent());
        assert!(!p(ProcessState::Top, false).is_persistent());
        // Others are not persistent.
        assert!(!p(ProcessState::BoundForegroundService, false).is_persistent());
        assert!(!p(ProcessState::ForegroundService, false).is_persistent());
        assert!(!p(ProcessState::TopSleeping, false).is_persistent());
        assert!(!p(ProcessState::ImportantForeground, false).is_persistent());
        assert!(!p(ProcessState::ImportantBackground, false).is_persistent());
        assert!(!p(ProcessState::Backup, false).is_persistent());
        assert!(!p(ProcessState::HeavyWeight, false).is_persistent());
        assert!(!p(ProcessState::Service, false).is_persistent());
        assert!(!p(ProcessState::Receiver, false).is_persistent());
        assert!(!p(ProcessState::Home, false).is_persistent());
        assert!(!p(ProcessState::LastActivity, false).is_persistent());
        assert!(!p(ProcessState::CachedActivity, false).is_persistent());
        assert!(!p(ProcessState::CachedActivityClient, false).is_persistent());
        assert!(!p(ProcessState::CachedEmpty, false).is_persistent());
        // Set of custom processes that are persistent.
        assert!(ArcProcess::new(
            0,
            0,
            "com.google.android.apps.work.clouddpc.arc",
            ProcessState::Service,
            false,
            0
        )
        .is_persistent());
    }

    #[test]
    fn test_stringification() {
        let text = ArcProcess::new(0, 0, "p", ProcessState::Persistent, false, 0).to_string();
        assert!(!text.is_empty());
        assert!(text.contains("process_name: p"));
        assert!(text.contains("is_focused: 0"));
    }

    #[test]
    fn gms_core_protection() {
        let pattern = ArcProcess::new(0, 0, "", ProcessState::CachedEmpty, false, 0);
        assert!(create_from_pattern(&pattern, "com.google.process.gservices").is_persistent());
        assert!(create_from_pattern(&pattern, "com.google.process.gservices").is_important());
        assert!(create_from_pattern(&pattern, "com.google.android.gms").is_persistent());
        assert!(create_from_pattern(&pattern, "com.google.android.gms").is_important());
        assert!(create_from_pattern(&pattern, "com.google.android.gms.persistent").is_persistent());
        assert!(create_from_pattern(&pattern, "com.google.android.gms.persistent").is_important());
        // GMS UI is not protected.
        assert!(!create_from_pattern(&pattern, "com.google.android.gms.ui").is_persistent());
        assert!(!create_from_pattern(&pattern, "com.google.android.gms.ui").is_important());
        assert!(create_from_pattern(&pattern, "com.google.android.gms.unstable").is_persistent());
        assert!(create_from_pattern(&pattern, "com.google.android.gms.unstable").is_important());
    }
}
