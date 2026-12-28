// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/cloud_host_starter.{h,cc}`.
//!
//! The cloud starter registers the host with the cloud provisioning service
//! (`ProvisionGceInstance`). It gets an access token from the Compute Engine
//! metadata server, or it uses an API key from the parameters.
//!
//! The callbacks of the clients refer to the starter through `Weak` pointers, so
//! the starter's state is in an `Rc` that the variant holds.
//!
//! Differences from the C++:
//! - The C++ takes the version of the build from the build configuration. Here
//!   the caller passes it to [`provision_cloud_instance`].
//! - The C++ `ProvisionCloudInstance` makes the base and its dependencies. Here
//!   the caller supplies them, since the crate has no platform defaults.
//! - A response that has no body while the status is OK is reported as an
//!   internal error.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_proto::remoting::proto::google::remoting::cloud::v1::provisioning_service::ProvisionGceInstanceResponse;
use components_optimization_guide_s9::gaia_oauth_client::GaiaOAuthEnvironment;
use google_apis_gaia_s1::google_api_keys::ApiKeyCache;
use gpu_command_buffer_s6::passthrough_oauth_token_getter::PassthroughOAuthTokenGetter;
use remoting_base_s1::http_status::{Code as HttpCode, HttpStatus};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use remoting_base_s4::service_urls::ServiceUrls;
use remoting_base_s5::cloud_service_client::CloudServiceClient;
use remoting_base_s7::compute_engine_service_client::ComputeEngineServiceClient;
use remoting_host_s1::host_config::{
    CLOUD_HOST_TYPE_HINT, HOST_TYPE_HINT_PATH, REQUIRE_SESSION_AUTHORIZATION_PATH,
};
use remoting_host_s14::instance_identity_token::InstanceIdentityToken;
use remoting_host_s3::setup::host_starter::{HostStarter, HostStarterResult};
use remoting_host_s6::setup::daemon_controller::DaemonController;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use super::host_starter_base::{
    HostStarterBase, HostStarterHandle, HostStarterKeyPair, HostStarterVariant,
};

/// The state of the cloud starter. The callbacks of the clients hold a `Weak`
/// of it.
struct CloudState {
    /// `compute_engine_service_client_`.
    compute_engine_service_client: ComputeEngineServiceClient,
    /// `cloud_service_client_`. Made once the registration starts.
    cloud_service_client: RefCell<Option<Box<CloudServiceClient>>>,
    /// `url_loader_factory_`.
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    /// `api_access_token_getter_`. Kept alive for the cloud client, which holds
    /// a `Weak` of it.
    api_access_token_getter: RefCell<Option<Rc<RefCell<dyn OAuthTokenGetter>>>>,
    /// `instance_identity_token_`.
    instance_identity_token: RefCell<Option<String>>,
    /// The queue of the timers and the requests.
    task_queue: TaskQueue,
    /// The version of the build, sent to the service.
    version: String,
}

/// `CloudHostStarter`.
struct CloudHostStarter(Rc<CloudState>);

impl CloudHostStarter {
    /// `CloudHostStarter(url_loader_factory)`.
    fn new(
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
        version: String,
    ) -> Self {
        Self(Rc::new(CloudState {
            compute_engine_service_client: ComputeEngineServiceClient::new(
                url_loader_factory.clone(),
                task_queue.clone(),
            ),
            cloud_service_client: RefCell::new(None),
            url_loader_factory,
            api_access_token_getter: RefCell::new(None),
            instance_identity_token: RefCell::new(None),
            task_queue,
            version,
        }))
    }
}

impl HostStarterVariant for CloudHostStarter {
    /// `RetrieveApiAccessToken()`. The identity token is asked for first. It
    /// makes the access token request unnecessary when an API key is used.
    fn retrieve_api_access_token(&self, base: &HostStarterBase) {
        let audience = format!(
            "https://{}",
            ServiceUrls::get_instance(None).remoting_cloud_public_endpoint()
        );
        let state = Rc::downgrade(&self.0);
        let base_weak = base.weak();
        self.0
            .compute_engine_service_client
            .get_instance_identity_token(
                &audience,
                Box::new(move |status| {
                    if let (Some(state), Some(base)) = (state.upgrade(), base_weak.upgrade()) {
                        state.on_identity_token_retrieved(&base, status);
                    }
                }),
            );
    }

    fn register_new_host(&self, base: &HostStarterBase, access_token: Option<String>) {
        self.0.register_new_host(base, access_token);
    }

    /// `RemoveOldHostFromDirectory()`. The provisioning call removes the old host,
    /// so nothing else is needed.
    fn remove_old_host_from_directory(
        &self,
        _base: &HostStarterBase,
        on_host_removed: Box<dyn FnOnce()>,
    ) {
        on_host_removed();
    }

    fn apply_config_values(&self, config: &mut Dict) {
        config.insert(
            HOST_TYPE_HINT_PATH.to_string(),
            Value::String(CLOUD_HOST_TYPE_HINT.to_string()),
        );
        config.insert(
            REQUIRE_SESSION_AUTHORIZATION_PATH.to_string(),
            Value::Bool(true),
        );
    }
}

