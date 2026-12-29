// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_manager_client.{h,cc}`:
//! `password_manager::PasswordManagerClient`.
//!
//! The C++ class is an abstract interface with virtual methods. Here it is a
//! trait. The C++ default bodies are the default methods of the trait. Pure
//! virtual methods are required methods.
//!
//! Objects that the embedder owns, and that no crate of this tree has ported
//! yet, are associated types, so the trait does not depend on them: the
//! embedder names its own types. Methods whose default is `nullptr` return
//! `Option`. Methods that return a pointer that the embedder must always give
//! return a reference.
//!
//! Only the Linux and ChromeOS branches are ported. The Android methods are
//! `other-system Android` and are not here. The Windows, Linux, Mac and
//! ChromeOS methods, and the methods that depend on `ON_FOCUS_PING_ENABLED`, are
//! ported. Methods guarded by `BUILDFLAG(IS_IOS)` are left out, as iOS is not
//! a target here.
//!
//! The C++ `GetPasswordManager()` and `GetPasswordFeatureManager()` have a
//! const and a non-const overload. The Rust trait has the `&self` method and a
//! `_mut` method. The `_mut` default returns `None`, as the default of the const
//! method does.
//!
//! The `base::Location` argument of the C++ store methods is not ported.
//!
//! The callbacks are `Box<dyn FnOnce>` or `Box<dyn Fn>`, as in the C++.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FocusedFieldType;
use components_autofill_s3::unique_ids::{FieldGlobalId, FieldRendererId, FormGlobalId};
use components_autofill_s4::language_code::LanguageCode;
use components_autofill_s6::components::password_manager::core::browser::manage_passwords_referrer::ManagePasswordsReferrer;
use components_autofill_s9::password_generation_util::PasswordGenerationType;
use components_password_manager_s1::browser::password_cross_domain_confirmation_popup_controller::PasswordCrossDomainConfirmationPopupController;
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_manager_driver::PasswordManagerDriver;
use net_cert_s2::cert_status_flags::CertStatus;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `password_manager::ErrorMessageFlowType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorMessageFlowType {
    SaveFlow,
    FillFlow,
}

/// `password_manager::LeakDetectionInitiator`, from
/// `leak_detection/leak_detection_request_utils.h`. Only the first variant
/// is used by the defaults here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeakDetectionInitiator {
    #[default]
    SignInCheck = 0,
    BulkSyncedPasswordsCheck = 1,
    EditCheck = 2,
    IGABulkSyncedPasswordsCheck = 3,
    ClientUseCaseUnspecified = 4,
    DesktopProactivePasswordCheckup = 5,
    IosProactivePasswordCheckup = 6,
    IOSWebViewSignInCheck = 7,
}

/// `profile_metrics::BrowserProfileType`, from `components/profile_metrics/`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserProfileType {
    #[default]
    Regular = 0,
    Incognito = 1,
    Guest = 2,
    System = 3,
    OtherOffTheRecordProfile = 4,
    EnterpriseIsolated = 6,
    TopChromeWebUIProfile = 7,
}

/// `PasswordManagerClient::ReauthSucceeded`: a `base::StrongAlias<bool>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReauthSucceeded(pub bool);

/// `PasswordManagerClient::CredentialsCallback`.
pub type CredentialsCallback = Box<dyn FnOnce(Option<&PasswordForm>)>;

