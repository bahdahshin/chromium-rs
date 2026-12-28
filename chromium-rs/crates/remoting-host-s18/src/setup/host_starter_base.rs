// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/host_starter_base.{h,cc}`.
//!
//! [`HostStarterBase`] holds the registration process that all host starters
//! share. The C++ subclasses override some steps (virtual methods). Here they
//! implement [`HostStarterVariant`], which the base calls for those steps. The
//! variant gets the base as an argument, so the state of the base stays in
//! [`RefCell`]s and no borrow is held while a variant runs.
//!
//! The base is made in an `Rc` with [`HostStarterBase::new`], because the
//! callbacks it passes to the daemon controller and the OAuth helper refer to it
//! through a `Weak`.
//!
//! Differences from the C++:
//! - The C++ constructor generates the RSA key pair and creates the daemon
//!   controller with `DaemonController::Create()`. Here both are passed to
//!   [`HostStarterBase::new`], since there is no platform default in the crate.
//!   The same goes for the API key cache, which the C++ reads as a global.
//! - Getters return clones, because the callers only read the values.
//! - Logging is left out, since the crate has no logging facility. The text of
//!   the errors is kept.
//! - HTTP bodies are `&str`, which is already UTF-8, so the Latin-1 conversion
//!   of the C++ is not needed.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromium_base::value::{Dict, Value};
use components_optimization_guide_s9::gaia_oauth_client::{GaiaOAuthEnvironment, OAuthClientInfo};
use crypto_s2::keypair::KeyLibrary;
use google_apis_gaia_s1::google_api_keys::{
    get_oauth2_client_id, get_oauth2_client_secret, ApiKeyCache, OAuth2Client,
};
use remoting_base_s1::http_status::{Code as HttpCode, HttpStatus};
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_base_s4::fqdn::get_fqdn;
use remoting_host_s1::host_config::{
    HOST_ID_CONFIG_PATH, HOST_NAME_CONFIG_PATH, HOST_OWNER_CONFIG_PATH,
    OAUTH_REFRESH_TOKEN_CONFIG_PATH, PRIVATE_KEY_CONFIG_PATH, SERVICE_ACCOUNT_CONFIG_PATH,
    USAGE_STATS_CONSENT_CONFIG_PATH,
};
use remoting_host_s3::setup::host_starter::{HostStarter, HostStarterParams, HostStarterResult};
use remoting_host_s6::setup::daemon_controller::{
    AsyncResult, DaemonController, State as DaemonState,
};

use super::host_starter_oauth_helper::HostStarterOAuthHelper;

/// `HostStarterBase::CompletionCallback`: runs once with the result.
pub type CompletionCallback = Box<dyn FnOnce(HostStarterResult)>;

/// The part of an RSA key pair that the starters use. `RsaKeyPair` implements it
/// for every key library.
pub trait HostStarterKeyPair {
    /// `ToString()`: the key, as base64.
    fn to_base64_string(&self) -> String;
    /// `GetPublicKey()`.
    fn get_public_key(&self) -> String;
}

impl<L: KeyLibrary> HostStarterKeyPair for RsaKeyPair<L> {
    fn to_base64_string(&self) -> String {
        RsaKeyPair::to_base64_string(self)
    }

    fn get_public_key(&self) -> String {
        RsaKeyPair::get_public_key(self)
    }
}

/// The steps that a subclass of `HostStarterBase` overrides. The defaults are the
/// C++ defaults. `RegisterNewHost`, `RemoveOldHostFromDirectory` and
/// `ApplyConfigValues` are pure virtual in C++, so they have no default.
pub trait HostStarterVariant {
    /// `RetrieveApiAccessToken()`. The default registers the host without an
    /// access token.
    fn retrieve_api_access_token(&self, base: &HostStarterBase) {
        self.register_new_host(base, None);
    }

    /// `RegisterNewHost()`. Ends in `HostStarterBase::on_new_host_registered`
    /// or `HostStarterBase::handle_error`.
    fn register_new_host(&self, base: &HostStarterBase, access_token: Option<String>);

    /// `RemoveOldHostFromDirectory()`. Runs `on_host_removed` once the old host is
    /// removed or no longer needs removing.
    fn remove_old_host_from_directory(
        &self,
        base: &HostStarterBase,
        on_host_removed: Box<dyn FnOnce()>,
    );

    /// `ApplyConfigValues()`. Adds the values that depend on the starter.
    fn apply_config_values(&self, config: &mut Dict);

