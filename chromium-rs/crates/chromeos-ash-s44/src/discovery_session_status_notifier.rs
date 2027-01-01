// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/discovery_session_status_notifier.{h,cc}`.
//!
//! The `BLUETOOTH_LOG` line is not ported.

use chromium_mojom::bindings::{PendingRemote, RemoteSet};
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::DiscoverySessionStatusObserver;

/// `bluetooth_config::DiscoverySessionStatusNotifier`: notifies all listeners of
/// changes in discovery session status.
#[derive(Default)]
pub struct DiscoverySessionStatusNotifier {
    observers: RemoteSet<dyn DiscoverySessionStatusObserver>,
}

impl DiscoverySessionStatusNotifier {
    /// `ObserveDiscoverySessionStatusChanges`: adds an observer, which is notified
    /// each time the discovery session status changes. To stop observing, the
    /// client drops the receiver of the pipe.
    pub fn observe_discovery_session_status_changes(
        &self,
        observer: PendingRemote<dyn DiscoverySessionStatusObserver>,
    ) {
        self.observers.add(observer);
    }

    /// `NotifyHasAtLeastOneDiscoverySessionChanged`: notifies all observers when
    /// "having at least one discovery session" changes between true and false.
    pub fn notify_has_at_least_one_discovery_session_changed(
        &self,
        has_at_least_one_discovery_session: bool,
    ) {
        self.observers.call_all(move |observer| {
            observer
                .on_has_at_least_one_discovery_session_changed(has_at_least_one_discovery_session)
        });
    }
}
