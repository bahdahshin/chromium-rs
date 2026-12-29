// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_request_details.h`
//! and `.cc`: the structs that carry the details of the Payments requests and
//! responses.
//!
//! The C++ copy constructors and copy assignments of these structs copy every
//! field, as the derived `Clone` does, so they are not written out. The C++
//! `= default` constructors are `Default` here, except for the structs that
//! hold a `CreditCard`: `CreditCard()` draws a random GUID, so those structs
//! are built with `new`, which takes the random GUID from `CreditCardDeps`.
//!
//! Three types come from headers that no crate has completely:
//! - `AutofillProfile` (`autofill_profile.h`) is the type parameter `Profile`
//!   of [`UploadCardRequestDetails`].
//! - `base::i18n::LanguageTag` (`language_tag.h`) is [`LanguageTag`], which
//!   holds the tag string only.
//! - `PaymentsWindowManager::RedirectCompletionResult`
//!   (`payments_window_manager.h`) is [`RedirectCompletionResult`].

use std::collections::BTreeSet;

use chromium_base::value::Dict;
use chromium_mojom::components::autofill::core::browser::data_model::payments::enum_types::VirtualCardEnrollmentState;
use components_autofill_s10::credit_card::{CreditCard, CreditCardDeps};
use components_autofill_s11::payments_autofill_client::{PaymentsRpcCardType, UnmaskAuthMethod};
use components_autofill_s3::payments::autofill_error_dialog_context::AutofillErrorDialogContext;
use components_autofill_s3::payments::client_behavior_constants::ClientBehaviorConstants;
use components_autofill_s4::card_unmask_challenge_option::CardUnmaskChallengeOption;
use components_autofill_s4::legal_message_line::LegalMessageLines;
use components_autofill_s4::virtual_card_enrollment_flow::{
    VirtualCardEnrollmentRequestType, VirtualCardEnrollmentSource,
};
use components_autofill_s6::components::autofill::core::browser::payments::card_unmask_delegate::UserProvidedUnmaskDetails;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `base::i18n::LanguageTag`: a BCP 47 tag. Only the tag string, `tag_string`
/// and `IsUndefined` are here. The subtag, extension and conversion members of
/// `language_tag.h` are not ported.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageTag {
    tag: String,
}

/// `base::i18n::GetKnownLanguageTag`. C++ checks the tag at compile time, here
/// any string is accepted. Every call in `payments_request_details.h` and
/// `.cc` passes `"und"`, which is well formed and known, so the missing check
/// does not change this file.
pub fn get_known_language_tag(tag: &str) -> LanguageTag {
    LanguageTag {
        tag: tag.to_string(),
    }
}

impl LanguageTag {
    /// `LanguageTag::tag_string`.
    pub fn tag_string(&self) -> &str {
        &self.tag
    }

    /// `LanguageTag::IsUndefined`.
    pub fn is_undefined(&self) -> bool {
        self.tag == "und"
    }
}

impl Default for LanguageTag {
    /// `GetKnownLanguageTag("und")`, the default of every `app_locale` here.
    fn default() -> Self {
        get_known_language_tag("und")
    }
}

/// `PaymentsWindowManager::RedirectCompletionResult`: the token of the final
/// redirect of a payments window flow. A strong alias of `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RedirectCompletionResult(pub String);

/// `UnmaskDetails::MandatoryReauthStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MandatoryReauthStatus {
    /// The setting has not been chosen for the device.
    Unknown,
    /// The user turned the setting off.
    Disabled,
    /// The setting is on: FIDO authentication is required to unmask a card.
    Enabled,
}

