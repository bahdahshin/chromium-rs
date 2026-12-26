// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/actor_login_types.h`
//! and `.cc`: the types that the actor login flow passes around.

use chromium_base::observers::Subscription;
use chromium_mojom::components::actor::public::mojom::actor_types::ActionResultCode;
use chromium_proto::components::optimization_guide::proto::features::actor_login::{
    ActorLoginQuality_AttemptLoginDetails_AttemptLoginOutcome,
    ActorLoginQuality_GetCredentialsDetails_GetCredentialsOutcome,
    ActorLoginQuality_GetCredentialsDetails_PermissionDetails,
};
use std::sync::atomic::{AtomicI32, Ordering};
use ui_gfx_s1::image::Image;
use url_s3::origin::Origin;

/// `base::IdType32<Credential>`.
pub type CredentialId = content_public_s4::id_type::IdType32<Credential>;

/// The generator of `Credential::Id` values: `base::IdType32::Generator`, which
/// is shared by all credentials. It gives 1, 2, 3, ... in turn, as the C++
/// `next_id_++` does. `IdType32` has no generator crate, so this extension is
/// kept here.
static NEXT_CREDENTIAL_ID: AtomicI32 = AtomicI32::new(1);

/// `Credential::Id::Generator::GenerateNextId()`.
fn generate_credential_id() -> CredentialId {
    CredentialId::from_unsafe_value(NEXT_CREDENTIAL_ID.fetch_add(1, Ordering::Relaxed))
}

/// `actor_login::CredentialType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CredentialType {
    #[default]
    Password,
    Federated,
}

/// `actor_login::FederationDetail`: the parts of a federated credential that
/// only apply to it.
#[derive(Clone, Default)]
pub struct FederationDetail {
    /// The `Origin` of the identity provider.
    pub idp_origin: Origin,
    /// The account ID provided by the identity provider.
    pub account_id: String,
    /// The picture for the account provided by the identity provider.
    pub account_picture: Image,
    /// An icon of the identity provider.
    pub brand_icon: Image,
}

/// `actor_login::Credential`.
#[derive(Clone)]
pub struct Credential {
    /// A unique identifier for this credential. Used for internal tracking. It
    /// should not be displayed to the user.
    pub id: CredentialId,
    /// The username associated with the credential. It may be empty. For
    /// federated credentials, this is the user's email, if the identity
    /// provider uses it, otherwise the account display identifier (not the
    /// display name). It may be presented to the user, who is formatted by
    /// the caller.
    pub username: String,
    /// The original website or application for which this credential was saved
    /// in GPM. It may be presented to the user. For federated credentials, this
    /// is the site of the identity provider formatted for display.
    pub source_site_or_app: String,
    /// The signon realm for which this credential was saved. It is only
    /// intended for internal use, and only relevant for password credentials.
    pub signon_realm: String,
    /// The origin for which this credential was requested.
    pub request_origin: Origin,
    /// The value of `request_origin` formatted for display to the user.
    pub display_origin: String,
    /// The type of the credential used for the login process.
    pub credential_type: CredentialType,
    /// Whether any sign-in fields were seen on the page, or whether the APIs of
    /// this `CredentialType` report that this login is available on the tab.
    pub immediately_available_to_login: bool,
    /// Whether the user has granted persistent permission for this credential
    /// to be used on `request_origin`.
    pub has_persistent_permission: bool,
    /// Only set if `credential_type` is [`CredentialType::Federated`].
    pub federation_detail: Option<FederationDetail>,
}

impl Default for Credential {
    /// `Credential()`: a credential with a new ID.
    fn default() -> Self {
        Self {
            id: generate_credential_id(),
            username: String::new(),
            source_site_or_app: String::new(),
            signon_realm: String::new(),
            request_origin: Origin::default(),
            display_origin: String::new(),
            credential_type: CredentialType::Password,
            immediately_available_to_login: false,
            has_persistent_permission: false,
            federation_detail: None,
        }
    }
}

/// `actor_login::ActorLoginError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorLoginError {
    /// Only one request at a time is allowed per `WebContents` (i.e per tab).
    ServiceBusy,
    /// The provided `TabInterface` was invalid (e.g. no associated
    /// `WebContents` was loaded, or the tab is no longer present).
    InvalidTabInterface,
    /// Filling is disallowed (e.g. because of a policy).
    FillingNotAllowed,
    /// The feature is disabled.
    FeatureDisabled,
}

