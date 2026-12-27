// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/disk_space_status.h`
//! and `.cc`.
//!
//! `DiskSpaceStatus` keeps its state in a shared cell, so that the callback
//! handed to the delegate can reach it through a `Weak` pointer, as the
//! C++ `WeakPtr` does. Callbacks run after the borrow of that state is
//! released, so they can call back into the status.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::byte_size::{gib, mib, ByteSize};
use crate::manifest_asset_manager_delegate::{FreeDiskSpaceCallback, ManifestMonitorDelegate};

/// `kOnDeviceModelCachesDiskSpaceCheck`. Whether on-device model session
/// creation is gated on sufficient disk space to build execution caches.
pub const ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK: Feature = Feature {
    name: "OnDeviceModelCachesDiskSpaceCheck",
    enabled_by_default: true,
};

/// The disk space required for on-device model install.
pub const DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL: ByteSize = gib(20);

/// The disk space required to retain the on-device model.
pub const DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_RETAIN: ByteSize = gib(5);

/// Whether there is enough free disk space to allow on-device model
/// installation.
pub const fn is_free_disk_space_sufficient_for_on_device_model_install(
    free_disk_space_bytes: ByteSize,
) -> bool {
    DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_INSTALL.in_bytes() <= free_disk_space_bytes.in_bytes()
}

/// Whether there is too little disk space to retain the on-device model
/// installation.
pub const fn is_free_disk_space_too_low_for_on_device_model_install(
    free_disk_space_bytes: ByteSize,
) -> bool {
    DISK_SPACE_REQUIRED_FOR_ON_DEVICE_MODEL_RETAIN.in_bytes() >= free_disk_space_bytes.in_bytes()
}

/// Whether there is too little disk space to build caches for the on-device
/// model installed. `features` is the feature list that the caller uses, as
/// C++ reads the global one. The parameter `free_space_mb_required_to_build_caches`
/// is read in MiB, and defaults to 10 GiB. A negative value counts as zero, as
/// `saturated_cast<uint64_t>` does.
pub fn is_free_disk_space_too_low_for_on_device_model_caches_build(
    features: &FeatureList,
    free_disk_space_bytes: ByteSize,
) -> bool {
    if !features.is_enabled(&ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK) {
        return false;
    }
    let default_mib = gib(10).in_mib();
    let required_mib = features
        .param(
            &ON_DEVICE_MODEL_CACHES_DISK_SPACE_CHECK,
            "free_space_mb_required_to_build_caches",
        )
        .and_then(string_to_int::<i32>)
        .map_or(default_mib, i64::from);
    mib(required_mib.max(0)) >= free_disk_space_bytes
}

/// TTL for disk space evaluation result.
pub const DISK_SPACE_FRESHNESS_THRESHOLD: TimeDelta = TimeDelta::from_secs(10);

/// Point-in-time snapshot of disk-space freshness and free space, captured
/// once per policy evaluation pass so every asset observes the same clock
/// read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub is_fresh: bool,
    pub free_space: Option<ByteSize>,
}

impl Snapshot {
    /// Compares against the last known `free_space` reading regardless of
    /// `is_fresh`, matching `DiskSpaceStatus::IsSufficientForOnDemandInstall()`.
    /// Callers gating new downloads should check `is_fresh` first.
    pub fn has_at_least(&self, required: ByteSize) -> bool {
        self.free_space.is_some_and(|free| free >= required)
    }
}

/// The state that callbacks from the delegate reach through a `Weak`.
struct State {
    clock: Rc<dyn Clock>,
    /// `on_refreshed_`, run after every evaluation.
    on_refreshed: Option<Rc<dyn Fn()>>,
    free_space: Option<ByteSize>,
    last_evaluated: TimeTicks,
    evaluation_pending: bool,
    requesting_disk_space: bool,
    callbacks: Vec<Box<dyn FnOnce()>>,
}