    /// `ReportError()`. The default reports nothing and runs
    /// `on_error_reported` at once. The C++ default only logs the message.
    fn report_error(&self, _message: &str, on_error_reported: Box<dyn FnOnce()>) {
        on_error_reported();
    }
}

/// The state that changes during the registration.
#[derive(Default)]
struct State {
    /// `start_host_params_`.
    params: HostStarterParams,
    /// `existing_host_id_`.
    existing_host_id: Option<String>,
    /// `service_account_email_`.
    service_account_email: String,
    /// `service_account_refresh_token_`.
    service_account_refresh_token: String,
    /// `on_done_`.
    on_done: Option<CompletionCallback>,
}

/// `HostStarterBase`.
pub struct HostStarterBase {
    /// The base, as the callbacks refer to it.
    self_weak: Weak<Self>,
    /// The subclass.
    variant: Box<dyn HostStarterVariant>,
    state: RefCell<State>,
    /// `key_pair_`.
    key_pair: Rc<dyn HostStarterKeyPair>,
    /// `oauth_helper_`.
    oauth_helper: Rc<HostStarterOAuthHelper>,
    /// `daemon_controller_`.
    daemon_controller: RefCell<DaemonController>,
    /// The cache of the client IDs and secrets of `GetOAuth2ClientID()`.
    api_key_cache: Rc<dyn ApiKeyCache>,
}

