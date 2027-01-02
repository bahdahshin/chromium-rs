// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/background_sync_controller.h`.

#![allow(clippy::mutable_key_type)]
// An `Origin` has a lazily set nonce in a cell, but its order does not change
// with it, so the sets keep working as the C++ `std::set` does.
//!
//! The C++ class is an embedder hook. Every method except the last four has a
//! C++ default body, which is the same in the trait. `BackgroundSyncParameters`
//! is a struct of `content/browser/background_sync`, which is in no slice. The
//! controller only reads and writes it, so it is passed through this module as
//! the type parameter `P`.

use std::collections::BTreeSet;
use std::time::Duration;

use content_public_s7::background_sync_registration::BackgroundSyncRegistration;
use content_public_s7::stand_ins::BackgroundSyncType;
use third_party_blink_s3::service_worker_status_code::ServiceWorkerStatusCode;
use url_s3::origin::Origin;

/// `content::BackgroundSyncController::BackgroundSyncEventKeepAlive`. Its
/// destructor ends the keep-alive; a holder keeps it while a sync event runs.
pub trait BackgroundSyncEventKeepAlive {}

/// `content::BackgroundSyncController`.
///
/// `P` is `content::BackgroundSyncParameters`.
pub trait BackgroundSyncController<P> {
    /// Changes the parameters in place. The C++ default does nothing.
    fn get_parameter_overrides(&mut self, _parameters: &mut P) {}

    /// The C++ default does nothing.
    fn notify_one_shot_background_sync_registered(
        &mut self,
        _origin: &Origin,
        _can_fire: bool,
        _is_reregistered: bool,
    ) {
    }

    /// The C++ default does nothing.
    fn notify_periodic_background_sync_registered(
        &mut self,
        _origin: &Origin,
        _min_interval: i32,
        _is_reregistered: bool,
    ) {
    }

    /// The C++ default does nothing.
    fn notify_one_shot_background_sync_completed(
        &mut self,
        _origin: &Origin,
        _status_code: ServiceWorkerStatusCode,
        _num_attempts: i32,
        _max_attempts: i32,
    ) {
    }

    /// The C++ default does nothing.
    fn notify_periodic_background_sync_completed(
        &mut self,
        _origin: &Origin,
        _status_code: ServiceWorkerStatusCode,
        _num_attempts: i32,
        _max_attempts: i32,
    ) {
    }

    /// The C++ default does nothing.
    fn schedule_browser_wake_up_with_delay(
        &mut self,
        _sync_type: BackgroundSyncType,
        _delay: Duration,
    ) {
    }

    /// The C++ default does nothing.
    fn cancel_browser_wakeup(&mut self, _sync_type: BackgroundSyncType) {}

    /// The delay until the next event of `registration`.
    fn get_next_event_delay(
        &mut self,
        registration: &BackgroundSyncRegistration,
        parameters: &mut P,
        time_till_soonest_scheduled_event_for_origin: Duration,
    ) -> Duration;

    fn create_background_sync_event_keep_alive(&mut self) -> Box<dyn BackgroundSyncEventKeepAlive>;

    fn note_suspended_periodic_sync_origins(&mut self, suspended_origins: BTreeSet<Origin>);

    fn note_registered_periodic_sync_origins(&mut self, registered_origins: BTreeSet<Origin>);

    fn add_to_tracked_origins(&mut self, origin: &Origin);

    fn remove_from_tracked_origins(&mut self, origin: &Origin);
}
