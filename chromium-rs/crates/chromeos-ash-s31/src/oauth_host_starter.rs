// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/oauth_host_starter.{h,cc}`.
//!
//! [`create_oauth_host_starter`] makes a [`HostStarter`] that registers and starts
//! a host using OAuth. It is a [`HostStarterVariant`] of [`HostStarterBase`], as
//! the cloud starter of `remoting-host-s18` is.
//!
//! Differences from the C++:
//! - The C++ takes the URL loader factory and makes the rest. Here the caller
//!   supplies the OAuth environment, the key pair, the API key cache, the
//!   primitives for the PIN hash, the task queue, and the build version and CPU
//!   type that the directory client sends.
//! - The C++ `CHECK`s and `DCHECK`s become error results of the base, with
//!   [`HostStarterResult::OauthError`].
//! - The owner email that the OAuth tokens give is set when the host is registered:
//!   it is passed to `HostStarterBase::on_new_host_registered()`, which stores it
//!   as the C++ `OnUserTokensRetrieved()` does, only when the parameters have no
//!   owner email.
//! - `ApplyConfigValues()` receives no base, so the host ID and PIN are captured
//!   when `RetrieveApiAccessToken()` runs, which is the first hook of a start.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_proto::remoting::proto::remoting::v1::directory_messages::{
    DeleteHostResponse, RegisterHostResponse,
};
use components_optimization_guide_s9::gaia_oauth_client::GaiaOAuthEnvironment;
use components_optimization_guide_s9::gaia_oauth_client::OAuthClientInfo;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_api_keys::{
    get_oauth2_client_id, get_oauth2_client_secret, ApiKeyCache, OAuth2Client,
};
use gpu_command_buffer_s6::passthrough_oauth_token_getter::PassthroughOAuthTokenGetter;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s5::directory_service_client::DirectoryServiceClient;
use remoting_host_s1::host_config::{
    HOST_SECRET_HASH_CONFIG_PATH, HOST_TYPE_HINT_PATH, ME2ME_HOST_TYPE_HINT,
};
use remoting_host_s10::pin_hash::make_host_pin_hash;
use remoting_host_s18::setup::host_starter_base::{
    HostStarterBase, HostStarterHandle, HostStarterKeyPair, HostStarterVariant,
};
use remoting_host_s18::setup::host_starter_oauth_helper::HostStarterOAuthHelper;
use remoting_host_s3::setup::host_starter::{HostStarter, HostStarterResult};
use remoting_host_s6::setup::daemon_controller::DaemonController;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// The host ID and PIN of the start, which `ApplyConfigValues()` needs.
#[derive(Clone, Default)]
struct CapturedParams {
    id: String,
    pin: String,
}

/// The state of the OAuth starter. The callbacks of the clients hold a `Weak` of it.
struct OAuthState {
    /// `token_getter_`. The directory client holds only a `Weak` of it, so the
    /// starter keeps it alive.
    token_getter: Rc<RefCell<PassthroughOAuthTokenGetter>>,
    /// `directory_service_client_`.
    directory_service_client: RefCell<DirectoryServiceClient>,
    /// `oauth_helper_`.
    oauth_helper: Rc<HostStarterOAuthHelper>,
    /// `on_host_removed_`, set by `RemoveOldHostFromDirectory()`.
    on_host_removed: RefCell<Option<Box<dyn FnOnce()>>>,
    /// The lower-case user email of the OAuth tokens, when the parameters had no
    /// owner email. It is the owner email of the new host, and is empty otherwise.
    owner_from_tokens: RefCell<String>,
    api_key_cache: Rc<dyn ApiKeyCache>,
    primitives: Rc<dyn Primitives>,
    captured: RefCell<Option<CapturedParams>>,
}

/// `OAuthHostStarter`.
struct OAuthHostStarter(Rc<OAuthState>);