/// Details for card unmasking, such as the suggested method of authentication,
/// along with any information required to facilitate the authentication.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnmaskDetails {
    /// The type of authentication method suggested for card unmask.
    pub unmask_auth_method: UnmaskAuthMethod,
    /// Boolean to denote that the user is not opted-in to FIDO in the server,
    /// but is eligible for opt-in.
    pub server_denotes_fido_eligible_but_not_opted_in: bool,
    /// Public Key Credential Request Options required for authentication.
    pub fido_request_options: Dict,
    /// Public Key Credential Creation Options required for enrolling this device
    /// into FIDO authentication while unmasking a card. Empty unless the server
    /// expects a new credential to be created.
    pub fido_creation_options: Dict,
    /// Set of credit cards ids that are eligible for FIDO Authentication.
    pub fido_eligible_card_ids: BTreeSet<String>,
    /// Set of card instrument IDs that have already been CVC-verified on this
    /// device.
    pub verified_instrument_ids: BTreeSet<i64>,
    /// The mandatory re-authentication status of this device. `None` if the
    /// server did not report one, which means that the server does not control
    /// mandatory re-authentication.
    pub mandatory_reauth_status: Option<MandatoryReauthStatus>,
}

/// A collection of the information required to make a credit card unmask
/// request.
#[derive(Clone, Debug)]
pub struct UnmaskRequestDetails {
    pub billing_customer_number: i64,
    pub card: CreditCard,
    pub risk_data: String,
    pub user_response: UserProvidedUnmaskDetails,
    pub fido_assertion_info: Option<Dict>,
    /// The WebAuthn response that enrolls this device into FIDO authentication
    /// with the same request that unmasks the card: either the attestation of a
    /// newly created credential or an assertion signed with an existing one.
    /// Mutually exclusive with `fido_assertion_info`, which only authenticates.
    pub fido_authenticator_response: Option<Dict>,
    /// The one-time password, as UTF-16 code units.
    pub otp: Vec<u16>,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
    /// The origin of the primary main frame where the unmasking happened. An
    /// opaque origin is never sent to the server.
    pub last_committed_primary_main_frame_origin: Option<Origin>,
    /// The selected challenge option. Should be populated when we are doing CVC
    /// unmasking for a virtual card.
    pub selected_challenge_option: Option<CardUnmaskChallengeOption>,
    /// A vector of signals used to share client behavior with the Payments
    /// server.
    pub client_behavior_signals: Vec<ClientBehaviorConstants>,
    /// The token received in the final redirect of a PaymentsWindowManager flow.
    pub redirect_completion_result: RedirectCompletionResult,
}

impl UnmaskRequestDetails {
    /// `UnmaskRequestDetails()`: the card gets a random GUID from `deps`.
    pub fn new(deps: &dyn CreditCardDeps) -> Self {
        Self {
            billing_customer_number: 0,
            card: CreditCard::new(deps),
            risk_data: String::new(),
            user_response: UserProvidedUnmaskDetails::default(),
            fido_assertion_info: None,
            fido_authenticator_response: None,
            otp: Vec::new(),
            context_token: String::new(),
            last_committed_primary_main_frame_origin: None,
            selected_challenge_option: None,
            client_behavior_signals: Vec::new(),
            redirect_completion_result: RedirectCompletionResult::default(),
        }
    }
}

/// Information retrieved from an UnmaskRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnmaskResponseDetails {
    pub real_pan: String,
    pub dcvv: String,
    /// The expiration month of the card. It falls in between 1 - 12. Should be
    /// populated when the card is a virtual-card which does not necessarily
    /// have the same expiration date as its related actual card.
    pub expiration_month: String,
    /// The four-digit expiration year of the card. Should be populated when the
    /// card is a virtual-card which does not necessarily have the same
    /// expiration date as its related actual card.
    pub expiration_year: String,
    /// Challenge required for authorizing user for FIDO authentication for
    /// future card unmasking.
    pub fido_request_options: Dict,
    /// An opaque token used to logically chain consecutive UnmaskCard and
    /// OptChange calls together.
    pub card_authorization_token: String,
    /// Available card unmask challenge options.
    pub card_unmask_challenge_options: Vec<CardUnmaskChallengeOption>,
    /// An opaque token used to chain consecutive payments requests together.
    /// Client should not update or modify this token.
    pub context_token: String,
    /// An intermediate status in cases other than immediate success or failure.
    pub flow_status: String,
    /// The type of the returned credit card.
    pub card_type: PaymentsRpcCardType,
    /// Context for the error dialog that is returned from the Payments server.
    /// If present, that means this response was an error, and these fields
    /// should be used for the autofill error dialog.
    pub autofill_error_dialog_context: Option<AutofillErrorDialogContext>,
}

