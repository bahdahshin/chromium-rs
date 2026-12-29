// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types of the desktop-to-mobile promos, from
//! `components/desktop_to_mobile_promos/promos_types.h`.

/// `PromoType`: the feature that a promo highlights. The values are persisted to
/// sync protos, so they are never renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PromoType {
    Password = 1,
    Address = 2,
    Payment = 3,
    EnhancedBrowsing = 4,
    Lens = 5,
    TabGroups = 6,
    PriceTracking = 7,
    Safety = 8,
}

impl PromoType {
    /// `PromoType::kMaxValue`.
    pub const MAX_VALUE: PromoType = PromoType::Safety;
}

/// `BubbleType`: a promo bubble either shows a QR code, or is a reminder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BubbleType {
    QRCode,
    Reminder,
    ReminderConfirmation,
}
