// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_autofill_client.h`
//! and `.cc`.
//!
//! `PaymentsAutofillClient` is a trait. Its pure virtual methods are required
//! methods, and its virtual methods with a default body are provided methods.
//! The classes that no crate has yet (credit cards, suggestions, BNPL issuers,
//! managers, the UI delegates and the like) are associated types of the trait,
//! so that this slice does not depend on them.
//!
//! The C++ `NOTREACHED()` bodies are `unreachable!()` here. A pointer result
//! that may be null is an `Option`. A `base::OnceCallback` is a `Box<dyn
//! FnOnce(..)>`, and a `base::RepeatingCallback` is an `Rc<dyn Fn(..)>`. A
//! `base::WeakPtr` is a `std::rc::Weak`. A `std::u16string` is a `Vec<u16>`.
//!
//! The methods that exist only for Android or iOS are left out, as the
//! preprocessor conditions of the C++ leave them out on Linux. They are listed
//! in `PORTED.tsv`.
//!
//! The const overloads of `GetAutofillOfferManager`, `GetPaymentsDataManager`
//! and `GetSaveAndFillManager` forward to the non-const ones in C++, with a
//! `const_cast`. A Rust `&self` cannot reach a `&mut self` method, so each const
//! overload is a required method that the implementor writes as the same
//! forwarding.

use std::rc::{Rc, Weak};

use components_autofill_s1::autofill_offer_data::AutofillOfferData;
use components_autofill_s3::loyalty_card::LoyaltyCard;
use components_autofill_s3::payments::autofill_error_dialog_context::AutofillErrorDialogContext;
use components_autofill_s4::card_unmask_challenge_option::CardUnmaskChallengeOption;
use components_autofill_s4::legal_message_line::LegalMessageLines;
use components_autofill_s4::suggestion_hiding_reason::SuggestionHidingReason;
use components_autofill_s6::components::autofill::core::browser::payments::card_unmask_delegate::CardUnmaskDelegate;
use components_autofill_s6::components::autofill::core::browser::payments::webauthn_callback_types::WebauthnDialogCallbackType;
use components_autofill_s7::otp_unmask_delegate::OtpUnmaskDelegate;
use components_autofill_s7::otp_unmask_result::OtpUnmaskResult;
use components_autofill_s7::risk_data_loader::RiskDataLoader;
use url_s3::origin::Origin;

use crate::iban::Iban;

/// `PaymentsAutofillClient::PaymentsRpcCardType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PaymentsRpcCardType {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kServerCard`.
    ServerCard = 1,
    /// `kVirtualCard`.
    VirtualCard = 2,
}

/// `PaymentsAutofillClient::PaymentsRpcResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PaymentsRpcResult {
    /// `kNone`.
    #[default]
    None,
    /// `kSuccess`.
    Success,
    /// `kTryAgainFailure`.
    TryAgainFailure,
    /// `kPermanentFailure`.
    PermanentFailure,
    /// `kNetworkError`.
    NetworkError,
    /// `kVcnRetrievalTryAgainFailure`.
    VcnRetrievalTryAgainFailure,
    /// `kVcnRetrievalPermanentFailure`.
    VcnRetrievalPermanentFailure,
    /// `kClientSideTimeout`.
    ClientSideTimeout,
}

/// `PaymentsAutofillClient::SaveIbanOfferUserDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveIbanOfferUserDecision {
    /// `kAccepted`.
    Accepted,
    /// `kDeclined`.
    Declined,
    /// `kIgnored`.
    Ignored,
}

/// `PaymentsAutofillClient::UnmaskCardReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnmaskCardReason {
    /// `kPaymentRequest`.
    PaymentRequest,
    /// `kAutofill`.
    Autofill,
}

/// `PaymentsAutofillClient::UnmaskAuthMethod`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UnmaskAuthMethod {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kCvc`.
    Cvc = 1,
    /// `kFido`.
    Fido = 2,
}

