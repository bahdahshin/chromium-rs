// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/one_time_token_backend_notification.h`
//! and `.cc`.

use chromium_base::time::{Clock, Time, TimeTicks};

/// `one_time_tokens::EncryptedMessageReference`: a `base::StrongAlias` of a
/// string. The text is opaque to this code.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EncryptedMessageReference(pub String);

/// `one_time_tokens::OneTimeTokenBackendNotification`: the times of one
/// notification from the backend about a one-time token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OneTimeTokenBackendNotification {
    pub encrypted_message_reference: EncryptedMessageReference,
    pub otp_created_timestamp: Time,
    pub email_received_timestamp: Time,
    pub email_delivered_timestamp: Time,
    pub notification_sent_timestamp: Time,
    pub notification_received_timestamp: Time,
    pub notification_received_timeticks: TimeTicks,
}

/// `OneTimeTokenBackendNotification::EncryptedMessageReferenceProjection`: the
/// projection that gives the reference of a notification.
#[derive(Clone, Copy, Debug, Default)]
pub struct EncryptedMessageReferenceProjection;

impl EncryptedMessageReferenceProjection {
    /// `operator()`.
    pub fn call<'a>(
        &self,
        notification: &'a OneTimeTokenBackendNotification,
    ) -> &'a EncryptedMessageReference {
        &notification.encrypted_message_reference
    }
}

impl OneTimeTokenBackendNotification {
    /// `OneTimeTokenBackendNotification(EncryptedMessageReference)`: the
    /// notification is received now, by `clock`.
    pub fn new(encrypted_message_reference: EncryptedMessageReference, clock: &dyn Clock) -> Self {
        Self {
            encrypted_message_reference,
            notification_received_timestamp: clock.now(),
            notification_received_timeticks: clock.now_ticks(),
            ..Self::default()
        }
    }

    /// `OneTimeTokenBackendNotification(reference, ..., timeticks)`: all the
    /// times are given.
    #[allow(clippy::too_many_arguments)]
    pub fn with_timestamps(
        encrypted_message_reference: EncryptedMessageReference,
        otp_created_timestamp: Time,
        email_received_timestamp: Time,
        email_delivered_timestamp: Time,
        notification_sent_timestamp: Time,
        notification_received_timestamp: Time,
        notification_received_timeticks: TimeTicks,
    ) -> Self {
        Self {
            encrypted_message_reference,
            otp_created_timestamp,
            email_received_timestamp,
            email_delivered_timestamp,
            notification_sent_timestamp,
            notification_received_timestamp,
            notification_received_timeticks,
        }
    }
}