impl UnmaskResponseDetails {
    /// Sets `real_pan` and returns `self`, as the C++ `with_real_pan`.
    pub fn with_real_pan(&mut self, r: String) -> &mut Self {
        self.real_pan = r;
        self
    }

    /// Sets `dcvv` and returns `self`, as the C++ `with_dcvv`.
    pub fn with_dcvv(&mut self, d: String) -> &mut Self {
        self.dcvv = d;
        self
    }
}

/// A collection of information required to make an unmask IBAN request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnmaskIbanRequestDetails {
    pub billing_customer_number: i64,
    pub instrument_id: i64,
}

/// The reason of an OptChange request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OptChangeReason {
    /// Unknown default.
    #[default]
    Unknown = 0,
    /// The user wants to enable FIDO authentication for card unmasking.
    EnableFidoAuth = 1,
    /// The user wants to disable FIDO authentication for card unmasking.
    DisableFidoAuth = 2,
    /// The user is authorizing a new card for future FIDO authentication
    /// unmasking.
    AddCardForFidoAuth = 3,
    /// The authenticator of this device can no longer be used for the FIDO
    /// authentication that the server mandates for card unmasking, so the
    /// server has to stop mandating it for this device. This also wipes all
    /// previous CVC verifications of cards on this device, so that the lowered
    /// security does not unintentionally allow risk-based unmasking.
    ForceDisableMandatoryReauth = 4,
}

impl OptChangeReason {
    /// `kMaxValue` of `OptChangeRequestDetails::Reason`.
    pub const MAX_VALUE: Self = Self::ForceDisableMandatoryReauth;
}

/// Information required to either opt-in or opt-out a user for FIDO
/// Authentication.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptChangeRequestDetails {
    pub app_locale: LanguageTag,
    /// Reason for the request.
    pub reason: OptChangeReason,
    /// Signature required for enrolling user into FIDO authentication for future
    /// card unmasking.
    pub fido_authenticator_response: Option<Dict>,
    /// An opaque token used to logically chain consecutive UnmaskCard and
    /// OptChange calls together.
    pub card_authorization_token: String,
}

/// Information retrieved from an OptChange request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptChangeResponseDetails {
    /// Unset if response failed. True if user is opted-in for FIDO
    /// authentication for card unmasking. False otherwise.
    pub user_is_opted_in: Option<bool>,
    /// Challenge required for enrolling user into FIDO authentication for future
    /// card unmasking.
    pub fido_creation_options: Option<Dict>,
    /// Challenge required for authorizing user for FIDO authentication for
    /// future card unmasking.
    pub fido_request_options: Option<Dict>,
}

/// A collection of the information required to make local credit cards
/// migration request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MigrationRequestDetails {
    pub billing_customer_number: i64,
    pub context_token: Vec<u16>,
    pub risk_data: String,
    pub app_locale: LanguageTag,
}

/// A collection of the information required to make select challenge option
/// request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectChallengeOptionRequestDetails {
    pub selected_challenge_option: CardUnmaskChallengeOption,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
    pub billing_customer_number: i64,
}

