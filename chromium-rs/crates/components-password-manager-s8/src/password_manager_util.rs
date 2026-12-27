// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_manager_util`.
//!
//! This port is for Linux. The functions that only Android, iOS, macOS, Windows
//! or ChromeOS compile are left out, except the biometric functions, which the
//! port keeps although the C++ compiles them for macOS, Windows and ChromeOS.
//! Where the C++ reads global state, the port
//! takes it as an argument: the feature flags as a `FeatureList`, the histograms
//! as `Histograms`, the URL parser as a `UrlEnv`, and the Google-domain check as
//! a closure. The C++ null checks on the stores are not needed here: the
//! `PasswordManagerClient` trait returns the stores as references.

use crate::browser_save_password_progress_logger::BrowserSavePasswordProgressLogger;
use crate::password_sync_util;
use crate::sync_service::{SyncService, UserActionableError};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s9::log_manager::LogManager as AutofillLogManager;
use components_autofill_s9::password_generation_util::{
    log_password_generation_event, PasswordGenerationEvent, PasswordGenerationType,
};
use components_password_manager_s1::browser::features::password_features::{
    DEVICE_REAUTH_REFACTOR, PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION,
    PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION,
    PASSWORD_SIGN_IN_IN_CONTEXT_ERROR_RESOLUTION,
};
use components_password_manager_s1::browser::password_store::actionable_error::ActionableError;
use components_password_manager_s1::common::password_manager_constants::SPECIAL_SYMBOLS;
use components_password_manager_s1::common::password_manager_pref_names::{
    BIOMETRIC_AUTHENTICATION_BEFORE_FILLING, HAD_BIOMETRICS_AVAILABLE,
};
use components_password_manager_s4::affiliations::match_type::MatchType;
use components_password_manager_s4::browser::password_form::{PasswordForm, Store, Type};
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s5::password_form_manager_for_ui::PasswordFormManagerForUI;
use components_password_manager_s5::password_manager_driver::PasswordManagerDriver;
use components_password_manager_s6::password_store_util::is_able_to_save_passwords;
use components_password_manager_s7::password_manager_client::PasswordManagerClient;
use components_prefs_s2::pref_service::PrefService;
use components_regional_capabilities_s1::affiliation_utils::FacetUri;
use components_regional_capabilities_s1::url_env::UrlEnv;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use std::borrow::Borrow;
use std::collections::BTreeMap;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::host_is_ip_address;
use url_s3::origin::Origin;

/// `password_manager_util::GetLoginMatchType`: the type of the match for the
/// requested page. A higher value is a weaker match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GetLoginMatchType {
    /// Exact origin or Android credentials.
    Exact,
    /// A web site affiliated with the requesting page.
    Affiliated,
    /// eTLD + 1 match.
    Psl,
    /// The signon realm is grouped with the requesting page URL.
    Grouped,
}

/// `password_manager_util::FrameFillingStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameFillingStatus {
    Allowed,
    TargetFrameDisabled,
    MainFrameDisabled,
}

/// The part of `PasswordManagerClient` that `AutofillClient` gives the context
/// menu flow: `HideSuggestions` for the password generation popup and
/// `HideAutofillFieldIph`. The autofill client is in no crate of the tree.
pub trait ContextMenuAutofillClient {
    /// `AutofillClient::HideSuggestions` with
    /// `SuggestionHidingReason::kOverlappingWithPasswordGenerationPopup`.
    fn hide_suggestions_overlapping_with_password_generation(&mut self);
    /// `AutofillClient::HideAutofillFieldIph`.
    fn hide_autofill_field_iph(&mut self);
}

/// The password generation helper of a driver. `IsGenerationEnabled` is the
/// only method the port calls.
pub trait PasswordGenerationHelper {
    /// `PasswordGenerationFrameHelper::IsGenerationEnabled`.
    fn is_generation_enabled(&self, logging: bool) -> bool;
}

/// `PasswordManagerDriver::GetLastCommittedOrigin`. The driver trait in
/// `components-password-manager-s5` does not have this method, so it is named
/// here.
pub trait DriverLastCommittedOrigin {
    /// The origin of the driver's frame.
    fn get_last_committed_origin(&self) -> Origin;
}

