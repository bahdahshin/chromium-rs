// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/page_action/page_action_icon_type.h`.
//!
//! The values are persisted, so they keep their C++ numbers. The deprecated
//! values are left out, as their numbers are not reused.

/// `PageActionIconType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PageActionIconType {
    BookmarkStar = 0,
    CookieControls = 2,
    FileSystemAccess = 3,
    Find = 4,
    MemorySaver = 5,
    IntentPicker = 6,
    ManagePasswords = 8,
    PaymentsOfferNotification = 9,
    PwaInstall = 11,
    AutofillAddress = 14,
    SaveCard = 15,
    Translate = 20,
    VirtualCardEnroll = 21,
    FilledCardInformation = 22,
    Zoom = 23,
    MandatoryReauth = 25,
    PriceInsights = 26,
    LensOverlay = 29,
    Discounts = 30,
    OptimizationGuide = 31,
    LensOverlayHomework = 34,
    AiMode = 35,
    ReadingMode = 36,
    ContextualSidePanel = 37,
    JsOptimizations = 38,
    Indigo = 40,
    Federation = 41,
    Glic = 42,
    AnchoredContextualCue = 43,
    AutofillPayment = 45,
    MultistepFilter = 46,
    PaymentsChurnedUsers = 47,
    FakePageActionForDebug = 48,
    WalletReminderNotice = 49,
    GmailOtpOptIn = 50,
    OnDeviceAi = 51,
}

impl PageActionIconType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OnDeviceAi;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_persisted() {
        assert_eq!(PageActionIconType::BookmarkStar as i32, 0);
        assert_eq!(PageActionIconType::Translate as i32, 20);
        assert_eq!(PageActionIconType::OnDeviceAi as i32, 51);
        assert_eq!(
            PageActionIconType::MAX_VALUE,
            PageActionIconType::OnDeviceAi
        );
    }
}
