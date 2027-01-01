// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a Bsd-style license that can be
// found in the License file.

//! Port of `chrome/browser/ui/views/autofill/payments/dialog_view_ids.h`.

/// `autofill::DialogViewId`. The values are the positions in the list, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogViewId {
    ViewIdNone = 0,
    MainContentViewLocal,
    MainContentViewUpload,
    FootnoteView,
    LegalMessageView,
    SignInPromoView,
    ManageCardsView,
    ManageIbansView,
    ExpirationDateView,
    UserInformationView,
    SignInView,
    MainContentViewMigrationBubble,
    MainContentViewMigrationOfferDialog,
    SavePaymentMethodAndVirtualCardEnrollConfirmationBubbleViews,
    OkButton,
    CancelButton,
    CloseButton,
    ManageCardsButton,
    ManageIbansButton,
    LearnMoreLink,
    CardholderNameTextfield,
    NicknameTextfield,
    CardholderNameTooltip,
    UploadExplanationTooltip,
    ExpirationDateDropboxMonth,
    ExpirationDateDropboxYear,
    ExpirationDateLabel,
    NicknameLabel,
    DescriptionLabel,
    SettingsLabel,
    LoadingThrobber,
    BubbleTitleIcon,
    GpayPillIcon,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_count_up_from_zero() {
        assert_eq!(DialogViewId::ViewIdNone as i32, 0);
        assert_eq!(DialogViewId::MainContentViewLocal as i32, 1);
        assert_eq!(DialogViewId::SignInView as i32, 10);
        assert_eq!(DialogViewId::OkButton as i32, 14);
        assert_eq!(DialogViewId::GpayPillIcon as i32, 32);
    }
}
