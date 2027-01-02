// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_v2_enroller.{h,cc}`.
//!
//! `CryptAuthV2Enroller` is an abstract class. The attempt itself is done by
//! the implementation of [`CryptAuthV2Enroller::on_attempt_started`]. The
//! protos `cryptauthv2::ClientMetadata` and `ClientAppMetadata` are not in any
//! crate, so they are the type parameters `M` and `A`. The directive is `D`.

use chromeos_ash_s36::cryptauth_enrollment_result::CryptAuthEnrollmentResult;
use chromeos_ash_s37::cryptauth_v2::PolicyReference;

/// `EnrollmentAttemptFinishedCallback`.
pub type EnrollmentAttemptFinishedCallback<D> = Box<dyn FnOnce(&CryptAuthEnrollmentResult<D>)>;

/// The state that every enroller keeps: the callback of the attempt, and
/// whether `Enroll()` was called.
pub struct CryptAuthV2EnrollerState<D> {
    callback: Option<EnrollmentAttemptFinishedCallback<D>>,
    was_enroll_called: bool,
}

impl<D> Default for CryptAuthV2EnrollerState<D> {
    fn default() -> Self {
        Self {
            callback: None,
            was_enroll_called: false,
        }
    }
}

impl<D> CryptAuthV2EnrollerState<D> {
    /// `OnAttemptFinished()`: runs the callback with the result. The callback
    /// must be set.
    pub fn on_attempt_finished(&mut self, enrollment_result: &CryptAuthEnrollmentResult<D>) {
        debug_assert!(self.callback.is_some());
        if let Some(callback) = self.callback.take() {
            callback(enrollment_result);
        }
    }
}

/// `CryptAuthV2Enroller`.
pub trait CryptAuthV2Enroller<M, A, D> {
    /// The state that the implementation keeps.
    fn enroller_state(&mut self) -> &mut CryptAuthV2EnrollerState<D>;

    /// `OnAttemptStarted()`: the implementation makes the enrollment attempt.
    /// It reports the outcome with [`CryptAuthV2EnrollerState::on_attempt_finished`].
    fn on_attempt_started(
        &mut self,
        client_metadata: &M,
        client_app_metadata: &A,
        client_directive_policy_reference: Option<&PolicyReference>,
    );

    /// `Enroll()`. May be called only once.
    fn enroll(
        &mut self,
        client_metadata: &M,
        client_app_metadata: &A,
        client_directive_policy_reference: Option<&PolicyReference>,
        callback: EnrollmentAttemptFinishedCallback<D>,
    ) {
        debug_assert!(!self.enroller_state().was_enroll_called);
        self.enroller_state().was_enroll_called = true;
        self.enroller_state().callback = Some(callback);
        self.on_attempt_started(
            client_metadata,
            client_app_metadata,
            client_directive_policy_reference,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s36::cryptauth_enrollment_result::ResultCode;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeEnroller {
        state: CryptAuthV2EnrollerState<u32>,
        attempts: Vec<(u32, u32)>,
    }

    impl CryptAuthV2Enroller<u32, u32, u32> for FakeEnroller {
        fn enroller_state(&mut self) -> &mut CryptAuthV2EnrollerState<u32> {
            &mut self.state
        }

        fn on_attempt_started(
            &mut self,
            client_metadata: &u32,
            client_app_metadata: &u32,
            _policy: Option<&PolicyReference>,
        ) {
            self.attempts.push((*client_metadata, *client_app_metadata));
            let result =
                CryptAuthEnrollmentResult::new(ResultCode::SuccessNewKeysEnrolled, Some(7));
            self.state.on_attempt_finished(&result);
        }
    }

    #[test]
    fn enroll_runs_attempt_and_callback() {
        let seen = Rc::new(RefCell::new(None));
        let seen_in_callback = Rc::clone(&seen);
        let mut enroller = FakeEnroller::default();
        enroller.enroll(
            &1,
            &2,
            None,
            Box::new(move |result| {
                *seen_in_callback.borrow_mut() = Some(result.client_directive().copied());
            }),
        );
        assert_eq!(enroller.attempts, vec![(1, 2)]);
        assert_eq!(*seen.borrow(), Some(Some(7)));
    }
}
