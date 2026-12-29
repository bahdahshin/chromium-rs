// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/user_context.{h,cc}`.
//!
//! `UserContext` holds the information that is passed around while
//! authentication is in progress: the account, the credentials and the state of
//! the cryptohome session. The data that only cryptohome uses is in
//! [`CryptohomeContext`].
//!
//! Where C++ returns a reference to a field that may be missing (the replacement
//! key, the authentication factors configuration), the Rust method panics or
//! returns the default, as documented on the method.

use std::cell::OnceCell;

use chromeos_ash_s1::auth_session_intent::{AuthSessionIntent, AuthSessionIntents};
use chromeos_ash_s10::saml_password_attributes::SamlPasswordAttributes;
use chromeos_ash_s10::sync_trusted_vault_keys::SyncTrustedVaultKeys;
use chromeos_ash_s12::auth_factors_configuration::AuthFactorsConfiguration;
use chromeos_ash_s3::challenge_response_key::ChallengeResponseKey;
use chromeos_ash_s6::auth_types::{
    GaiaPassword, LocalPasswordInput, OnlinePassword, PasswordInput, SamlPassword,
};
use chromeos_ash_s6::key::Key;
use chromium_base::time::Time;
use components_optimization_guide_s7::session_auth_factors::SessionAuthFactors;
use components_password_manager_s2::browser::password_hash_data::PasswordHashData;
use components_user_manager_s1::account_id::{empty_account_id, AccountId};
use components_user_manager_s1::user::User;
use components_user_manager_s1::user_type::UserType;
use google_apis_gaia_s1::gaia_auth_util::canonicalize_email;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `user_manager::kGuestUserName`, from `user_names.h`, which has no crate. The
/// guest name is not canonicalized.
const GUEST_USER_NAME: &str = "$guest";

/// `user_manager::CanonicalizeUserID` from `user_names.cc`: the guest name stays
/// as it is, and any other ID is canonicalized as an email.
fn canonicalize_user_id(user_id: &str) -> String {
    if user_id == GUEST_USER_NAME {
        return user_id.to_string();
    }
    canonicalize_email(user_id)
}

/// The authentication flow used during sign-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthFlow {
    /// Online authentication against GAIA. GAIA did not redirect to a SAML IdP.
    GaiaWithoutSaml,
    /// Online authentication against GAIA. GAIA redirected to a SAML IdP.
    GaiaWithSaml,
    /// Offline authentication against a cached key.
    #[default]
    Offline,
    /// Authentication against Active Directory server.
    ActiveDirectory,
}

/// Details of the home directory mount of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountState {
    /// The home directory is persistent, and was freshly created during login.
    NewPersistent,
    /// The home directory is persistent, and existed before the current login.
    ExistingPersistent,
    /// The home directory is mounted as ephemeral.
    Ephemeral,
}

/// The data that is relevant only for the interaction with cryptohome.
#[derive(Clone, Debug, Default)]
pub struct CryptohomeContext {
    is_forcing_dircrypto: bool,
    session_auth_factors: SessionAuthFactors,
    /// The configuration is set, or it is the default when it is read unset.
    auth_factors_configuration: OnceCell<AuthFactorsConfiguration>,
    authsession_id: String,
    broadcast_id: String,
    authorized_for: AuthSessionIntents,
    user_id_hash: String,
    valid_until: Time,
    mount_state: Option<MountState>,
}

impl PartialEq for CryptohomeContext {
    /// `CryptohomeContext::operator==`: the user ID hash and the session ID.
    fn eq(&self, other: &Self) -> bool {
        other.user_id_hash == self.user_id_hash && other.authsession_id == self.authsession_id
    }
}

impl CryptohomeContext {
    /// Whether the directory encryption is being forced.
    pub fn is_forcing_dircrypto(&self) -> bool {
        self.is_forcing_dircrypto
    }

    /// Sets whether the directory encryption is forced.
    pub fn set_is_forcing_dircrypto(&mut self, is_forcing_dircrypto: bool) {
        self.is_forcing_dircrypto = is_forcing_dircrypto;
    }