/// The client of the password manager. One is created for each `WebContents`.
///
/// "Main frame" means the primary main frame, as in the C++.
pub trait PasswordManagerClient {
    /// `PasswordFormManagerForUI`, the form manager that the UI gets.
    type FormManagerForUi: components_password_manager_s5::password_form_manager_for_ui::PasswordFormManagerForUI;
    /// `signin::IdentityManager`.
    type IdentityManager: ?Sized;
    /// `syncer::SyncService`.
    type SyncService: ?Sized;
    /// `metrics::ProfileMetricsService`.
    type ProfileMetricsService: ?Sized;
    /// `affiliations::AffiliationService`.
    type AffiliationService: ?Sized;
    /// `PasswordStoreInterface`.
    type PasswordStoreInterface: ?Sized;
    /// `PasswordReuseManager`.
    type PasswordReuseManager: ?Sized;
    /// `PasswordChangeServiceInterface`.
    type PasswordChangeService: ?Sized;
    /// `PasswordFeatureManager`.
    type PasswordFeatureManager: ?Sized;
    /// `PasswordManagerInterface`.
    type PasswordManagerInterface: ?Sized;
    /// `HttpAuthManager`.
    type HttpAuthManager: ?Sized;
    /// `OtpManager`.
    type OtpManager: ?Sized;
    /// `autofill::AutofillCrowdsourcingManager`.
    type AutofillCrowdsourcingManager: ?Sized;
    /// `autofill::LogManager`.
    type LogManager: ?Sized;
    /// `FieldInfoManager`.
    type FieldInfoManager: ?Sized;
    /// `PasswordRequirementsService`.
    type PasswordRequirementsService: ?Sized;
    /// `favicon::FaviconService`.
    type FaviconService: ?Sized;
    /// `network::SharedURLLoaderFactory`, held as `scoped_refptr` in C++.
    type SharedUrlLoaderFactory: ?Sized;
    /// `network::mojom::NetworkContext`.
    type NetworkContext: ?Sized;
    /// `PasswordManagerMetricsRecorder`.
    type PasswordManagerMetricsRecorder: ?Sized;
    /// `UndoPasswordChangeController`.
    type UndoPasswordChangeController: ?Sized;
    /// `CredentialsFilter` of the store results.
    type StoreResultFilter: ?Sized;
    /// `WebAuthnCredentialsDelegate`.
    type WebAuthnCredentialsDelegate: ?Sized;
    /// `safe_browsing::PasswordProtectionService`.
    type PasswordProtectionService: ?Sized;
    /// `LeakedPasswordDetails`.
    type LeakedPasswordDetails;
    /// `trusted_vault::TrustedVaultUserActionTriggerForUMA`.
    type TrustedVaultUserActionTrigger;

    // `PasswordManagerClient()` and the deleted copy operations: a Rust type
    // is built by its implementation, and is not copied by this trait.

    /// Is saving new data for password autofill and filling of saved data
    /// enabled for the current profile and page? Saving is disabled in
    /// Incognito mode.
    ///
    /// Opaque origins (e.g., sandboxed iframes or data URLs) are blocked from
    /// saving and filling for security reasons.
    fn is_saving_and_filling_enabled(&self, _origin: &Origin) -> bool {
        true
    }

    /// Checks if filling is enabled on the current page. Filling is disabled in
    /// the presence of SSL errors or untrusted active content on a page.
    ///
    /// Opaque origins are blocked from filling for security reasons.
    fn is_filling_enabled(&self, _origin: &Origin) -> bool {
        true
    }

    /// Checks if the field was last filled with an OTP.
    fn is_field_filled_with_otp(
        &mut self,
        _form_id: FormGlobalId,
        _field_id: FieldGlobalId,
    ) -> bool {
        false
    }

    /// Checks if the auto sign-in functionality is enabled.
    fn is_auto_sign_in_enabled(&self) -> bool {
        false
    }

    /// Informs the embedder of a password form that can be saved or updated in
    /// password store if the user allows it. The embedder is not required to
    /// prompt the user. Returns true if the prompt was displayed.
    ///
    /// `is_update` is true in three cases: a change password form was submitted
    /// with one stored credential, or with more than one, or a sign-in form was
    /// submitted with a password different from the stored one.
    fn prompt_user_to_save_or_update_password(
        &mut self,
        form_to_save: Box<Self::FormManagerForUi>,
        is_update: bool,
    ) -> bool;

    /// Informs the embedder that the user can move the given form to their
    /// account store.
    fn prompt_user_to_move_password_to_account(
        &mut self,
        form_to_move: Box<Self::FormManagerForUi>,
    );

    /// Informs the embedder that the user started typing a password and a
    /// password prompt should be available on click on the omnibox icon.
    fn show_manual_fallback_for_saving(
        &mut self,
        form_to_save: Box<Self::FormManagerForUi>,
        has_generated_password: bool,
        is_update: bool,
    );