/// `LoginErrorToActorResult`: the action result for an `ActorLoginError`.
pub fn login_error_to_actor_result(login_error: ActorLoginError) -> ActionResultCode {
    match login_error {
        ActorLoginError::ServiceBusy => ActionResultCode::kLoginTooManyRequests,
        ActorLoginError::InvalidTabInterface => ActionResultCode::kTabWentAway,
        ActorLoginError::FillingNotAllowed => ActionResultCode::kLoginFillingNotAllowed,
        ActorLoginError::FeatureDisabled => ActionResultCode::kLoginFeatureDisabled,
    }
}

/// `CredentialsOrError`.
pub type CredentialsOrError = Result<Vec<Credential>, ActorLoginError>;

/// `CredentialsOrErrorReply`: receives the credentials, once.
pub type CredentialsOrErrorReply = Box<dyn FnOnce(CredentialsOrError)>;

/// `actor_login::LoginStatusResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginStatusResult {
    /// Either there was only a username field in the form, or only the
    /// username field was filled successfully.
    SuccessUsernameFilled,
    /// Either there was only a password field in the form, or only the
    /// password field was filled successfully.
    SuccessPasswordFilled,
    /// Both the username and the password fields were filled successfully.
    SuccessUsernameAndPasswordFilled,
    /// The page has no sign-in form. Cross-origin iframes are not supported.
    ErrorNoSigninForm,
    /// The provided credential is not a saved match for the site on which login
    /// was triggered.
    ErrorInvalidCredential,
    /// Neither the username nor the password field could be filled.
    ErrorNoFillableFields,
    /// The task is in a background tab and filling requires device reauth. The
    /// user needs to focus that tab first.
    ErrorDeviceReauthRequired,
    /// The device re-authentication failed.
    ErrorDeviceReauthFailed,
    /// The page navigated away while filling was pending.
    ErrorPageChangedDuringFilling,
    /// Federated login was successful.
    SuccessFederated,
    /// A continuation flow was encountered.
    ErrorFederatedContinuation,
    /// Federated login failed because the account is not logged in.
    ErrorFederatedAccountNotLoggedIn,
    /// Federated login failed because the account is a sign-up.
    ErrorFederatedAccountIsSignUp,
    /// Federated login failed because the account is not available.
    ErrorFederatedAccountNotAvailable,
    /// Federated login failed because the IdP returned an error.
    ErrorFederatedIdpReturnedError,
    /// Federated login failed because of a network error.
    ErrorFederatedIdpNetworkError,
    /// Federated login failed because the token request was aborted.
    ErrorFederatedTokenRequestAborted,
    /// Federated login failed because the frame is not active.
    ErrorFederatedFrameNotActive,
    /// Federated login failed because the expected account is not present.
    ErrorFederatedExpectedAccountNotPresent,
    /// Federated login failed because of a timeout.
    ErrorFederatedTimeout,
    /// Federated login requires a button click to trigger sign-in.
    RequiresButtonClick,
}

/// `LoginResultToActorResult`: the action result for a `LoginStatusResult`.
pub fn login_result_to_actor_result(login_result: LoginStatusResult) -> ActionResultCode {
    // Note from the C++ source (crbug.com/427817201): it is open whether all
    // success statuses should map to kOk or need differentiation.
    match login_result {
        LoginStatusResult::SuccessUsernameAndPasswordFilled
        | LoginStatusResult::SuccessUsernameFilled
        | LoginStatusResult::SuccessPasswordFilled
        | LoginStatusResult::SuccessFederated => ActionResultCode::kOk,
        LoginStatusResult::ErrorNoSigninForm => ActionResultCode::kLoginNotLoginPage,
        LoginStatusResult::ErrorInvalidCredential => ActionResultCode::kLoginNoCredentialsAvailable,
        LoginStatusResult::ErrorNoFillableFields => ActionResultCode::kLoginNoFillableFields,
        LoginStatusResult::ErrorDeviceReauthRequired => {
            ActionResultCode::kLoginDeviceReauthRequired
        }
        LoginStatusResult::ErrorDeviceReauthFailed => ActionResultCode::kLoginDeviceReauthFailed,
        LoginStatusResult::ErrorFederatedContinuation => {
            ActionResultCode::kLoginFederatedContinuation
        }
        LoginStatusResult::ErrorFederatedAccountNotLoggedIn => {
            ActionResultCode::kLoginFederatedAccountNotLoggedIn
        }
        LoginStatusResult::ErrorFederatedAccountIsSignUp => {
            ActionResultCode::kLoginFederatedAccountIsSignUp
        }
        LoginStatusResult::ErrorFederatedAccountNotAvailable => {
            ActionResultCode::kLoginFederatedAccountNotAvailable
        }
        LoginStatusResult::ErrorFederatedIdpReturnedError => {
            ActionResultCode::kLoginFederatedIdpReturnedError
        }
        LoginStatusResult::ErrorFederatedIdpNetworkError => {
            ActionResultCode::kLoginFederatedIdpNetworkError
        }
        LoginStatusResult::ErrorFederatedTokenRequestAborted => {
            ActionResultCode::kLoginFederatedTokenRequestAborted
        }
        LoginStatusResult::ErrorFederatedFrameNotActive => {
            ActionResultCode::kLoginFederatedFrameNotActive
        }
        LoginStatusResult::ErrorFederatedExpectedAccountNotPresent => {
            ActionResultCode::kLoginFederatedExpectedAccountNotPresent
        }
        LoginStatusResult::ErrorFederatedTimeout => ActionResultCode::kLoginFederatedTimeout,
        // Note from the C++ source (crbug.com/479505793): a more specific error
        // code could be added here.
        LoginStatusResult::RequiresButtonClick => ActionResultCode::kArgumentsInvalid,
        LoginStatusResult::ErrorPageChangedDuringFilling => {
            ActionResultCode::kLoginPasswordFillingPageChanged
        }
    }
}