/// `PaymentsAutofillClient::CardSaveType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CardSaveType {
    /// `kCardSaveOnly`.
    #[default]
    CardSaveOnly = 0,
    /// `kCardSaveWithCvc`.
    CardSaveWithCvc = 1,
    /// `kCvcSaveOnly`.
    CvcSaveOnly = 2,
    /// `kCardholderNameUpdateOnly`.
    CardholderNameUpdateOnly = 3,
}

/// `PaymentsAutofillClient::SourceFeature`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SourceFeature {
    /// `kOfferSaveAfterFormSubmit`.
    #[default]
    OfferSaveAfterFormSubmit,
    /// `kScanCardSaveAndFill`.
    ScanCardSaveAndFill,
}

/// `PaymentsAutofillClient::SaveCreditCardOptions`: the options of the save
/// card prompts. The C++ builders take `*this` by reference and return it. Here
/// each builder takes the options by value and returns them, so that a chain
/// of calls gives the same value.
///
/// `O` is `PaymentsAutofillClient::SaveCardPromptOffer`
/// (`autofill_metrics::SaveCardPromptOffer`), which is in no crate yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveCreditCardOptions<O> {
    /// `should_request_name_from_user`.
    pub should_request_name_from_user: bool,
    /// `should_request_expiration_date_from_user`.
    pub should_request_expiration_date_from_user: bool,
    /// `show_prompt`.
    pub show_prompt: bool,
    /// `has_multiple_legal_lines`.
    pub has_multiple_legal_lines: bool,
    /// `has_same_last_four_as_server_card_but_different_expiration_date`.
    pub has_same_last_four_as_server_card_but_different_expiration_date: bool,
    /// `num_strikes`.
    pub num_strikes: Option<i32>,
    /// `card_save_type`.
    pub card_save_type: CardSaveType,
    /// `source_feature`.
    pub source_feature: SourceFeature,
    /// `save_card_prompt_offer_decision`.
    pub save_card_prompt_offer_decision: Option<O>,
}

impl<O> Default for SaveCreditCardOptions<O> {
    fn default() -> Self {
        Self {
            should_request_name_from_user: false,
            should_request_expiration_date_from_user: false,
            show_prompt: false,
            has_multiple_legal_lines: false,
            has_same_last_four_as_server_card_but_different_expiration_date: false,
            num_strikes: None,
            card_save_type: CardSaveType::CardSaveOnly,
            source_feature: SourceFeature::OfferSaveAfterFormSubmit,
            save_card_prompt_offer_decision: None,
        }
    }
}

impl<O> SaveCreditCardOptions<O> {
    /// `with_should_request_name_from_user`.
    #[must_use]
    pub fn with_should_request_name_from_user(mut self, b: bool) -> Self {
        self.should_request_name_from_user = b;
        self
    }

    /// `with_should_request_expiration_date_from_user`.
    #[must_use]
    pub fn with_should_request_expiration_date_from_user(mut self, b: bool) -> Self {
        self.should_request_expiration_date_from_user = b;
        self
    }

    /// `with_show_prompt`. The C++ default argument is `true`, so callers pass
    /// `true` for the C++ `with_show_prompt()`.
    #[must_use]
    pub fn with_show_prompt(mut self, b: bool) -> Self {
        self.show_prompt = b;
        self
    }

    /// `with_has_multiple_legal_lines`. The C++ default argument is `true`.
    #[must_use]
    pub fn with_has_multiple_legal_lines(mut self, b: bool) -> Self {
        self.has_multiple_legal_lines = b;
        self
    }

    /// `with_same_last_four_as_server_card_but_different_expiration_date`.
    #[must_use]
    pub fn with_same_last_four_as_server_card_but_different_expiration_date(
        mut self,
        b: bool,
    ) -> Self {
        self.has_same_last_four_as_server_card_but_different_expiration_date = b;
        self
    }

    /// `with_num_strikes`.
    #[must_use]
    pub fn with_num_strikes(mut self, strikes: i32) -> Self {
        self.num_strikes = Some(strikes);
        self
    }

    /// `with_card_save_type`.
    #[must_use]
    pub fn with_card_save_type(mut self, b: CardSaveType) -> Self {
        self.card_save_type = b;
        self
    }

    /// `with_source_feature`.
    #[must_use]
    pub fn with_source_feature(mut self, feature: SourceFeature) -> Self {
        self.source_feature = feature;
        self
    }

