// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/autofill_bubble_handler.{h,cc}`.
//!
//! The header has no unit tests.
//!
//! The controllers, the profile, the bubble and the web contents are classes
//! of other slices, so they are associated types of the trait.
//!
//! The header's `DECLARE_USER_DATA` and the `.cc`'s `DEFINE_USER_DATA` are
//! [`AutofillBubbleHandlerUserData`].

use std::any::Any;
use std::cell::RefCell;

/// `AutofillBubbleHandler`: receives calls from the controllers and shows the
/// autofill bubbles.
///
/// The C++ returns a non-owning `AutofillBubbleBase*`, which may be null.
/// Here each method returns `Option<Self::Bubble>`, where `Bubble` is the
/// handle that the implementation chooses. `None` is the null pointer.
/// Controllers passed as `std::unique_ptr` are `Box`es, and the others are
/// references.
pub trait AutofillBubbleHandler {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `AutofillBubbleBase`, as the handle returned to the controller.
    type Bubble;
    /// `AutofillProfile`.
    type AutofillProfile: ?Sized;
    /// `SaveCardBubbleController`.
    type SaveCardBubbleController: ?Sized;
    /// `IbanBubbleController`.
    type IbanBubbleController: ?Sized;
    /// `IbanBubbleType`.
    type IbanBubbleType;
    /// `OfferNotificationBubbleController`.
    type OfferNotificationBubbleController: ?Sized;
    /// `AutofillAiImportDataController`.
    type AutofillAiImportDataController: ?Sized;
    /// `SaveAddressBubbleController`.
    type SaveAddressBubbleController: ?Sized;
    /// `UpdateAddressBubbleController`.
    type UpdateAddressBubbleController: ?Sized;
    /// `FilledCardInformationBubbleController`.
    type FilledCardInformationBubbleController: ?Sized;
    /// `VirtualCardEnrollBubbleController`.
    type VirtualCardEnrollBubbleController: ?Sized;
    /// `MandatoryReauthBubbleController`.
    type MandatoryReauthBubbleController: ?Sized;
    /// `MandatoryReauthBubbleType`.
    type MandatoryReauthBubbleType;
    /// `OmniboxAutofillBubbleController`.
    type OmniboxAutofillBubbleController: ?Sized;
    /// `PaymentsChurnedUsersBubbleController`.
    type PaymentsChurnedUsersBubbleController: ?Sized;
    /// `WalletReminderNoticeBubbleController`.
    type WalletReminderNoticeBubbleController: ?Sized;

    fn show_save_credit_card_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::SaveCardBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_iban_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::IbanBubbleController,
        is_user_gesture: bool,
        bubble_type: Self::IbanBubbleType,
    ) -> Option<Self::Bubble>;

    fn show_offer_notification_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::OfferNotificationBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_save_autofill_ai_data_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::AutofillAiImportDataController,
    ) -> Option<Self::Bubble>;

    fn show_autofill_ai_local_save_notification(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::AutofillAiImportDataController,
    ) -> Option<Self::Bubble>;

    /// Opens a save address bubble. The bubble's lifecycle is controlled by its
    /// widget, and the controller must handle the widget closing to invalidate
    /// the returned handle, see `SaveAddressBubbleController::OnBubbleClosed()`.
    /// The bubble view takes ownership of the `controller`.
    fn show_save_address_profile_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: Box<Self::SaveAddressBubbleController>,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    /// Opens a promo bubble after an address save or update, offering to move
    /// the address to account store if the user signs in through the bubble.
    /// Invokes `on_bubble_closed_callback` once when the bubble closes.
    ///
    /// The C++ declares it only with `BUILDFLAG(ENABLE_DICE_SUPPORT)`. That
    /// flag is not in the source tree, so the method is declared in every build.
    fn show_address_sign_in_promo(
        &mut self,
        web_contents: &Self::WebContents,
        autofill_profile: &Self::AutofillProfile,
        on_bubble_closed_callback: Box<dyn FnOnce()>,
    ) -> Option<Self::Bubble>;

    /// Opens an update address bubble. The bubble's lifecycle is controlled by
    /// its widget, and the controller must handle the widget closing to
    /// invalidate the returned handle, see
    /// `UpdateAddressBubbleController::OnBubbleClosed()`. The bubble view takes
    /// ownership of the `controller`.
    fn show_update_address_profile_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: Box<Self::UpdateAddressBubbleController>,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_filled_card_information_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::FilledCardInformationBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_virtual_card_enroll_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::VirtualCardEnrollBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_virtual_card_enroll_confirmation_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::VirtualCardEnrollBubbleController,
    ) -> Option<Self::Bubble>;

    fn show_mandatory_reauth_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::MandatoryReauthBubbleController,
        is_user_gesture: bool,
        bubble_type: Self::MandatoryReauthBubbleType,
    ) -> Option<Self::Bubble>;

    fn show_save_card_confirmation_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::SaveCardBubbleController,
    ) -> Option<Self::Bubble>;

    fn show_save_iban_confirmation_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::IbanBubbleController,
    ) -> Option<Self::Bubble>;

    fn show_omnibox_autofill_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::OmniboxAutofillBubbleController,
    ) -> Option<Self::Bubble>;

    fn show_payments_churned_users_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::PaymentsChurnedUsersBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;

    fn show_payments_churned_users_confirmation_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::PaymentsChurnedUsersBubbleController,
    ) -> Option<Self::Bubble>;

    fn show_wallet_reminder_notice_bubble(
        &mut self,
        web_contents: &Self::WebContents,
        controller: &Self::WalletReminderNoticeBubbleController,
        is_user_gesture: bool,
    ) -> Option<Self::Bubble>;
}

