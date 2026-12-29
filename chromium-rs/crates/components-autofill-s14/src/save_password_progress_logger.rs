// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/save_password_progress_logger.h`
//! and `.cc`.
//!
//! [`SavePasswordProgressLogger`] is the C++ base class: its methods format and
//! scrub a log entry, and then call [`SavePasswordProgressLogger::send_log`],
//! which the subclass implements. The C++ class has `SendLog` as a pure virtual
//! method and `LogValue` as a protected method. Here `LogValue` is a provided
//! method of the trait, and it is not protected.
//!
//! The C++ `SavePasswordProgressLogger::StringID` is [`StringId`]. The C++
//! overloads `LogNumber(int)` and `LogNumber(size_t)` are
//! [`SavePasswordProgressLogger::log_number`] and
//! [`SavePasswordProgressLogger::log_number_unsigned`].
//!
//! The C++ static methods are free functions: [`scrub_url`],
//! [`scrub_element_id`], [`scrub_element_id_utf16`],
//! [`get_form_field_data_log_string`] and [`get_string_from_id`].
//!
//! The signature functions of the C++ (`CalculateFormSignature` and the
//! others) hash with the crypto library of the process. In this port they take
//! the hash backend as a parameter, and [`SavePasswordProgressLogger`] has the
//! method `obsolete_primitives` for it.

use chromium_base::value::Value;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{form_control_type_to_string, FormFieldData};
use components_autofill_s8::signatures::{
    calculate_alternative_form_signature, calculate_field_signature_for_field,
    calculate_form_signature, calculate_structural_form_signature, hash_form_signature,
    FormSignature,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use url_s2::gurl::GURL;

/// `SavePasswordProgressLogger::StringID`: the IDs of the strings allowed in
/// the logs. For security reasons, the renderer passes only the IDs, and the
/// browser maps them to strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StringId {
    DecisionAsk,
    DecisionDrop,
    DecisionAttemptToSaveWithoutPrompt,
    DecisionUpdate,
    DecisionUpdateOnlyMetadata,
    DecisionSaveNewCredential,
    DecisionAutoSave,
    NoPasswordStoreAvailable,
    Other,
    SchemeHtml,
    SchemeBasic,
    SchemeDigest,
    SchemeUsernameOnly,
    SchemeMessage,
    SignonRealm,
    Origin,
    Action,
    UsernameElement,
    UsernameElementRendererId,
    PasswordElement,
    PasswordElementRendererId,
    NewPasswordElement,
    NewPasswordElementRendererId,
    ConfirmationPasswordElement,
    ConfirmationPasswordElementRendererId,
    PasswordIsGenerated,
    TimesUsed,
    NameOrId,
    Message,
    SetAuthMethod,
    AuthenticationHandled,
    LoginhandlerForm,
    SendPasswordFormsMethod,
    SecurityOrigin,
    SecurityOriginFailure,
    WebpageEmpty,
    NumberOfAllForms,
    FormFoundOnPage,
    FormIsVisible,
    FormIsPassword,
    HtmlFormForSubmit,
    DidStartProvisionalLoadMethod,
    FrameNotMainFrame,
    ProvisionallySaveFormMethod,
    EmptyPassword,
    MatchingNotComplete,
    InvalidForm,
    SyncCredential,
    BlockPasswordSameOriginInsecureScheme,
    OnPasswordFormsRenderedMethod,
    OnDynamicFormSubmission,
    OnPasswordFormCleared,
    OnSubframeFormSubmission,
    OnAskUserOrSavePassword,
    CanProvisionalManagerSaveMethod,
    NoProvisionalSaveManager,
    AnotherManagerWasSubmitted,
    NumberOfVisibleForms,
    PasswordFormReappeared,
    SavingDisabled,
    NoMatchingForm,
    SslErrorsPresent,
    OnlyVisible,
    ShowPasswordPrompt,
    PasswordmanagerAutofill,
    WaitForUsername,
    WasLastNavigationHttpErrorMethod,
    HttpStatusCode,
    ProvisionallySavedFormIsNotHtml,
    OnGetStoreResultsMethod,
    NumberResults,
    FetchMethod,
    NoStore,
    CreateLoginManagersMethod,
    PasswordManagementEnabledForCurrentPage,
    ShowLoginPromptMethod,
    NewUiState,
    FormSignature,
    AlternativeFormSignature,
    StructuralFormSignature,
    FormFetcherState,
    UnownedInputsVisible,
    OnFillPasswordFormMethod,
    FormDataWait,
    FillUsernameAndPasswordMethod,
    UsernamesMatch,
    MatchInAdditional,
    UsernameFilled,
    PasswordFilled,
    FormName,
    Fields,
    FirstuseFormVote,
    PasswordFormVote,
    ReuseFound,
    GenerationDisabledByUserOrPolicy,
    GenerationDisabledStoreError,
    GenerationDisabledNoSync,
    GenerationRendererAutomaticGenerationAvailable,
    GenerationRendererShowGenerationPopup,
    GenerationRendererGeneratedPasswordAccepted,
    GenerationStorePreSave,
    GenerationStoreCommit,
    GenerationStoreRollback,
    GenerationPresaveIgnoredWithoutAcceptance,
    SuccessfulSubmissionIndicatorEvent,
    MainFrameOrigin,
    IsFormTag,
    FormParsingInput,
    FormParsingOutput,
    FailedToFillIntoIframe,
    FailedToFillNoAutocompleteableElement,
    FailedToFillPrefilledUsername,
    FailedToFillFoundNoPasswordForUsername,
    HttpauthOnAskUserOrSavePassword,
    HttpauthOnPromptUser,
    HttpauthOnSetObserver,
    HttpauthOnDetachObserver,
    LeakDetectionDisabledFeature,
    LeakDetectionDisabledSafeBrowsing,
    LeakDetectionFinished,
    LeakDetectionHashError,
    LeakDetectionInvalidServerResponseError,
    LeakDetectionSignedOutError,
    LeakDetectionTokenRequestError,
    LeakDetectionNetworkError,
    LeakDetectionQuotaLimit,
    LeakDetectionUrlBlocked,
    PasswordRequirementsVoteForLetter,
    PasswordRequirementsVoteForSpecialSymbol,
    PasswordRequirementsVoteForSpecificSpecialSymbol,
    PasswordRequirementsVoteForPasswordLength,
    SavePasswordHash,
    DidNavigateMainFrame,
    NavigationNtp,
    UsernameFirstFlowVote,
    PossibleUsernameUsed,
    PossibleUsernameNotUsed,
    SavingBlocklistedExplicitly,
    SavingBlocklistedBySmartBubble,
    PasswordChangeStarted,
    PasswordChangeFinished,
    PasswordChangeStateChanged,
    ResourceFailedLoadingNoSubmittedManager,
    ResourceFailedLoadingForWrongFrame,
    ResourceFailedLoadingForWrongOrigin,
    ResourceFailedLoadingLoginFailed,
    PasswordChangeCurrentPasswordRendererId,
    PasswordChangeNewPasswordRendererId,
    PasswordChangeConfirmationPasswordRendererId,
    PasswordChangeFormFillingResult,
    PasswordChangeSubmitWithEnterResult,
    PasswordChangeSubmitWithModelResult,
    PasswordPotentiallyFailedLogin,
    PasswordChangeInitialFormWaitingResult,
    PasswordChangeModelPagePredictionType,
    PasswordChangeSubsequentFormWaitingResult,
    AutomatedPasswordChangeOtpDisappeared,
    AutomatedPasswordChangeStartFlow,
    AutomatedPasswordChangeCancelFlow,
    AutomatedPasswordChangeFormFound,
    AutomatedPasswordChangeLoginFormFound,
    AutomatedPasswordChangeTabDetach,
    AutomatedPasswordChangeFormSubmission,
    AutomatedPasswordChangeOtpDetected,
    AutomatedPasswordChangePrivacyNoticeAccepted,
    AutomatedPasswordChangePasswordChangeDeclined,
    AutomatedPasswordChangeStateChanged,
    AutomatedPasswordChangeSubmissionVerified,
    AutomatedPasswordChangeUserInterventionAfterSubmission,
    AutomatedPasswordChangeCrossOriginNavigation,
    AutomatedPasswordChangePageContentReceived,
    AutomatedPasswordChangeButtonClickActionResult,
    AutomatedPasswordChangeDomNodeIdToClick,
    AutomatedPasswordChangeFormNotFound,
    AutomatedPasswordChangeTimeout,
    AutomatedPasswordChangeFillingActionResult,
    PasswordChangeFromCheckupStartFlow,
    PasswordChangeFromCheckupCancelFlow,
    PasswordChangeFromCheckupFormFound,
    PasswordChangeFromCheckupFormFilled,
    PasswordChangeFromCheckupTimeout,
    PasswordChangeFromCheckupNoCredentialFound,
    PasswordChangeFromCheckupCredentialOverridden,
    PasswordChangeFromCheckupFindFormTaskFound,
    PasswordChangeFromCheckupVerificationCreated,
    PasswordChangeFromCheckupVerificationFinished,
    PasswordChangeGlicInstanceNotAvailable,
    PasswordChangeFailedToRegisterExperimentalTriggering,
    PasswordChangeStatusUpdate,
    PasswordChangeWorklog,
    PasswordChangeOverriddenBySwitch,
    PasswordChangeGenerationUnavailable,
    PasswordChangeModelExecutionNotAllowed,
    PasswordChangeSavingDisabled,
    PasswordChangeDisabledByPolicy,
    PasswordChangeDisabledByUser,
    PasswordChangeUnsupportedLanguage,
    PasswordChangeUnsupportedCountry,
    PasswordChangeUrlAvailable,
    PasswordChangeUserIsNotActive,
    PasswordChangeSignupForm,
    PasswordChangeNonPasswordLogin,
    PasswordChangeAffiliationDataUnavailable,
    LoginStateCheckStarted,
    LoginStateCheckRequestSent,
    LoginStateCheckResponseReceived,
    LoginStateCheckServerError,
    LoginStateCheckResult,
    LoginStateCheckMaxAttemptsReached,
    LoginStateCheckNoContent,
    LoginStateCheckFailure,
    ActorLoginAttemptLoginOnAffiliatedOrigin,
    ActorLoginFillingAttemptStarted,
    ActorLoginFillingNotAllowed,
    ActorLoginNoSigninForm,
    ActorLoginInvalidCredential,
    ActorLoginWaitingForReauth,
    ActorLoginReauthFailed,
    ActorLoginFrameChanged,
    ActorLoginFormWentAway,
    ActorLoginNoUsernameField,
    ActorLoginNoPasswordField,
    ActorLoginFillingFieldWithId,
    ActorLoginUsernameFillSuccess,
    ActorLoginPasswordFillSuccess,
    ActorLoginGetCredentialsFetchingStarted,
    ActorLoginGetCredentialsSigninFormExists,
    ActorLoginGetCredentialsFormFetcherDestroyed,
    ActorLoginGetCredentialsNumCredentials,
    ActorLoginPrimaryMainFrameOriginChanged,
    NumberOfUniqueMatchedCredentials,
    Invalid,
}