/// `password_manager_util::UpdateMetadataForUsage`.
pub fn update_metadata_for_usage(credential: &mut PasswordForm) {
    if credential.scheme == components_password_manager_s4::browser::password_form::Scheme::Html {
        credential.times_used_in_html_form += 1;
    }
    credential.all_alternative_usernames.clear();
}

/// `password_manager_util::IsLoggingActive`: the client has a log manager, and
/// that log manager is logging.
pub fn is_logging_active<C>(client: &mut C) -> bool
where
    C: PasswordManagerClient<LogManager: AutofillLogManager>,
{
    client
        .get_current_log_manager()
        .is_some_and(|log_manager| log_manager.is_logging_active())
}

/// `password_manager_util::GetLoggerIfAvailable`.
pub fn get_logger_if_available<'a, C>(
    client: &'a mut C,
    deps: &'a dyn ObsoletePrimitives,
) -> Option<BrowserSavePasswordProgressLogger<'a>>
where
    C: PasswordManagerClient<LogManager: AutofillLogManager + Sized>,
{
    if !is_logging_active(client) {
        return None;
    }
    let log_manager = client.get_current_log_manager()?;
    Some(BrowserSavePasswordProgressLogger::new(log_manager, deps))
}

/// `password_manager_util::ManualPasswordGenerationEnabled`. Records the context
/// menu event in `histograms` when the generation is enabled.
pub fn manual_password_generation_enabled<D>(
    driver: Option<&mut D>,
    histograms: &Histograms,
) -> bool
where
    D: PasswordManagerDriver<GenerationHelper: PasswordGenerationHelper>,
{
    let helper_enabled = driver
        .and_then(|driver| driver.get_password_generation_helper())
        .is_some_and(|helper| helper.is_generation_enabled(false));
    if !helper_enabled {
        return false;
    }
    log_password_generation_event(
        histograms,
        PasswordGenerationEvent::PASSWORD_GENERATION_CONTEXT_MENU_SHOWN,
    );
    true
}

/// `password_manager_util::UserTriggeredManualGenerationFromContextMenu`.
pub fn user_triggered_manual_generation_from_context_menu<C, A>(
    password_manager_client: &mut C,
    autofill_client: Option<&mut A>,
    histograms: &Histograms,
) where
    C: PasswordManagerClient,
    A: ContextMenuAutofillClient,
{
    if let Some(autofill_client) = autofill_client {
        autofill_client.hide_suggestions_overlapping_with_password_generation();
        autofill_client.hide_autofill_field_iph();
    }
    password_manager_client.generate_password(PasswordGenerationType::kManual);
    log_password_generation_event(
        histograms,
        PasswordGenerationEvent::PASSWORD_GENERATION_CONTEXT_MENU_PRESSED,
    );
}

/// `password_manager_util::IsAbleToSavePasswords` for the client. Linux checks
/// the profile store only.
pub fn is_able_to_save_passwords_for_client<C>(client: &C) -> bool
where
    C: PasswordManagerClient,
    C::PasswordStoreInterface: PasswordStoreInterface,
{
    is_able_to_save_passwords(client.get_profile_password_store().get_error())
}

/// `GetRecoverableErrorBlockingPasswordSavingOnDesktop`.
fn get_recoverable_error_blocking_password_saving_on_desktop<C, F>(
    client: &C,
    form_manager: Option<&F>,
    features: &FeatureList,
) -> Option<ActionableError>
where
    C: PasswordManagerClient,
    C::PasswordStoreInterface: PasswordStoreInterface,
    F: PasswordFormManagerForUI,
{
    let form_manager = form_manager?;
    let mut has_recoverable_passphrase_error = false;
    let mut has_recoverable_trusted_vault_error = false;
    let mut has_other_blocking_errors = false;
    let store_for_saving =
        form_manager.get_password_store_for_saving(form_manager.get_pending_credentials());
    for store_type in [Store::PROFILE_STORE, Store::ACCOUNT_STORE] {
        if (store_for_saving & store_type) != store_type {
            continue;
        }
        let store = if store_type == Store::ACCOUNT_STORE {
            client.get_account_password_store()
        } else {
            client.get_profile_password_store()
        };
        let error = store.get_error();
        if error == ActionableError::NeedsPassphrase
            && features.is_enabled(&PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION)
        {
            has_recoverable_passphrase_error = true;
        } else if error == ActionableError::TrustedVaultKeyNeeded
            && features.is_enabled(&PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION)
        {
            has_recoverable_trusted_vault_error = true;
        } else if !is_able_to_save_passwords(error) {
            has_other_blocking_errors = true;
        }
    }
    if has_other_blocking_errors {
        return None;
    }
    // DCHECK(!(passphrase && trusted vault)).
    if has_recoverable_passphrase_error {
        return Some(ActionableError::NeedsPassphrase);
    }
    if has_recoverable_trusted_vault_error {
        return Some(ActionableError::TrustedVaultKeyNeeded);
    }
    None
}