    /// The auth factors data of the session.
    pub fn get_auth_factors_data(&self) -> &SessionAuthFactors {
        &self.session_auth_factors
    }

    /// Sets the auth factors data of the session.
    pub fn set_session_auth_factors(&mut self, data: SessionAuthFactors) {
        self.session_auth_factors = data;
    }

    /// The auth factors configuration.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the configuration was never set, as the C++
    /// `DCHECK` does. Release builds give the default configuration and keep
    /// it, as the C++ does.
    pub fn get_auth_factors_configuration(&self) -> &AuthFactorsConfiguration {
        self.auth_factors_configuration.get_or_init(|| {
            debug_assert!(false, "AuthFactorsConfiguration has not been set");
            AuthFactorsConfiguration::default()
        })
    }

    /// Whether the auth factors configuration is set.
    pub fn has_auth_factors_configuration(&self) -> bool {
        self.auth_factors_configuration.get().is_some()
    }

    /// Sets the auth factors configuration.
    pub fn set_auth_factors_configuration(&mut self, auth_factors: AuthFactorsConfiguration) {
        self.auth_factors_configuration = OnceCell::from(auth_factors);
    }

    /// Clears the auth factors configuration.
    pub fn clear_auth_factors_configuration(&mut self) {
        self.auth_factors_configuration = OnceCell::new();
    }

    /// The hash of the user ID.
    pub fn get_user_id_hash(&self) -> &str {
        &self.user_id_hash
    }

    /// Sets the hash of the user ID.
    pub fn set_user_id_hash(&mut self, user_id_hash: &str) {
        self.user_id_hash = user_id_hash.to_string();
    }

    /// Sets the auth session ID and the broadcast ID.
    pub fn set_auth_session_ids(&mut self, authsession_id: &str, broadcast_id: &str) {
        // "Overwriting existing auth session ID"
        debug_assert!(self.authsession_id.is_empty());
        self.authsession_id = authsession_id.to_string();
        self.broadcast_id = broadcast_id.to_string();
    }

    /// Clears the auth session IDs, the authorized intents and the lifetime.
    pub fn reset_auth_session_ids(&mut self) {
        self.authsession_id.clear();
        self.broadcast_id.clear();
        self.authorized_for.clear();
        self.valid_until = Time::default();
    }

    /// The auth session ID.
    pub fn get_auth_session_id(&self) -> &str {
        &self.authsession_id
    }

    /// The broadcast ID.
    pub fn get_broadcast_id(&self) -> &str {
        &self.broadcast_id
    }

    /// The time when the session expires.
    pub fn get_session_lifetime(&self) -> Time {
        self.valid_until
    }

    /// Sets the time when the session expires.
    pub fn set_session_lifetime(&mut self, valid_until: Time) {
        self.valid_until = valid_until;
    }

    /// The mount state, if it is known.
    pub fn get_mount_state(&self) -> Option<MountState> {
        self.mount_state
    }

    /// Sets the mount state.
    pub fn set_mount_state(&mut self, mount_state: MountState) {
        self.mount_state = Some(mount_state);
    }

    /// Clears the authorized intents.
    pub fn clear_authorized_intents(&mut self) {
        self.authorized_for.clear();
    }

    /// Adds an authorized intent.
    pub fn add_authorized_intent(&mut self, auth_intent: AuthSessionIntent) {
        self.authorized_for.insert(auth_intent);
    }

    /// The authorized intents.
    pub fn get_authorized_intents(&self) -> AuthSessionIntents {
        self.authorized_for.clone()
    }

    /// Clears the auth session ID.
    pub fn clear_secrets(&mut self) {
        self.authsession_id.clear();
    }
}