impl StringId {
    /// Every ID before `STRING_MAX` (which is `STRING_INVALID`), in the order of
    /// the C++ enum.
    pub const ALL: &'static [StringId] = &[
        StringId::DecisionAsk,
        StringId::DecisionDrop,
        StringId::DecisionAttemptToSaveWithoutPrompt,
        StringId::DecisionUpdate,
        StringId::DecisionUpdateOnlyMetadata,
        StringId::DecisionSaveNewCredential,
        StringId::DecisionAutoSave,
        StringId::NoPasswordStoreAvailable,
        StringId::Other,
        StringId::SchemeHtml,
        StringId::SchemeBasic,
        StringId::SchemeDigest,
        StringId::SchemeUsernameOnly,
        StringId::SchemeMessage,
        StringId::SignonRealm,
        StringId::Origin,
        StringId::Action,
        StringId::UsernameElement,
        StringId::UsernameElementRendererId,
        StringId::PasswordElement,
        StringId::PasswordElementRendererId,
        StringId::NewPasswordElement,
        StringId::NewPasswordElementRendererId,
        StringId::ConfirmationPasswordElement,
        StringId::ConfirmationPasswordElementRendererId,
        StringId::PasswordIsGenerated,
        StringId::TimesUsed,
        StringId::NameOrId,
        StringId::Message,
        StringId::SetAuthMethod,
        StringId::AuthenticationHandled,
        StringId::LoginhandlerForm,
        StringId::SendPasswordFormsMethod,
        StringId::SecurityOrigin,
        StringId::SecurityOriginFailure,
        StringId::WebpageEmpty,
        StringId::NumberOfAllForms,
        StringId::FormFoundOnPage,
        StringId::FormIsVisible,
        StringId::FormIsPassword,
        StringId::HtmlFormForSubmit,
        StringId::DidStartProvisionalLoadMethod,
        StringId::FrameNotMainFrame,
        StringId::ProvisionallySaveFormMethod,
        StringId::EmptyPassword,
        StringId::MatchingNotComplete,
        StringId::InvalidForm,
        StringId::SyncCredential,
        StringId::BlockPasswordSameOriginInsecureScheme,
        StringId::OnPasswordFormsRenderedMethod,
        StringId::OnDynamicFormSubmission,
        StringId::OnPasswordFormCleared,
        StringId::OnSubframeFormSubmission,
        StringId::OnAskUserOrSavePassword,
        StringId::CanProvisionalManagerSaveMethod,
        StringId::NoProvisionalSaveManager,
        StringId::AnotherManagerWasSubmitted,
        StringId::NumberOfVisibleForms,
        StringId::PasswordFormReappeared,
        StringId::SavingDisabled,
        StringId::NoMatchingForm,
        StringId::SslErrorsPresent,
        StringId::OnlyVisible,
        StringId::ShowPasswordPrompt,
        StringId::PasswordmanagerAutofill,
        StringId::WaitForUsername,
        StringId::WasLastNavigationHttpErrorMethod,
        StringId::HttpStatusCode,
        StringId::ProvisionallySavedFormIsNotHtml,
        StringId::OnGetStoreResultsMethod,
        StringId::NumberResults,
        StringId::FetchMethod,
        StringId::NoStore,
        StringId::CreateLoginManagersMethod,
        StringId::PasswordManagementEnabledForCurrentPage,
        StringId::ShowLoginPromptMethod,
        StringId::NewUiState,
        StringId::FormSignature,
        StringId::AlternativeFormSignature,
        StringId::StructuralFormSignature,
        StringId::FormFetcherState,
        StringId::UnownedInputsVisible,
        StringId::OnFillPasswordFormMethod,
        StringId::FormDataWait,
        StringId::FillUsernameAndPasswordMethod,
        StringId::UsernamesMatch,
        StringId::MatchInAdditional,
        StringId::UsernameFilled,
        StringId::PasswordFilled,
        StringId::FormName,
        StringId::Fields,
        StringId::FirstuseFormVote,
        StringId::PasswordFormVote,
        StringId::ReuseFound,
        StringId::GenerationDisabledByUserOrPolicy,
        StringId::GenerationDisabledStoreError,
        StringId::GenerationDisabledNoSync,
        StringId::GenerationRendererAutomaticGenerationAvailable,
        StringId::GenerationRendererShowGenerationPopup,
        StringId::GenerationRendererGeneratedPasswordAccepted,
        StringId::GenerationStorePreSave,
        StringId::GenerationStoreCommit,
        StringId::GenerationStoreRollback,
        StringId::GenerationPresaveIgnoredWithoutAcceptance,
        StringId::SuccessfulSubmissionIndicatorEvent,
        StringId::MainFrameOrigin,
        StringId::IsFormTag,
        StringId::FormParsingInput,
        StringId::FormParsingOutput,
        StringId::FailedToFillIntoIframe,
        StringId::FailedToFillNoAutocompleteableElement,
        StringId::FailedToFillPrefilledUsername,
        StringId::FailedToFillFoundNoPasswordForUsername,
        StringId::HttpauthOnAskUserOrSavePassword,
        StringId::HttpauthOnPromptUser,
        StringId::HttpauthOnSetObserver,
        StringId::HttpauthOnDetachObserver,
        StringId::LeakDetectionDisabledFeature,
        StringId::LeakDetectionDisabledSafeBrowsing,
        StringId::LeakDetectionFinished,
        StringId::LeakDetectionHashError,
        StringId::LeakDetectionInvalidServerResponseError,
        StringId::LeakDetectionSignedOutError,
        StringId::LeakDetectionTokenRequestError,
        StringId::LeakDetectionNetworkError,
        StringId::LeakDetectionQuotaLimit,
        StringId::LeakDetectionUrlBlocked,
        StringId::PasswordRequirementsVoteForLetter,
        StringId::PasswordRequirementsVoteForSpecialSymbol,
        StringId::PasswordRequirementsVoteForSpecificSpecialSymbol,
        StringId::PasswordRequirementsVoteForPasswordLength,
        StringId::SavePasswordHash,
        StringId::DidNavigateMainFrame,
        StringId::NavigationNtp,
        StringId::UsernameFirstFlowVote,
        StringId::PossibleUsernameUsed,
        StringId::PossibleUsernameNotUsed,
        StringId::SavingBlocklistedExplicitly,
        StringId::SavingBlocklistedBySmartBubble,
        StringId::PasswordChangeStarted,
        StringId::PasswordChangeFinished,
        StringId::PasswordChangeStateChanged,
        StringId::ResourceFailedLoadingNoSubmittedManager,
        StringId::ResourceFailedLoadingForWrongFrame,
        StringId::ResourceFailedLoadingForWrongOrigin,
        StringId::ResourceFailedLoadingLoginFailed,
        StringId::PasswordChangeCurrentPasswordRendererId,
        StringId::PasswordChangeNewPasswordRendererId,
        StringId::PasswordChangeConfirmationPasswordRendererId,
        StringId::PasswordChangeFormFillingResult,
        StringId::PasswordChangeSubmitWithEnterResult,
        StringId::PasswordChangeSubmitWithModelResult,
        StringId::PasswordPotentiallyFailedLogin,
        StringId::PasswordChangeInitialFormWaitingResult,
        StringId::PasswordChangeModelPagePredictionType,
        StringId::PasswordChangeSubsequentFormWaitingResult,
        StringId::AutomatedPasswordChangeOtpDisappeared,
        StringId::AutomatedPasswordChangeStartFlow,
        StringId::AutomatedPasswordChangeCancelFlow,
        StringId::AutomatedPasswordChangeFormFound,
        StringId::AutomatedPasswordChangeLoginFormFound,
        StringId::AutomatedPasswordChangeTabDetach,
        StringId::AutomatedPasswordChangeFormSubmission,
        StringId::AutomatedPasswordChangeOtpDetected,
        StringId::AutomatedPasswordChangePrivacyNoticeAccepted,
        StringId::AutomatedPasswordChangePasswordChangeDeclined,
        StringId::AutomatedPasswordChangeStateChanged,
        StringId::AutomatedPasswordChangeSubmissionVerified,
        StringId::AutomatedPasswordChangeUserInterventionAfterSubmission,
        StringId::AutomatedPasswordChangeCrossOriginNavigation,
        StringId::AutomatedPasswordChangePageContentReceived,
        StringId::AutomatedPasswordChangeButtonClickActionResult,
        StringId::AutomatedPasswordChangeDomNodeIdToClick,
        StringId::AutomatedPasswordChangeFormNotFound,
        StringId::AutomatedPasswordChangeTimeout,
        StringId::AutomatedPasswordChangeFillingActionResult,
        StringId::PasswordChangeFromCheckupStartFlow,
        StringId::PasswordChangeFromCheckupCancelFlow,
        StringId::PasswordChangeFromCheckupFormFound,
        StringId::PasswordChangeFromCheckupFormFilled,
        StringId::PasswordChangeFromCheckupTimeout,
        StringId::PasswordChangeFromCheckupNoCredentialFound,
        StringId::PasswordChangeFromCheckupCredentialOverridden,
        StringId::PasswordChangeFromCheckupFindFormTaskFound,
        StringId::PasswordChangeFromCheckupVerificationCreated,
        StringId::PasswordChangeFromCheckupVerificationFinished,
        StringId::PasswordChangeGlicInstanceNotAvailable,
        StringId::PasswordChangeFailedToRegisterExperimentalTriggering,
        StringId::PasswordChangeStatusUpdate,
        StringId::PasswordChangeWorklog,
        StringId::PasswordChangeOverriddenBySwitch,
        StringId::PasswordChangeGenerationUnavailable,
        StringId::PasswordChangeModelExecutionNotAllowed,
        StringId::PasswordChangeSavingDisabled,
        StringId::PasswordChangeDisabledByPolicy,
        StringId::PasswordChangeDisabledByUser,
        StringId::PasswordChangeUnsupportedLanguage,
        StringId::PasswordChangeUnsupportedCountry,
        StringId::PasswordChangeUrlAvailable,
        StringId::PasswordChangeUserIsNotActive,
        StringId::PasswordChangeSignupForm,
        StringId::PasswordChangeNonPasswordLogin,
        StringId::PasswordChangeAffiliationDataUnavailable,
        StringId::LoginStateCheckStarted,
        StringId::LoginStateCheckRequestSent,
        StringId::LoginStateCheckResponseReceived,
        StringId::LoginStateCheckServerError,
        StringId::LoginStateCheckResult,
        StringId::LoginStateCheckMaxAttemptsReached,
        StringId::LoginStateCheckNoContent,
        StringId::LoginStateCheckFailure,
        StringId::ActorLoginAttemptLoginOnAffiliatedOrigin,
        StringId::ActorLoginFillingAttemptStarted,
        StringId::ActorLoginFillingNotAllowed,
        StringId::ActorLoginNoSigninForm,
        StringId::ActorLoginInvalidCredential,
        StringId::ActorLoginWaitingForReauth,
        StringId::ActorLoginReauthFailed,
        StringId::ActorLoginFrameChanged,
        StringId::ActorLoginFormWentAway,
        StringId::ActorLoginNoUsernameField,
        StringId::ActorLoginNoPasswordField,
        StringId::ActorLoginFillingFieldWithId,
        StringId::ActorLoginUsernameFillSuccess,
        StringId::ActorLoginPasswordFillSuccess,
        StringId::ActorLoginGetCredentialsFetchingStarted,
        StringId::ActorLoginGetCredentialsSigninFormExists,
        StringId::ActorLoginGetCredentialsFormFetcherDestroyed,
        StringId::ActorLoginGetCredentialsNumCredentials,
        StringId::ActorLoginPrimaryMainFrameOriginChanged,
        StringId::NumberOfUniqueMatchedCredentials,
    ];
}