/// `password_manager_util::IsLocalPasswordUpdate`.
pub fn is_local_password_update<F>(form_manager: Option<&F>) -> bool
where
    F: PasswordFormManagerForUI,
{
    let Some(form_manager) = form_manager else {
        return false;
    };
    if form_manager.is_password_update() {
        return !form_manager.is_update_affecting_passwords_stored_in_the_google_account();
    }
    let best_matches = form_manager.get_best_matches();
    if best_matches.is_empty() {
        return false;
    }
    let pending_credentials = form_manager.get_pending_credentials();
    if pending_credentials.r#type == Type::Generated {
        return false;
    }
    let account_matches: Vec<&StoredCredential> = best_matches
        .iter()
        .filter(|credential| credential.is_using_account_store())
        .collect();
    if get_match_for_updating(pending_credentials, &account_matches, true).is_some() {
        return false;
    }
    let profile_matches: Vec<&StoredCredential> = best_matches
        .iter()
        .filter(|credential| credential.is_using_profile_store())
        .collect();
    match get_match_for_updating(pending_credentials, &profile_matches, true) {
        Some(profile_match) => profile_match.password_value == pending_credentials.password_value,
        None => false,
    }
}

/// `password_manager_util::GetRecoverableErrorBlockingPasswordSaving`, for
/// desktop. Returns the error, or `None` when saving is not blocked by a
/// recoverable error.
pub fn get_recoverable_error_blocking_password_saving<C, F>(
    client: &C,
    form_manager: Option<&F>,
    features: &FeatureList,
) -> Option<ActionableError>
where
    C: PasswordManagerClient,
    C::PasswordStoreInterface: PasswordStoreInterface,
    C::SyncService: SyncService,
    F: PasswordFormManagerForUI,
{
    if !password_sync_util::has_chosen_to_sync_passwords(client.get_sync_service()) {
        return None;
    }
    if is_local_password_update(form_manager) {
        return None;
    }
    get_recoverable_error_blocking_password_saving_on_desktop(client, form_manager, features)
}

/// `password_manager_util::IsSavingBlockedByTrustedVaultError`.
pub fn is_saving_blocked_by_trusted_vault_error<C, F>(
    client: &C,
    form_manager: Option<&F>,
    features: &FeatureList,
) -> bool
where
    C: PasswordManagerClient,
    C::PasswordStoreInterface: PasswordStoreInterface,
    C::SyncService: SyncService,
    F: PasswordFormManagerForUI,
{
    get_recoverable_error_blocking_password_saving(client, form_manager, features)
        == Some(ActionableError::TrustedVaultKeyNeeded)
}

/// `password_manager_util::IsSavingBlockedByRecoverableError`. The C++ checks
/// only exist on iOS, so on Linux the answer is always false.
pub fn is_saving_blocked_by_recoverable_error<C, F>(_client: &C, _form_manager: Option<&F>) -> bool
where
    C: PasswordManagerClient,
{
    false
}