    /// `with_save_card_prompt_offer_decision`.
    #[must_use]
    pub fn with_save_card_prompt_offer_decision(mut self, decision: O) -> Self {
        self.save_card_prompt_offer_decision = Some(decision);
        self
    }
}

/// `PaymentsAutofillClient::SaveCardOfferUserDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveCardOfferUserDecision {
    /// `kAccepted`.
    Accepted,
    /// `kDeclined`.
    Declined,
    /// `kIgnored`.
    Ignored,
}

/// `PaymentsAutofillClient::UserProvidedCardDetails`. The strings are UTF-16
/// code units, as in the C++ `std::u16string`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserProvidedCardDetails {
    /// `cardholder_name`.
    pub cardholder_name: Vec<u16>,
    /// `expiration_date_month`.
    pub expiration_date_month: Vec<u16>,
    /// `expiration_date_year`.
    pub expiration_date_year: Vec<u16>,
    /// `cvc`.
    pub cvc: Vec<u16>,
}

/// `PaymentsAutofillClient::CardSaveAndFillDialogUserDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardSaveAndFillDialogUserDecision {
    /// `kAccepted`.
    Accepted,
    /// `kDeclined`.
    Declined,
    /// `kIgnored`.
    Ignored,
}

/// `PaymentsAutofillClient::UserProvidedCardSaveAndFillDetails`. It extends
/// [`UserProvidedCardDetails`]. The C++ `nickname` field exists only on iOS
/// and is not here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserProvidedCardSaveAndFillDetails {
    /// The fields of `UserProvidedCardDetails`.
    pub details: UserProvidedCardDetails,
    /// `card_number`.
    pub card_number: Vec<u16>,
    /// `security_code`.
    pub security_code: Option<Vec<u16>>,
}

/// `PaymentsAutofillClient::CardSaveAndFillDialogCallback`.
pub type CardSaveAndFillDialogCallback =
    Box<dyn FnOnce(CardSaveAndFillDialogUserDecision, &UserProvidedCardSaveAndFillDetails)>;
/// `PaymentsAutofillClient::SaveIbanPromptCallback`. The nickname is UTF-16.
pub type SaveIbanPromptCallback = Box<dyn FnOnce(SaveIbanOfferUserDecision, &[u16])>;
/// `PaymentsAutofillClient::OnConfirmationClosedCallback`.
pub type OnConfirmationClosedCallback = Box<dyn FnOnce()>;
/// `PaymentsAutofillClient::WebauthnDialogCallback`.
pub type WebauthnDialogCallback = Rc<dyn Fn(WebauthnDialogCallbackType)>;
/// `PaymentsAutofillClient::CreditCardScanCallback`.
pub type CreditCardScanCallback<C> = Box<dyn FnOnce(&C)>;
/// `PaymentsAutofillClient::LocalSaveCardPromptCallback`.
pub type LocalSaveCardPromptCallback = Box<dyn FnOnce(SaveCardOfferUserDecision)>;
/// `RepeatingCallback<void(base::span<const Suggestion>)>`.
pub type SuggestionsShownCallback<S> = Rc<dyn Fn(&[S])>;
/// `RepeatingCallback<void(const Suggestion&)>`.
pub type SuggestionCallback<S> = Rc<dyn Fn(&S)>;
/// `RepeatingCallback<void(const Suggestion&, const SuggestionMetadata&)>`.
pub type AcceptSuggestionCallback<S, M> = Rc<dyn Fn(&S, &M)>;
/// `PaymentsAutofillClient::UploadSaveCardPromptCallback`.
pub type UploadSaveCardPromptCallback =
    Box<dyn FnOnce(SaveCardOfferUserDecision, &UserProvidedCardDetails)>;