impl OAuthHostStarter {
    /// The constructor. The directory client gets the token getter, which the
    /// starter keeps, and the URL loader factory.
    fn new(
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        oauth_environment: Rc<dyn GaiaOAuthEnvironment>,
        api_key_cache: Rc<dyn ApiKeyCache>,
        primitives: Rc<dyn Primitives>,
        task_queue: TaskQueue,
        build_version: &str,
        cpu_type: &str,
    ) -> Self {
        let token_getter = Rc::new(RefCell::new(PassthroughOAuthTokenGetter::new(
            task_queue.clone(),
        )));
        let weak_token_getter: Weak<RefCell<dyn OAuthTokenGetter>> =
            Rc::downgrade(&token_getter) as _;
        let directory_service_client = DirectoryServiceClient::new(
            Some(weak_token_getter),
            Some(url_loader_factory),
            task_queue,
            build_version,
            cpu_type,
        );
        Self(Rc::new(OAuthState {
            token_getter,
            directory_service_client: RefCell::new(directory_service_client),
            oauth_helper: HostStarterOAuthHelper::new(oauth_environment),
            on_host_removed: RefCell::new(None),
            owner_from_tokens: RefCell::new(String::new()),
            api_key_cache,
            primitives,
            captured: RefCell::new(None),
        }))
    }
}

impl HostStarterVariant for OAuthHostStarter {
    /// `RetrieveApiAccessToken()`. Exchanges the authorization code for tokens.
    fn retrieve_api_access_token(&self, base: &HostStarterBase) {
        let params = base.params();
        *self.0.captured.borrow_mut() = Some(CapturedParams {
            id: params.id.clone(),
            pin: params.pin.clone(),
        });

        // CHECK(!params().auth_code.empty()) in the C++.
        if params.auth_code.is_empty() {
            base.handle_error(
                "Authorization code is missing.".to_string(),
                HostStarterResult::OauthError,
            );
            return;
        }

        let client_info = OAuthClientInfo {
            client_id: get_oauth2_client_id(&*self.0.api_key_cache, OAuth2Client::ClientRemoting)
                .to_string(),
            client_secret: get_oauth2_client_secret(
                &*self.0.api_key_cache,
                OAuth2Client::ClientRemoting,
            )
            .to_string(),
            redirect_uri: params.redirect_url.clone(),
        };

        let state = Rc::downgrade(&self.0);
        let base_weak = base.weak();
        let done_state = state.clone();
        let done_base = base_weak.clone();
        self.0.oauth_helper.fetch_tokens(
            &params.owner_email,
            &params.auth_code,
            client_info,
            Box::new(move |user_email, access_token, refresh_token, scope| {
                if let (Some(state), Some(base)) = (done_state.upgrade(), done_base.upgrade()) {
                    state.on_user_tokens_retrieved(
                        &base,
                        &user_email,
                        &access_token,
                        &refresh_token,
                        &scope,
                    );
                }
            }),
            Box::new(move |message, result| {
                if let Some(base) = base_weak.upgrade() {
                    base.handle_error(message, result);
                }
            }),
        );
    }

    /// `RegisterNewHost()`.
    fn register_new_host(&self, base: &HostStarterBase, access_token: Option<String>) {
        self.0.register_new_host(base, access_token);
    }

    /// `RemoveOldHostFromDirectory()`. The old host is deleted from the directory
    /// when there is one, and `on_host_removed` runs after the response.
    fn remove_old_host_from_directory(
        &self,
        base: &HostStarterBase,
        on_host_removed: Box<dyn FnOnce()>,
    ) {
        match base.existing_host_id() {
            Some(existing_host_id) => {
                *self.0.on_host_removed.borrow_mut() = Some(on_host_removed);
                let weak = Rc::downgrade(&self.0);
                self.0.directory_service_client.borrow_mut().delete_host(
                    &existing_host_id,
                    Box::new(move |status, response| {
                        if let Some(state) = weak.upgrade() {
                            state.on_delete_host_response(status, response);
                        }
                    }),
                );
            }
            None => on_host_removed(),
        }
    }

    /// `ApplyConfigValues()`. The host type hint and the hash of the host secret.
    /// The hash is set only when the host ID and PIN were captured.
    fn apply_config_values(&self, config: &mut Dict) {
        config.insert(
            HOST_TYPE_HINT_PATH.to_string(),
            Value::String(ME2ME_HOST_TYPE_HINT.to_string()),
        );
        let captured = self.0.captured.borrow().clone();
        if let Some(captured) = captured {
            let hash = make_host_pin_hash(
                &*self.0.primitives,
                captured.id.as_bytes(),
                captured.pin.as_bytes(),
            );
            config.insert(
                HOST_SECRET_HASH_CONFIG_PATH.to_string(),
                Value::String(hash),
            );
        }
    }
}

