// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `chromeos/ash/components/carrier_lock/fcm_topic_subscriber.h` and
//! `chromeos/ash/components/carrier_lock/psm_claim_verifier.h`. Both are interfaces
//! with virtual methods, so both are traits. The implementations are in
//! `fcm_topic_subscriber_impl` and `psm_claim_verifier_impl`, which no slice of this
//! port has.

use std::cell::Cell;

use chromeos_ash_s2::carrier_lock_common::Callback;

/// `ash::carrier_lock::FcmTopicSubscriber`: registers with Firebase Cloud Messaging,
/// and subscribes to a topic that announces carrier lock changes.
pub trait FcmTopicSubscriber {
    /// The flag that the protected `is_testing_` member of C++ holds.
    fn testing_flag(&self) -> &Cell<bool>;

    /// Sets the initialization of the notification handler. `notification` runs with
    /// `from_topic`, as `NotificationCallback` does.
    fn initialize(&self, notification: Box<dyn Fn(bool)>) -> bool;

    /// Registers to FCM and requests a token.
    fn request_token(&self, callback: Callback);

    /// Verifies the token and subscribes to the notification topic.
    fn subscribe_topic(&self, topic: &str, callback: Callback);

    /// The token received in the response.
    fn token(&self) -> String;

    /// `set_is_testing`.
    fn set_is_testing(&self, testing: bool) {
        self.testing_flag().set(testing);
    }

    /// `is_testing`.
    fn is_testing(&self) -> bool {
        self.testing_flag().get()
    }
}

/// `ash::carrier_lock::PsmClaimVerifier`: asks the Private Set Membership service
/// whether the cellular modem should be locked to a carrier.
pub trait PsmClaimVerifier {
    /// The flag that the protected `is_testing_` member of C++ holds.
    fn testing_flag(&self) -> &Cell<bool>;

    /// Sends a request to the PSM server. The result is success or an error code.
    fn check_psm_claim(&self, serial: &str, manufacturer: &str, model: &str, callback: Callback);

    /// Whether the device belongs to the carrier lock group.
    fn get_membership(&self) -> bool;

    /// `set_testing`.
    fn set_testing(&self, testing: bool) {
        self.testing_flag().set(testing);
    }

    /// `is_testing`.
    fn is_testing(&self) -> bool {
        self.testing_flag().get()
    }
}