impl CloudState {
    /// `OnIdentityTokenRetrieved()`.
    fn on_identity_token_retrieved(self: &Rc<Self>, base: &HostStarterBase, status: HttpStatus) {
        if status.ok() {
            let jwt = status.response_body().to_string();
            // A token that does not validate is not kept.
            if InstanceIdentityToken::create(jwt.as_bytes()).is_some() {
                *self.instance_identity_token.borrow_mut() = Some(jwt);
            }
        }
        // A failure to get the identity token is only logged in the C++, so the
        // registration goes on.

        // An API key skips the access token request, since it is not used then.
        if base.params().api_key.is_empty() {
            let state = Rc::downgrade(self);
            let base_weak = base.weak();
            self.compute_engine_service_client
                .get_service_account_access_token(Box::new(move |status| {
                    if let (Some(state), Some(base)) = (state.upgrade(), base_weak.upgrade()) {
                        state.on_api_access_token_retrieved(&base, status);
                    }
                }));
        } else {
            self.register_new_host(base, None);
        }
    }

    /// `OnApiAccessTokenRetrieved()`.
    fn on_api_access_token_retrieved(self: &Rc<Self>, base: &HostStarterBase, status: HttpStatus) {
        if !status.ok() {
            base.handle_http_status_error(&status);
            return;
        }
        let body = status.response_body();
        if body.is_empty() {
            base.handle_error(
                "Token response is empty.".to_string(),
                HostStarterResult::OauthError,
            );
            return;
        }
        let Some(payload) = Value::from_json_with(body, JsonOptions::CHROMIUM_EXTENSIONS) else {
            base.handle_error(
                "Token response was not valid JSON.".to_string(),
                HostStarterResult::OauthError,
            );
            return;
        };
        let access_token = payload
            .as_dict()
            .and_then(|dict| dict.get("access_token"))
            .and_then(Value::as_str);
        let Some(access_token) = access_token else {
            base.handle_error(
                "Token response did not include an access token field.".to_string(),
                HostStarterResult::OauthError,
            );
            return;
        };
        self.register_new_host(base, Some(access_token.to_string()));
    }

    /// `RegisterNewHost()`.
    fn register_new_host(self: &Rc<Self>, base: &HostStarterBase, access_token: Option<String>) {
        let params = base.params();
        let cloud_service_client = match access_token.filter(|token| !token.is_empty()) {
            Some(access_token) => {
                assert!(params.api_key.is_empty());
                let getter: Rc<RefCell<dyn OAuthTokenGetter>> =
                    Rc::new(RefCell::new(PassthroughOAuthTokenGetter::with_token_info(
                        OAuthTokenInfo::new(&access_token),
                        self.task_queue.clone(),
                    )));
                let client = CloudServiceClient::create_for_gce_default_service_account(
                    Some(Rc::downgrade(&getter)),
                    Some(self.url_loader_factory.clone()),
                    self.task_queue.clone(),
                    &self.version,
                );
                *self.api_access_token_getter.borrow_mut() = Some(getter);
                client
            }
            None => {
                assert!(!params.api_key.is_empty());
                CloudServiceClient::create_for_gcp_project(
                    &params.api_key,
                    Some(self.url_loader_factory.clone()),
                    self.task_queue.clone(),
                    &self.version,
                )
            }
        };
        *self.cloud_service_client.borrow_mut() = Some(cloud_service_client);

        // `std::move(instance_identity_token_)`: the token is used once.
        let instance_identity_token = self.instance_identity_token.borrow_mut().take();
        let public_key = base.key_pair().get_public_key();
        let existing_host_id = base.existing_host_id();
        let state = Rc::downgrade(self);
        let base_weak = base.weak();
        let mut client = self.cloud_service_client.borrow_mut();
        if let Some(client) = client.as_mut() {
            client.provision_gce_instance(
                &params.owner_email,
                &params.name,
                &public_key,
                existing_host_id.as_deref(),
                instance_identity_token.as_deref(),
                Box::new(move |status, response| {
                    if let (Some(state), Some(base)) = (state.upgrade(), base_weak.upgrade()) {
                        state.on_provision_gce_instance_response(&base, status, response);
                    }
                }),
            );
        }
    }

    /// `OnProvisionGceInstanceResponse()`.
    fn on_provision_gce_instance_response(
        &self,
        base: &HostStarterBase,
        status: &HttpStatus,
        response: Option<Box<ProvisionGceInstanceResponse>>,
    ) {
        if !status.ok() {
            base.handle_http_status_error(status);
            return;
        }
        let Some(response) = response else {
            base.handle_http_status_error(&HttpStatus::new(
                HttpCode::INTERNAL,
                "The provisioning response is missing.".to_string(),
            ));
            return;
        };
        let service_account_info = response.service_account_info();
        base.on_new_host_registered(
            &response.directory_id.to_ascii_lowercase(),
            // The owner is not returned by the cloud service.
            "",
            &service_account_info.email.to_ascii_lowercase(),
            service_account_info
                .authorization_code
                .as_deref()
                .unwrap_or(""),
        );
    }
}

/// `ProvisionCloudInstance()`: makes a starter for a Cloud host.
pub fn provision_cloud_instance(
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    oauth_environment: Rc<dyn GaiaOAuthEnvironment>,
    daemon_controller: DaemonController,
    key_pair: Rc<dyn HostStarterKeyPair>,
    api_key_cache: Rc<dyn ApiKeyCache>,
    task_queue: TaskQueue,
    version: String,
) -> Box<dyn HostStarter> {
    let variant = CloudHostStarter::new(url_loader_factory, task_queue, version);
    let base = HostStarterBase::new(
        Box::new(variant),
        oauth_environment,
        daemon_controller,
        key_pair,
        api_key_cache,
    );
    Box::new(HostStarterHandle(base))
}
