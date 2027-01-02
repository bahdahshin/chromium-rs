// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/save_payment_method_and_virtual_card_enroll_confirmation_ui_params.h`
//! and `.cc`.
//!
//! The strings are UTF-16, as in the C++ `std::u16string`, so they are
//! `Vec<u16>`. The `IDS_*` resource ids are numbers given out at build time, so
//! they are the variants of [`StringId`], and the text lookup is the trait
//! [`UiStrings`]. The feature flag is read from the [`FeatureList`] that the
//! caller passes in.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_autofill_s3::autofill_payments_features::AUTOFILL_ENABLE_WALLET_BRANDING_V2;

/// The resource ids of the strings that these parameters use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringId {
    AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText,
    AutofillSaveCardConfirmationSuccessTitleText,
    AutofillSaveCardToWalletConfirmationSuccessDescriptionTextV2,
    AutofillSaveCardToWalletConfirmationSuccessDescriptionText,
    AutofillSaveCardholderNameConfirmationSuccessTitleText,
    AutofillSaveCardholderNameConfirmationSuccessDescriptionText,
    AutofillSaveCardholderNameConfirmationFailureTitleText,
    AutofillSaveCardholderNameConfirmationFailureDescriptionText,
    AutofillVirtualCardEnrollConfirmationSuccessTitleText,
    AutofillVirtualCardEnrollConfirmationSuccessDescriptionText,
    AutofillChurnedUsersConfirmationBubbleDescription,
    AutofillChurnedUsersConfirmationBubbleLinkText,
    AutofillChurnedUsersConfirmationBubbleTitle,
    AutofillSaveCardConfirmationFailureTitleText,
    AutofillSaveCardToWalletConfirmationFailureDescriptionText,
    AutofillVirtualCardEnrollConfirmationFailureTitleText,
    AutofillVirtualCardEnrollConfirmationFailureDescriptionText,
    AutofillSaveIbanConfirmationSuccessTitleText,
    AutofillSaveIbanToWalletConfirmationSuccessDescriptionText,
    AutofillSaveIbanConfirmationFailureTitleText,
    AutofillSaveIbanToWalletConfirmationFailureDescriptionText,
    AutofillSaveIbanToWalletConfirmationFailureHitMaxStrikeDescriptionText,
}

/// `l10n_util`: the text of a resource, in UTF-16.
pub trait UiStrings {
    /// `l10n_util::GetStringUTF16(id)`.
    fn get_string_utf16(&self, id: StringId) -> Vec<u16>;

    /// `l10n_util::GetStringFUTF16(id, replacement)`: the text with its one
    /// placeholder replaced by `replacement`.
    fn get_string_f_utf16(&self, id: StringId, replacement: &[u16]) -> Vec<u16>;
}

/// `SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::DescriptionTextLinkStart`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptionTextLinkStart(pub usize);

/// `SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::DescriptionTextLinkEnd`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptionTextLinkEnd(pub usize);

/// The range of the link in the description, and the callback of the link.
pub type DescriptionTextLinkRangeAndCallback = (
    DescriptionTextLinkStart,
    DescriptionTextLinkEnd,
    Rc<dyn Fn()>,
);

/// The parameters of the confirmation dialog of a save or enrollment.
#[derive(Clone)]
pub struct SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams {
    pub is_success: bool,
    /// Whether the Google Wallet logo is shown next to the title. Applies to both
    /// success and failure confirmations, depending on the situation.
    pub should_display_wallet_logo: bool,
    pub title_text: Vec<u16>,
    pub description_text: Vec<u16>,
    pub failure_ok_button_text: Vec<u16>,
    /// The range of the link in `description_text`, and the callback of the
    /// link. `base::RepeatingClosure` is `Rc<dyn Fn()>`.
    pub description_text_link_range_and_callback: Option<DescriptionTextLinkRangeAndCallback>,
}