    /// Informs the embedder that the user cleared the password field and the
    /// fallback for password saving should be not available.
    fn hide_manual_fallback_for_saving(&mut self);

    /// Informs the embedder that the focus changed to a different input in the
    /// same frame (e.g. tabbed from email to password field).
    fn focused_input_changed<D: PasswordManagerDriver>(
        &mut self,
        driver: &mut D,
        focused_field_id: FieldRendererId,
        focused_field_type: FocusedFieldType,
    );

    /// Informs the embedder of password forms that the user should choose from.
    /// Returns true if the prompt is displayed. If it is not displayed, returns
    /// false and does not call `callback`. `callback` gets the chosen form.
    fn prompt_user_to_choose_credentials(
        &mut self,
        local_forms: Vec<Box<PasswordForm>>,
        origin: &Origin,
        callback: CredentialsCallback,
    ) -> bool;

    /// Checks whether user re-authentication should be triggered before password
    /// filling.
    fn is_reauth_before_filling_required<C: ?Sized>(&mut self, _checker: &mut C) -> bool {
        false
    }

    /// `IsReauthBeforeFillingRequiredLegacy`, kept until `kDeviceReauthRefactor`
    /// is removed.
    fn is_reauth_before_filling_required_legacy<A: ?Sized>(
        &mut self,
        _authenticator: &mut A,
    ) -> bool {
        false
    }

    /// Creates a `DeviceAuthAvailabilityChecker`, or returns `None` if device
    /// auth isn't supported on this platform (e.g. Linux).
    fn get_device_auth_availability_checker(
        &mut self,
    ) -> Option<Box<dyn components_feature_engagement_s1::device_auth_availability_checker::DeviceAuthAvailabilityChecker>>{
        None
    }

    /// Creates a `DeviceAuthenticator`, or returns `None` if device auth isn't
    /// supported on this platform (e.g. Linux).
    fn get_device_authenticator(
        &mut self,
    ) -> Option<Box<dyn components_feature_engagement_s1::device_authenticator::DeviceAuthenticator>>
    {
        None
    }

    /// Informs the embedder that the user has requested to generate a password
    /// in the focused password field.
    fn generate_password(&mut self, _type: PasswordGenerationType) {}

    /// Informs the embedder that automatic signing in just happened. The form
    /// returned to the site is `local_forms[0]`. `origin` is the site the user
    /// was auto signed in to.
    fn notify_user_auto_signin(&mut self, local_forms: Vec<Box<PasswordForm>>, origin: &Origin);

    /// Informs the embedder that automatic signin would have happened if the
    /// user had been through the first-run experience.
    fn notify_user_could_be_auto_signed_in(&mut self, form: Box<PasswordForm>);

    /// Informs the embedder that the user signed in with a saved credential.
    /// `submitted_manager` is the form used, and allows the credentials to be
    /// moved.
    fn notify_successful_login_with_existing_password(
        &mut self,
        submitted_manager: Box<Self::FormManagerForUi>,
    );

    /// Informs that a successful login has just happened.
    fn notify_on_successful_login(&mut self, _submitted_username: &[u16]) {}

    /// Informs that the Keychain is not available.
    fn notify_keychain_error(&mut self);

    /// Informs that a credential filled by Touch To Fill can be submitted.
    fn start_submission_tracking_after_touch_to_fill(&mut self, _filled_username: &[u16]) {}

    /// Informs that a successful submission didn't happen after Touch To Fill.
    fn reset_submission_tracking_after_touch_to_fill(&mut self) {}

    /// True if there is a Password Change ongoing in the tab.
    fn is_password_change_ongoing(&mut self) -> bool;

    /// Informs the embedder that the site called `store()`.
    fn notify_store_password_called(&mut self);

    /// Updates the CredentialCache used to display fetched credentials in the UI.
    fn update_credential_cache(
        &mut self,
        _origin: &Origin,
        _best_matches: &[PasswordForm],
        _is_blocklisted: bool,
        _backend_error: Option<PasswordStoreBackendError>,
    ) {
    }