/// `SavePasswordProgressLogger::GetStringFromID`: the text of an ID.
///
/// The strings do not end with a full stop: the logger controls how log items
/// end, and some of the strings are used as dictionary keys.
pub fn get_string_from_id(id: StringId) -> &'static str {
    match id {
        StringId::DecisionAsk => "Decision: ASK the user",
        StringId::DecisionDrop => "Decision: DROP the password",
        StringId::DecisionAttemptToSaveWithoutPrompt => "Decision: Attempting to SAVE/UPDATE the password without prompting the user",
        StringId::DecisionUpdate => "Decision: UPDATE the saved credential with a new password",
        StringId::DecisionUpdateOnlyMetadata => "Decision: UPDATE only the metadata of the saved credential because the username and password are already stored",
        StringId::DecisionSaveNewCredential => "Decision: SAVE the newly created credential",
        StringId::DecisionAutoSave => "Decision: SAVE the credential because the username and password are already stored, but for a weakly affiliated domain",
        StringId::NoPasswordStoreAvailable => "No password store available",
        StringId::Other => "(other)",
        StringId::SchemeHtml => "HTML",
        StringId::SchemeBasic => "Basic",
        StringId::SchemeDigest => "Digest",
        StringId::SchemeUsernameOnly => "Username only",
        StringId::SchemeMessage => "Scheme",
        StringId::SignonRealm => "Signon realm",
        StringId::Origin => "Origin",
        StringId::Action => "Action",
        StringId::UsernameElement => "Username element",
        StringId::UsernameElementRendererId => "Username element renderer id",
        StringId::PasswordElement => "Password element",
        StringId::PasswordElementRendererId => "Password element renderer id",
        StringId::NewPasswordElement => "New password element",
        StringId::NewPasswordElementRendererId => "New password element renderer id",
        StringId::ConfirmationPasswordElement => "Confirmation password element",
        StringId::ConfirmationPasswordElementRendererId => "Confirmation password element renderer id",
        StringId::PasswordIsGenerated => "Password is generated",
        StringId::TimesUsed => "Times used",
        StringId::NameOrId => "Form name or ID",
        StringId::Message => "Message",
        StringId::SetAuthMethod => "LoginHandler::SetAuth",
        StringId::AuthenticationHandled => "Authentication already handled",
        StringId::LoginhandlerForm => "LoginHandler reports this form",
        StringId::SendPasswordFormsMethod => "PasswordAutofillAgent::SendPasswordForms",
        StringId::SecurityOrigin => "Security origin",
        StringId::SecurityOriginFailure => "Security origin cannot access password manager",
        StringId::WebpageEmpty => "Webpage is empty",
        StringId::NumberOfAllForms => "Number of all forms",
        StringId::FormFoundOnPage => "Form found on page",
        StringId::FormIsVisible => "Form is visible",
        StringId::FormIsPassword => "Form is a password form",
        StringId::HtmlFormForSubmit => "HTML form for submit",
        StringId::DidStartProvisionalLoadMethod => "PasswordAutofillAgent::DidStartProvisionalLoad",
        StringId::FrameNotMainFrame => "|frame| is not the main frame",
        StringId::ProvisionallySaveFormMethod => "PasswordManager::ProvisionallySaveForm",
        StringId::EmptyPassword => "Empty password",
        StringId::MatchingNotComplete => "No form manager has completed matching",
        StringId::InvalidForm => "Invalid form",
        StringId::SyncCredential => "Credential is used for syncing passwords",
        StringId::BlockPasswordSameOriginInsecureScheme => "Blocked password due to same origin but insecure scheme",
        StringId::OnPasswordFormsRenderedMethod => "PasswordManager::OnPasswordFormsRendered",
        StringId::OnDynamicFormSubmission => "PasswordManager::OnDynamicFormSubmission",
        StringId::OnPasswordFormCleared => "PasswordManager::OnPasswordFormCleared",
        StringId::OnSubframeFormSubmission => "PasswordManager::OnSubframeFormSubmission",
        StringId::OnAskUserOrSavePassword => "PasswordManager::AskUserOrSavePassword",
        StringId::CanProvisionalManagerSaveMethod => "PasswordManager::IsAutomaticSavePromptAvailable",
        StringId::NoProvisionalSaveManager => "No provisional save manager",
        StringId::AnotherManagerWasSubmitted => "Another form manager was submitted",
        StringId::NumberOfVisibleForms => "Number of visible forms",
        StringId::PasswordFormReappeared => "Password form re-appeared",
        StringId::SavingDisabled => "Saving disabled",
        StringId::NoMatchingForm => "No matching form",
        StringId::SslErrorsPresent => "SSL errors present",
        StringId::OnlyVisible => "only_visible",
        StringId::ShowPasswordPrompt => "Show password prompt",
        StringId::PasswordmanagerAutofill => "PasswordManager::Autofill",
        StringId::WaitForUsername => "wait_for_username",
        StringId::WasLastNavigationHttpErrorMethod => "ChromePasswordManagerClient::WasLastNavigationHTTPError",
        StringId::HttpStatusCode => "HTTP status code for landing page",
        StringId::ProvisionallySavedFormIsNotHtml => "Provisionally saved form is not HTML",
        StringId::OnGetStoreResultsMethod => "FormFetcherImpl::OnGetPasswordStoreResults",
        StringId::NumberResults => "Number of results from",
        StringId::FetchMethod => "FormFetcherImpl::Fetch",
        StringId::NoStore => "PasswordStore is not available",
        StringId::CreateLoginManagersMethod => "PasswordManager::CreatePendingLoginManagers",
        StringId::PasswordManagementEnabledForCurrentPage => "IsPasswordManagementEnabledForCurrentPage",
        StringId::ShowLoginPromptMethod => "ShowLoginPrompt",
        StringId::NewUiState => "The new state of the UI",
        StringId::FormSignature => "Signature of form",
        StringId::AlternativeFormSignature => "Alternative signature of form",
        StringId::StructuralFormSignature => "Structural signature of form",
        StringId::FormFetcherState => "FormFetcherImpl::state_",
        StringId::UnownedInputsVisible => "Some control elements not associated to a form element are visible",
        StringId::OnFillPasswordFormMethod => "PasswordAutofillAgent::OnFillPasswordForm",
        StringId::FormDataWait => "form_data's wait_for_username",
        StringId::FillUsernameAndPasswordMethod => "FillUserNameAndPassword in PasswordAutofillAgent",
        StringId::UsernamesMatch => "Username to fill matches that on the page",
        StringId::MatchInAdditional => "Match found in additional logins",
        StringId::UsernameFilled => "Filled username element",
        StringId::PasswordFilled => "Filled password element",
        StringId::FormName => "Form name",
        StringId::Fields => "Form fields",
        StringId::FirstuseFormVote => "FirstUse vote",
        StringId::PasswordFormVote => "PasswordForm vote",
        StringId::ReuseFound => "Password reused from ",
        StringId::GenerationDisabledByUserOrPolicy => "Generation disabled: Settings preference, session type, SSL status, or policy block",
        StringId::GenerationDisabledStoreError => "Generation disabled: Storage backend error, auth issue, or locked keychain",
        StringId::GenerationDisabledNoSync => "Generation disabled: no sync",
        StringId::GenerationRendererAutomaticGenerationAvailable => "Generation: Field is eligible for automatic generation",
        StringId::GenerationRendererShowGenerationPopup => "Generation: Renderer requested displaying password generation popup",
        StringId::GenerationRendererGeneratedPasswordAccepted => "Generated password accepted",
        StringId::SuccessfulSubmissionIndicatorEvent => "Successful submission indicator event",
        StringId::MainFrameOrigin => "Main frame origin",
        StringId::IsFormTag => "Form with form tag",
        StringId::FormParsingInput => "Form parsing input",
        StringId::FormParsingOutput => "Form parsing output",
        StringId::FailedToFillIntoIframe => "Failed to fill: Form is in iframe on a non-PSL-matching security origin",
        StringId::FailedToFillNoAutocompleteableElement => "Failed to fill: No autocompleteable element found",
        StringId::FailedToFillPrefilledUsername => "Failed to fill: Username field was prefilled, but no credential exists whose username matches the prefilled value",
        StringId::FailedToFillFoundNoPasswordForUsername => "Failed to fill: No credential matching found",
        StringId::HttpauthOnAskUserOrSavePassword => "HttpAuthManager::AskUserOrSavePassword",
        StringId::HttpauthOnPromptUser => "HttpAuthManager::PromptUser",
        StringId::HttpauthOnSetObserver => "HttpAuthManager::SetObserver",
        StringId::HttpauthOnDetachObserver => "HttpAuthManager::DetachObserver",
        StringId::LeakDetectionDisabledFeature => "Leak detection disabled in settings",
        StringId::LeakDetectionDisabledSafeBrowsing => "Leak detection is off as the safe browsing is disabled",
        StringId::LeakDetectionFinished => "Leak detection finished with result",
        StringId::LeakDetectionHashError => "Leak detection failed: hashing/encryption error",
        StringId::LeakDetectionInvalidServerResponseError => "Leak detection failed: invalid server response",
        StringId::LeakDetectionSignedOutError => "Leak detection failed: signed out",
        StringId::LeakDetectionTokenRequestError => "Leak detection failed: can't get a token",
        StringId::LeakDetectionNetworkError => "Leak detection failed: network error",
        StringId::LeakDetectionQuotaLimit => "Leak detection failed: quota limit",
        StringId::LeakDetectionUrlBlocked => "Leak detection disabled by SafeBrowsingAllowlistDomains policy",
        StringId::PasswordRequirementsVoteForLetter => "Uploading password requirements vote for using letters",
        StringId::PasswordRequirementsVoteForSpecialSymbol => "Uploading password requirements vote for using special symbols",
        StringId::PasswordRequirementsVoteForSpecificSpecialSymbol => "Used specific special symbol",
        StringId::PasswordRequirementsVoteForPasswordLength => "Uploading password requirements vote for password length",
        StringId::SavePasswordHash => "Password hash is saved",
        StringId::DidNavigateMainFrame => "PasswordManager::DidNavigateMainFrame",
        StringId::NavigationNtp => "Navigation to New Tab page",
        StringId::UsernameFirstFlowVote => "Username first flow vote",
        StringId::PossibleUsernameUsed => "Possible username is used",
        StringId::PossibleUsernameNotUsed => "Possible username is not used",
        StringId::SavingBlocklistedExplicitly => "Saving on this domain is explicitly blocklisted",
        StringId::SavingBlocklistedBySmartBubble => "Saving on this domain is blocklisted by the smart bubble",
        StringId::PasswordChangeStarted => "Password Change started",
        StringId::PasswordChangeFinished => "Password Change finished with result",
        StringId::PasswordChangeStateChanged => "Password Change internal state changed to",
        StringId::ResourceFailedLoadingNoSubmittedManager => "POST error with 400-403 status is detected, ignoring since there is no submitted form",
        StringId::ResourceFailedLoadingForWrongFrame => "POST error with 400-403 status is detected, ignoring since it is for a different frame",
        StringId::ResourceFailedLoadingForWrongOrigin => "POST error with 400-403 status is detected, ignoring since it is for a different origin",
        StringId::ResourceFailedLoadingLoginFailed => "POST error with 400-403 status is detected, considering current submission failed",
        StringId::PasswordChangeCurrentPasswordRendererId => "Automated password change: Current password element renderer id",
        StringId::PasswordChangeNewPasswordRendererId => "Automated password change: New password element renderer id",
        StringId::PasswordChangeConfirmationPasswordRendererId => "Automated password change: Confirmation password element renderer id",
        StringId::PasswordChangeFormFillingResult => "Automated password change: Result of password change form filling",
        StringId::PasswordChangeSubmitWithEnterResult => "Automated password change: Result of password change form submission with Enter",
        StringId::PasswordChangeSubmitWithModelResult => "Automated password change: Result of password change form submission with model",
        StringId::PasswordPotentiallyFailedLogin => "Automated password change: Potentially failed login attempt detected",
        StringId::PasswordChangeInitialFormWaitingResult => "Automated password change: Is change password form detected after navigation to change-pwd URL",
        StringId::PasswordChangeModelPagePredictionType => "Page type prediction for OPEN_FORM step",
        StringId::PasswordChangeSubsequentFormWaitingResult => "Is change password form detected after OPEN_FORM step",
        StringId::AutomatedPasswordChangeOtpDisappeared => "No one-time-password received on page load",
        StringId::AutomatedPasswordChangeStartFlow => "Automated password change: flow started",
        StringId::AutomatedPasswordChangeCancelFlow => "Automated password change: flow cancelled",
        StringId::AutomatedPasswordChangeFormFound => "Automated password change: form found",
        StringId::AutomatedPasswordChangeLoginFormFound => "Automated password change: login form found",
        StringId::AutomatedPasswordChangeTabDetach => "Tab with Automated password change: detached",
        StringId::AutomatedPasswordChangeFormSubmission => "Automated password change: form submission",
        StringId::AutomatedPasswordChangeOtpDetected => "Automated password change: OTP detected",
        StringId::AutomatedPasswordChangePrivacyNoticeAccepted => "Automated password change: privacy notice accepted",
        StringId::AutomatedPasswordChangePasswordChangeDeclined => "Automated password change: declined",
        StringId::AutomatedPasswordChangeStateChanged => "Automated password change: state changed",
        StringId::AutomatedPasswordChangeSubmissionVerified => "Automated password change: submission verified",
        StringId::AutomatedPasswordChangeUserInterventionAfterSubmission => "Automated password change: user intervention needed after submission",
        StringId::AutomatedPasswordChangeCrossOriginNavigation => "Automated password change: cross-origin navigation detected",
        StringId::AutomatedPasswordChangePageContentReceived => "Automated password change: page content received",
        StringId::AutomatedPasswordChangeButtonClickActionResult => "Automated password change: button click action result",
        StringId::AutomatedPasswordChangeDomNodeIdToClick => "Automated password change: DOM node ID to click",
        StringId::AutomatedPasswordChangeFormNotFound => "Automated password change: form not found",
        StringId::AutomatedPasswordChangeTimeout => "Automated password change: timeout during form filling/submission",
        StringId::AutomatedPasswordChangeFillingActionResult => "Automated password change: filling action result",
        StringId::PasswordChangeFromCheckupStartFlow => "Password change from checkup: flow started",
        StringId::PasswordChangeFromCheckupCancelFlow => "Password change from checkup: flow cancelled",
        StringId::PasswordChangeFromCheckupFormFound => "Password change from checkup: form found",
        StringId::PasswordChangeFromCheckupFormFilled => "Password change from checkup: form filled",
        StringId::PasswordChangeFromCheckupTimeout => "Password change from checkup: timeout",
        StringId::PasswordChangeFromCheckupNoCredentialFound => "Password change from checkup: no credential found",
        StringId::PasswordChangeFromCheckupCredentialOverridden => "Password change from checkup: credential overridden",
        StringId::PasswordChangeFromCheckupFindFormTaskFound => "Password change from checkup: actor task for finding form found",
        StringId::PasswordChangeFromCheckupVerificationCreated => "Password change from checkup: verification task created",
        StringId::PasswordChangeFromCheckupVerificationFinished => "Password change from checkup: verification task finished",
        StringId::PasswordChangeGlicInstanceNotAvailable => "Automated password change: Glic instance not available",
        StringId::PasswordChangeFailedToRegisterExperimentalTriggering => "Automated password change: Failed to register experimental triggering",
        StringId::PasswordChangeStatusUpdate => "Automated password change: status update",
        StringId::PasswordChangeWorklog => "Automated password change: worklog",
        StringId::PasswordChangeOverriddenBySwitch => "Automated password change: Overridden by switch",
        StringId::PasswordChangeGenerationUnavailable => "Automated password change: Generation unavailable",
        StringId::PasswordChangeModelExecutionNotAllowed => "Automated password change: Model execution not allowed",
        StringId::PasswordChangeSavingDisabled => "Automated password change: Saving disabled",
        StringId::PasswordChangeDisabledByPolicy => "Automated password change: Disabled by policy",
        StringId::PasswordChangeDisabledByUser => "Automated password change: Disabled by user",
        StringId::PasswordChangeUnsupportedLanguage => "Automated password change: Unsupported language",
        StringId::PasswordChangeUnsupportedCountry => "Automated password change: Unsupported country",
        StringId::PasswordChangeUrlAvailable => "Automated password change: URL available",
        StringId::PasswordChangeUserIsNotActive => "Automated password change: User is not active",
        StringId::PasswordChangeSignupForm => "Automated password change: Signup form",
        StringId::PasswordChangeNonPasswordLogin => "Automated password change: Non-password login detected",
        StringId::PasswordChangeAffiliationDataUnavailable => "Automated password change: Affiliation data unavailable",
        StringId::LoginStateCheckStarted => "Login state check: has started",
        StringId::LoginStateCheckRequestSent => "Login state check: request sent",
        StringId::LoginStateCheckResponseReceived => "Login state check: response received",
        StringId::LoginStateCheckResult => "Login state check: result",
        StringId::LoginStateCheckMaxAttemptsReached => "Login state check: max attempts reached",
        StringId::LoginStateCheckNoContent => "Login state check: no page content",
        StringId::LoginStateCheckServerError => "Login state check: model execution server error, code: ",
        StringId::LoginStateCheckFailure => "Login state check: failure",
        StringId::ActorLoginAttemptLoginOnAffiliatedOrigin => "Actor login: Attempt login was requested on affiliated origin",
        StringId::ActorLoginFillingAttemptStarted => "Actor login: starting filling attempt",
        StringId::ActorLoginFillingNotAllowed => "Actor login: filling not allowed",
        StringId::ActorLoginNoSigninForm => "Actor login: no signin form",
        StringId::ActorLoginInvalidCredential => "Actor login: the provided credential is not saved for this site",
        StringId::ActorLoginWaitingForReauth => "Actor login: waiting for reauth",
        StringId::ActorLoginReauthFailed => "Actor login: reauthentication failed",
        StringId::ActorLoginFrameChanged => "Actor login: the frame hosting the form went away",
        StringId::ActorLoginFormWentAway => "Actor login: the form to fill went away",
        StringId::ActorLoginNoUsernameField => "Actor login: no username field",
        StringId::ActorLoginNoPasswordField => "Actor login: no password field",
        StringId::ActorLoginFillingFieldWithId => "Actor login: filling field with id",
        StringId::ActorLoginUsernameFillSuccess => "Actor login: username filled",
        StringId::ActorLoginPasswordFillSuccess => "Actor login: password filled",
        StringId::ActorLoginGetCredentialsFetchingStarted => "Actor login: get credentials fetching started",
        StringId::ActorLoginGetCredentialsSigninFormExists => "Actor login: get credentials signin form exists",
        StringId::ActorLoginGetCredentialsFormFetcherDestroyed => "Actor login: get credentials form fetcher destroyed, falling back to owned fetcher",
        StringId::ActorLoginGetCredentialsNumCredentials => "Actor login: get credentials number of credentials",
        StringId::ActorLoginPrimaryMainFrameOriginChanged => "Actor login: origin is not equal to or affiliated with the credential's request origin",
        StringId::GenerationStorePreSave => "Password Generation: Saving draft of accepted generated password to password store (pre-save)",
        StringId::GenerationStoreCommit => "Password Generation: Finalizing and committing pre-saved draft to password store upon form submission",
        StringId::GenerationStoreRollback => "Password Generation: User cancelled generation or cleared the field, removing draft from password store",
        StringId::GenerationPresaveIgnoredWithoutAcceptance => "Password Generation: Ignored pre-save without accepted generation",
        StringId::NumberOfUniqueMatchedCredentials => "Number of unique matched credentials",
        StringId::Invalid => "INVALID",
    }
}