/// A collection of information needed for the
/// UpdateVirtualCardEnrollmentRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateVirtualCardEnrollmentRequestDetails {
    /// The source that the corresponding UpdateVirtualCardEnrollmentRequest
    /// originated from.
    pub virtual_card_enrollment_source: VirtualCardEnrollmentSource,
    /// The type of this specific UpdateVirtualCardEnrollmentRequest.
    pub virtual_card_enrollment_request_type: VirtualCardEnrollmentRequestType,
    /// The billing customer number for the account this request is sent to. If
    /// non-zero, the user has a Google Payments account.
    pub billing_customer_number: i64,
    /// Populated if it is an unenroll request. `instrument_id` lets the server
    /// know which card to unenroll from VCN.
    pub instrument_id: Option<i64>,
    /// Populated if it is an enroll request, to link the request with its
    /// GetDetailsForEnroll call.
    pub vcn_context_token: Option<String>,
}

/// The struct to hold all detailed information to construct a
/// GetDetailsForEnrollmentRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForEnrollmentRequestDetails {
    /// The type of the enrollment this request is for.
    pub source: VirtualCardEnrollmentSource,
    /// `instrument_id` is used by the server to identify a specific card to get
    /// details for.
    pub instrument_id: i64,
    /// The billing customer number of the account this request is sent to.
    pub billing_customer_number: i64,
    /// `risk_data` contains some fingerprint data for the user and the device.
    pub risk_data: String,
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
}

/// A collection of information received in the response for a
/// GetDetailsForEnrollRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForEnrollmentResponseDetails {
    /// `vcn_context_token` is used in the sequential Enroll call, where it
    /// allows the server to link this GetDetailsForEnroll call with its
    /// corresponding Enroll call.
    pub vcn_context_token: String,
    /// Google's legal message lines in the virtual-card enroll flow for this
    /// specific card.
    pub google_legal_message: LegalMessageLines,
    /// The issuer's legal message lines in the virtual-card enroll flow for this
    /// specific card.
    pub issuer_legal_message: LegalMessageLines,
}

/// An enum set in the GetCardUploadDetailsRequest indicating the source of the
/// request when uploading a card to Google Payments. It should stay consistent
/// with the same enum in Google Payments server code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UploadCardSource {
    /// Source unknown.
    #[default]
    Unknown = 0,
    /// Single card is being uploaded from the normal credit card
    /// offer-to-save prompt during a checkout flow.
    UpstreamCheckoutFlow = 1,
    /// Single card is being uploaded from chrome://settings/payments.
    UpstreamSettingsPage = 2,
    /// Single card is being uploaded after being scanned by OCR.
    UpstreamCardOcr = 3,
    /// Single card is being uploaded from the Save and Fill dialog during a
    /// non-post-checkout flow.
    UpstreamSaveAndFill = 4,
}

impl UploadCardSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UpstreamSaveAndFill;
}

/// A collection of the information required to make a credit card upload
/// request.
///
/// `Profile` is the C++ `AutofillProfile`, from a header that no crate has.
#[derive(Clone, Debug)]
pub struct UploadCardRequestDetails<Profile> {
    pub billing_customer_number: i64,
    pub detected_values: i32,
    pub card: CreditCard,
    pub cvc: Vec<u16>,
    pub profiles: Vec<Profile>,
    pub context_token: Vec<u16>,
    pub risk_data: String,
    pub app_locale: LanguageTag,
    pub client_behavior_signals: Vec<ClientBehaviorConstants>,
    pub upload_card_source: UploadCardSource,
}

impl<Profile> UploadCardRequestDetails<Profile> {
    /// `UploadCardRequestDetails()`: the card gets a random GUID from `deps`.
    pub fn new(deps: &dyn CreditCardDeps) -> Self {
        Self {
            billing_customer_number: 0,
            detected_values: 0,
            card: CreditCard::new(deps),
            cvc: Vec::new(),
            profiles: Vec::new(),
            context_token: Vec::new(),
            risk_data: String::new(),
            app_locale: LanguageTag::default(),
            client_behavior_signals: Vec::new(),
            upload_card_source: UploadCardSource::Unknown,
        }
    }
}