/// The state that `UserContext` keeps for one authentication attempt.
#[derive(Clone, Debug)]
pub struct UserContext {
    account_id: AccountId,
    key: Key,
    password_key: Key,
    gaia_password: Option<GaiaPassword>,
    saml_password: Option<SamlPassword>,
    local_input: Option<LocalPasswordInput>,
    replacement_key: Option<Key>,
    challenge_response_keys: Vec<ChallengeResponseKey>,
    auth_code: String,
    refresh_token: String,
    /// The OAuthLogin scoped access token.
    access_token: String,
    is_using_oauth: bool,
    is_using_pin: bool,
    auth_flow: AuthFlow,
    is_using_saml_principals_api: bool,
    user_type: UserType,
    public_session_locale: String,
    public_session_input_method: String,
    device_id: String,
    gaps_cookie: String,
    reauth_proof_token: String,
    is_under_advanced_protection: bool,
    can_lock_managed_guest_session: bool,
    generate_fresh_recovery_id: bool,
    requires_password_confirmation: bool,
    /// The input method used to log in, if a password or a code was used.
    login_input_method_id_used: String,
    /// Used for the SAMLConfirmPassword flow.
    scraped_saml_passwords: Vec<String>,
    cryptohome: CryptohomeContext,
    /// For password reuse detection.
    sync_password_data: Option<PasswordHashData>,
    /// Information about the user's SAML password, such as when it expires.
    saml_password_attributes: Option<SamlPasswordAttributes>,
    /// Information about the user's sync encryption keys.
    sync_trusted_vault_keys: Option<SyncTrustedVaultKeys>,
}

impl Default for UserContext {
    /// The C++ default constructor: an empty account ID.
    fn default() -> Self {
        Self {
            account_id: empty_account_id().clone(),
            key: Key::default(),
            password_key: Key::default(),
            gaia_password: None,
            saml_password: None,
            local_input: None,
            replacement_key: None,
            challenge_response_keys: Vec::new(),
            auth_code: String::new(),
            refresh_token: String::new(),
            access_token: String::new(),
            is_using_oauth: true,
            is_using_pin: false,
            auth_flow: AuthFlow::Offline,
            is_using_saml_principals_api: false,
            user_type: UserType::Regular,
            public_session_locale: String::new(),
            public_session_input_method: String::new(),
            device_id: String::new(),
            gaps_cookie: String::new(),
            reauth_proof_token: String::new(),
            is_under_advanced_protection: false,
            can_lock_managed_guest_session: false,
            generate_fresh_recovery_id: false,
            requires_password_confirmation: false,
            login_input_method_id_used: String::new(),
            scraped_saml_passwords: Vec::new(),
            cryptohome: CryptohomeContext::default(),
            sync_password_data: None,
            saml_password_attributes: None,
            sync_trusted_vault_keys: None,
        }
    }
}

impl PartialEq for UserContext {
    /// `UserContext::operator==`: the account, the key, the tokens, the flags,
    /// the user type, the session values and the cryptohome context. The
    /// passwords and the replacement key are not compared.
    fn eq(&self, context: &Self) -> bool {
        context.account_id == self.account_id
            && context.key == self.key
            && context.auth_code == self.auth_code
            && context.refresh_token == self.refresh_token
            && context.access_token == self.access_token
            && context.is_using_oauth == self.is_using_oauth
            && context.auth_flow == self.auth_flow
            && context.user_type == self.user_type
            && context.public_session_locale == self.public_session_locale
            && context.public_session_input_method == self.public_session_input_method
            && context.login_input_method_id_used == self.login_input_method_id_used
            && context.cryptohome == self.cryptohome
    }
}

impl UserContext {
    /// The constructor from a user: the account ID is canonicalized for a
    /// regular user.
    pub fn new_from_user(user: &User) -> Self {
        let mut context = Self {
            account_id: user.get_account_id().clone(),
            user_type: user.get_type(),
            ..Self::default()
        };
        if context.user_type == UserType::Regular {
            let canonical = canonicalize_user_id(context.account_id.get_user_email());
            context.account_id.set_user_email(&canonical);
        }
        context
    }

    /// The constructor from a user type and an account ID: the account ID is
    /// canonicalized for a regular user.
    pub fn new_with_type(user_type: UserType, account_id: &AccountId) -> Self {
        let mut context = Self {
            account_id: account_id.clone(),
            user_type,
            ..Self::default()
        };
        if context.user_type == UserType::Regular {
            let canonical = canonicalize_user_id(context.account_id.get_user_email());
            context.account_id.set_user_email(&canonical);
        }
        context
    }