/// `password_manager_util::ShouldShowTrustedVaultErrorInAutofill`. The Linux
/// branch. `is_google_domain_url` is the `IsGoogleDomainUrl` check with
/// `ALLOW_SUBDOMAIN` and `ALLOW_NON_STANDARD_PORTS`.
pub fn should_show_trusted_vault_error_in_autofill<C, D>(
    client: Option<&C>,
    driver: Option<&D>,
    features: &FeatureList,
    is_google_domain_url: &dyn Fn(&GURL) -> bool,
) -> bool
where
    C: PasswordManagerClient,
    C::PasswordStoreInterface: PasswordStoreInterface,
    C::SyncService: SyncService,
    D: DriverLastCommittedOrigin,
{
    if !features.is_enabled(&PASSWORD_SIGN_IN_IN_CONTEXT_ERROR_RESOLUTION) {
        return false;
    }
    let Some(client) = client else {
        return false;
    };
    if client.is_off_the_record() {
        return false;
    }
    if !password_sync_util::has_chosen_to_sync_passwords(client.get_sync_service()) {
        return false;
    }
    let is_eligible_url =
        |url: &GURL| url.is_valid() && url.scheme_is_http_or_https() && !is_google_domain_url(url);
    if !is_eligible_url(client.get_last_committed_url()) {
        return false;
    }
    if let Some(driver) = driver {
        let frame_url = driver.get_last_committed_origin().get_url(&Url::default());
        if !is_eligible_url(&frame_url) {
            return false;
        }
    }
    if client.get_account_password_store().get_error() == ActionableError::TrustedVaultKeyNeeded {
        return true;
    }
    if client.get_profile_password_store().get_error() == ActionableError::TrustedVaultKeyNeeded {
        return true;
    }
    if let Some(sync_service) = client.get_sync_service() {
        let sync_error = sync_service.get_user_actionable_error();
        if sync_error == UserActionableError::NeedsTrustedVaultKeyForPasswords
            || sync_error == UserActionableError::NeedsTrustedVaultKeyForEverything
        {
            return true;
        }
    }
    false
}

/// `password_manager_util::GetSignonRealmWithProtocolExcluded`: the part of the
/// signon realm after the host's position. It is empty when the host is not in
/// the realm.
pub fn get_signon_realm_with_protocol_excluded(form: &PasswordForm) -> &str {
    let host = form.url.get_host();
    let host = String::from_utf8_lossy(&host);
    match form.signon_realm.find(host.as_ref()) {
        Some(after_protocol) => form.signon_realm.get(after_protocol..).unwrap_or(""),
        None => "",
    }
}

/// Maps a match type to a `GetLoginMatchType`.
fn login_match_type(match_type: MatchType) -> GetLoginMatchType {
    if match_type == MatchType::EXACT {
        return GetLoginMatchType::Exact;
    }
    if (match_type & MatchType::AFFILIATED).to_int() != 0 {
        return GetLoginMatchType::Affiliated;
    }
    if (match_type & MatchType::PSL).to_int() != 0 {
        return GetLoginMatchType::Psl;
    }
    if (match_type & MatchType::GROUPED).to_int() != 0 {
        return GetLoginMatchType::Grouped;
    }
    // NOTREACHED: every value of the match type has one of the bits above.
    unreachable!("a match type has no known bit")
}

/// `password_manager_util::GetMatchType` for a `PasswordForm`.
pub fn get_match_type_of_form(form: &PasswordForm) -> GetLoginMatchType {
    // CHECK(form.match_type.has_value()).
    let match_type = form
        .match_type
        .expect_checked("CHECK(form.match_type.has_value())");
    login_match_type(match_type)
}

/// `password_manager_util::GetMatchType` for a `StoredCredential`.
pub fn get_match_type(form: &StoredCredential) -> GetLoginMatchType {
    // CHECK(form.match_type.has_value()).
    let match_type = form
        .match_type
        .expect_checked("CHECK(form.match_type.has_value())");
    login_match_type(match_type)
}

/// Returns the value of an optional that the C++ CHECK requires to be set.
trait ExpectChecked<T> {
    fn expect_checked(self, message: &str) -> T;
}

impl<T: Copy> ExpectChecked<T> for Option<T> {
    /// # Panics
    ///
    /// Panics when the option is empty, as the C++ `CHECK` does.
    fn expect_checked(self, message: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("{message}"),
        }
    }
}

/// `password_manager_util::IsCredentialWeakMatch` for a `PasswordForm`.
pub fn is_credential_weak_match_of_form(form: &PasswordForm) -> bool {
    let match_type = get_match_type_of_form(form);
    match_type == GetLoginMatchType::Psl || match_type == GetLoginMatchType::Grouped
}