/// `IsSuccessfulPasswordCredentialFilling`: whether `login_result` says that
/// password credentials were filled.
pub fn is_successful_password_credential_filling(login_result: LoginStatusResult) -> bool {
    matches!(
        login_result,
        LoginStatusResult::SuccessUsernameAndPasswordFilled
            | LoginStatusResult::SuccessUsernameFilled
            | LoginStatusResult::SuccessPasswordFilled
    )
}

/// `FrameFillingStartedCallback`: invoked once password filling starts in
/// `global_frame_ids`. `login_form_origin` is the login origin that the origin
/// of a later OTP form is compared against.
pub type FrameFillingStartedCallback = Box<dyn FnOnce(&Origin, &[i32])>;

/// `LoginStatusResultOrError`.
pub type LoginStatusResultOrError = Result<LoginStatusResult, ActorLoginError>;

/// `LoginStatusResultOrErrorReply`: receives the result, once.
pub type LoginStatusResultOrErrorReply = Box<dyn FnOnce(LoginStatusResultOrError)>;

/// `LoginStatusResultCallback`: receives the result, once.
pub type LoginStatusResultCallback = Box<dyn FnOnce(LoginStatusResult)>;

/// `actor_login::GetCredentialsOutcomeMqls`: a copy of
/// `GetCredentialsOutcome` in `actor_login.proto`, for the quality logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetCredentialsOutcomeMqls {
    Unspecified,
    NoCredentials,
    SignInFormExists,
    NoSignInForm,
    FillingNotAllowed,
}

/// `OutcomeEnumToProtoType` for [`GetCredentialsOutcomeMqls`].
pub fn outcome_enum_to_proto_type(
    outcome: GetCredentialsOutcomeMqls,
) -> ActorLoginQuality_GetCredentialsDetails_GetCredentialsOutcome {
    use ActorLoginQuality_GetCredentialsDetails_GetCredentialsOutcome as P;
    match outcome {
        GetCredentialsOutcomeMqls::Unspecified => P::UNSPECIFIED,
        GetCredentialsOutcomeMqls::NoCredentials => P::NO_CREDENTIALS,
        GetCredentialsOutcomeMqls::SignInFormExists => P::SIGN_IN_FORM_EXISTS,
        GetCredentialsOutcomeMqls::NoSignInForm => P::NO_SIGN_IN_FORM,
        GetCredentialsOutcomeMqls::FillingNotAllowed => P::FILLING_NOT_ALLOWED,
    }
}

/// `actor_login::PermissionDetailsMqls`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionDetailsMqls {
    Unknown,
    HasPermanentPermission,
    NoPermanentPermission,
}

/// `PermissionEnumToProtoType`.
pub fn permission_enum_to_proto_type(
    permission: PermissionDetailsMqls,
) -> ActorLoginQuality_GetCredentialsDetails_PermissionDetails {
    use ActorLoginQuality_GetCredentialsDetails_PermissionDetails as P;
    match permission {
        PermissionDetailsMqls::Unknown => P::UNKNOWN,
        PermissionDetailsMqls::HasPermanentPermission => P::HAS_PERMANENT_PERMISSION,
        PermissionDetailsMqls::NoPermanentPermission => P::NO_PERMANENT_PERMISSION,
    }
}