/// `SavePasswordProgressLogger`: the logger of the decisions of the password
/// management code. The methods have built-in privacy protections: they never
/// include a password, and they scrub URLs.
pub trait SavePasswordProgressLogger {
    /// `SendLog`: sends `log` immediately for display.
    fn send_log(&mut self, log: &str);

    /// The hash backend of the signatures in the logs.
    fn obsolete_primitives(&self) -> &dyn ObsoletePrimitives;

    /// `LogFormData`: logs the form, with its signatures and its fields.
    ///
    /// # Panics
    ///
    /// The C++ `CHECK`s that the form has a URL, and this panics when it has
    /// none.
    fn log_form_data(&mut self, label: StringId, form_data: &FormData) {
        assert!(
            !form_data.url().is_empty(),
            "CHECK failed: !form_data.url().is_empty()"
        );
        let deps = self.obsolete_primitives();
        let mut message = format!("{}: {{\n", get_string_from_id(label));
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::FormSignature),
            form_signature_to_debug_string(calculate_form_signature(deps, form_data))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::AlternativeFormSignature),
            form_signature_to_debug_string(calculate_alternative_form_signature(deps, form_data))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::StructuralFormSignature),
            form_signature_to_debug_string(calculate_structural_form_signature(deps, form_data))
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::Origin),
            scrub_url(form_data.url())
        );
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::Action),
            scrub_url(form_data.action())
        );
        let url_deps = url_parse_s1::Url::default();
        let main_frame_origin = form_data.main_frame_origin().get_url(&url_deps);
        if main_frame_origin.is_valid() {
            message += &format!(
                "{}: {}\n",
                get_string_from_id(StringId::MainFrameOrigin),
                scrub_url(&main_frame_origin)
            );
        }
        message += &format!(
            "{}: {}\n",
            get_string_from_id(StringId::FormName),
            scrub_element_id_utf16(form_data.name())
        );
        let renderer_id = form_data.renderer_id();
        if renderer_id.is_set() {
            message += &format!("Form renderer id: {}\n", renderer_id.value());
        }

        // Log fields.
        message += &format!("{}: \n", get_string_from_id(StringId::Fields));
        for field in form_data.fields() {
            message += &format!(
                "{}\n",
                get_form_field_data_log_string(field, self.obsolete_primitives())
            );
        }
        message += "}";
        self.send_log(&message);
    }

    /// `LogHTMLForm`: logs the name or ID and the action of an HTML form.
    fn log_html_form(&mut self, label: StringId, name_or_id: &str, action: &GURL) {
        let mut log = chromium_base::value::Dict::new();
        log.insert(
            get_string_from_id(StringId::NameOrId).to_owned(),
            Value::String(scrub_element_id(name_or_id)),
        );
        log.insert(
            get_string_from_id(StringId::Action).to_owned(),
            Value::String(scrub_url(action)),
        );
        self.log_value(label, &Value::Dict(log));
    }

    /// `LogURL`: logs the scrubbed URL.
    fn log_url(&mut self, label: StringId, url: &GURL) {
        self.log_value(label, &Value::String(scrub_url(url)));
    }

    /// `LogBoolean`.
    fn log_boolean(&mut self, label: StringId, truth_value: bool) {
        self.log_value(label, &Value::Bool(truth_value));
    }

    /// `LogNumber(StringID, int)`.
    fn log_number(&mut self, label: StringId, signed_number: i32) {
        self.log_value(label, &Value::Int(signed_number));
    }

    /// `LogNumber(StringID, size_t)`.
    ///
    /// # Panics
    ///
    /// The C++ `checked_cast<int>` `CHECK`s that the number fits in an `int`,
    /// and this panics when it does not.
    fn log_number_unsigned(&mut self, label: StringId, unsigned_number: usize) {
        let Ok(signed_number) = i32::try_from(unsigned_number) else {
            panic!("CHECK failed: the number does not fit in an int");
        };
        self.log_number(label, signed_number);
    }

    /// `LogMessage`: logs the text of `message` under the label `Message`.
    fn log_message(&mut self, message: StringId) {
        self.log_value(
            StringId::Message,
            &Value::String(get_string_from_id(message).to_owned()),
        );
    }

    /// `LogValue` (protected in C++): converts `log` and its `label` to a
    /// string and calls `send_log` on the result. The double quotes of the JSON
    /// become spaces.
    fn log_value(&mut self, label: StringId, log: &Value) {
        let log_string = pretty_json(log).replace('"', " ");
        self.send_log(&format!("{}: {}", get_string_from_id(label), log_string));
    }
}