/// `password_manager_util::IsCredentialWeakMatch` for a `StoredCredential`.
pub fn is_credential_weak_match(form: &StoredCredential) -> bool {
    let match_type = get_match_type(form);
    match_type == GetLoginMatchType::Psl || match_type == GetLoginMatchType::Grouped
}

/// The priority of a credential: non-PSL before PSL, then the most recently
/// used, then the store.
fn get_priority_properties(form: &StoredCredential) -> (i32, Time, i32) {
    (
        -(get_match_type(form) as i32),
        form.date_last_used,
        form.in_store.to_int(),
    )
}

/// `IsBetterMatchStored`.
fn is_better_match_stored(lhs: &StoredCredential, rhs: &StoredCredential) -> bool {
    let lhs_props = get_priority_properties(lhs);
    let rhs_props = get_priority_properties(rhs);
    lhs_props.partial_cmp(&rhs_props) == Some(std::cmp::Ordering::Greater)
}

/// `password_manager_util::FindBestMatches`. Sorts `matches` in place, best
/// first, and returns the best matches.
///
/// # Panics
///
/// Panics when a match is blocked by the user, as the C++ `CHECK` does.
pub fn find_best_matches(matches: &mut [StoredCredential]) -> Vec<StoredCredential> {
    assert!(
        !matches.iter().any(|credential| credential.blocked_by_user),
        "CHECK(none_of(matches, blocked_by_user))"
    );
    matches.sort_by(|lhs, rhs| {
        if is_better_match_stored(lhs, rhs) {
            std::cmp::Ordering::Less
        } else if is_better_match_stored(rhs, lhs) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut best_matches: Vec<StoredCredential> = Vec::new();
    let mut matches_per_username: BTreeMap<Vec<u16>, Vec<StoredCredential>> = BTreeMap::new();
    for match_ in matches.iter() {
        match matches_per_username.get_mut(&match_.username_value) {
            None => {
                matches_per_username
                    .entry(match_.username_value.clone())
                    .or_default()
                    .push(clone_stored_credential(match_));
                best_matches.push(clone_stored_credential(match_));
            }
            Some(forms_for_username) => {
                if forms_for_username
                    .iter()
                    .any(|form| form.in_store == match_.in_store)
                {
                    continue;
                }
                if let Some(duplicate) = best_matches.iter_mut().find(|form| {
                    match_.username_value == form.username_value
                        && match_.password_value == form.password_value
                }) {
                    duplicate.in_store = duplicate.in_store | match_.in_store;
                    continue;
                }
                best_matches.push(clone_stored_credential(match_));
                forms_for_username.push(clone_stored_credential(match_));
            }
        }
    }
    best_matches
}

/// `password_manager_util::FindFormByUsername`. Returns the first form with
/// `username_value`. The slice may hold forms or references to forms.
pub fn find_form_by_username<'a, F: Borrow<PasswordForm>>(
    forms: &'a [F],
    username_value: &[u16],
) -> Option<&'a PasswordForm> {
    forms
        .iter()
        .map(|form| form.borrow())
        .find(|form| form.username_value == username_value)
}

/// `password_manager_util::FindCredentialByUsername`. Returns the first
/// credential with `username_value`.
pub fn find_credential_by_username<'a, F: Borrow<StoredCredential>>(
    forms: &'a [F],
    username_value: &[u16],
) -> Option<&'a StoredCredential> {
    forms
        .iter()
        .map(|form| form.borrow())
        .find(|form| form.username_value == username_value)
}

/// `password_manager_util::FindChangedPasswordLoginWithBackup`.
pub fn find_changed_password_login_with_backup<F>(
    submitted_manager: &F,
) -> Option<&StoredCredential>
where
    F: PasswordFormManagerForUI,
{
    let match_ = find_credential_by_username(
        submitted_manager.get_best_matches(),
        &submitted_manager.get_pending_credentials().username_value,
    )?;
    if match_.r#type == Type::ChangeSubmission && match_.get_password_backup().is_some() {
        Some(match_)
    } else {
        None
    }
}