    /// The account ID.
    pub fn get_account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// The GAIA ID of the account.
    pub fn get_gaia_id(&self) -> GaiaId {
        self.account_id.get_gaia_id().clone()
    }

    /// The key that is used for authentication.
    pub fn get_key(&self) -> &Key {
        &self.key
    }

    /// The key that is used for authentication, for changing it.
    pub fn get_key_mut(&mut self) -> &mut Key {
        &mut self.key
    }

    /// The key that would replace the key of the authentication.
    ///
    /// # Panics
    ///
    /// Panics when there is no replacement key, as the C++ `value()` does.
    pub fn get_replacement_key(&self) -> &Key {
        match &self.replacement_key {
            Some(key) => key,
            None => panic!("there is no replacement key"),
        }
    }

    /// The replacement key, for changing it.
    ///
    /// # Panics
    ///
    /// Panics when there is no replacement key, as the C++ `value()` does.
    pub fn get_replacement_key_mut(&mut self) -> &mut Key {
        match &mut self.replacement_key {
            Some(key) => key,
            None => panic!("there is no replacement key"),
        }
    }

    /// The plain-text user password.
    pub fn get_password_key(&self) -> &Key {
        &self.password_key
    }

    /// The plain-text user password, for changing it.
    pub fn get_mutable_password_key(&mut self) -> &mut Key {
        &mut self.password_key
    }

    /// The challenge-response keys.
    pub fn get_challenge_response_keys(&self) -> &Vec<ChallengeResponseKey> {
        &self.challenge_response_keys
    }

    /// The challenge-response keys, for changing them.
    pub fn get_mutable_challenge_response_keys(&mut self) -> &mut Vec<ChallengeResponseKey> {
        &mut self.challenge_response_keys
    }

    /// The auth factors data of the session.
    pub fn get_auth_factors_data(&self) -> &SessionAuthFactors {
        self.cryptohome.get_auth_factors_data()
    }

    /// The auth factors configuration. See
    /// [`CryptohomeContext::get_auth_factors_configuration`].
    pub fn get_auth_factors_configuration(&self) -> &AuthFactorsConfiguration {
        self.cryptohome.get_auth_factors_configuration()
    }

    /// Whether the auth factors configuration is set.
    pub fn has_auth_factors_configuration(&self) -> bool {
        self.cryptohome.has_auth_factors_configuration()
    }

    /// The auth code.
    pub fn get_auth_code(&self) -> &str {
        &self.auth_code
    }

    /// The refresh token.
    pub fn get_refresh_token(&self) -> &str {
        &self.refresh_token
    }

    /// The access token.
    pub fn get_access_token(&self) -> &str {
        &self.access_token
    }

    /// The hash of the user ID.
    pub fn get_user_id_hash(&self) -> &str {
        self.cryptohome.get_user_id_hash()
    }

    /// Whether OAuth is used.
    pub fn is_using_oauth(&self) -> bool {
        self.is_using_oauth
    }

    /// Whether a PIN is used.
    pub fn is_using_pin(&self) -> bool {
        self.is_using_pin
    }

    /// Whether the directory encryption is forced.
    pub fn is_forcing_dircrypto(&self) -> bool {
        self.cryptohome.is_forcing_dircrypto()
    }

    /// The authentication flow.
    pub fn get_auth_flow(&self) -> AuthFlow {
        self.auth_flow
    }

    /// Whether the SAML principals API is used.
    pub fn is_using_saml_principals_api(&self) -> bool {
        self.is_using_saml_principals_api
    }

    /// The type of the user.
    pub fn get_user_type(&self) -> UserType {
        self.user_type
    }

    /// The locale of the public session.
    pub fn get_public_session_locale(&self) -> &str {
        &self.public_session_locale
    }

    /// The input method of the public session.
    pub fn get_public_session_input_method(&self) -> &str {
        &self.public_session_input_method
    }

    /// The device ID.
    pub fn get_device_id(&self) -> &str {
        &self.device_id
    }

    /// The GAPS cookie.
    pub fn get_gaps_cookie(&self) -> &str {
        &self.gaps_cookie
    }

    /// The reauth proof token.
    pub fn get_reauth_proof_token(&self) -> &str {
        &self.reauth_proof_token
    }