/// `SavePasswordProgressLogger::GetFormFieldDataLogString`: a line about the
/// field, with its scrubbed name, signature, type, renderer ID and state.
pub fn get_form_field_data_log_string(
    field: &FormFieldData,
    deps: &dyn ObsoletePrimitives,
) -> String {
    let is_visible = if field.is_focusable() {
        "visible"
    } else {
        "invisible"
    };
    let is_empty = if field.value().is_empty() {
        "empty"
    } else {
        "non-empty"
    };
    let autocomplete = if field.autocomplete_attribute().is_empty() {
        String::new()
    } else {
        format!(
            ", autocomplete={}",
            scrub_element_id_bytes(field.autocomplete_attribute())
        )
    };
    format!(
        "{}: signature={}, type={}, renderer_id={}, {}, {}{}",
        scrub_element_id_utf16(field.name()),
        calculate_field_signature_for_field(deps, field).value(),
        scrub_element_id(form_control_type_to_string(field.form_control_type())),
        field.renderer_id().value(),
        is_visible,
        is_empty,
        autocomplete
    )
}

/// `SavePasswordProgressLogger::ScrubURL`: the URL with its path removed (all
/// but the scheme, the host and the port). An invalid URL gives an empty string.
pub fn scrub_url(url: &GURL) -> String {
    if url.is_valid() {
        String::from_utf8_lossy(url.get_with_empty_path().spec()).into_owned()
    } else {
        String::new()
    }
}