/// `IsEligibleForEmptyUsernameMatching`.
fn is_eligible_for_empty_username_matching(submitted_form: &PasswordForm) -> bool {
    submitted_form.username_value.is_empty() && submitted_form.r#type != Type::Api
}

/// `password_manager_util::GetMatchForUpdating`. Returns the credential in
/// `credentials` to update with the submitted form, or `None` when the form
/// looks like a new credential.
pub fn get_match_for_updating<'a>(
    submitted_form: &PasswordForm,
    credentials: &[&'a StoredCredential],
    username_updated_in_bubble: bool,
) -> Option<&'a StoredCredential> {
    if submitted_form.is_federated_credential() {
        return None;
    }
    let submitted_form_password_value = submitted_form.password_value.secure_value();
    if is_eligible_for_empty_username_matching(submitted_form) {
        let mut best_match: Option<&'a StoredCredential> = None;
        for &stored_match in credentials {
            if stored_match.password_value == submitted_form_password_value
                && best_match.is_none_or(|best| is_better_match_stored(stored_match, best))
            {
                best_match = Some(stored_match);
            }
        }
        if best_match.is_some() {
            return best_match;
        }
    }
    let username_match: Option<&'a StoredCredential> = credentials
        .iter()
        .copied()
        .find(|credential| credential.username_value == submitted_form.username_value);
    if let Some(username_match) = username_match {
        // An unset optional compares less than any match type.
        let password_change_should_update_match = submitted_form.r#type == Type::ChangeSubmission
            && username_match
                .match_type
                .is_none_or(|match_type| match_type.to_int() < MatchType::GROUPED.to_int());
        if !is_credential_weak_match(username_match) || password_change_should_update_match {
            return Some(username_match);
        }
        let password_to_save = if submitted_form.new_password_value.empty() {
            &submitted_form.password_value
        } else {
            &submitted_form.new_password_value
        };
        return if *password_to_save == username_match.password_value {
            Some(username_match)
        } else {
            None
        };
    }
    if is_eligible_for_empty_username_matching(submitted_form)
        && !username_updated_in_bubble
        && !credentials.is_empty()
    {
        return credentials.first().copied();
    }
    None
}

/// `password_manager_util::MakeNormalizedBlocklistedForm`. Android facet URIs
/// keep their URL; other URLs keep only the origin.
pub fn make_normalized_blocklisted_form(digest: PasswordFormDigest, env: &UrlEnv) -> PasswordForm {
    let mut result = PasswordForm {
        blocked_by_user: true,
        scheme: digest.scheme,
        signon_realm: digest.signon_realm,
        ..PasswordForm::default()
    };
    let spec = digest.url.spec();
    if FacetUri::from_potentially_invalid_spec(env, spec).is_valid_android_facet_uri() {
        result.url = digest.url;
    } else {
        result.url = digest.url.deprecated_get_origin_as_url(&env.url());
    }
    result
}

/// `password_manager_util::ShouldBiometricAuthenticationForFillingToggleBeVisible`.
/// The C++ compiles it for macOS, Windows and ChromeOS. It reads the local state.
pub fn should_biometric_authentication_for_filling_toggle_be_visible(
    local_state: &PrefService,
) -> bool {
    local_state.get_boolean(HAD_BIOMETRICS_AVAILABLE)
}

/// `password_manager_util::ShouldShowBiometricAuthenticationBeforeFillingPromo`.
/// `client` is `None` where the C++ passes `nullptr`. The device auth checker
/// comes from the legacy authenticator while `kDeviceReauthRefactor` is off.
pub fn should_show_biometric_authentication_before_filling_promo<C>(
    client: Option<&mut C>,
    features: &FeatureList,
) -> bool
where
    C: PasswordManagerClient,
{
    let Some(client) = client else {
        return false;
    };
    if !features.is_enabled(&DEVICE_REAUTH_REFACTOR) {
        let Some(mut device_authenticator) = client.get_device_authenticator() else {
            return false;
        };
        if !device_authenticator.can_authenticate_with_biometrics() {
            return false;
        }
        return !client
            .get_prefs()
            .get_boolean(BIOMETRIC_AUTHENTICATION_BEFORE_FILLING);
    }
    let Some(mut checker) = client.get_device_auth_availability_checker() else {
        return false;
    };
    if !checker.can_authenticate_with_biometrics() {
        return false;
    }
    !client
        .get_prefs()
        .get_boolean(BIOMETRIC_AUTHENTICATION_BEFORE_FILLING)
}