    /// The sync password data, if it is set.
    pub fn get_sync_password_data(&self) -> &Option<PasswordHashData> {
        &self.sync_password_data
    }

    /// The SAML password attributes, if they are set.
    pub fn get_saml_password_attributes(&self) -> &Option<SamlPasswordAttributes> {
        &self.saml_password_attributes
    }

    /// The sync trusted vault keys, if they are set.
    pub fn get_sync_trusted_vault_keys(&self) -> &Option<SyncTrustedVaultKeys> {
        &self.sync_trusted_vault_keys
    }

    /// Whether a managed guest session can be locked.
    pub fn can_lock_managed_guest_session(&self) -> bool {
        self.can_lock_managed_guest_session
    }

    /// Whether a fresh recovery ID is generated.
    pub fn generate_fresh_recovery_id(&self) -> bool {
        self.generate_fresh_recovery_id
    }

    /// The authorized intents.
    pub fn get_authorized_intents(&self) -> AuthSessionIntents {
        self.cryptohome.get_authorized_intents()
    }

    /// Sets the GAIA password.
    pub fn set_gaia_password(&mut self, password: &GaiaPassword) {
        self.gaia_password = Some(password.clone());
    }

    /// Sets the SAML password.
    pub fn set_saml_password(&mut self, password: &SamlPassword) {
        self.saml_password = Some(password.clone());
    }

    /// Sets the password that was typed locally.
    pub fn set_local_password_input(&mut self, password: &LocalPasswordInput) {
        self.local_input = Some(password.clone());
    }

    /// The online password: the GAIA password, else the SAML password.
    pub fn get_online_password(&self) -> Option<OnlinePassword> {
        if let Some(gaia) = &self.gaia_password {
            Some(OnlinePassword::new(gaia.value().to_string()))
        } else {
            self.saml_password
                .as_ref()
                .map(|saml| OnlinePassword::new(saml.value().to_string()))
        }
    }

    /// The password that was entered: the local input, else the GAIA password,
    /// else the SAML password.
    pub fn get_password(&self) -> Option<PasswordInput> {
        if let Some(local) = &self.local_input {
            Some(PasswordInput::new(local.value().to_string()))
        } else if let Some(gaia) = &self.gaia_password {
            Some(PasswordInput::new(gaia.value().to_string()))
        } else {
            self.saml_password
                .as_ref()
                .map(|saml| PasswordInput::new(saml.value().to_string()))
        }
    }

    /// Whether there are credentials: a valid account with a secret, or an auth
    /// code.
    pub fn has_credentials(&self) -> bool {
        (self.account_id.is_valid() && !self.key.get_secret().is_empty())
            || !self.auth_code.is_empty()
    }

    /// Whether there is a replacement key.
    pub fn has_replacement_key(&self) -> bool {
        self.replacement_key.is_some()
    }

    /// Whether the user is under advanced protection.
    pub fn is_under_advanced_protection(&self) -> bool {
        self.is_under_advanced_protection
    }

    /// Sets the account ID.
    pub fn set_account_id(&mut self, account_id: &AccountId) {
        self.account_id = account_id.clone();
    }

    /// Sets the key.
    pub fn set_key(&mut self, key: &Key) {
        self.key = key.clone();
    }

    /// Sets the replacement key.
    pub fn set_replacement_key(&mut self, replacement_key: &Key) {
        self.replacement_key = Some(replacement_key.clone());
    }

    /// Saves the key as the replacement key, for the key replacement scenario.
    /// An existing replacement key is kept, so that old passwords can be
    /// tried again.
    pub fn save_key_for_replacement(&mut self) {
        if self.replacement_key.is_some() {
            return;
        }
        self.replacement_key = Some(self.key.clone());
    }

    /// Replaces the key with the replacement key, for the password changed
    /// scenario. The replacement key is then gone.
    pub fn reuse_replacement_key(&mut self) {
        let replacement = self.replacement_key.take();
        debug_assert!(replacement.is_some(), "no replacement key to reuse");
        if let Some(key) = replacement {
            self.key = key;
        }
    }