/// `PaymentsAutofillClient`: the interface through which the payments code
/// reaches the browser UI and the managers of the tab.
///
/// The `Self::` associated types are the classes that are not in this crate:
/// the credit card, the suggestions, the BNPL issuers and the managers. An
/// implementor names its own types. `iban::Iban` is in this crate, and the
/// other classes that are ported are used directly.
pub trait PaymentsAutofillClient: RiskDataLoader {
    /// `CreditCard`.
    type CreditCard;
    /// `CreditCard::RecordType`.
    type CreditCardRecordType: Copy;
    /// `Suggestion`.
    type Suggestion;
    /// `BnplIssuer`.
    type BnplIssuer;
    /// `payments::BnplIssuerContext`.
    type BnplIssuerContext;
    /// `payments::BnplTosModel`.
    type BnplTosModel;
    /// `VirtualCardEnrollmentFields`.
    type VirtualCardEnrollmentFields;
    /// `VirtualCardEnrollmentManager`.
    type VirtualCardEnrollmentManager;
    /// `CreditCardCvcAuthenticator`.
    type CreditCardCvcAuthenticator;
    /// `CreditCardOtpAuthenticator`.
    type CreditCardOtpAuthenticator;
    /// `CreditCardRiskBasedAuthenticator`.
    type CreditCardRiskBasedAuthenticator;
    /// `payments::PaymentsNetworkInterface`.
    type PaymentsNetworkInterface;
    /// `payments::MultipleRequestPaymentsNetworkInterface`.
    type MultipleRequestPaymentsNetworkInterface;
    /// `payments::PaymentsWindowManager`.
    type PaymentsWindowManager;
    /// `IbanManager`.
    type IbanManager;
    /// `IbanAccessManager`.
    type IbanAccessManager;
    /// `MerchantPromoCodeManager`.
    type MerchantPromoCodeManager;
    /// `AutofillOfferManager`.
    type AutofillOfferManager;
    /// `OfferNotificationOptions`.
    type OfferNotificationOptions;
    /// `CardUnmaskPromptOptions`.
    type CardUnmaskPromptOptions;
    /// `FilledCardInformationBubbleOptions`.
    type FilledCardInformationBubbleOptions;
    /// `PaymentsDataManager`.
    type PaymentsDataManager;
    /// `payments::SaveAndFillManager`.
    type SaveAndFillManager;
    /// `payments::MandatoryReauthManager`.
    type MandatoryReauthManager;
    /// `payments::BnplStrategy`.
    type BnplStrategy;
    /// `payments::BnplUiDelegate`.
    type BnplUiDelegate;
    /// `payments::WalletReminderNoticeManager`.
    type WalletReminderNoticeManager;
    /// `AccountInfo`.
    type AccountInfo;
    /// `PaymentsUiClosedReason`.
    type PaymentsUiClosedReason;
    /// `OmniboxAutofillDelegate` (desktop only).
    type OmniboxAutofillDelegate;
    /// `AutofillSuggestionDelegate::SuggestionMetadata` (desktop only).
    type SuggestionMetadata;
    /// `TouchToFillPaymentMethodDelegate`.
    type TouchToFillPaymentMethodDelegate;
    /// `PaymentsAutofillClient::SaveCardPromptOffer`, that is
    /// `autofill_metrics::SaveCardPromptOffer`.
    type SaveCardPromptOffer: Copy;
    /// `AutofillProgressUiType`.
    type AutofillProgressUiType: Copy;
    /// `webauthn::InternalAuthenticator` (not iOS).
    type InternalAuthenticator;
    /// `AutofillDriver`, as the `AutofillDriver*` argument.
    type AutofillDriver;

    /// `ShowWebauthnOfferDialog` (not iOS and not Android).
    fn show_webauthn_offer_dialog(&mut self, offer_dialog_callback: WebauthnDialogCallback);
    /// `ShowWebauthnVerifyPendingDialog` (not iOS and not Android).
    fn show_webauthn_verify_pending_dialog(
        &mut self,
        verify_pending_dialog_callback: WebauthnDialogCallback,
    );
    /// `UpdateWebauthnOfferDialogWithError` (not iOS and not Android).
    fn update_webauthn_offer_dialog_with_error(&mut self);
    /// `CloseWebauthnDialog` (not iOS and not Android).
    fn close_webauthn_dialog(&mut self) -> bool;
    /// `HideVirtualCardEnrollBubbleAndIconIfVisible` (not iOS and not Android).
    fn hide_virtual_card_enroll_bubble_and_icon_if_visible(&mut self);

