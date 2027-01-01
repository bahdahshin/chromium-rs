// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/one_time_tokens/otp_source.h`:
//! the interface of the tab-scoped OTP sources (SMS and Gmail) that the
//! coordinator owns. The header has no `.cc`.
//!
//! The types of the OTP candidates and targets are in the autofill code, which
//! no crate of this workspace has, so they are associated types.

use std::rc::Weak;

/// `autofill::OtpSource::Observer`.
pub trait OtpSourceObserver {
    type Target;
    type Candidate;
    type RetrievalError;

    /// A new candidate, or a retrieval error, arrived from the source. A `None`
    /// target means that the candidate applies to the active target.
    fn on_source_candidate_available(
        &self,
        target: Option<Self::Target>,
        candidate_or_error: Result<Self::Candidate, Self::RetrievalError>,
    );
}

/// `autofill::OtpSource`.
pub trait OtpSource {
    type Target;
    type Candidate;
    type TokenIdentity;
    type Origin;
    type RetrievalError;
    type Observer: OtpSourceObserver<
            Target = Self::Target,
            Candidate = Self::Candidate,
            RetrievalError = Self::RetrievalError,
        > + ?Sized;

    /// Starts or renews listening for `target`. Idempotent while listening for
    /// the same origin and channel.
    fn start(&mut self, target: &Self::Target);

    /// Stops the subscriptions. Cached OTPs stay until they expire, unless they
    /// are cleared.
    fn stop(&mut self);

    /// Stops the subscriptions and clears the cached OTPs of `origin`, and
    /// keeps the others. The default does nothing, as the C++ default does.
    fn stop_listening_for_origin(&mut self, _origin: &Self::Origin) {}

    /// The unconsumed OTP candidates for `target`.
    fn get_available(&self, target: &Self::Target) -> Vec<Self::Candidate>;

    /// Marks `identity` as consumed, so that it is not offered again.
    fn mark_consumed(&mut self, identity: &Self::TokenIdentity);

    /// Clears the cached OTPs of `origin`.
    fn clear_verified_cache_for_origin(&mut self, origin: &Self::Origin);

    /// Sets or clears the observer. The source keeps a weak pointer, so an
    /// observer that is gone is not notified.
    fn set_observer(&mut self, observer: Option<Weak<Self::Observer>>);
}
