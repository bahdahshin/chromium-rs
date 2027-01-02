// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/bubble_controller_base.h`.
//!
//! [`BubbleControllerBase`] is the interface of the controllers of the Autofill
//! bubbles. The controllers are in other files.

use std::rc::Weak;

/// `autofill::BubbleType`: the kind of an Autofill bubble. The values are
/// persisted to logs: they are never renumbered and never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BubbleType {
    /// The save or update address bubble.
    SaveUpdateAddress = 0,
    /// The bubble for saving a new IBAN.
    SaveIban = 1,
    /// The bubble for saving or updating a credit card.
    SaveUpdateCard = 2,
    /// The bubble for saving or updating Autofill AI data.
    SaveUpdateAutofillAi = 3,
    /// The bubble for the confirmation of a virtual card enrollment.
    VirtualCardEnrollConfirmation = 4,
    /// The bubble for the mandatory reauth types.
    MandatoryReauth = 5,
    /// The bubble for offer notifications.
    OfferNotification = 6,
    /// The bubble for filled card information.
    FilledCardInformation = 7,
    /// The password related bubbles.
    Password = 8,
    /// The bubble for the walletable pass detection consent.
    WalletablePassConsent = 9,
    /// The bubble for saving a walletable pass.
    WalletablePassSave = 10,
    /// The bubble for Omnibox Autofill.
    OmniboxAutofill = 11,
    /// The bubble for payments churned users.
    PaymentsChurnedUsers = 12,
    /// The bubble for the Wallet reminder notice.
    WalletReminderNotice = 13,
    /// The bubble for the Gmail OTP opt-in.
    GmailOtpOptIn = 14,
    /// The post-save cross-device sign-in QR promo bubble.
    CrossDeviceSigninPromo = 15,
}

impl BubbleType {
    /// `BubbleType::kMaxValue`, which is `kCrossDeviceSigninPromo`.
    pub const MAX_VALUE: BubbleType = BubbleType::CrossDeviceSigninPromo;
}

/// `autofill::BubbleControllerBase`: the logic and state of one Autofill
/// bubble.
pub trait BubbleControllerBase {
    /// Tells the controller to show the bubble view.
    fn show_bubble(&mut self);

    /// Tells the controller to hide the bubble view. `initiated_by_bubble_manager`
    /// is true when the bubble manager started the hide.
    fn hide_bubble(&mut self, initiated_by_bubble_manager: bool);

    /// Tells the controller that its active or pending bubble was discarded, and
    /// will not be shown again: on a timeout, when it cannot be reshown, on a
    /// tab discard, or at teardown.
    fn on_bubble_discarded(&mut self);

    /// The `BubbleType` of the controller.
    fn get_bubble_type(&self) -> BubbleType;

    /// Whether the bubble is visible.
    fn is_showing_bubble(&self) -> bool;

    /// Whether the mouse is inside the bubble view.
    fn is_mouse_hovered(&self) -> bool;

    /// False when the data of the bubble is stale, or the flow is finished. The
    /// bubble manager checks this before it queues a bubble, and before it shows
    /// a queued one.
    fn can_be_reshown(&self) -> bool;

    /// Whether the bubble stays in the queue when its tab is hidden, so that it
    /// can appear again when the tab is shown. It is checked when the tab is
    /// hidden.
    fn should_reshow_on_tab_visible(&self) -> bool;

    /// The weak pointer to this controller. The implementation invalidates it as
    /// soon as the controller is dropped.
    fn get_bubble_controller_base_weak_ptr(&mut self) -> Weak<dyn BubbleControllerBase>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_type_values_are_the_logged_numbers() {
        assert_eq!(BubbleType::SaveUpdateAddress as u8, 0);
        assert_eq!(BubbleType::SaveIban as u8, 1);
        assert_eq!(BubbleType::SaveUpdateCard as u8, 2);
        assert_eq!(BubbleType::Password as u8, 8);
        assert_eq!(BubbleType::WalletablePassConsent as u8, 9);
        assert_eq!(BubbleType::WalletablePassSave as u8, 10);
        assert_eq!(BubbleType::GmailOtpOptIn as u8, 14);
        assert_eq!(BubbleType::CrossDeviceSigninPromo as u8, 15);
    }

    #[test]
    fn max_value_is_the_last_bubble_type() {
        assert_eq!(BubbleType::MAX_VALUE, BubbleType::CrossDeviceSigninPromo);
        assert_eq!(BubbleType::MAX_VALUE as u8, 15);
    }
}