    /// `HasCreditCardScanFeature`.
    fn has_credit_card_scan_feature(&self) -> bool;
    /// `ScanCreditCard`.
    fn scan_credit_card(&mut self, callback: CreditCardScanCallback<Self::CreditCard>);
    /// `LocalCardSaveIsSupported`.
    fn local_card_save_is_supported(&mut self) -> bool;
    /// `ShowSaveCreditCardLocally`.
    fn show_save_credit_card_locally(
        &mut self,
        card: &Self::CreditCard,
        options: SaveCreditCardOptions<Self::SaveCardPromptOffer>,
        callback: LocalSaveCardPromptCallback,
    );
    /// `ShowSaveCreditCardToCloud`.
    fn show_save_credit_card_to_cloud(
        &mut self,
        card: &Self::CreditCard,
        legal_message_lines: &LegalMessageLines,
        options: SaveCreditCardOptions<Self::SaveCardPromptOffer>,
        callback: UploadSaveCardPromptCallback,
    );
    /// `CreditCardUploadCompleted`.
    fn credit_card_upload_completed(
        &mut self,
        result: PaymentsRpcResult,
        on_confirmation_closed_callback: Option<OnConfirmationClosedCallback>,
    );
    /// `HideSaveCardPrompt`.
    fn hide_save_card_prompt(&mut self);
    /// `ShowVirtualCardEnrollDialog`.
    fn show_virtual_card_enroll_dialog(
        &mut self,
        virtual_card_enrollment_fields: &Self::VirtualCardEnrollmentFields,
        accept_virtual_card_callback: Box<dyn FnOnce()>,
        decline_virtual_card_callback: Box<dyn FnOnce()>,
    );
    /// `VirtualCardEnrollCompleted`.
    fn virtual_card_enroll_completed(&mut self, result: PaymentsRpcResult);
    /// `OnCardDataAvailable`.
    fn on_card_data_available(
        &mut self,
        options: &Self::FilledCardInformationBubbleOptions,
        origin: &Origin,
    );
    /// `ConfirmSaveIbanLocally`.
    fn confirm_save_iban_locally(
        &mut self,
        iban: &Iban,
        should_show_prompt: bool,
        callback: SaveIbanPromptCallback,
    );
    /// `ConfirmUploadIbanToCloud`.
    fn confirm_upload_iban_to_cloud(
        &mut self,
        iban: &Iban,
        legal_message_lines: LegalMessageLines,
        should_show_prompt: bool,
        callback: SaveIbanPromptCallback,
    );
    /// `IbanUploadCompleted`.
    fn iban_upload_completed(&mut self, iban_saved: bool, hit_max_strikes: bool);
    /// `ShowAutofillProgressDialog`.
    fn show_autofill_progress_dialog(
        &mut self,
        autofill_progress_dialog_type: Self::AutofillProgressUiType,
        cancel_callback: Box<dyn FnOnce()>,
    );
    /// `CloseAutofillProgressDialog`.
    fn close_autofill_progress_dialog(
        &mut self,
        show_confirmation_before_closing: bool,
        no_interactive_authentication_callback: Box<dyn FnOnce()>,
    );
    /// `ShowCardUnmaskOtpInputDialog`.
    fn show_card_unmask_otp_input_dialog(
        &mut self,
        card_type: Self::CreditCardRecordType,
        challenge_option: &CardUnmaskChallengeOption,
        delegate: Weak<dyn OtpUnmaskDelegate>,
    );
    /// `OnUnmaskOtpVerificationResult`.
    fn on_unmask_otp_verification_result(&mut self, unmask_result: OtpUnmaskResult);
    /// `ShowUnmaskAuthenticatorSelectionDialog`.
    fn show_unmask_authenticator_selection_dialog(
        &mut self,
        challenge_options: &[CardUnmaskChallengeOption],
        confirm_unmask_challenge_option_callback: Box<dyn FnOnce(&str)>,
        cancel_unmasking_closure: Box<dyn FnOnce()>,
    );
    /// `DismissUnmaskAuthenticatorSelectionDialog`.
    fn dismiss_unmask_authenticator_selection_dialog(&mut self, server_success: bool);
    /// `GetPaymentsNetworkInterface`.
    fn get_payments_network_interface(&mut self) -> Option<&mut Self::PaymentsNetworkInterface>;
    /// `GetMultipleRequestPaymentsNetworkInterface`.
    fn get_multiple_request_payments_network_interface(
        &mut self,
    ) -> Option<&mut Self::MultipleRequestPaymentsNetworkInterface>;
    /// `ShowAutofillErrorDialog`.
    fn show_autofill_error_dialog(&mut self, context: AutofillErrorDialogContext);
    /// `GetPaymentsWindowManager`.
    fn get_payments_window_manager(&mut self) -> Option<&mut Self::PaymentsWindowManager>;
    /// `ShowUnmaskPrompt`.
    fn show_unmask_prompt(
        &mut self,
        card: &Self::CreditCard,
        card_unmask_prompt_options: &Self::CardUnmaskPromptOptions,
        delegate: Weak<dyn CardUnmaskDelegate>,
    );
    /// `OnUnmaskVerificationResult`.
    fn on_unmask_verification_result(&mut self, result: PaymentsRpcResult);
    /// `GetVirtualCardEnrollmentManager`.
    fn get_virtual_card_enrollment_manager(
        &mut self,
    ) -> Option<&mut Self::VirtualCardEnrollmentManager>;
    /// `GetCvcAuthenticator`.
    fn get_cvc_authenticator(&mut self) -> &mut Self::CreditCardCvcAuthenticator;
    /// `GetOtpAuthenticator`.
    fn get_otp_authenticator(&mut self) -> Option<&mut Self::CreditCardOtpAuthenticator>;
    /// `GetRiskBasedAuthenticator`.
    fn get_risk_based_authenticator(
        &mut self,
    ) -> Option<&mut Self::CreditCardRiskBasedAuthenticator>;
    /// `IsMandatoryReauthEnabled`.
    fn is_mandatory_reauth_enabled(&mut self) -> bool;
    /// `ShowMandatoryReauthOptInPrompt`.
    fn show_mandatory_reauth_opt_in_prompt(
        &mut self,
        accept_mandatory_reauth_callback: Box<dyn FnOnce()>,
        cancel_mandatory_reauth_callback: Box<dyn FnOnce()>,
        close_mandatory_reauth_callback: Rc<dyn Fn()>,
    );
    /// `ShowMandatoryReauthOptInConfirmation`.
    fn show_mandatory_reauth_opt_in_confirmation(&mut self);
    /// `IsAutofillPaymentMethodsEnabled`.
    fn is_autofill_payment_methods_enabled(&self) -> bool;
    /// `DisablePaymentsAutofill`.
    fn disable_payments_autofill(&mut self);
    /// `GetIbanManager`.
    fn get_iban_manager(&mut self) -> Option<&mut Self::IbanManager>;
    /// `GetIbanAccessManager`.
    fn get_iban_access_manager(&mut self) -> Option<&mut Self::IbanAccessManager>;
    /// `GetMerchantPromoCodeManager`.
    fn get_merchant_promo_code_manager(&mut self) -> Option<&mut Self::MerchantPromoCodeManager>;
    /// `GetAutofillOfferManager`.
    fn get_autofill_offer_manager(&mut self) -> Option<&mut Self::AutofillOfferManager>;
    /// `GetAutofillOfferManager() const`, which forwards to
    /// [`Self::get_autofill_offer_manager`] in C++.
    fn get_autofill_offer_manager_const(&self) -> Option<&Self::AutofillOfferManager>;
    /// `UpdateOfferNotification`.
    fn update_offer_notification(
        &mut self,
        offer: &AutofillOfferData,
        options: &Self::OfferNotificationOptions,
    );
    /// `DismissOfferNotification`.
    fn dismiss_offer_notification(&mut self);
    /// `ShowTouchToFillCreditCard`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_credit_card(
        &mut self,
        _delegate: Weak<Self::TouchToFillPaymentMethodDelegate>,
        _suggestions: &[Self::Suggestion],
    ) -> bool {
        unreachable!("ShowTouchToFillCreditCard is not implemented by this client")
    }
    /// `ShowTouchToFillIban`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_iban(
        &mut self,
        _delegate: Weak<Self::TouchToFillPaymentMethodDelegate>,
        _ibans_to_suggest: &[Iban],
    ) -> bool {
        unreachable!("ShowTouchToFillIban is not implemented by this client")
    }
    /// `ShowTouchToFillAffiliatedLoyaltyCard`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_affiliated_loyalty_card(
        &mut self,
        _delegate: Weak<Self::TouchToFillPaymentMethodDelegate>,
        _loyalty_cards_to_suggest: Vec<LoyaltyCard>,
    ) -> bool {
        unreachable!("ShowTouchToFillAffiliatedLoyaltyCard is not implemented by this client")
    }
    /// `ShowTouchToFillForAllLoyaltyCards`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_for_all_loyalty_cards(
        &mut self,
        _delegate: Weak<Self::TouchToFillPaymentMethodDelegate>,
        _loyalty_cards_to_suggest: Vec<LoyaltyCard>,
    ) -> bool {
        unreachable!("ShowTouchToFillForAllLoyaltyCards is not implemented by this client")
    }
    /// `OnPurchaseAmountExtracted`. C++ default: `NOTREACHED()`.
    ///
    /// `app_locale` is a BCP 47 tag, which stands for `base::i18n::LanguageTag`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    #[allow(clippy::too_many_arguments)]
    fn on_purchase_amount_extracted(
        &mut self,
        _bnpl_issuer_contexts: &[Self::BnplIssuerContext],
        _extracted_amount: Option<i64>,
        _is_amount_supported_by_any_issuer: bool,
        _app_locale: Option<&str>,
        _selected_issuer_callback: Box<dyn FnOnce(Self::BnplIssuer)>,
        _cancel_callback: Box<dyn FnOnce()>,
    ) -> bool {
        unreachable!("OnPurchaseAmountExtracted is not implemented by this client")
    }
    /// `ShowTouchToFillProgress`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_progress(&mut self, _cancel_callback: Box<dyn FnOnce()>) -> bool {
        unreachable!("ShowTouchToFillProgress is not implemented by this client")
    }
    /// `CloseTouchToFillProgress`. The C++ default does nothing.
    fn close_touch_to_fill_progress(&mut self) {}
    /// `ShowTouchToFillBnplIssuers`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_bnpl_issuers(
        &mut self,
        _bnpl_issuer_contexts: &[Self::BnplIssuerContext],
        _app_locale: &str,
        _selected_issuer_callback: Box<dyn FnOnce(Self::BnplIssuer)>,
        _cancel_callback: Box<dyn FnOnce()>,
    ) -> bool {
        unreachable!("ShowTouchToFillBnplIssuers is not implemented by this client")
    }
    /// `ShowTouchToFillBnplTos`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_bnpl_tos(
        &mut self,
        _bnpl_tos_model: Self::BnplTosModel,
        _accept_callback: Box<dyn FnOnce()>,
        _cancel_callback: Box<dyn FnOnce()>,
    ) -> bool {
        unreachable!("ShowTouchToFillBnplTos is not implemented by this client")
    }
    /// `ShowTouchToFillError`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn show_touch_to_fill_error(&mut self, _context: &AutofillErrorDialogContext) -> bool {
        unreachable!("ShowTouchToFillError is not implemented by this client")
    }
    /// `HideTouchToFillPaymentMethod`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn hide_touch_to_fill_payment_method(&mut self) {
        unreachable!("HideTouchToFillPaymentMethod is not implemented by this client")
    }
    /// `SetTouchToFillVisible`. C++ default: `NOTREACHED()`.
    ///
    /// # Panics
    /// The default panics, as the C++ default crashes with `NOTREACHED()`.
    fn set_touch_to_fill_visible(&mut self, _visible: bool) {
        unreachable!("SetTouchToFillVisible is not implemented by this client")
    }
    /// `GetPaymentsDataManager`.
    fn get_payments_data_manager(&mut self) -> &mut Self::PaymentsDataManager;
    /// `GetPaymentsDataManager() const`, which forwards to
    /// [`Self::get_payments_data_manager`] in C++.
    fn get_payments_data_manager_const(&self) -> &Self::PaymentsDataManager;
    /// `CreateCreditCardInternalAuthenticator` (not iOS).
    fn create_credit_card_internal_authenticator(
        &mut self,
        driver: Option<&mut Self::AutofillDriver>,
    ) -> Box<Self::InternalAuthenticator>;
    /// `GetOrCreatePaymentsMandatoryReauthManager`.
    fn get_or_create_payments_mandatory_reauth_manager(
        &mut self,
    ) -> Option<&mut Self::MandatoryReauthManager>;
    /// `GetSaveAndFillManager`.
    fn get_save_and_fill_manager(&mut self) -> Option<&mut Self::SaveAndFillManager>;
    /// `GetSaveAndFillManager() const`, which forwards to
    /// [`Self::get_save_and_fill_manager`] in C++.
    fn get_save_and_fill_manager_const(&self) -> Option<&Self::SaveAndFillManager>;
    /// `ShowCreditCardLocalSaveAndFillDialog`.
    fn show_credit_card_local_save_and_fill_dialog(
        &mut self,
        callback: CardSaveAndFillDialogCallback,
    );
    /// `ShowCreditCardUploadSaveAndFillDialog`.
    fn show_credit_card_upload_save_and_fill_dialog(
        &mut self,
        legal_message_lines: &LegalMessageLines,
        callback: CardSaveAndFillDialogCallback,
    );
    /// `ShowCreditCardSaveAndFillPendingDialog`.
    fn show_credit_card_save_and_fill_pending_dialog(
        &mut self,
        callback: CardSaveAndFillDialogCallback,
    );
    /// `HideCreditCardSaveAndFillDialog`.
    fn hide_credit_card_save_and_fill_dialog(&mut self);
    /// `IsTabModalPopup`.
    fn is_tab_modal_popup(&self) -> bool;
    /// `GetBnplStrategy`.
    fn get_bnpl_strategy(&mut self) -> Option<&mut Self::BnplStrategy>;
    /// `GetBnplUiDelegate`.
    fn get_bnpl_ui_delegate(&mut self) -> Option<&mut Self::BnplUiDelegate>;
    /// `ShowWalletReminderNotice`. The C++ default does nothing.
    fn show_wallet_reminder_notice(&mut self, _legal_message_lines: LegalMessageLines) {}
    /// `GetWalletReminderNoticeManager`. The C++ default returns `nullptr`.
    fn get_wallet_reminder_notice_manager(
        &mut self,
    ) -> Option<&mut Self::WalletReminderNoticeManager> {
        None
    }
    /// `ShowPaymentsChurnedUsersUI`. The C++ default does nothing.
    fn show_payments_churned_users_ui(
        &mut self,
        _account_info: Self::AccountInfo,
        _closed_callback: Box<dyn FnOnce(Self::PaymentsUiClosedReason)>,
    ) {
    }
    /// `GetOmniboxAutofillDelegate` (desktop only).
    fn get_omnibox_autofill_delegate(&mut self) -> Option<&mut Self::OmniboxAutofillDelegate>;
    /// `ShowExpandedOmniboxAutofillChip` (desktop only).
    #[allow(clippy::too_many_arguments)]
    fn show_expanded_omnibox_autofill_chip(
        &mut self,
        suggestions: Vec<Self::Suggestion>,
        on_chip_shown: Box<dyn FnOnce()>,
        on_suggestions_shown: SuggestionsShownCallback<Self::Suggestion>,
        on_suggestions_hidden: Rc<dyn Fn(SuggestionHidingReason)>,
        did_select_suggestion: SuggestionCallback<Self::Suggestion>,
        did_deselect_suggestion: Rc<dyn Fn()>,
        did_accept_suggestion: AcceptSuggestionCallback<Self::Suggestion, Self::SuggestionMetadata>,
    );
    /// `HideOmniboxAutofillChip` (desktop only).
    fn hide_omnibox_autofill_chip(&mut self);
}