    /// Called when a password is saved in an automated fashion.
    fn automatic_password_save(
        &mut self,
        saved_form_manager: Box<Self::FormManagerForUi>,
        is_update_confirmation: bool,
    );

    /// Called when a password is autofilled. `best_matches` contains the form
    /// into which a password was filled. `federated_matches` are the stored
    /// federated matches relevant to the filled form. The default is a no-op.
    fn password_was_autofilled(
        &mut self,
        _best_matches: &[StoredCredential],
        _origin: &Origin,
        _federated_matches: &[StoredCredential],
        _was_autofilled_on_pageload: bool,
    ) {
    }

    /// Sends the username and password from `preferred_match` for filling in the
    /// http auth prompt.
    fn autofill_http_auth(
        &mut self,
        _preferred_match: &PasswordForm,
        _form_manager: Option<&Self::FormManagerForUi>,
    ) {
    }

    /// Informs the embedder that user credentials were leaked.
    fn notify_user_credentials_were_leaked(&mut self, _details: Self::LeakedPasswordDetails) {}

    /// Gets prefs associated with this embedder.
    fn get_prefs(&self) -> &components_prefs_s2::pref_service::PrefService;

    /// Returns the `ProfileMetricsService` associated with this client.
    fn get_profile_metrics_service(&mut self) -> &mut Self::ProfileMetricsService;

    /// Gets local state prefs.
    fn get_local_state_prefs(&self) -> &components_prefs_s2::pref_service::PrefService;

    /// Gets the sync service associated with this client.
    fn get_sync_service(&self) -> Option<&Self::SyncService>;

    /// Returns the current sync or trusted vault error state that requires user
    /// action, or `ActionableError::NoError` if there is none.
    fn get_actionable_error(&self) -> ActionableError {
        ActionableError::NoError
    }

    /// Starts trusted vault key retrieval for the primary account. The default is
    /// a no-op.
    fn start_trusted_vault_key_retrieval(&mut self, _trigger: Self::TrustedVaultUserActionTrigger) {
    }

    /// Opens the UI allowing the user to enter their custom sync passphrase to
    /// decrypt synced data. The default is a no-op.
    fn start_sync_passphrase_decryption(&mut self) {}

    /// Gets the affiliation service associated with this client.
    fn get_affiliation_service(&mut self) -> &mut Self::AffiliationService;

    /// Returns the profile PasswordStore associated with this instance.
    fn get_profile_password_store(&self) -> &Self::PasswordStoreInterface;

    /// Returns the account PasswordStore associated with this instance.
    fn get_account_password_store(&self) -> &Self::PasswordStoreInterface;

    /// Returns the PasswordReuseManager associated with this instance.
    fn get_password_reuse_manager(&self) -> &Self::PasswordReuseManager;

    /// Returns the PasswordChangeServiceInterface associated with this instance.
    fn get_password_change_service(&self) -> &Self::PasswordChangeService;

    /// Returns true if last navigation page had HTTP error i.e 5XX or 4XX.
    fn was_last_navigation_http_error(&self) -> bool {
        false
    }

    /// Obtains the cert status for the main frame.
    fn get_main_frame_cert_status(&self) -> CertStatus {
        CertStatus::default()
    }

    /// Shows the dialog where the user can accept or decline the global autosignin
    /// setting as a first run experience.
    fn prompt_user_to_enable_autosignin(&mut self) {}

    /// If this browsing session should not be persisted.
    fn is_off_the_record(&self) -> bool {
        false
    }

    /// Returns the profile type of the session.
    fn get_profile_type(&self) -> BrowserProfileType {
        // This is an abstract interface and thus never instantiated directly,
        // therefore it is safe to always return `Regular` here.
        BrowserProfileType::Regular
    }

    /// Returns the PasswordManager associated with this client.
    fn get_password_manager(&self) -> Option<&Self::PasswordManagerInterface> {
        None
    }

    /// The non-const overload of `get_password_manager`.
    fn get_password_manager_mut(&mut self) -> Option<&mut Self::PasswordManagerInterface> {
        None
    }

