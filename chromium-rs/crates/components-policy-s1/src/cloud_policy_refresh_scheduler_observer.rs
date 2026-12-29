// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observer of the events of the cloud policy refresh scheduler.
//!
//! Ports `components/policy/core/common/cloud/cloud_policy_refresh_scheduler_observer.h`.

/// Callbacks for policy refresh scheduler events. The scheduler type is not
/// part of this crate, so it is a parameter.
pub trait CloudPolicyRefreshSchedulerObserver<Scheduler: ?Sized> {
    /// Called before each attempt to fetch policy.
    fn on_fetch_attempt(&self, scheduler: &Scheduler);

    /// Called upon refresh scheduler destruction.
    fn on_refresh_scheduler_destruction(&self, scheduler: &Scheduler);
}
