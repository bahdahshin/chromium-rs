// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_scheduler.{h,cc}`.
//!
//! `CryptAuthScheduler` is an interface: the pure virtual methods are trait
//! methods, and the delegates, which the C++ keeps as `base::WeakPtr`, are kept
//! in [`SchedulerDelegates`] as `Weak` references. The C++ proto
//! `cryptauthv2::ClientMetadata` is not in the source tree of any crate, so it
//! is the type parameter `M`. The directive of the results is `D`.

use std::rc::Weak;

use chromeos_ash_s36::cryptauth_device_sync_result::CryptAuthDeviceSyncResult;
use chromeos_ash_s36::cryptauth_enrollment_result::CryptAuthEnrollmentResult;
use chromeos_ash_s37::cryptauth_v2::{ClientMetadata_InvocationReason, PolicyReference};
use chromium_base::time::{Time, TimeDelta};

/// `CryptAuthScheduler::EnrollmentDelegate`.
pub trait EnrollmentDelegate<M> {
    /// `OnEnrollmentRequested()`.
    fn on_enrollment_requested(
        &self,
        client_metadata: &M,
        client_directive_policy_reference: Option<&PolicyReference>,
    );
}

/// `CryptAuthScheduler::DeviceSyncDelegate`.
pub trait DeviceSyncDelegate<M> {
    /// `OnDeviceSyncRequested()`.
    fn on_device_sync_requested(&self, client_metadata: &M);
}

/// The delegates that the scheduler notifies. A delegate that has been dropped
/// counts as absent, as an invalidated `base::WeakPtr` does in the C++.
pub struct SchedulerDelegates<M> {
    enrollment_delegate: Option<Weak<dyn EnrollmentDelegate<M>>>,
    device_sync_delegate: Option<Weak<dyn DeviceSyncDelegate<M>>>,
}

impl<M> Default for SchedulerDelegates<M> {
    fn default() -> Self {
        Self {
            enrollment_delegate: None,
            device_sync_delegate: None,
        }
    }
}

impl<M> SchedulerDelegates<M> {
    /// `HasEnrollmentSchedulingStarted()`.
    pub fn has_enrollment_scheduling_started(&self) -> bool {
        self.enrollment_delegate
            .as_ref()
            .is_some_and(|delegate| delegate.strong_count() > 0)
    }

    /// `HasDeviceSyncSchedulingStarted()`.
    pub fn has_device_sync_scheduling_started(&self) -> bool {
        self.device_sync_delegate
            .as_ref()
            .is_some_and(|delegate| delegate.strong_count() > 0)
    }

    /// `NotifyEnrollmentRequested()`: does nothing if no delegate is set.
    pub fn notify_enrollment_requested(
        &self,
        client_metadata: &M,
        client_directive_policy_reference: Option<&PolicyReference>,
    ) {
        if let Some(delegate) = self.enrollment_delegate.as_ref().and_then(Weak::upgrade) {
            delegate.on_enrollment_requested(client_metadata, client_directive_policy_reference);
        }
    }

    /// `NotifyDeviceSyncRequested()`: does nothing if no delegate is set.
    pub fn notify_device_sync_requested(&self, client_metadata: &M) {
        if let Some(delegate) = self.device_sync_delegate.as_ref().and_then(Weak::upgrade) {
            delegate.on_device_sync_requested(client_metadata);
        }
    }
}

/// `CryptAuthScheduler`.
pub trait CryptAuthScheduler<M, D> {
    /// The delegates that the implementation keeps.
    fn scheduler_delegates(&self) -> &SchedulerDelegates<M>;

    /// The delegates that the implementation keeps, for changing them.
    fn scheduler_delegates_mut(&mut self) -> &mut SchedulerDelegates<M>;

    /// `OnEnrollmentSchedulingStarted()`. Does nothing by default.
    fn on_enrollment_scheduling_started(&mut self) {}

    /// `OnDeviceSyncSchedulingStarted()`. Does nothing by default.
    fn on_device_sync_scheduling_started(&mut self) {}

    /// `StartEnrollmentScheduling()`. The delegate must be alive.
    fn start_enrollment_scheduling(
        &mut self,
        enrollment_delegate: Weak<dyn EnrollmentDelegate<M>>,
    ) {
        debug_assert!(!self
            .scheduler_delegates()
            .has_enrollment_scheduling_started());
        debug_assert!(enrollment_delegate.strong_count() > 0);
        self.scheduler_delegates_mut().enrollment_delegate = Some(enrollment_delegate);
        self.on_enrollment_scheduling_started();
    }

    /// `StartDeviceSyncScheduling()`. The delegate must be alive.
    fn start_device_sync_scheduling(
        &mut self,
        device_sync_delegate: Weak<dyn DeviceSyncDelegate<M>>,
    ) {
        debug_assert!(!self
            .scheduler_delegates()
            .has_device_sync_scheduling_started());
        debug_assert!(device_sync_delegate.strong_count() > 0);
        self.scheduler_delegates_mut().device_sync_delegate = Some(device_sync_delegate);
        self.on_device_sync_scheduling_started();
    }

    /// `HasEnrollmentSchedulingStarted()`.
    fn has_enrollment_scheduling_started(&self) -> bool {
        self.scheduler_delegates()
            .has_enrollment_scheduling_started()
    }

    /// `HasDeviceSyncSchedulingStarted()`.
    fn has_device_sync_scheduling_started(&self) -> bool {
        self.scheduler_delegates()
            .has_device_sync_scheduling_started()
    }

    /// `RequestEnrollment()`.
    fn request_enrollment(
        &mut self,
        invocation_reason: ClientMetadata_InvocationReason,
        session_id: Option<String>,
    );

    /// `RequestDeviceSync()`.
    fn request_device_sync(
        &mut self,
        invocation_reason: ClientMetadata_InvocationReason,
        session_id: Option<String>,
    );

    /// `HandleEnrollmentResult()`.
    fn handle_enrollment_result(&mut self, enrollment_result: &CryptAuthEnrollmentResult<D>);

    /// `HandleDeviceSyncResult()`.
    fn handle_device_sync_result(&mut self, device_sync_result: &CryptAuthDeviceSyncResult<D>);

    /// `GetLastSuccessfulEnrollmentTime()`.
    fn get_last_successful_enrollment_time(&self) -> Option<Time>;

    /// `GetLastSuccessfulDeviceSyncTime()`.
    fn get_last_successful_device_sync_time(&self) -> Option<Time>;

    /// `GetRefreshPeriod()`.
    fn get_refresh_period(&self) -> TimeDelta;

    /// `GetTimeToNextEnrollmentRequest()`.
    fn get_time_to_next_enrollment_request(&self) -> Option<TimeDelta>;

    /// `GetTimeToNextDeviceSyncRequest()`.
    fn get_time_to_next_device_sync_request(&self) -> Option<TimeDelta>;

    /// `IsWaitingForEnrollmentResult()`.
    fn is_waiting_for_enrollment_result(&self) -> bool;

    /// `IsWaitingForDeviceSyncResult()`.
    fn is_waiting_for_device_sync_result(&self) -> bool;

    /// `GetNumConsecutiveEnrollmentFailures()`.
    fn get_num_consecutive_enrollment_failures(&self) -> usize;

    /// `GetNumConsecutiveDeviceSyncFailures()`.
    fn get_num_consecutive_device_sync_failures(&self) -> usize;
}