    /// Returns the PasswordFeatureManager associated with this client.
    fn get_password_feature_manager(&self) -> Option<&Self::PasswordFeatureManager> {
        None
    }

    /// The non-const overload of `get_password_feature_manager`.
    fn get_password_feature_manager_mut(&mut self) -> Option<&mut Self::PasswordFeatureManager> {
        None
    }

    /// Returns the HttpAuthManager associated with this client.
    fn get_http_auth_manager(&mut self) -> Option<&mut Self::HttpAuthManager> {
        None
    }

    /// Returns the OtpManager associated with this client.
    fn get_otp_manager(&mut self) -> Option<&mut Self::OtpManager> {
        None
    }

    /// Returns the AutofillCrowdsourcingManager for votes uploading.
    fn get_autofill_crowdsourcing_manager(
        &mut self,
    ) -> Option<&mut Self::AutofillCrowdsourcingManager> {
        None
    }

    /// Returns true if the main frame URL has a secure origin.
    fn is_committed_main_frame_secure(&self) -> bool {
        false
    }

    /// Returns the committed main frame URL.
    fn get_last_committed_url(&self) -> &GURL;

    /// Returns last committed origin of the main frame.
    fn get_last_committed_origin(&self) -> Origin;

    /// Use this to filter credentials before handling them in password manager.
    fn get_store_result_filter(&self) -> &Self::StoreResultFilter;

    /// Returns a LogManager instance (for chrome://password-manager-internals).
    /// The return value may change over the lifetime of a client, so callers
    /// should call this again instead of storing the result.
    fn get_current_log_manager(&mut self) -> Option<&mut Self::LogManager> {
        None
    }

    /// Records that a password field was seen on this page.
    fn annotate_navigation_entry(&mut self, _has_password_field: bool) {}

    /// Returns the current best guess as to the page's display language.
    fn get_page_language(&self) -> LanguageCode {
        LanguageCode::default()
    }

    /// Returns the `PasswordProtectionService` associated with this instance.
    fn get_password_protection_service(&self) -> &Self::PasswordProtectionService;

    /// Triggers a survey about personalization features in Chrome. The survey is
    /// displayed with a 5s delay, after form submissions. `filling_assistance` is
    /// a human-readable string sent to the server with the survey answers.
    fn trigger_personalization_and_trust_survey(&mut self, _filling_assistance: &str) {}

    /// Checks the safe browsing reputation of the webpage when the user focuses on
    /// a username/password field. Used for reporting only. Pure virtual in C++.
    fn check_safe_browsing_reputation(&mut self, form_action: &GURL, frame_url: &GURL);

    /// If the feature is enabled, sends an event to the enterprise reporting
    /// connector server indicating that the user signed in to a website.
    fn maybe_report_enterprise_login_event(
        &self,
        _url: &GURL,
        _is_federated: bool,
        _federated_origin: &url_s3::scheme_host_port::SchemeHostPort,
        _login_user_name: &[u16],
    ) {
    }

    /// If the feature is enabled, sends an event to the enterprise reporting
    /// connector server indicating that the user has some leaked credentials.
    /// `identities` contains the (url, username) pairs for each leaked identity.
    fn maybe_report_enterprise_password_breach_event(&self, _identities: &[(GURL, Vec<u16>)]) {}

    /// Gets a `ukm::SourceId` associated with the WebContents and its last
    /// committed main frame navigation.
    fn get_ukm_source_id(&mut self) -> SourceId;

    /// Gets a metrics recorder for the currently committed navigation. A caller
    /// must not hold on to the pointer. Returns `None` if the client does not
    /// support metrics recording.
    fn get_metrics_recorder(&mut self) -> Option<&mut Self::PasswordManagerMetricsRecorder>;

    /// Gets the PasswordRequirementsService associated with the client. It may be
    /// `None` if it has not been implemented for a platform, or in an incognito
    /// context.
    fn get_password_requirements_service(
        &mut self,
    ) -> Option<&mut Self::PasswordRequirementsService> {
        None
    }