/// A collection of information required to make an IBAN upload request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UploadIbanRequestDetails {
    pub app_locale: LanguageTag,
    pub billing_customer_number: i64,
    pub context_token: Vec<u16>,
    pub value: Vec<u16>,
    pub nickname: Vec<u16>,
    pub risk_data: String,
    pub client_behavior_signals: Vec<ClientBehaviorConstants>,
}

/// A collection of information received in the response for an
/// UploadCardRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UploadCardResponseDetails {
    /// `instrument_id` is used by the server as an identifier for the card that
    /// was uploaded. It is not populated in the case of an imperfect conversion
    /// from string to int64_t, or if the server does not return an instrument
    /// id.
    pub instrument_id: Option<i64>,
    /// Whether further action with the uploaded card is needed for virtual card
    /// enrollment.
    pub virtual_card_enrollment_state: VirtualCardEnrollmentState,
    /// The mapping that PersonalDataManager uses to get the card art for the
    /// uploaded card. The actual card art might not be synced yet.
    pub card_art_url: GURL,
    /// If the uploaded card is VCN eligible, the details for the virtual card
    /// enrollment bubble, so that no other GetDetailsForEnroll call is needed.
    pub get_details_for_enrollment_response_details: Option<GetDetailsForEnrollmentResponseDetails>,
}

/// A collection of information required to fetch details for creating a payment
/// instrument request to link a BNPL partner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForCreateBnplPaymentInstrumentRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// A vector of signals used to share client behavior with the Payments
    /// server.
    pub client_behavior_signals: Vec<ClientBehaviorConstants>,
    /// The ID of the BNPL partner to be linked. i.e. Affirm
    pub issuer_id: String,
}

/// A collection of information required to create a payment instrument request
/// to link a BNPL partner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreateBnplPaymentInstrumentRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The ID of the BNPL partner to be linked. i.e. Affirm
    pub issuer_id: String,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
    /// Client encoded risk data.
    pub risk_data: String,
}

/// A collection of information required to fetch the BNPL VCN details.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetBnplPaymentInstrumentForFetchingVcnRequestDetails {
    /// The number for the Google Payments account this request is sent to.
    pub billing_customer_number: i64,
    /// The instrument ID is used by the server to identify a specific BNPL issuer.
    pub instrument_id: String,
    /// The fingerprint data for the user and the device.
    pub risk_data: String,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
    /// The URL the partner redirected the user to after finishing the BNPL flow
    /// on the partner website.
    pub redirect_url: GURL,
    /// The ID of the BNPL partner the user is trying to retrieve the VCN from.
    pub issuer_id: String,
}

/// Information retrieved from a BNPL FetchVcnRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BnplFetchVcnResponseDetails {
    pub pan: String,
    pub cvv: String,
    /// The expiration month of the card. It falls in between 1 - 12.
    pub expiration_month: String,
    /// The four-digit expiration year of the card.
    pub expiration_year: String,
    pub cardholder_name: String,
}

/// A collection of information required to fetch the BNPL redirect URL details.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetBnplPaymentInstrumentForFetchingUrlRequestDetails {
    /// The number for the Google Payments account this request is sent to.
    pub billing_customer_number: i64,
    /// The instrument ID is used by the server to identify a specific BNPL issuer.
    pub instrument_id: String,
    /// The fingerprint data for the user and the device.
    pub risk_data: String,
    /// The merchant domain (including the scheme).
    pub merchant_domain: GURL,
    /// The total purchase amount (in micros) from the merchant checkout page.
    pub total_amount: i64,
    /// Currency of the amount represented by a three-letter currency code.
    pub currency: String,
}

/// Information retrieved from a BNPL FetchUrlRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BnplFetchUrlResponseDetails {
    /// The URL used to redirect the user to the partner website.
    pub redirect_url: GURL,
    /// The prefix of the URL the partner redirects the user to after finishing
    /// the BNPL flow successfully on the partner website.
    pub success_url_prefix: GURL,
    /// The prefix of the URL the partner redirects the user to after failing to
    /// finish the BNPL flow on the partner website.
    pub failure_url_prefix: GURL,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
}

