// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/enrollment_handler.h`: the interface of
//! the handler of the enrollment into a security domain.
//!
//! This file has only the interface. The UMA outcome enums are in a header that
//! no crate has, so the trait takes them as associated types.

/// `EnrollmentHandler::CanEnrollCallback`.
pub type CanEnrollCallback<Outcome> = Box<dyn FnOnce(bool, Outcome)>;

/// `EnrollmentHandler::EnrollCallback`.
pub type EnrollCallback<Outcome> = Box<dyn FnOnce(&[u8], i32, Outcome)>;

/// `EnrollmentHandler`.
pub trait EnrollmentHandler {
    /// `TrustedVaultCanEnrollOutcomeForUMA`, which the caller chooses.
    type CanEnrollOutcome;
    /// `TrustedVaultEnrollOutcomeForUMA`, which the caller chooses.
    type EnrollOutcome;

    /// Asynchronously checks whether the account can be enrolled into the
    /// security domain without user interaction. Concurrent calls are supported.
    ///
    /// The callback receives `true` if the account is eligible for
    /// non-interactive enrollment, or `false` otherwise, along with the outcome
    /// for metric recording.
    fn can_enroll(&mut self, callback: CanEnrollCallback<Self::CanEnrollOutcome>);

    /// Initiates enrollment (factor registration and vault key rotation).
    ///
    /// The callback receives the newly rotated vault key and its version on
    /// success, or an empty vector and -1 on failure (including if another
    /// `enroll` call is already in flight), along with the outcome for metric
    /// recording.
    fn enroll(&mut self, callback: EnrollCallback<Self::EnrollOutcome>);
}