/// The user data of `AutofillBubbleHandler`: `DECLARE_USER_DATA` and
/// `DEFINE_USER_DATA`. A window registers its handler in its
/// `UnownedUserDataHost` under this key, and `get` finds it there. The C++
/// `AutofillBubbleHandler::Get` is [`UserData::get`].
///
/// The handler is a trait with associated types, so it is not itself a value
/// that the host can hold. The value holds the handler as `dyn Any`, and
/// [`AutofillBubbleHandlerUserData::with`] gives it back as its concrete type.
pub struct AutofillBubbleHandlerUserData {
    handler: RefCell<Box<dyn Any>>,
}

impl AutofillBubbleHandlerUserData {
    /// Wraps `handler`, the handler of one window.
    pub fn new<H: AutofillBubbleHandler + 'static>(handler: H) -> Self {
        Self {
            handler: RefCell::new(Box::new(handler)),
        }
    }

    /// Calls `f` with the handler when the handler is of type `H`. Returns
    /// `None` when it is of another type, or when it is already in use, as it
    /// is during a call to `f` itself.
    pub fn with<H: 'static, R>(&self, f: impl FnOnce(&mut H) -> R) -> Option<R> {
        let mut handler = self.handler.try_borrow_mut().ok()?;
        let concrete = (*handler).downcast_mut::<H>()?;
        Some(f(concrete))
    }
}

ui_base_s3::user_data!(AutofillBubbleHandlerUserData);

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
    use ui_base_s3::scoped_unowned_user_data::{ScopedUnownedUserData, UserData};
    use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

    /// A handler that shows no bubble.
    struct NoBubbles;

    impl AutofillBubbleHandler for NoBubbles {
        type WebContents = ();
        type Bubble = ();
        type AutofillProfile = ();
        type SaveCardBubbleController = ();
        type IbanBubbleController = ();
        type IbanBubbleType = ();
        type OfferNotificationBubbleController = ();
        type AutofillAiImportDataController = ();
        type SaveAddressBubbleController = ();
        type UpdateAddressBubbleController = ();
        type FilledCardInformationBubbleController = ();
        type VirtualCardEnrollBubbleController = ();
        type MandatoryReauthBubbleController = ();
        type MandatoryReauthBubbleType = ();
        type OmniboxAutofillBubbleController = ();
        type PaymentsChurnedUsersBubbleController = ();
        type WalletReminderNoticeBubbleController = ();

        fn show_save_credit_card_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_iban_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
            _bubble_type: (),
        ) -> Option<()> {
            None
        }
        fn show_offer_notification_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_save_autofill_ai_data_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_autofill_ai_local_save_notification(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_save_address_profile_bubble(
            &mut self,
            _web_contents: &(),
            _controller: Box<()>,
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_address_sign_in_promo(
            &mut self,
            _web_contents: &(),
            _autofill_profile: &(),
            _on_bubble_closed_callback: Box<dyn FnOnce()>,
        ) -> Option<()> {
            None
        }
        fn show_update_address_profile_bubble(
            &mut self,
            _web_contents: &(),
            _controller: Box<()>,
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_filled_card_information_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_virtual_card_enroll_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_virtual_card_enroll_confirmation_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_mandatory_reauth_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
            _bubble_type: (),
        ) -> Option<()> {
            None
        }
        fn show_save_card_confirmation_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_save_iban_confirmation_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_omnibox_autofill_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_payments_churned_users_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
        fn show_payments_churned_users_confirmation_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
        ) -> Option<()> {
            None
        }
        fn show_wallet_reminder_notice_bubble(
            &mut self,
            _web_contents: &(),
            _controller: &(),
            _is_user_gesture: bool,
        ) -> Option<()> {
            None
        }
    }

    #[test]
    fn handler_registered_in_the_host_is_found_and_downcast() {
        let host = Rc::new(UnownedUserDataHost::new());
        let data = Rc::new(AutofillBubbleHandlerUserData::new(NoBubbles));
        let _scoped = ScopedUnownedUserData::new(Rc::clone(&host), Rc::downgrade(&data));
        let found = AutofillBubbleHandlerUserData::get(&host).expect("registered");
        assert!(found.with(|_: &mut NoBubbles| ()).is_some());
        // A handler of another type is not given out.
        assert!(found.with(|_: &mut u8| ()).is_none());
    }

    #[test]
    fn no_handler_is_found_in_an_empty_host() {
        let host = UnownedUserDataHost::new();
        assert!(AutofillBubbleHandlerUserData::get(&host).is_none());
    }

    #[test]
    fn handler_in_use_is_not_given_out_again() {
        let data = AutofillBubbleHandlerUserData::new(NoBubbles);
        let inner = data.with(|_: &mut NoBubbles| data.with(|_: &mut NoBubbles| ()));
        assert_eq!(inner, Some(None));
        assert_eq!(data.with(|_: &mut NoBubbles| ()), Some(()));
    }
}