/// `std::u16string::find`: the index of the first occurrence of `needle`. An
/// empty needle is found at 0.
fn find_utf16(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

impl SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams {
    fn new(
        strings: &dyn UiStrings,
        is_success: bool,
        should_display_wallet_logo: bool,
        title_text: Vec<u16>,
        description_text: Vec<u16>,
        description_text_link_range_and_callback: Option<DescriptionTextLinkRangeAndCallback>,
    ) -> Self {
        let failure_ok_button_text = if is_success {
            Vec::new()
        } else {
            strings.get_string_utf16(
                StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText,
            )
        };
        Self {
            is_success,
            should_display_wallet_logo,
            title_text,
            description_text,
            failure_ok_button_text,
            description_text_link_range_and_callback,
        }
    }

    /// The success confirmation for a saved card. The description depends on
    /// `kAutofillEnableWalletBrandingV2` in `features`.
    pub fn create_for_save_card_success(
        strings: &dyn UiStrings,
        features: &FeatureList,
        is_for_save_and_fill: bool,
    ) -> Self {
        let description_id = if features.is_enabled(&AUTOFILL_ENABLE_WALLET_BRANDING_V2) {
            StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionTextV2
        } else {
            StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionText
        };
        Self::new(
            strings,
            true,
            !is_for_save_and_fill,
            strings.get_string_utf16(StringId::AutofillSaveCardConfirmationSuccessTitleText),
            strings.get_string_utf16(description_id),
            None,
        )
    }

    /// The success confirmation for a cardholder name update.
    pub fn create_for_save_cardholder_name_success(strings: &dyn UiStrings) -> Self {
        Self::new(
            strings,
            true,
            true,
            strings
                .get_string_utf16(StringId::AutofillSaveCardholderNameConfirmationSuccessTitleText),
            strings.get_string_utf16(
                StringId::AutofillSaveCardholderNameConfirmationSuccessDescriptionText,
            ),
            None,
        )
    }

    /// The failure confirmation for a cardholder name update. There is no local
    /// fallback, so the Google Wallet logo is still shown.
    pub fn create_for_save_cardholder_name_failure(strings: &dyn UiStrings) -> Self {
        Self::new(
            strings,
            false,
            true,
            strings
                .get_string_utf16(StringId::AutofillSaveCardholderNameConfirmationFailureTitleText),
            strings.get_string_utf16(
                StringId::AutofillSaveCardholderNameConfirmationFailureDescriptionText,
            ),
            None,
        )
    }

    /// The success confirmation for a virtual card enrollment. It is a
    /// server-side action with no local fallback, so the Google Wallet logo is
    /// shown.
    pub fn create_for_virtual_card_success(strings: &dyn UiStrings) -> Self {
        Self::new(
            strings,
            true,
            true,
            strings
                .get_string_utf16(StringId::AutofillVirtualCardEnrollConfirmationSuccessTitleText),
            strings.get_string_utf16(
                StringId::AutofillVirtualCardEnrollConfirmationSuccessDescriptionText,
            ),
            None,
        )
    }

    /// The success confirmation for a churned user who accepts. The link text
    /// is found in the description, and the range of the link is stored with
    /// the callback.
    ///
    /// # Panics
    ///
    /// Panics if the link text is not in the description, as the C++ `CHECK`
    /// does. The texts come from the resources, so this does not happen with
    /// them.
    pub fn create_for_churned_users_acceptance_success(
        strings: &dyn UiStrings,
        link_callback: Rc<dyn Fn()>,
    ) -> Self {
        let link_text =
            strings.get_string_utf16(StringId::AutofillChurnedUsersConfirmationBubbleLinkText);
        let description = strings.get_string_f_utf16(
            StringId::AutofillChurnedUsersConfirmationBubbleDescription,
            &link_text,
        );
        let link_start = find_utf16(&description, &link_text);
        assert!(
            link_start.is_some(),
            "the link text is not in the description"
        );
        let link_start = link_start.unwrap_or(0);
        let link_end = link_start + link_text.len();
        Self::new(
            strings,
            true,
            false,
            strings.get_string_utf16(StringId::AutofillChurnedUsersConfirmationBubbleTitle),
            description,
            Some((
                DescriptionTextLinkStart(link_start),
                DescriptionTextLinkEnd(link_end),
                link_callback,
            )),
        )
    }

    /// The failure confirmation for a card upload. A failed upload falls back
    /// to saving the card on the device, so the Google Wallet logo is not shown.
    pub fn create_for_save_card_failure(strings: &dyn UiStrings) -> Self {
        Self::new(
            strings,
            false,
            false,
            strings.get_string_utf16(StringId::AutofillSaveCardConfirmationFailureTitleText),
            strings.get_string_utf16(
                StringId::AutofillSaveCardToWalletConfirmationFailureDescriptionText,
            ),
            None,
        )
    }

    /// The failure confirmation for a virtual card enrollment. There is no local
    /// fallback, so the Google Wallet logo is still shown.
    pub fn create_for_virtual_card_failure(strings: &dyn UiStrings, card_label: &[u16]) -> Self {
        Self::new(
            strings,
            false,
            true,
            strings
                .get_string_utf16(StringId::AutofillVirtualCardEnrollConfirmationFailureTitleText),
            strings.get_string_f_utf16(
                StringId::AutofillVirtualCardEnrollConfirmationFailureDescriptionText,
                card_label,
            ),
            None,
        )
    }

    /// The success confirmation for an IBAN.
    pub fn create_for_save_iban_success(strings: &dyn UiStrings) -> Self {
        Self::new(
            strings,
            true,
            true,
            strings.get_string_utf16(StringId::AutofillSaveIbanConfirmationSuccessTitleText),
            strings.get_string_utf16(
                StringId::AutofillSaveIbanToWalletConfirmationSuccessDescriptionText,
            ),
            None,
        )
    }

    /// The failure confirmation for an IBAN. A failed upload falls back to
    /// saving the IBAN on the device, so the Google Wallet logo is not shown.
    pub fn create_for_save_iban_failure(strings: &dyn UiStrings, hit_max_strikes: bool) -> Self {
        let description_id = if hit_max_strikes {
            StringId::AutofillSaveIbanToWalletConfirmationFailureHitMaxStrikeDescriptionText
        } else {
            StringId::AutofillSaveIbanToWalletConfirmationFailureDescriptionText
        };
        Self::new(
            strings,
            false,
            false,
            strings.get_string_utf16(StringId::AutofillSaveIbanConfirmationFailureTitleText),
            strings.get_string_utf16(description_id),
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns each text as its id name, so that a test sees which id was used.
    /// The replacement is put between brackets.
    struct FakeStrings;

    impl UiStrings for FakeStrings {
        fn get_string_utf16(&self, id: StringId) -> Vec<u16> {
            format!("{id:?}").encode_utf16().collect()
        }

        fn get_string_f_utf16(&self, id: StringId, replacement: &[u16]) -> Vec<u16> {
            let mut text: Vec<u16> = format!("{id:?}(").encode_utf16().collect();
            text.extend_from_slice(replacement);
            text.push(u16::from(b')'));
            text
        }
    }

    fn text(id: StringId) -> Vec<u16> {
        FakeStrings.get_string_utf16(id)
    }

    fn features(branding_v2: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_WALLET_BRANDING_V2, branding_v2);
        features
    }

    #[test]
    fn verify_attributes_for_save_card_success() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_card_success(
                &FakeStrings,
                &features(true),
                false,
            );
        assert!(ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionTextV2)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_card_success_save_and_fill() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_card_success(
                &FakeStrings,
                &features(true),
                true,
            );
        assert!(ui_params.is_success);
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionTextV2)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_card_success_wallet_branding_v2_disabled() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_card_success(
                &FakeStrings,
                &features(false),
                false,
            );
        assert!(ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionText)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_card_success_save_and_fill_wallet_branding_v2_disabled() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_card_success(
                &FakeStrings,
                &features(false),
                true,
            );
        assert!(ui_params.is_success);
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardToWalletConfirmationSuccessDescriptionText)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_cardholder_name_success() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_cardholder_name_success(&FakeStrings);
        assert!(ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardholderNameConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardholderNameConfirmationSuccessDescriptionText)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_cardholder_name_failure() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_cardholder_name_failure(&FakeStrings);
        assert!(!ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardholderNameConfirmationFailureTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardholderNameConfirmationFailureDescriptionText)
        );
        assert_eq!(
            ui_params.failure_ok_button_text,
            text(StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText)
        );
    }

    #[test]
    fn verify_attributes_for_virtual_card_success() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_virtual_card_success(&FakeStrings);
        assert!(ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillVirtualCardEnrollConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillVirtualCardEnrollConfirmationSuccessDescriptionText)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_iban_success() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_iban_success(
                &FakeStrings,
            );
        assert!(ui_params.is_success);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveIbanConfirmationSuccessTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveIbanToWalletConfirmationSuccessDescriptionText)
        );
        assert!(ui_params.failure_ok_button_text.is_empty());
    }

    #[test]
    fn verify_attributes_for_save_card_failure() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_card_failure(
                &FakeStrings,
            );
        assert!(!ui_params.is_success);
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveCardConfirmationFailureTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveCardToWalletConfirmationFailureDescriptionText)
        );
        assert_eq!(
            ui_params.failure_ok_button_text,
            text(StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText)
        );
    }

    #[test]
    fn verify_attributes_for_virtual_card_failure() {
        let card_label: Vec<u16> = "Visa ****2345".encode_utf16().collect();
        let ui_params = SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_virtual_card_failure(
            &FakeStrings,
            &card_label,
        );
        assert!(!ui_params.is_success);
        assert!(ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillVirtualCardEnrollConfirmationFailureTitleText)
        );
        let mut expected_description: Vec<u16> = format!(
            "{:?}(",
            StringId::AutofillVirtualCardEnrollConfirmationFailureDescriptionText
        )
        .encode_utf16()
        .collect();
        expected_description.extend_from_slice(&card_label);
        expected_description.push(u16::from(b')'));
        assert_eq!(ui_params.description_text, expected_description);
        assert_eq!(
            ui_params.failure_ok_button_text,
            text(StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText)
        );
    }

    #[test]
    fn verify_attributes_for_save_iban_failure() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_iban_failure(
                &FakeStrings,
                false,
            );
        assert!(!ui_params.is_success);
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveIbanConfirmationFailureTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveIbanToWalletConfirmationFailureDescriptionText)
        );
        assert_eq!(
            ui_params.failure_ok_button_text,
            text(StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText)
        );
    }

    #[test]
    fn verify_attributes_for_save_iban_failure_max_strike_hit() {
        let ui_params =
            SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_save_iban_failure(
                &FakeStrings,
                true,
            );
        assert!(!ui_params.is_success);
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillSaveIbanConfirmationFailureTitleText)
        );
        assert_eq!(
            ui_params.description_text,
            text(StringId::AutofillSaveIbanToWalletConfirmationFailureHitMaxStrikeDescriptionText)
        );
        assert_eq!(
            ui_params.failure_ok_button_text,
            text(StringId::AutofillSaveCardAndVirtualCardEnrollConfirmationButtonText)
        );
    }

    #[test]
    fn churned_users_acceptance_link_range_points_at_the_link_text() {
        let ui_params = SavePaymentMethodAndVirtualCardEnrollConfirmationUiParams::create_for_churned_users_acceptance_success(
            &FakeStrings,
            Rc::new(|| {}),
        );
        let link_text = text(StringId::AutofillChurnedUsersConfirmationBubbleLinkText);
        let (start, end, _callback) = ui_params
            .description_text_link_range_and_callback
            .clone()
            .expect("the churned users dialog has a link");
        assert_eq!(ui_params.description_text[start.0..end.0], link_text[..]);
        assert_eq!(end.0 - start.0, link_text.len());
        assert!(!ui_params.should_display_wallet_logo);
        assert_eq!(
            ui_params.title_text,
            text(StringId::AutofillChurnedUsersConfirmationBubbleTitle)
        );
    }

    #[test]
    fn find_utf16_matches_std_find() {
        assert_eq!(Some(0), find_utf16(&[1, 2, 3], &[]));
        assert_eq!(Some(1), find_utf16(&[1, 2, 3], &[2, 3]));
        assert_eq!(None, find_utf16(&[1, 2, 3], &[3, 2]));
    }
}