impl HostStarterBase {
    /// `HostStarterBase(url_loader_factory)`. The C++ makes the key pair and the
    /// daemon controller itself. Here they are passed in.
    pub fn new(
        variant: Box<dyn HostStarterVariant>,
        oauth_environment: Rc<dyn GaiaOAuthEnvironment>,
        daemon_controller: DaemonController,
        key_pair: Rc<dyn HostStarterKeyPair>,
        api_key_cache: Rc<dyn ApiKeyCache>,
    ) -> Rc<Self> {
        let oauth_helper = HostStarterOAuthHelper::new(oauth_environment);
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            self_weak: weak.clone(),
            variant,
            state: RefCell::new(State::default()),
            key_pair,
            oauth_helper,
            daemon_controller: RefCell::new(daemon_controller),
            api_key_cache,
        })
    }

    /// A `Weak` of this base, for the callbacks.
    pub fn weak(&self) -> Weak<Self> {
        self.self_weak.clone()
    }

    /// `params()`: the parameters, as a copy.
    pub fn params(&self) -> HostStarterParams {
        self.state.borrow().params.clone()
    }

    /// `key_pair()`.
    pub fn key_pair(&self) -> Rc<dyn HostStarterKeyPair> {
        self.key_pair.clone()
    }

    /// `existing_host_id()`: the ID of the host that is already set up, if any.
    pub fn existing_host_id(&self) -> Option<String> {
        self.state.borrow().existing_host_id.clone()
    }

    /// `StartHost()`. `on_done` runs once with the result.
    ///
    /// # Panics
    ///
    /// Panics if the starter is already in use, or if only one of `auth_code`
    /// and `redirect_url` is set, as the C++ `CHECK`s do.
    pub fn start_host(&self, params: HostStarterParams, on_done: CompletionCallback) {
        debug_assert!(self.state.borrow().on_done.is_none());
        // `auth_code` and `redirect_url` must either both be populated or both
        // empty.
        assert!(params.auth_code.is_empty() == params.redirect_url.is_empty());
        {
            let mut state = self.state.borrow_mut();
            state.params = params;
            state.on_done = Some(on_done);
            if state.params.name.is_empty() {
                // Use the FQDN if a name was not provided via the command line.
                state.params.name = get_fqdn();
            }
        }
        // Check to see if there is an existing host instance on this machine
        // which needs to be cleaned up before we can create and start a new
        // host instance.
        let daemon_controller = self.daemon_controller.borrow().clone();
        let weak = self.weak();
        daemon_controller.get_config(Box::new(move |config| {
            if let Some(base) = weak.upgrade() {
                base.on_existing_config_loaded(config);
            }
        }));
    }

    /// `OnExistingConfigLoaded()`.
    pub fn on_existing_config_loaded(&self, config: Option<Dict>) {
        if let Some(config) = config {
            if let Some(host_id) = config.get(HOST_ID_CONFIG_PATH).and_then(Value::as_str) {
                self.state.borrow_mut().existing_host_id = Some(host_id.to_string());
            }
        }
        self.variant.retrieve_api_access_token(self);
    }

    /// `OnNewHostRegistered()`.
    pub fn on_new_host_registered(
        &self,
        directory_id: &str,
        owner_account_email: &str,
        service_account_email: &str,
        authorization_code: &str,
    ) {
        if directory_id.is_empty() {
            self.handle_error(
                "No host id returned by the Directory.".to_string(),
                HostStarterResult::RegistrationError,
            );
            return;
        }
        let provided_id = self.state.borrow().params.id.clone();
        if !provided_id.is_empty() && !provided_id.eq_ignore_ascii_case(directory_id) {
            self.handle_error(
                format!(
                    "Host id ({directory_id}) returned from the service does not match the host id provided ({provided_id})"
                ),
                HostStarterResult::RegistrationError,
            );
            return;
        }
        // For some use cases, the CRD backend will return the service account
        // and for others we will need to use the email associated with the authz
        // code. The first approach is preferred as then we can provide the email
        // address to the OAuth helper to make sure they match, so the service
        // account email is set here if a value was provided. Otherwise it is set
        // after the service account refresh token is retrieved.
        {
            let mut state = self.state.borrow_mut();
            state.params.id = directory_id.to_ascii_lowercase();
            if !owner_account_email.is_empty() {
                state.params.owner_email = owner_account_email.to_ascii_lowercase();
            }
            if !service_account_email.is_empty() {
                state.service_account_email = service_account_email.to_ascii_lowercase();
            }
        }
        if authorization_code.is_empty() {
            self.handle_error(
                "No authorization code returned by the Directory.".to_string(),
                HostStarterResult::RegistrationError,
            );
            return;
        }
        let cache: &dyn ApiKeyCache = &*self.api_key_cache;
        // Service account requests do not set `redirect_uri`.
        let client_info = OAuthClientInfo {
            client_id: get_oauth2_client_id(cache, OAuth2Client::ClientRemotingHost).to_string(),
            client_secret: get_oauth2_client_secret(cache, OAuth2Client::ClientRemotingHost)
                .to_string(),
            redirect_uri: String::new(),
        };
        let weak_done = self.weak();
        let weak_error = self.weak();
        self.oauth_helper.fetch_tokens(
            service_account_email,
            authorization_code,
            client_info,
            Box::new(move |email, access_token, refresh_token, scopes| {
                if let Some(base) = weak_done.upgrade() {
                    base.on_service_account_tokens_retrieved(
                        &email,
                        &access_token,
                        &refresh_token,
                        &scopes,
                    );
                }
            }),
            Box::new(move |message, result| {
                if let Some(base) = weak_error.upgrade() {
                    base.handle_error(message, result);
                }
            }),
        );
    }

    /// `OnServiceAccountTokensRetrieved()`.
    pub fn on_service_account_tokens_retrieved(
        &self,
        service_account_email: &str,
        _access_token: &str,
        refresh_token: &str,
        _scopes: &str,
    ) {
        {
            let mut state = self.state.borrow_mut();
            if state.service_account_email.is_empty() {
                state.service_account_email = service_account_email.to_ascii_lowercase();
            }
            state.service_account_refresh_token = refresh_token.to_string();
        }
        let weak = self.weak();
        self.variant.remove_old_host_from_directory(
            self,
            Box::new(move || {
                if let Some(base) = weak.upgrade() {
                    base.stop_old_host();
                }
            }),
        );
    }

    /// `StopOldHost()`.
    pub fn stop_old_host(&self) {
        let has_existing_host = self.state.borrow().existing_host_id.is_some();
        if has_existing_host {
            let daemon_controller = self.daemon_controller.borrow().clone();
            let weak = self.weak();
            daemon_controller.stop(Box::new(move |result| {
                if let Some(base) = weak.upgrade() {
                    base.on_old_host_stopped(result);
                }
            }));
        } else {
            self.generate_config_file();
        }
    }

    /// `OnOldHostStopped()`. Waits up to ten seconds for the old host to stop. The
    /// setup goes on even if it does not, as in the C++.
    pub fn on_old_host_stopped(&self, _result: AsyncResult) {
        let daemon_controller = self.daemon_controller.borrow().clone();
        let stopped = (0..10).any(|_| {
            if daemon_controller.get_state() == DaemonState::Stopped {
                return true;
            }
            std::thread::sleep(Duration::from_secs(1));
            false
        });
        // A failure is only logged in the C++, so nothing is done here.
        let _ = stopped;
        self.generate_config_file();
    }

    /// `GenerateConfigFile()`.
    pub fn generate_config_file(&self) {
        let mut config = Dict::new();
        // These 5 values are required for the host to start up properly. Other
        // values are optional depending on the use case.
        let (enable_crash_reporting, daemon_controller) = {
            let state = self.state.borrow();
            config.insert(
                HOST_OWNER_CONFIG_PATH.to_string(),
                Value::String(state.params.owner_email.clone()),
            );
            config.insert(
                SERVICE_ACCOUNT_CONFIG_PATH.to_string(),
                Value::String(state.service_account_email.clone()),
            );
            config.insert(
                OAUTH_REFRESH_TOKEN_CONFIG_PATH.to_string(),
                Value::String(state.service_account_refresh_token.clone()),
            );
            config.insert(
                HOST_ID_CONFIG_PATH.to_string(),
                Value::String(state.params.id.clone()),
            );
            config.insert(
                PRIVATE_KEY_CONFIG_PATH.to_string(),
                Value::String(self.key_pair.to_base64_string()),
            );
            if !state.params.name.is_empty() {
                config.insert(
                    HOST_NAME_CONFIG_PATH.to_string(),
                    Value::String(state.params.name.clone()),
                );
            }
            (
                state.params.enable_crash_reporting,
                self.daemon_controller.borrow().clone(),
            )
        };
        self.variant.apply_config_values(&mut config);
        config.insert(
            USAGE_STATS_CONSENT_CONFIG_PATH.to_string(),
            Value::Bool(enable_crash_reporting),
        );
        let weak = self.weak();
        daemon_controller.set_config_and_start(
            config,
            enable_crash_reporting,
            Box::new(move |result| {
                if let Some(base) = weak.upgrade() {
                    base.on_new_host_started(result);
                }
            }),
        );
    }

    /// `OnNewHostStarted()`.
    pub fn on_new_host_started(&self, result: AsyncResult) {
        if result != AsyncResult::Ok {
            self.handle_error(
                format!("Failed to start host: {}", result as i32),
                HostStarterResult::StartError,
            );
        } else {
            let on_done = self.state.borrow_mut().on_done.take();
            if let Some(on_done) = on_done {
                on_done(HostStarterResult::StartComplete);
            }
        }
    }

    /// `HandleError()`. Reports the error, and then runs the done callback with
    /// `error_result`.
    pub fn handle_error(&self, error_message: String, error_result: HostStarterResult) {
        let on_done = self.state.borrow_mut().on_done.take();
        self.variant.report_error(
            &error_message,
            Box::new(move || {
                if let Some(on_done) = on_done {
                    on_done(error_result);
                }
            }),
        );
    }

    /// `HandleHttpStatusError()`: converts `status` into a starter error.
    pub fn handle_http_status_error(&self, status: &HttpStatus) {
        let error_code = status.error_code();
        let mut error_message = status.error_message().to_string();
        let body = status.response_body();
        if !body.is_empty() {
            // The part of the body after the last "Caused by: ", if there is one.
            let extended_error_info = match body.rfind("Caused by: ") {
                Some(pos) => body.get(pos..).unwrap_or(body),
                None => body,
            };
            error_message =
                format!("{error_message}\nExtended error information: {extended_error_info}\n");
        }
        let result = if error_code == HttpCode::PERMISSION_DENIED {
            HostStarterResult::PermissionDenied
        } else if error_code == HttpCode::UNAUTHENTICATED {
            HostStarterResult::OauthError
        } else {
            HostStarterResult::NetworkError
        };
        self.handle_error(error_message, result);
    }

    /// `SetDaemonControllerForTest()`.
    pub fn set_daemon_controller_for_test(&self, daemon_controller: DaemonController) {
        *self.daemon_controller.borrow_mut() = daemon_controller;
    }
}

/// A starter that can be used as a `HostStarter`. It holds the base in an `Rc`,
/// as the base needs a `Weak` of itself.
pub struct HostStarterHandle(pub Rc<HostStarterBase>);

impl HostStarter for HostStarterHandle {
    fn start_host(
        &mut self,
        params: HostStarterParams,
        on_done: Box<dyn FnOnce(HostStarterResult)>,
    ) {
        self.0.start_host(params, on_done);
    }
}

#[cfg(test)]
mod tests;