/// The type of a GetDetailsForUpdateBnplPaymentInstrument request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GetDetailsForUpdateBnplPaymentInstrumentType {
    /// Type unknown.
    #[default]
    Unknown = 0,
    /// The user needs to accept the ToS for this instrument.
    GetDetailsForAcceptTos = 1,
}

impl GetDetailsForUpdateBnplPaymentInstrumentType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GetDetailsForAcceptTos;
}

/// A collection of information required to fetch details for creating an update
/// payment instrument request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForUpdateBnplPaymentInstrumentRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// A vector of signals used to share client behavior with the Payments
    /// server.
    pub client_behavior_signals: Vec<ClientBehaviorConstants>,
    /// The platform identifier for the instrument being updated.
    pub instrument_id: String,
    /// The type of the GetDetailsForUpdateBnplPaymentInstrument request.
    pub r#type: GetDetailsForUpdateBnplPaymentInstrumentType,
    /// The BNPL issuer ID this request is being sent for.
    pub issuer_id: String,
}

/// Information required to make a GetDetailsForUpdateCard request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForUpdateCardRequestDetails {
    /// The Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The platform identifier for the instrument being updated.
    pub instrument_id: i64,
}

/// The type of an UpdateBnplPaymentInstrument request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UpdateBnplPaymentInstrumentType {
    /// Type unknown.
    #[default]
    Unknown = 0,
    /// The user has accepted the ToS, prompting this instrument update.
    AcceptTos = 1,
}

impl UpdateBnplPaymentInstrumentType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AcceptTos;
}

/// A collection of information required to create an update BNPL payment
/// instrument request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateBnplPaymentInstrumentRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The ID of the BNPL partner to be linked. i.e. Affirm
    pub issuer_id: String,
    /// The platform identifier for the instrument being updated.
    pub instrument_id: String,
    /// An opaque token used to chain consecutive payments requests together.
    pub context_token: String,
    /// Client encoded risk data.
    pub risk_data: String,
    /// The type of the UpdateBnplPaymentInstrument request.
    pub r#type: UpdateBnplPaymentInstrumentType,
}

/// Information required to make an UpdateCard request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateCardRequestDetails {
    /// The Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The platform identifier for the instrument being updated.
    pub instrument_id: i64,
    /// The cardholder name provided by the user to update, as UTF-16 code units.
    pub cardholder_name: Vec<u16>,
    /// The CVC entered by the user to verify and update the card, as UTF-16 code
    /// units.
    pub cvc: Vec<u16>,
    /// An opaque token returned by the preflight request chaining this update.
    pub context_token: String,
    /// Client encoded risk data.
    pub risk_data: String,
}

/// Information required to make a GetWalletReminderNotice request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetWalletReminderNoticeRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The billable service number defined to distinguish this request.
    pub billable_service_number: i32,
}

/// Information retrieved from a GetWalletReminderNotice request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetWalletReminderNoticeResponseDetails {
    /// Used to show the legal message.
    pub legal_message_lines: LegalMessageLines,
    /// An opaque token that will be sent back to the Payments server after the
    /// user is shown the reminder.
    pub acknowledgement_token: String,
    /// Used to track if the user has already been shown the reminder.
    pub has_user_been_shown_reminder: bool,
}

/// The feature that records a legal reminder acknowledgment. It should stay
/// consistent with the same enum in Google Payments server code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LegalReminderFlowType {
    /// Unknown (should not be used).
    #[default]
    Unknown = 0,
    /// The legal reminder flow was triggered by using a server card.
    ChromeDownstream = 1,
    /// The legal reminder flow was triggered by using a Wallet pass.
    WalletPass = 2,
}