    /// Sets the plain-text password, which is kept for the system services
    /// that need it.
    pub fn set_password_key(&mut self, key: &Key) {
        self.password_key = key.clone();
    }

    /// Sets the auth code.
    pub fn set_auth_code(&mut self, auth_code: &str) {
        self.auth_code = auth_code.to_string();
    }

    /// Sets the refresh token.
    pub fn set_refresh_token(&mut self, refresh_token: &str) {
        self.refresh_token = refresh_token.to_string();
    }

    /// Sets the access token.
    pub fn set_access_token(&mut self, access_token: &str) {
        self.access_token = access_token.to_string();
    }

    /// Sets the hash of the user ID.
    pub fn set_user_id_hash(&mut self, user_id_hash: &str) {
        self.cryptohome.set_user_id_hash(user_id_hash);
    }

    /// Sets whether OAuth is used.
    pub fn set_is_using_oauth(&mut self, is_using_oauth: bool) {
        self.is_using_oauth = is_using_oauth;
    }

    /// Sets whether a PIN is used.
    pub fn set_is_using_pin(&mut self, is_using_pin: bool) {
        self.is_using_pin = is_using_pin;
    }

    /// Sets whether the directory encryption is forced.
    pub fn set_is_forcing_dircrypto(&mut self, is_forcing_dircrypto: bool) {
        self.cryptohome
            .set_is_forcing_dircrypto(is_forcing_dircrypto);
    }

    /// Sets the authentication flow.
    pub fn set_auth_flow(&mut self, auth_flow: AuthFlow) {
        self.auth_flow = auth_flow;
    }

    /// Sets whether the SAML principals API is used.
    pub fn set_is_using_saml_principals_api(&mut self, is_using_saml_principals_api: bool) {
        self.is_using_saml_principals_api = is_using_saml_principals_api;
    }

    /// Sets the locale of the public session.
    pub fn set_public_session_locale(&mut self, locale: &str) {
        self.public_session_locale = locale.to_string();
    }

    /// Sets the input method of the public session.
    pub fn set_public_session_input_method(&mut self, input_method: &str) {
        self.public_session_input_method = input_method.to_string();
    }

    /// Sets the device ID.
    pub fn set_device_id(&mut self, device_id: &str) {
        self.device_id = device_id.to_string();
    }

    /// Sets the GAPS cookie.
    pub fn set_gaps_cookie(&mut self, gaps_cookie: &str) {
        self.gaps_cookie = gaps_cookie.to_string();
    }

    /// Sets the reauth proof token.
    pub fn set_reauth_proof_token(&mut self, reauth_proof_token: &str) {
        self.reauth_proof_token = reauth_proof_token.to_string();
    }

    /// Sets the sync password data.
    pub fn set_sync_password_data(&mut self, sync_password_data: &PasswordHashData) {
        self.sync_password_data = Some(sync_password_data.clone());
    }

    /// Sets the SAML password attributes.
    pub fn set_saml_password_attributes(
        &mut self,
        saml_password_attributes: &SamlPasswordAttributes,
    ) {
        self.saml_password_attributes = Some(saml_password_attributes.clone());
    }

    /// Sets the sync trusted vault keys.
    pub fn set_sync_trusted_vault_keys(&mut self, sync_trusted_vault_keys: &SyncTrustedVaultKeys) {
        self.sync_trusted_vault_keys = Some(sync_trusted_vault_keys.clone());
    }

    /// Sets whether the user is under advanced protection.
    pub fn set_is_under_advanced_protection(&mut self, is_under_advanced_protection: bool) {
        self.is_under_advanced_protection = is_under_advanced_protection;
    }

    /// Sets whether a managed guest session can be locked.
    pub fn set_can_lock_managed_guest_session(&mut self, can_lock_managed_guest_session: bool) {
        self.can_lock_managed_guest_session = can_lock_managed_guest_session;
    }

    /// Sets whether a fresh recovery ID is generated.
    pub fn set_generate_fresh_recovery_id(&mut self, generate_fresh_recovery_id: bool) {
        self.generate_fresh_recovery_id = generate_fresh_recovery_id;
    }

