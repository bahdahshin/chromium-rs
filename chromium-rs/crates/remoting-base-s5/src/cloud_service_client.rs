// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/cloud_service_client.{h,cc}`: the client of the
//! Remoting Cloud APIs.
//!
//! ## Differences from the C++
//!
//! - The C++ `STRINGIZE(VERSION)` is the build's version. It is passed to the
//!   constructors as `version`.
//! - The `OAuthTokenGetter*` is a `Weak` pointer to the getter, and the
//!   `SharedURLLoaderFactory` is an `Rc`. The C++ `SequencedTaskRunner` is the
//!   [`TaskQueue`] the caller passes, and the caller runs it.
//! - The traffic annotations keep their unique names. The text of their
//!   `semantics` and `policy` blocks is not copied, since
//!   `define_network_traffic_annotation` ignores it.
//! - `LOG(WARNING)` is left out, since logging is not ported.
//! - `ProtobufHttpRequestConfig` takes the body as a `Box<dyn MessageLite>`.
//!   The C++ `unique_ptr<MessageLite>` is the same.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::google::internal::remoting::cloud::v1alpha::{
    empty::Empty,
    network_traversal_service::{GenerateIceConfigRequest, GenerateIceConfigResponse},
    remote_access_host::RemoteAccessHost,
    remote_access_service::SendHeartbeatRequest,
    session_authz_service::{
        GenerateHostTokenRequest, GenerateHostTokenResponse, ReauthorizeHostRequest,
        ReauthorizeHostResponse, VerifySessionTokenRequest, VerifySessionTokenResponse,
    },
};
use chromium_proto::remoting::proto::google::remoting::cloud::v1::provisioning_service::{
    ProvisionGceInstanceRequest, ProvisionGceInstanceResponse,
};
use chromium_proto::wire::Message;
use net_http_s1::http_request_headers::{PATCH_METHOD, POST_METHOD};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::{
    get_simple_retry_policy, MessageLite, ProtobufHttpRequestConfig, RetryPolicy,
};
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_base_s4::service_urls::ServiceUrls;
use remoting_host_s9::base::protobuf_http_request::{ProtobufHttpRequest, ResponseCallback};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `GenerateHostTokenCallback`.
pub type GenerateHostTokenCallback = ResponseCallback<GenerateHostTokenResponse>;
/// `GenerateIceConfigCallback`.
pub type GenerateIceConfigCallback = ResponseCallback<GenerateIceConfigResponse>;
/// `ProvisionGceInstanceCallback`.
pub type ProvisionGceInstanceCallback = ResponseCallback<ProvisionGceInstanceResponse>;
/// `ReauthorizeHostCallback`.
pub type ReauthorizeHostCallback = ResponseCallback<ReauthorizeHostResponse>;
/// `SendHeartbeatCallback`.
pub type SendHeartbeatCallback = ResponseCallback<Empty>;
/// `UpdateRemoteAccessHostCallback`.
pub type UpdateRemoteAccessHostCallback = ResponseCallback<RemoteAccessHost>;
/// `VerifySessionTokenCallback`.
pub type VerifySessionTokenCallback = ResponseCallback<VerifySessionTokenResponse>;

const GENERATE_HOST_TOKEN_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_generate_host_token"),
        "",
    );
const PROVISION_GCE_INSTANCE_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_provision_gce_instance"),
        "",
    );
const REAUTHORIZE_HOST_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_reauthorize_host"),
        "",
    );
const SEND_HEARTBEAT_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_send_heartbeat"),
        "",
    );
const UPDATE_REMOTE_ACCESS_HOST_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_update_remote_access_host"),
        "",
    );
const VERIFY_SESSION_TOKEN_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_verify_session_token"),
        "",
    );
const GENERATE_ICE_CONFIG_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_cloud_generate_ice_config"),
        "",
    );

/// `kFtlResourceSeparator`: separates the account ID and the registration ID
/// in a signaling ID.
const FTL_RESOURCE_SEPARATOR: &str = "/chromoting_ftl_";

/// A service client that communicates with the Remoting Cloud APIs.
pub struct CloudServiceClient {
    /// The customer API key used for calling the Remoting Cloud API.
    api_key: String,
    /// The version of this build, sent in the requests that carry it.
    version: String,
    http_client: ProtobufHttpClient,
}