/// `IsUnwantedInElementID`: whether `c` must not appear in a logged ID or name.
fn is_unwanted_in_element_id(c: u8) -> bool {
    !(c == b'_' || c == b'-' || c.is_ascii_alphabetic() || c.is_ascii_digit())
}

/// `SavePasswordProgressLogger::ScrubElementID` for bytes. The C++ works per
/// byte, so each byte of a multi-byte character becomes a `_`.
pub fn scrub_element_id_bytes(element_id: &[u8]) -> String {
    element_id
        .iter()
        .map(|&c| {
            if is_unwanted_in_element_id(c) {
                '_'
            } else {
                c as char
            }
        })
        .collect()
}

/// `SavePasswordProgressLogger::ScrubElementID` for UTF-8 text.
pub fn scrub_element_id(element_id: &str) -> String {
    scrub_element_id_bytes(element_id.as_bytes())
}

/// `SavePasswordProgressLogger::ScrubElementID` for UTF-16 text. As
/// `base::UTF16ToUTF8`, an unpaired surrogate becomes U+FFFD first.
pub fn scrub_element_id_utf16(element_id: &[u16]) -> String {
    scrub_element_id(&String::from_utf16_lossy(element_id))
}

/// `FormSignatureToDebugString`: the signature, and its reduced hash for the
/// metrics.
fn form_signature_to_debug_string(form_signature: FormSignature) -> String {
    format!(
        "{} - {}",
        form_signature.value(),
        hash_form_signature(form_signature)
    )
}