/// `password_manager_util::StripAuthAndParams`: removes the credentials, the
/// query and the reference.
pub fn strip_auth_and_params(gurl: &GURL) -> GURL {
    let mut rep = Replacements::<u8>::new(gurl.spec(), gurl.parsed_for_possibly_invalid_spec());
    rep.clear_username();
    rep.clear_password();
    rep.clear_query();
    rep.clear_ref();
    gurl.replace_components(&Url::default(), &rep)
}

/// `password_manager_util::ConstructGURLWithScheme`. Adds `https://` when the URL
/// has no scheme, and `http://` for an IP address.
pub fn construct_gurl_with_scheme(url: &str) -> GURL {
    let deps = Url::default();
    let gurl = url_parse_s1::gurl(url);
    if gurl.has_scheme() {
        return gurl;
    }
    let https_url = url_parse_s1::gurl(&format!("https://{url}"));
    let host = https_url.get_host();
    if host_is_ip_address(&deps, &host) {
        let mut replacements = Replacements::<u8>::new(
            https_url.spec(),
            https_url.parsed_for_possibly_invalid_spec(),
        );
        replacements.set_scheme_str(b"http");
        return https_url.replace_components(&deps, &replacements);
    }
    https_url
}

/// `password_manager_util::GetSignonRealm`: the origin of `url`, as the signon
/// realm of an HTML form.
pub fn get_signon_realm(url: &GURL) -> String {
    let mut rep = Replacements::<u8>::new(url.spec(), url.parsed_for_possibly_invalid_spec());
    rep.clear_username();
    rep.clear_password();
    rep.clear_query();
    rep.clear_ref();
    rep.set_path_str(b"");
    String::from_utf8_lossy(url.replace_components(&Url::default(), &rep).spec()).into_owned()
}

/// `password_manager_util::IsNumeric`.
pub fn is_numeric(c: u16) -> bool {
    (u16::from(b'0')..=u16::from(b'9')).contains(&c)
}

/// `password_manager_util::IsLetter`.
pub fn is_letter(c: u16) -> bool {
    is_lowercase_letter(c) || is_uppercase_letter(c)
}

/// `password_manager_util::IsLowercaseLetter`.
pub fn is_lowercase_letter(c: u16) -> bool {
    (u16::from(b'a')..=u16::from(b'z')).contains(&c)
}

/// `password_manager_util::IsUppercaseLetter`.
pub fn is_uppercase_letter(c: u16) -> bool {
    (u16::from(b'A')..=u16::from(b'Z')).contains(&c)
}

/// `password_manager_util::IsSpecialSymbol`: `c` is one of the special symbols
/// of `password_manager::constants::kSpecialSymbols`.
pub fn is_special_symbol(c: u16) -> bool {
    u8::try_from(c).is_ok_and(|byte| SPECIAL_SYMBOLS.as_bytes().contains(&byte))
}

/// `password_manager_util::IsSingleUsernameType`.
pub fn is_single_username_type(type_: FieldType) -> bool {
    type_ == FieldType::SINGLE_USERNAME
        || type_ == FieldType::SINGLE_USERNAME_FORGOT_PASSWORD
        || type_ == FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES
}

/// `password_manager_util::GetHumanReadableRealm`. Android realms show the
/// package name; web realms show the host; anything else is shown as it is.
pub fn get_human_readable_realm(signon_realm: &str, env: &UrlEnv) -> Vec<u16> {
    let maybe_facet_uri = FacetUri::from_potentially_invalid_spec(env, signon_realm.as_bytes());
    if maybe_facet_uri.is_valid_android_facet_uri() {
        let package = String::from_utf8_lossy(maybe_facet_uri.android_package_name()).into_owned();
        return format!("android://{package}/").encode_utf16().collect();
    }
    let realm = url_parse_s1::gurl(signon_realm);
    if realm.is_valid() && realm.has_host() {
        return String::from_utf8_lossy(&realm.get_host())
            .encode_utf16()
            .collect();
    }
    signon_realm.encode_utf16().collect()
}

