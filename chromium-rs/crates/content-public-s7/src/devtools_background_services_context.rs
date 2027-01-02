// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/devtools_background_services_context.h`.

use std::collections::BTreeMap;

use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

/// `content::DevToolsBackgroundService`. The values are persisted, so they are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DevToolsBackgroundService {
    BackgroundFetch = 2,
    BackgroundSync = 3,
    PushMessaging = 4,
    Notifications = 5,
    PaymentHandler = 6,
    PeriodicBackgroundSync = 7,
}

impl DevToolsBackgroundService {
    /// `DevToolsBackgroundService::kMaxValue`, which is `kPeriodicBackgroundSync`.
    pub const MAX_VALUE: DevToolsBackgroundService =
        DevToolsBackgroundService::PeriodicBackgroundSync;
}

/// `content::DevToolsBackgroundServicesContext`: persists the debugging events
/// of the Web Platform Features. Called from the UI thread.
pub trait DevToolsBackgroundServicesContext {
    /// `DevToolsBackgroundServicesContext::IsRecording`: whether events of
    /// `service` should be recorded.
    fn is_recording(&self, service: DevToolsBackgroundService) -> bool;

    /// `DevToolsBackgroundServicesContext::LogBackgroundServiceEvent`: logs the
    /// event if recording for `service` is enabled. `storage_key` is the
    /// storage partition of the event, `event_name` describes it, and
    /// `instance_id` tracks events of the same feature instance.
    fn log_background_service_event(
        &self,
        service_worker_registration_id: u64,
        storage_key: StorageKey,
        service: DevToolsBackgroundService,
        event_name: &str,
        instance_id: &str,
        event_metadata: &BTreeMap<String, String>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_values_are_persisted_values() {
        assert_eq!(DevToolsBackgroundService::BackgroundFetch as i32, 2);
        assert_eq!(DevToolsBackgroundService::BackgroundSync as i32, 3);
        assert_eq!(DevToolsBackgroundService::PushMessaging as i32, 4);
        assert_eq!(DevToolsBackgroundService::Notifications as i32, 5);
        assert_eq!(DevToolsBackgroundService::PaymentHandler as i32, 6);
        assert_eq!(DevToolsBackgroundService::PeriodicBackgroundSync as i32, 7);
    }
}
