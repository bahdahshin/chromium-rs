// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/invalidations/fcm_registration_token_observer.h`.

/// `FCMRegistrationTokenObserver`: told about each change of the FCM
/// registration token.
pub trait FcmRegistrationTokenObserver {
    /// `OnFCMRegistrationTokenChanged`.
    fn on_fcm_registration_token_changed(&mut self);
}