impl LegalReminderFlowType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::WalletPass;
}

/// Information required to make a RecordLegalReminderAcknowledgment request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordLegalReminderAcknowledgmentRequestDetails {
    /// `app_locale` is the Chrome locale.
    pub app_locale: LanguageTag,
    /// The billing customer number for the account this request is sent to.
    pub billing_customer_number: i64,
    /// The billable service number defined to distinguish this request.
    pub billable_service_number: i32,
    /// An opaque token that will be sent back to the Payments server after the
    /// user is shown the reminder.
    pub legal_message_token: String,
    /// Represents the feature recording the legal reminder acknowledgment.
    pub flow_type: LegalReminderFlowType,
}

/// Details for a request to retrieve the card credentials that Google Payments
/// associated with an opaque token.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDataForAgentRequestDetails {
    /// The single-use opaque token issued by Google Payments. Chrome must not
    /// interpret or modify it.
    pub opaque_token: String,
    /// The Chrome locale.
    pub app_locale: LanguageTag,
}

/// The card credentials returned by a GetDataForAgent request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDataForAgentResponseDetails {
    pub card_number: String,
    /// May be empty because Google Payments does not have a CVC for every card.
    pub cvc: String,
    /// The expiration month (1-12).
    pub expiration_month: i32,
    /// The four-digit expiration year.
    pub expiration_year: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_app_locale_is_und() {
        assert_eq!(LanguageTag::default().tag_string(), "und");
        assert!(LanguageTag::default().is_undefined());
        assert_eq!(get_known_language_tag("en-US").tag_string(), "en-US");
        assert!(!get_known_language_tag("en-US").is_undefined());
    }

    #[test]
    fn max_values_are_the_last_enumerators() {
        assert_eq!(OptChangeReason::MAX_VALUE as i32, 4);
        assert_eq!(UploadCardSource::MAX_VALUE as i32, 4);
        assert_eq!(
            GetDetailsForUpdateBnplPaymentInstrumentType::MAX_VALUE as i32,
            1
        );
        assert_eq!(UpdateBnplPaymentInstrumentType::MAX_VALUE as i32, 1);
        assert_eq!(LegalReminderFlowType::MAX_VALUE as i32, 2);
    }

    #[test]
    fn default_details_have_the_unknown_values() {
        let details = UnmaskResponseDetails::default();
        assert_eq!(details.card_type, PaymentsRpcCardType::Unknown);
        assert!(details.autofill_error_dialog_context.is_none());
        assert_eq!(
            OptChangeRequestDetails::default().reason,
            OptChangeReason::Unknown
        );
        assert_eq!(
            OptChangeRequestDetails::default().app_locale.tag_string(),
            "und"
        );
        assert_eq!(
            UploadCardResponseDetails::default().virtual_card_enrollment_state,
            VirtualCardEnrollmentState::kUnspecified
        );
        assert_eq!(
            UpdateVirtualCardEnrollmentRequestDetails::default().virtual_card_enrollment_source,
            VirtualCardEnrollmentSource::None
        );
    }

    #[test]
    fn with_setters_return_self() {
        let mut details = UnmaskResponseDetails::default();
        details
            .with_real_pan("4111111111111111".to_string())
            .with_dcvv("123".to_string());
        assert_eq!(details.real_pan, "4111111111111111");
        assert_eq!(details.dcvv, "123");
        assert_eq!(details.expiration_month, "");
    }

    #[test]
    fn clone_copies_the_dictionaries() {
        let mut original = UnmaskDetails::default();
        original.fido_request_options.insert(
            "challenge".to_string(),
            chromium_base::value::Value::String("abc".to_string()),
        );
        let mut copy = original.clone();
        assert_eq!(copy, original);
        copy.fido_request_options.clear();
        assert_eq!(original.fido_request_options.len(), 1);
        assert_eq!(copy.fido_request_options.len(), 0);
    }
}