impl OAuthState {
    /// `OnUserTokensRetrieved()`. If the parameters have no owner email, the
    /// account that created the authorization code is the owner. The access token
    /// registers the host. The refresh token is not needed for the user, so it is
    /// ignored.
    fn on_user_tokens_retrieved(
        self: &Rc<Self>,
        base: &HostStarterBase,
        user_email: &str,
        access_token: &str,
        _refresh_token: &str,
        _scope: &str,
    ) {
        if base.params().owner_email.is_empty() {
            *self.owner_from_tokens.borrow_mut() = user_email.to_ascii_lowercase();
        }
        self.register_new_host(base, Some(access_token.to_string()));
    }

    /// `RegisterNewHost()`. The access token is set on the token getter, which
    /// registers the host with the directory.
    fn register_new_host(self: &Rc<Self>, base: &HostStarterBase, access_token: Option<String>) {
        let Some(access_token) = access_token.filter(|token| !token.is_empty()) else {
            // DCHECK(access_token.has_value()) and DCHECK(!access_token->empty()).
            base.handle_error(
                "Access token is missing.".to_string(),
                HostStarterResult::OauthError,
            );
            return;
        };

        self.token_getter
            .borrow_mut()
            .set_access_token(&access_token);

        let params = base.params();
        let public_key = base.key_pair().get_public_key();
        let host_client_id =
            get_oauth2_client_id(&*self.api_key_cache, OAuth2Client::ClientRemotingHost)
                .to_string();
        let weak = Rc::downgrade(self);
        let base_weak = base.weak();
        self.directory_service_client.borrow_mut().register_host(
            &params.id,
            &params.name,
            &public_key,
            &host_client_id,
            Box::new(move |status, response| {
                if let (Some(state), Some(base)) = (weak.upgrade(), base_weak.upgrade()) {
                    state.on_register_host_response(&base, status, response);
                }
            }),
        );
    }

    /// `OnRegisterHostResponse()`. The new host is registered with the base, which
    /// has no owner account or service account email here.
    fn on_register_host_response(
        &self,
        base: &HostStarterBase,
        status: &HttpStatus,
        response: Option<Box<RegisterHostResponse>>,
    ) {
        if !status.ok() {
            base.handle_http_status_error(status);
            return;
        }
        let Some(response) = response else {
            // A missing body is an error.
            base.handle_error(
                "Register host response is missing.".to_string(),
                HostStarterResult::RegistrationError,
            );
            return;
        };
        let owner_email = self.owner_from_tokens.borrow().clone();
        base.on_new_host_registered(
            &response.host_info().host_id().to_ascii_lowercase(),
            &owner_email,
            "",
            response.auth_code(),
        );
    }

    /// `OnDeleteHostResponse()`. A failure is logged, and the old host is treated as
    /// removed either way.
    fn on_delete_host_response(
        &self,
        status: &HttpStatus,
        _response: Option<Box<DeleteHostResponse>>,
    ) {
        if !status.ok() {
            // LOG(ERROR): an error occurred when unregistering the existing host.
        }
        let on_host_removed = self.on_host_removed.borrow_mut().take();
        if let Some(on_host_removed) = on_host_removed {
            on_host_removed();
        }
    }
}

/// `CreateOAuthHostStarter()`: makes a starter that registers and starts a host
/// using OAuth.
#[allow(clippy::too_many_arguments)]
pub fn create_oauth_host_starter(
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    oauth_environment: Rc<dyn GaiaOAuthEnvironment>,
    daemon_controller: DaemonController,
    key_pair: Rc<dyn HostStarterKeyPair>,
    api_key_cache: Rc<dyn ApiKeyCache>,
    primitives: Rc<dyn Primitives>,
    task_queue: TaskQueue,
    build_version: &str,
    cpu_type: &str,
) -> Box<dyn HostStarter> {
    let variant = OAuthHostStarter::new(
        url_loader_factory,
        oauth_environment.clone(),
        api_key_cache.clone(),
        primitives,
        task_queue,
        build_version,
        cpu_type,
    );
    let base = HostStarterBase::new(
        Box::new(variant),
        oauth_environment,
        daemon_controller,
        key_pair,
        api_key_cache,
    );
    Box::new(HostStarterHandle(base))
}