/// `password_manager_util::CheckFillingEnabledForFrame`.
pub fn check_filling_enabled_for_frame<C, D>(client: &C, driver: &D) -> FrameFillingStatus
where
    C: PasswordManagerClient,
    D: DriverLastCommittedOrigin,
{
    let frame_origin = driver.get_last_committed_origin();
    if !client.is_filling_enabled(&frame_origin) {
        return FrameFillingStatus::TargetFrameDisabled;
    }
    let main_frame_origin = client.get_last_committed_origin();
    if !frame_origin.is_same_origin_with(&main_frame_origin)
        && !client.is_filling_enabled(&main_frame_origin)
    {
        return FrameFillingStatus::MainFrameDisabled;
    }
    FrameFillingStatus::Allowed
}

/// `password_manager_util::IsFillingEnabledForFrame`.
pub fn is_filling_enabled_for_frame<C, D>(client: &C, driver: &D) -> bool
where
    C: PasswordManagerClient,
    D: DriverLastCommittedOrigin,
{
    check_filling_enabled_for_frame(client, driver) == FrameFillingStatus::Allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_classes_follow_the_ascii_ranges() {
        let digit = u16::from(b'7');
        assert!(is_numeric(digit));
        assert!(!is_numeric(u16::from(b'a')));
        assert!(is_letter(u16::from(b'q')));
        assert!(is_letter(u16::from(b'Q')));
        assert!(is_lowercase_letter(u16::from(b'z')));
        assert!(!is_lowercase_letter(u16::from(b'Z')));
        assert!(is_uppercase_letter(u16::from(b'A')));
        assert!(!is_uppercase_letter(u16::from(b'@')));
    }

    #[test]
    fn special_symbols_are_the_password_symbols() {
        assert!(is_special_symbol(u16::from(b'!')));
        assert!(is_special_symbol(u16::from(b'~')));
        assert!(!is_special_symbol(u16::from(b' ')));
        assert!(!is_special_symbol(u16::from(b'a')));
        // A non-ASCII character is never a symbol in the list.
        assert!(!is_special_symbol(0x2022));
    }

    #[test]
    fn signon_realm_with_protocol_excluded_starts_at_the_host() {
        let form = PasswordForm {
            signon_realm: "https://www.example.com/".to_string(),
            url: url_parse_s1::gurl("https://www.example.com/login"),
            ..PasswordForm::default()
        };
        assert_eq!(
            get_signon_realm_with_protocol_excluded(&form),
            "www.example.com/"
        );
    }

    #[test]
    fn strip_auth_and_params_keeps_only_the_origin_and_path() {
        let url = url_parse_s1::gurl("https://user:secret@example.com/path?query=1#ref");
        let stripped = strip_auth_and_params(&url);
        assert_eq!(stripped.spec(), b"https://example.com/path");
    }

    #[test]
    fn get_signon_realm_is_the_origin_with_an_empty_path() {
        let url = url_parse_s1::gurl("https://www.example.com/a/b?x#y");
        assert_eq!(get_signon_realm(&url), "https://www.example.com/");
    }

    #[test]
    fn construct_gurl_with_scheme_adds_https_or_http_for_ip_addresses() {
        assert_eq!(
            construct_gurl_with_scheme("example.com").spec(),
            b"https://example.com/"
        );
        assert_eq!(
            construct_gurl_with_scheme("https://example.com/x").spec(),
            b"https://example.com/x"
        );
        assert_eq!(
            construct_gurl_with_scheme("127.0.0.1").spec(),
            b"http://127.0.0.1/"
        );
    }

    #[test]
    fn update_metadata_for_usage_counts_html_forms_and_clears_usernames() {
        let mut form = PasswordForm {
            scheme: components_password_manager_s4::browser::password_form::Scheme::Html,
            all_alternative_usernames: Vec::new(),
            ..PasswordForm::default()
        };
        update_metadata_for_usage(&mut form);
        assert_eq!(form.times_used_in_html_form, 1);
        assert!(form.all_alternative_usernames.is_empty());
    }
}

#[cfg(test)]
mod unittest;
