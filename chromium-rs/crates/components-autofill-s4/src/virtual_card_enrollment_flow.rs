// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/virtual_card_enrollment_flow.h`:
//! the enums of the virtual card enrollment flow.

/// The specific source that the virtual card enrollment process originated
/// from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VirtualCardEnrollmentSource {
    /// Default value, should never be used.
    #[default]
    None = 0,
    /// Offering VCN Enrollment after Upstream, i.e., saving a card to Google
    /// Payments.
    Upstream = 1,
    /// Offering VCN Enrollment after Downstream, i.e., unmasking a card from
    /// Google Payments.
    Downstream = 2,
    /// Offering VCN Enrollment from the payment methods settings page.
    SettingsPage = 3,
}

impl VirtualCardEnrollmentSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SettingsPage;
}

/// The request type of an `UpdateVirtualCardEnrollmentRequest`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VirtualCardEnrollmentRequestType {
    /// Default value, should never be used.
    #[default]
    None = 0,
    /// An enroll request.
    Enroll = 1,
    /// An unenroll request.
    Unenroll = 2,
}

impl VirtualCardEnrollmentRequestType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Unenroll;
}
