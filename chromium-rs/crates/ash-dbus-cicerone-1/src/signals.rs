// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Which signals from Cicerone are connected.
//!
//! The client must not rely on a signal before it is connected. The flag for
//! each signal is set when the connection attempt finishes, and is never
//! cleared by a name-owner change, as in the C++ client.

const SIGNAL_COUNT: usize = 15;

/// One signal that Cicerone sends and that the client connects to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    ContainerStarted,
    ContainerShutdown,
    LxdContainerCreated,
    LxdContainerDeleted,
    LxdContainerDownloading,
    TremplinStarted,
    LxdContainerStarting,
    ExportLxdContainerProgress,
    ImportLxdContainerProgress,
    PendingAppListUpdates,
    StartLxdProgress,
    FileWatchTriggered,
    LowDiskSpaceTriggered,
    InhibitScreensaver,
    UninhibitScreensaver,
}

impl SignalKind {
    /// Every signal, in the order the C++ client connects to them.
    pub const ALL: [SignalKind; SIGNAL_COUNT] = [
        SignalKind::ContainerStarted,
        SignalKind::ContainerShutdown,
        SignalKind::LxdContainerCreated,
        SignalKind::LxdContainerDeleted,
        SignalKind::LxdContainerDownloading,
        SignalKind::TremplinStarted,
        SignalKind::LxdContainerStarting,
        SignalKind::ExportLxdContainerProgress,
        SignalKind::ImportLxdContainerProgress,
        SignalKind::PendingAppListUpdates,
        SignalKind::StartLxdProgress,
        SignalKind::FileWatchTriggered,
        SignalKind::LowDiskSpaceTriggered,
        SignalKind::InhibitScreensaver,
        SignalKind::UninhibitScreensaver,
    ];

    /// Index of this signal in `ConnectedSignals`.
    const fn slot(self) -> usize {
        match self {
            SignalKind::ContainerStarted => 0,
            SignalKind::ContainerShutdown => 1,
            SignalKind::LxdContainerCreated => 2,
            SignalKind::LxdContainerDeleted => 3,
            SignalKind::LxdContainerDownloading => 4,
            SignalKind::TremplinStarted => 5,
            SignalKind::LxdContainerStarting => 6,
            SignalKind::ExportLxdContainerProgress => 7,
            SignalKind::ImportLxdContainerProgress => 8,
            SignalKind::PendingAppListUpdates => 9,
            SignalKind::StartLxdProgress => 10,
            SignalKind::FileWatchTriggered => 11,
            SignalKind::LowDiskSpaceTriggered => 12,
            SignalKind::InhibitScreensaver => 13,
            SignalKind::UninhibitScreensaver => 14,
        }
    }
}

/// The connected state of every signal. All start disconnected.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConnectedSignals {
    connected: [bool; SIGNAL_COUNT],
}

impl ConnectedSignals {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the result of a connection attempt for `kind`. The C++ client
    /// also logs an error when `connected` is false. Logging is not ported.
    pub fn on_signal_connected(&mut self, kind: SignalKind, connected: bool) {
        if let Some(flag) = self.connected.get_mut(kind.slot()) {
            *flag = connected;
        }
    }

    /// Whether `kind` was connected by the last attempt.
    pub fn is_connected(&self, kind: SignalKind) -> bool {
        self.connected.get(kind.slot()).copied().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_signals_start_disconnected() {
        let s = ConnectedSignals::new();
        for kind in SignalKind::ALL {
            assert!(!s.is_connected(kind), "{kind:?}");
        }
    }

    #[test]
    fn slots_are_distinct_and_cover_every_signal() {
        let mut seen = [false; SIGNAL_COUNT];
        for kind in SignalKind::ALL {
            let slot = kind.slot();
            assert!(
                !seen.get(slot).copied().unwrap_or(true),
                "{kind:?} shares a slot"
            );
            if let Some(flag) = seen.get_mut(slot) {
                *flag = true;
            }
        }
        assert!(seen.iter().all(|&b| b));
    }

    #[test]
    fn connection_result_only_changes_its_own_signal() {
        let mut s = ConnectedSignals::new();
        s.on_signal_connected(SignalKind::ContainerStarted, true);
        assert!(s.is_connected(SignalKind::ContainerStarted));
        for kind in SignalKind::ALL.into_iter().skip(1) {
            assert!(!s.is_connected(kind), "{kind:?}");
        }

        s.on_signal_connected(SignalKind::ContainerStarted, false);
        assert!(!s.is_connected(SignalKind::ContainerStarted));
    }

    #[test]
    fn failed_connection_is_recorded_as_disconnected() {
        let mut s = ConnectedSignals::new();
        s.on_signal_connected(SignalKind::TremplinStarted, true);
        s.on_signal_connected(SignalKind::TremplinStarted, false);
        assert!(!s.is_connected(SignalKind::TremplinStarted));
    }
}
