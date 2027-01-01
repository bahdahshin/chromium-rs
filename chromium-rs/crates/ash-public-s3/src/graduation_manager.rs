// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/graduation/graduation_manager.h` and `.cc`.

use std::rc::Rc;

use chromium_base::time::Clock;
use content_public_s3::storage_partition_config::StoragePartitionConfig;
use content_public_s7::stand_ins::{BrowserContextRef, StoragePartitionRef};

/// Observes the Graduation app.
pub trait GraduationManagerObserver {
    /// Called when the enabled state of the Graduation app changes.
    fn on_graduation_app_update(&self, enabled: bool);
}

/// The interface to the browser side of the Graduation app.
pub trait GraduationManager {
    /// The language tag of the device's current locale, in the form that
    /// Google web properties expect.
    fn get_language_code(&self) -> String;

    /// The storage partition for `context` and `storage_partition_config`.
    fn get_storage_partition(
        &self,
        context: &dyn BrowserContextRef,
        storage_partition_config: &StoragePartitionConfig,
    ) -> Option<Rc<dyn StoragePartitionRef>>;

    fn add_observer(&self, observer: &Rc<dyn GraduationManagerObserver>);

    fn remove_observer(&self, observer: &Rc<dyn GraduationManagerObserver>);

    /// Sets the clocks for browser tests, which fast-forward the time.
    fn set_clocks_for_testing(&self, clock: &dyn Clock, tick_clock: &dyn Clock);

    /// Resumes the timer after browser tests paused it.
    fn resume_timer_for_testing(&self);
}

interface_singleton!(GraduationManager, INSTANCE, assert);