    /// Sets the auth factors data of the session.
    pub fn set_session_auth_factors(&mut self, data: SessionAuthFactors) {
        self.cryptohome.set_session_auth_factors(data);
    }

    /// Sets the auth factors configuration.
    pub fn set_auth_factors_configuration(&mut self, auth_factors: AuthFactorsConfiguration) {
        self.cryptohome.set_auth_factors_configuration(auth_factors);
    }

    /// Clears the auth factors configuration.
    pub fn clear_auth_factors_configuration(&mut self) {
        self.cryptohome.clear_auth_factors_configuration();
    }

    /// Remembers the input method that was used to log in. It can only be set
    /// once.
    ///
    /// # Panics
    ///
    /// Debug builds check that no input method was set before, as the C++
    /// `DCHECK` does.
    pub fn set_login_input_method_id_used(&mut self, input_method_id: &str) {
        debug_assert!(self.login_input_method_id_used.is_empty());
        self.login_input_method_id_used = input_method_id.to_string();
    }

    /// The input method that was used to log in.
    pub fn get_login_input_method_id_used(&self) -> &str {
        &self.login_input_method_id_used
    }

    /// Sets the auth session ID and the broadcast ID.
    pub fn set_auth_session_ids(&mut self, authsession_id: &str, broadcast_id: &str) {
        self.cryptohome
            .set_auth_session_ids(authsession_id, broadcast_id);
    }

    /// Clears the auth session IDs.
    pub fn reset_auth_session_ids(&mut self) {
        self.cryptohome.reset_auth_session_ids();
    }

    /// The auth session ID.
    pub fn get_auth_session_id(&self) -> &str {
        self.cryptohome.get_auth_session_id()
    }

    /// The broadcast ID.
    pub fn get_broadcast_id(&self) -> &str {
        self.cryptohome.get_broadcast_id()
    }

    /// The time when the session expires.
    pub fn get_session_lifetime(&self) -> Time {
        self.cryptohome.get_session_lifetime()
    }

    /// Sets the time when the session expires.
    pub fn set_session_lifetime(&mut self, valid_until: Time) {
        self.cryptohome.set_session_lifetime(valid_until);
    }

    /// The mount state, if it is known.
    pub fn get_mount_state(&self) -> Option<MountState> {
        self.cryptohome.get_mount_state()
    }

    /// Sets the mount state.
    pub fn set_mount_state(&mut self, mount_state: MountState) {
        self.cryptohome.set_mount_state(mount_state);
    }

    /// Clears the authorized intents.
    pub fn clear_authorized_intents(&mut self) {
        self.cryptohome.clear_authorized_intents();
    }

    /// Adds an authorized intent.
    pub fn add_authorized_intent(&mut self, auth_intent: AuthSessionIntent) {
        self.cryptohome.add_authorized_intent(auth_intent);
    }

    /// The SAML passwords that were scraped.
    pub fn get_scraped_saml_passwords(&self) -> Vec<String> {
        self.scraped_saml_passwords.clone()
    }

    /// Sets the SAML passwords that were scraped.
    pub fn set_scraped_saml_passwords(&mut self, scraped_saml_passwords: Vec<String>) {
        self.scraped_saml_passwords = scraped_saml_passwords;
    }

    /// Whether the user must confirm the password.
    pub fn get_requires_password_confirmation(&self) -> bool {
        self.requires_password_confirmation
    }

    /// Sets whether the user must confirm the password.
    pub fn set_requires_password_confirmation(&mut self, is_required: bool) {
        self.requires_password_confirmation = is_required;
    }

    /// Clears the secrets: the keys, the tokens, the passwords, the session IDs
    /// and the SAML passwords. The access token is kept, as in C++.
    pub fn clear_secrets(&mut self) {
        self.key.clear_secret();
        self.password_key.clear_secret();
        self.replacement_key = None;
        self.auth_code.clear();
        self.refresh_token.clear();
        self.sync_trusted_vault_keys = None;
        self.cryptohome.clear_secrets();
        self.gaia_password = None;
        self.saml_password = None;
        self.local_input = None;
        self.scraped_saml_passwords.clear();
    }
}