/// Tracks the available free disk space, its freshness TTL, and pending
/// evaluation callbacks.
pub struct DiskSpaceStatus<'a> {
    delegate: &'a dyn ManifestMonitorDelegate,
    state: Rc<RefCell<State>>,
}

impl<'a> DiskSpaceStatus<'a> {
    /// `DiskSpaceStatus(delegate, on_refreshed)`. The clock gives the time for
    /// the freshness TTL.
    pub fn new(
        delegate: &'a dyn ManifestMonitorDelegate,
        on_refreshed: Option<Rc<dyn Fn()>>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            delegate,
            state: Rc::new(RefCell::new(State {
                clock,
                on_refreshed,
                free_space: None,
                last_evaluated: TimeTicks::default(),
                evaluation_pending: false,
                requesting_disk_space: false,
                callbacks: Vec::new(),
            })),
        }
    }

    /// Ensures the disk space status is fresh. If already fresh, invokes
    /// `on_complete` (if any) immediately. Otherwise, starts an evaluation via
    /// the delegate (if one is not already pending) and queues `on_complete`
    /// to run after `on_refreshed` once the evaluation completes.
    ///
    /// # Panics
    ///
    /// Panics if the delegate runs the callback before it returns, as the C++
    /// `CHECK` does.
    pub fn ensure_evaluated(&self, on_complete: Option<Box<dyn FnOnce()>>) {
        if self.is_fresh() {
            if let Some(on_complete) = on_complete {
                on_complete();
            }
            return;
        }
        let start_evaluation = {
            let mut state = self.state.borrow_mut();
            if let Some(on_complete) = on_complete {
                state.callbacks.push(on_complete);
            }
            if state.evaluation_pending {
                false
            } else {
                state.evaluation_pending = true;
                state.requesting_disk_space = true;
                true
            }
        };
        if start_evaluation {
            let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
            let callback: FreeDiskSpaceCallback = Box::new(move |free_space| {
                if let Some(state) = weak.upgrade() {
                    on_disk_space_evaluated(&state, free_space);
                }
            });
            self.delegate.get_free_disk_space(callback);
            // Like `base::AutoReset`, clears the flag when the delegate call returns.
            self.state.borrow_mut().requesting_disk_space = false;
        }
    }

    /// Whether the last evaluation is younger than the freshness threshold.
    pub fn is_fresh(&self) -> bool {
        let state = self.state.borrow();
        let last = state.last_evaluated;
        !last.is_null() && (state.clock.now_ticks() - last) < DISK_SPACE_FRESHNESS_THRESHOLD
    }

    pub fn is_evaluation_pending(&self) -> bool {
        self.state.borrow().evaluation_pending
    }

    pub fn is_sufficient_for_on_demand_install(&self) -> bool {
        self.state
            .borrow()
            .free_space
            .is_some_and(is_free_disk_space_sufficient_for_on_device_model_install)
    }

    pub fn get_snapshot(&self) -> Snapshot {
        Snapshot {
            is_fresh: self.is_fresh(),
            free_space: self.state.borrow().free_space,
        }
    }

    pub fn free_space(&self) -> Option<ByteSize> {
        self.state.borrow().free_space
    }
}

/// `DiskSpaceStatus::OnDiskSpaceEvaluated`.
fn on_disk_space_evaluated(state: &RefCell<State>, free_space: Option<ByteSize>) {
    let (on_refreshed, callbacks) = {
        let mut state = state.borrow_mut();
        assert!(
            !state.requesting_disk_space,
            "ManifestMonitorDelegate::GetFreeDiskSpace() must invoke its callback asynchronously."
        );
        state.evaluation_pending = false;
        state.free_space = free_space;
        state.last_evaluated = state.clock.now_ticks();
        (
            state.on_refreshed.clone(),
            std::mem::take(&mut state.callbacks),
        )
    };
    if let Some(on_refreshed) = on_refreshed {
        on_refreshed();
    }
    for callback in callbacks {
        callback();
    }
}

#[cfg(test)]
mod tests;