    /// Returns the favicon service used to retrieve icons for an origin.
    fn get_favicon_service(&mut self) -> Option<&mut Self::FaviconService> {
        None
    }

    /// Returns the identity manager for profile.
    fn get_identity_manager(&mut self) -> &mut Self::IdentityManager;

    /// Returns the identity manager for profile (const overload).
    fn get_identity_manager_ref(&self) -> &Self::IdentityManager;

    /// Returns the field info manager for profile.
    fn get_field_info_manager(&self) -> Option<&Self::FieldInfoManager> {
        None
    }

    /// Returns the URLLoaderFactory owned by the storage partition of the current
    /// profile.
    fn get_url_loader_factory(&mut self) -> std::rc::Rc<Self::SharedUrlLoaderFactory>;

    /// Returns the NetworkContext owned by the storage partition of the current
    /// profile.
    fn get_network_context(&self) -> Option<&Self::NetworkContext> {
        None
    }

    /// Causes all live PasswordFormManager objects to query the password store
    /// again, and update the fill information on the page.
    fn update_form_managers(&mut self) {}

    /// Causes a navigation to the manage passwords page.
    fn navigate_to_manage_passwords_page(&mut self, _referrer: ManagePasswordsReferrer) {}

    /// Returns true if isolation for password sites is enabled.
    fn is_isolation_for_password_sites_enabled(&self) -> bool;

    /// Returns true if the current page is the new tab page.
    fn is_new_tab_page(&self) -> bool;

    /// Returns true if the current page is eligible for inline passkey QR code
    /// sign-in (i.e. a primary Chrome sign-in page).
    fn is_page_eligible_for_inline_qr_code_signin(&self) -> bool {
        false
    }

    /// Returns the WebAuthnCredentialsDelegate for the given driver, if available.
    fn get_web_authn_credentials_delegate_for_driver<D: PasswordManagerDriver>(
        &mut self,
        _driver: &mut D,
    ) -> Option<&mut Self::WebAuthnCredentialsDelegate> {
        None
    }

    /// Returns the Chrome channel for the installation.
    fn get_channel(&self) -> components_variations_s2::channel::Channel {
        components_variations_s2::channel::Channel::Unknown
    }

    /// Refreshes password manager settings stored in prefs.
    fn refresh_password_manager_settings_if_needed(&self) {
        // For most implementations settings do not need to be refreshed.
    }

    /// Starts sign-in from `access_point`.
    fn trigger_sign_in(&self, _access_point: components_signin_s2::signin_metrics::AccessPoint) {}

    /// Shows the bubble with the details of the `form`.
    fn open_password_details_bubble(&mut self, form: &PasswordForm);

    /// Possibly shows a promo priming the user to engage with password saving,
    /// based on the current URL.
    fn maybe_show_save_password_priming_promo(&mut self, origin: &Origin);

    /// Creates and shows the cross domain confirmation popup.
    fn show_cross_domain_confirmation_popup(
        &mut self,
        element_bounds: &RectF,
        text_direction: chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection,
        domain: &GURL,
        password_hostname: &[u16],
        show_warning_text: bool,
        confirmation_callback: Box<dyn FnOnce()>,
    ) -> Box<dyn PasswordCrossDomainConfirmationPopupController>;

    /// Returns the leak detection initiator. The default is `SignInCheck`.
    fn get_leak_detection_initiator(&self) -> LeakDetectionInitiator {
        LeakDetectionInitiator::SignInCheck
    }

    /// Returns the UndoPasswordChangeController. The default is `None`.
    fn get_undo_password_change_controller(
        &mut self,
    ) -> Option<&mut Self::UndoPasswordChangeController> {
        None
    }

    /// Returns true if an actor task is actively actuating on the tab/web state.
    fn is_actor_task_active(&self) -> bool {
        false
    }

    /// Returns true if an actor task is associated with the tab/web state,
    /// including when paused or interrupted.
    fn has_actor_task_on_tab(&self) -> bool {
        false
    }

    /// Notifies the client that a password fill event occurred.
    fn on_password_filled<D: PasswordManagerDriver>(&mut self, _driver: &mut D) {}
}