/// `actor_login::AttemptLoginOutcomeMqls`: a copy of `AttemptLoginOutcome` in
/// `actor_login.proto`, for the quality logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptLoginOutcomeMqls {
    Unspecified,
    Success,
    NoSignInForm,
    InvalidCredential,
    NoFillableFields,
    DisallowedOrigin,
    ReauthRequired,
    ReauthFailed,
    FederatedSuccess,
    FederatedContinuation,
    FederatedAccountNotLoggedIn,
    FederatedAccountIsSignUp,
    FederatedAccountIsNotAvailable,
    FederatedIdpReturnedError,
    FederatedIdpNetworkError,
    FederatedTokenRequestAborted,
    FederatedFrameNotActive,
    FederatedExpectedAccountNotPresent,
    FederatedTimeout,
    FillingNotAllowed,
    FillingInterruptedByPageChange,
}

/// `OutcomeEnumToProtoType` for [`AttemptLoginOutcomeMqls`].
pub fn attempt_login_outcome_enum_to_proto_type(
    outcome: AttemptLoginOutcomeMqls,
) -> ActorLoginQuality_AttemptLoginDetails_AttemptLoginOutcome {
    use ActorLoginQuality_AttemptLoginDetails_AttemptLoginOutcome as P;
    match outcome {
        AttemptLoginOutcomeMqls::Unspecified => P::UNSPECIFIED,
        AttemptLoginOutcomeMqls::Success => P::SUCCESS,
        AttemptLoginOutcomeMqls::NoSignInForm => P::NO_SIGN_IN_FORM,
        AttemptLoginOutcomeMqls::InvalidCredential => P::INVALID_CREDENTIAL,
        AttemptLoginOutcomeMqls::NoFillableFields => P::NO_FILLABLE_FIELDS,
        AttemptLoginOutcomeMqls::DisallowedOrigin => P::DISALLOWED_ORIGIN,
        AttemptLoginOutcomeMqls::ReauthRequired => P::REAUTH_REQUIRED,
        AttemptLoginOutcomeMqls::ReauthFailed => P::REAUTH_FAILED,
        AttemptLoginOutcomeMqls::FederatedSuccess => P::FEDERATED_SUCCESS,
        AttemptLoginOutcomeMqls::FederatedContinuation => P::FEDERATED_CONTINUATION,
        AttemptLoginOutcomeMqls::FederatedAccountNotLoggedIn => P::FEDERATED_ACCOUNT_NOT_LOGGED_IN,
        AttemptLoginOutcomeMqls::FederatedAccountIsSignUp => P::FEDERATED_ACCOUNT_IS_SIGN_UP,
        AttemptLoginOutcomeMqls::FederatedAccountIsNotAvailable => {
            P::FEDERATED_ACCOUNT_IS_NOT_AVAILABLE
        }
        AttemptLoginOutcomeMqls::FederatedIdpReturnedError => P::FEDERATED_IDP_RETURNED_ERROR,
        AttemptLoginOutcomeMqls::FederatedIdpNetworkError => P::FEDERATED_IDP_NETWORK_ERROR,
        AttemptLoginOutcomeMqls::FederatedTokenRequestAborted => P::FEDERATED_TOKEN_REQUEST_ABORTED,
        AttemptLoginOutcomeMqls::FederatedFrameNotActive => P::FEDERATED_FRAME_NOT_ACTIVE,
        AttemptLoginOutcomeMqls::FederatedExpectedAccountNotPresent => {
            P::FEDERATED_EXPECTED_ACCOUNT_NOT_PRESENT
        }
        AttemptLoginOutcomeMqls::FederatedTimeout => P::FEDERATED_TIMEOUT,
        AttemptLoginOutcomeMqls::FillingNotAllowed => P::FILLING_NOT_ALLOWED,
        AttemptLoginOutcomeMqls::FillingInterruptedByPageChange => {
            P::FILLING_INTERRUPTED_BY_PAGE_CHANGE
        }
    }
}

/// `actor_login::ActionSequenceDelegate`: outcomes of federated logins, which
/// can come after the AttemptLogin operation completes. It lets
/// password_manager know about them, as they change its own state.
pub trait ActionSequenceDelegate {
    /// `RegisterActionSequenceEnded(callback)`: registers `callback` to run
    /// when the current action sequence ends, with whether it succeeded. The
    /// callback runs until the returned subscription is dropped.
    fn register_action_sequence_ended(&mut self, callback: Box<dyn FnOnce(bool)>) -> Subscription;

    /// `OnFederatedLoginOutcome(result)`: reports the outcome of a federated
    /// login attempt.
    fn on_federated_login_outcome(&mut self, result: LoginStatusResult);
}