/// Writes `value` as `base::JSONWriter::WriteWithOptions` does with
/// `OPTIONS_PRETTY_PRINT`: each level of a dictionary is indented by three
/// spaces, and the text ends with a newline.
fn pretty_json(value: &Value) -> String {
    let mut out = String::new();
    write_pretty_json(value, 0, &mut out);
    out.push('\n');
    out
}

fn write_pretty_json(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push_str("{\n");
            for (index, (key, member)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&" ".repeat((depth + 1) * 3));
                out.push_str(&Value::from(key.as_str()).to_json());
                out.push_str(": ");
                write_pretty_json(member, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            out.push_str(&" ".repeat(depth * 3));
            out.push('}');
        }
        Value::List(list) => {
            out.push_str("[ ");
            for (index, item) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty_json(item, depth, out);
            }
            out.push_str(" ]");
        }
        scalar => out.push_str(&scalar.to_json()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_STRING: &str = "Message";

    /// The C++ `TestLogger`: it accumulates the sent logs.
    #[derive(Default)]
    struct TestLogger {
        accumulated_log: String,
    }

    /// The hash backend of the test logger. None of the tests here logs a form,
    /// so no signature is computed, and this backend is never asked for a hash.
    struct NoHashes;

    impl ObsoletePrimitives for NoHashes {
        fn sha1_start(&self) -> Box<dyn crypto_s1::primitives::HashState> {
            panic!("the hashes are not used by these tests")
        }
        fn md5_start(&self) -> Box<dyn crypto_s1::primitives::HashState> {
            panic!("the hashes are not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("the hashes are not used by these tests")
        }
    }

    static NO_HASHES: NoHashes = NoHashes;

    impl TestLogger {
        fn logs_contain_substring(&self, substring: &str) -> bool {
            self.accumulated_log.contains(substring)
        }
    }

    impl SavePasswordProgressLogger for TestLogger {
        fn send_log(&mut self, log: &str) {
            self.accumulated_log.push_str(log);
        }

        fn obsolete_primitives(&self) -> &dyn ObsoletePrimitives {
            &NO_HASHES
        }
    }

    /// The layout of `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`.
    #[test]
    fn pretty_json_layout() {
        let mut dict = chromium_base::value::Dict::new();
        dict.insert("Action".to_owned(), Value::from("x"));
        dict.insert("Form name or ID".to_owned(), Value::from("f"));
        assert_eq!(
            pretty_json(&Value::Dict(dict)),
            "{\n   \"Action\": \"x\",\n   \"Form name or ID\": \"f\"\n}\n"
        );
        assert_eq!(pretty_json(&Value::Dict(Default::default())), "{\n}\n");
    }

    #[test]
    fn log_html_form() {
        let mut logger = TestLogger::default();
        logger.log_html_form(
            StringId::Message,
            "form_name",
            &url_parse_s1::gurl("http://example.org/verysecret?verysecret"),
        );
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("form_name"));
        assert!(logger.logs_contain_substring("http://example.org"));
        assert!(!logger.logs_contain_substring("verysecret"));
    }

    #[test]
    fn log_url() {
        let mut logger = TestLogger::default();
        logger.log_url(
            StringId::Message,
            &url_parse_s1::gurl("http://example.org/verysecret?verysecret"),
        );
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("http://example.org"));
        assert!(!logger.logs_contain_substring("verysecret"));
    }

    #[test]
    fn log_boolean_true() {
        let mut logger = TestLogger::default();
        logger.log_boolean(StringId::Message, true);
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("true"));
    }

    #[test]
    fn log_boolean_false() {
        let mut logger = TestLogger::default();
        logger.log_boolean(StringId::Message, false);
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("false"));
    }

    #[test]
    fn log_signed_number() {
        let mut logger = TestLogger::default();
        logger.log_number(StringId::Message, -12345);
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("-12345"));
    }

    #[test]
    fn log_unsigned_number() {
        let mut logger = TestLogger::default();
        logger.log_number_unsigned(StringId::Message, 654321);
        assert!(logger.logs_contain_substring(TEST_STRING));
        assert!(logger.logs_contain_substring("654321"));
    }

    #[test]
    fn log_message() {
        let mut logger = TestLogger::default();
        logger.log_message(StringId::Message);
        assert!(logger.logs_contain_substring(TEST_STRING));
    }

    /// None of the strings associated to the string IDs contains a '.'.
    #[test]
    fn no_full_stops() {
        for &id in StringId::ALL {
            let mut logger = TestLogger::default();
            logger.log_message(id);
            assert!(
                !logger.logs_contain_substring("."),
                "Log string = [{}]",
                logger.accumulated_log
            );
        }
    }
}