impl CloudServiceClient {
    /// The C++ private constructor.
    fn new(
        api_key: &str,
        token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        base_service_url: &str,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Self {
        Self {
            api_key: api_key.to_string(),
            version: version.to_string(),
            http_client: ProtobufHttpClient::new(
                base_service_url,
                token_getter,
                url_loader_factory,
                task_queue,
            ),
        }
    }

    /// `CreateForChromotingRobotAccount`: calls the Remoting Cloud Private API
    /// with a scoped OAuth access token for the device robot account.
    pub fn create_for_chromoting_robot_account(
        oauth_token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Box<CloudServiceClient> {
        Box::new(CloudServiceClient::new(
            "",
            oauth_token_getter,
            ServiceUrls::get_instance(None).remoting_cloud_private_endpoint(),
            url_loader_factory,
            task_queue,
            version,
        ))
    }

    /// `CreateForGcpProject`: calls the Remoting Cloud API with `api_key`, which
    /// associates the requests with a GCP project.
    pub fn create_for_gcp_project(
        api_key: &str,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Box<CloudServiceClient> {
        Box::new(CloudServiceClient::new(
            api_key,
            None,
            ServiceUrls::get_instance(None).remoting_cloud_public_endpoint(),
            url_loader_factory,
            task_queue,
            version,
        ))
    }

    /// `CreateForGceDefaultServiceAccount`: calls the Remoting Cloud API with the
    /// access token of the default service account of the Compute Engine
    /// instance.
    pub fn create_for_gce_default_service_account(
        oauth_token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Box<CloudServiceClient> {
        Box::new(CloudServiceClient::new(
            "",
            oauth_token_getter,
            ServiceUrls::get_instance(None).remoting_cloud_public_endpoint(),
            url_loader_factory,
            task_queue,
            version,
        ))
    }

    /// `ProvisionGceInstance`.
    pub fn provision_gce_instance(
        &mut self,
        owner_email: &str,
        display_name: &str,
        public_key: &str,
        existing_directory_id: Option<&str>,
        instance_identity_token: Option<&str>,
        callback: ProvisionGceInstanceCallback,
    ) {
        const PATH: &str = "/v1/provisioning:provisionGceInstance";

        let mut request = ProvisionGceInstanceRequest {
            owner_email: owner_email.to_string(),
            display_name: display_name.to_string(),
            public_key: public_key.as_bytes().to_vec(),
            version: self.version.clone(),
            ..Default::default()
        };
        if let Some(existing) = existing_directory_id.filter(|id| !id.is_empty()) {
            request.existing_directory_id = Some(existing.to_string());
        }
        if let Some(token) = instance_identity_token.filter(|token| !token.is_empty()) {
            request.instance_identity_token = Some(token.to_string());
        }

        self.execute_request(
            &PROVISION_GCE_INSTANCE_TRAFFIC_ANNOTATION,
            PATH,
            &self.api_key.clone(),
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `SendHeartbeat`.
    pub fn send_heartbeat(
        &mut self,
        directory_id: &str,
        instance_identity_token: &str,
        callback: SendHeartbeatCallback,
    ) {
        const PATH: &str = "/v1alpha/access:sendHeartbeat";

        let request = SendHeartbeatRequest {
            directory_id: directory_id.to_string(),
            instance_identity_token: Some(instance_identity_token.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &SEND_HEARTBEAT_TRAFFIC_ANNOTATION,
            PATH,
            "",
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `UpdateRemoteAccessHost`.
    #[allow(clippy::too_many_arguments)]
    pub fn update_remote_access_host(
        &mut self,
        directory_id: &str,
        host_version: Option<String>,
        signaling_id: Option<String>,
        offline_reason: Option<String>,
        os_name: Option<String>,
        os_version: Option<String>,
        instance_identity_token: &str,
        callback: UpdateRemoteAccessHostCallback,
    ) {
        const PATH: &str = "/v1alpha/access:updateRemoteAccessHost";

        let mut host = RemoteAccessHost {
            directory_id: directory_id.to_string(),
            ..Default::default()
        };
        if let Some(version) = host_version {
            host.version = Some(version);
        }
        if let Some(signaling) = signaling_id {
            let parts: Vec<&str> = signaling
                .split(FTL_RESOURCE_SEPARATOR)
                .map(trim_ascii_whitespace)
                .collect();
            if let [account_id, registration_id] = parts.as_slice() {
                let info = host
                    .tachyon_account_info
                    .get_or_insert_with(Default::default);
                info.account_id = (*account_id).to_string();
                info.registration_id = (*registration_id).to_string();
            }
            // Otherwise the C++ logs a warning, which is not ported.
        }
        if let Some(reason) = offline_reason {
            host.offline_reason = Some(reason);
        }
        if let (Some(name), Some(version)) = (os_name, os_version) {
            let info = host
                .operating_system_info
                .get_or_insert_with(Default::default);
            info.name = name;
            info.version = version;
        }
        host.instance_identity_token = Some(instance_identity_token.to_string());

        self.execute_request(
            &UPDATE_REMOTE_ACCESS_HOST_TRAFFIC_ANNOTATION,
            PATH,
            "",
            PATCH_METHOD,
            Some(Box::new(host)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `GenerateIceConfig`.
    pub fn generate_ice_config(
        &mut self,
        instance_identity_token: &str,
        callback: GenerateIceConfigCallback,
    ) {
        const PATH: &str = "/v1alpha/networkTraversal:generateIceConfig";

        let request = GenerateIceConfigRequest {
            instance_identity_token: Some(instance_identity_token.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &GENERATE_ICE_CONFIG_TRAFFIC_ANNOTATION,
            PATH,
            "",
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `GenerateHostToken`.
    pub fn generate_host_token(
        &mut self,
        instance_identity_token: &str,
        callback: GenerateHostTokenCallback,
    ) {
        const PATH: &str = "/v1alpha/sessionAuthz:generateHostToken";

        let request = GenerateHostTokenRequest {
            instance_identity_token: Some(instance_identity_token.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &GENERATE_HOST_TOKEN_TRAFFIC_ANNOTATION,
            PATH,
            "",
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `VerifySessionToken`.
    pub fn verify_session_token(
        &mut self,
        session_token: &str,
        instance_identity_token: &str,
        callback: VerifySessionTokenCallback,
    ) {
        const PATH: &str = "/v1alpha/sessionAuthz:verifySessionToken";

        let request = VerifySessionTokenRequest {
            session_token: session_token.to_string(),
            instance_identity_token: Some(instance_identity_token.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &VERIFY_SESSION_TOKEN_TRAFFIC_ANNOTATION,
            PATH,
            "",
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            Some(get_simple_retry_policy()),
        );
    }

    /// `ReauthorizeHost`. `retry_policy` is passed through as it is, so `None`
    /// disables the retries.
    pub fn reauthorize_host(
        &mut self,
        session_reauth_token: &str,
        session_id: &str,
        instance_identity_token: &str,
        retry_policy: Option<Rc<RetryPolicy>>,
        callback: ReauthorizeHostCallback,
    ) {
        const PATH: &str = "/v1alpha/sessionAuthz:reauthorizeHost";

        let request = ReauthorizeHostRequest {
            session_reauth_token: session_reauth_token.to_string(),
            session_id: session_id.to_string(),
            instance_identity_token: Some(instance_identity_token.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &REAUTHORIZE_HOST_TRAFFIC_ANNOTATION,
            PATH,
            "",
            POST_METHOD,
            Some(Box::new(request)),
            callback,
            retry_policy,
        );
    }

    /// `CancelPendingRequests`.
    pub fn cancel_pending_requests(&mut self) {
        self.http_client.cancel_pending_requests();
    }

    /// `ExecuteRequest`. An empty `api_key` makes the request authenticated.
    /// `retry_policy` is passed through as it is.
    #[allow(clippy::too_many_arguments)]
    fn execute_request<R: Message + 'static>(
        &mut self,
        traffic_annotation: &NetworkTrafficAnnotationTag,
        path: &str,
        api_key: &str,
        method: &[u8],
        request_message: Option<Box<dyn MessageLite>>,
        callback: ResponseCallback<R>,
        retry_policy: Option<Rc<RetryPolicy>>,
    ) {
        let mut request_config = ProtobufHttpRequestConfig::new(*traffic_annotation);
        request_config.path = path.to_string();
        if api_key.is_empty() {
            request_config.authenticated = true;
        } else {
            request_config.api_key = api_key.to_string();
            request_config.authenticated = false;
        }
        request_config.method = String::from_utf8_lossy(method).into_owned();
        request_config.retry_policy = retry_policy;
        request_config.request_message = request_message;
        let mut request = ProtobufHttpRequest::new(Box::new(request_config));
        request.set_response_callback(callback);
        self.http_client
            .execute_request(Rc::new(RefCell::new(request)));
    }
}
