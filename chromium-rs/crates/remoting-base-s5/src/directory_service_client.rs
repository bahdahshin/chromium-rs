// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/directory_service_client.{h,cc}`: the client of the
//! Chrome Remote Desktop directory service.
//!
//! ## Differences from the C++
//!
//! - `STRINGIZE(VERSION)` is the build's version, passed as `version`.
//! - `base::SysInfo::OperatingSystemArchitecture()` has no port in
//!   `chromium-base`. Its value is passed as `cpu_type`.
//! - `GetFqdn()` is [`remoting_base_s4::fqdn::get_fqdn`].
//! - The C++ `#if !defined(NDEBUG)` is `cfg!(debug_assertions)`.
//! - The traffic annotations keep their unique names. The text of their
//!   `semantics` and `policy` blocks is not copied.
//! - `GetManagedChromeOsHost` uses the annotation of `GetHostList`, as the C++
//!   does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::remoting::v1::directory_messages::{
    DeleteHostRequest, DeleteHostResponse, GetHostListRequest, GetHostListResponse,
    HeartbeatRequest, HeartbeatResponse, RegisterHostRequest, RegisterHostResponse,
    SendHeartbeatRequest, SendHeartbeatResponse,
};
use chromium_proto::remoting::proto::remoting::v1::remote_support_host_messages::{
    GetManagedChromeOsHostRequest, GetManagedChromeOsHostResponse,
};
use chromium_proto::wire::Message;
use net_http_s1::http_request_headers::POST_METHOD;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::{
    get_simple_retry_policy, MessageLite, ProtobufHttpRequestConfig,
};
use remoting_base_s4::fqdn::get_fqdn;
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_base_s4::service_urls::ServiceUrls;
use remoting_host_s9::base::protobuf_http_request::{ProtobufHttpRequest, ResponseCallback};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `DeleteHostCallback`.
pub type DeleteHostCallback = ResponseCallback<DeleteHostResponse>;
/// `GetManagedChromeOsHostCallback`.
pub type GetManagedChromeOsHostCallback = ResponseCallback<GetManagedChromeOsHostResponse>;
/// `GetHostListCallback`.
pub type GetHostListCallback = ResponseCallback<GetHostListResponse>;
/// `LegacyHeartbeatCallback`.
pub type LegacyHeartbeatCallback = ResponseCallback<HeartbeatResponse>;
/// `RegisterHostCallback`.
pub type RegisterHostCallback = ResponseCallback<RegisterHostResponse>;
/// `SendHeartbeatCallback`.
pub type SendHeartbeatCallback = ResponseCallback<SendHeartbeatResponse>;

const DELETE_HOST_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_directory_delete_host"),
        "",
    );
const GET_HOST_LIST_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_directory_get_host_list"),
        "",
    );
const LEGACY_HEARTBEAT_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_directory_legacy_heartbeat"),
        "",
    );
const REGISTER_HOST_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_directory_register_host"),
        "",
    );
const SEND_HEARTBEAT_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_directory_send_heartbeat"),
        "",
    );

/// A service client that communicates with the directory service.
pub struct DirectoryServiceClient {
    /// The version of this build, sent in the requests that carry it.
    version: String,
    /// The CPU type of this machine, as `base::SysInfo` reports it.
    cpu_type: String,
    http_client: ProtobufHttpClient,
}

impl DirectoryServiceClient {
    /// Creates a client for the remoting server. `token_getter` is a `Weak`
    /// pointer, and `task_queue` is the sequence the requests run on.
    pub fn new(
        token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        task_queue: TaskQueue,
        version: &str,
        cpu_type: &str,
    ) -> Self {
        Self {
            version: version.to_string(),
            cpu_type: cpu_type.to_string(),
            http_client: ProtobufHttpClient::new(
                ServiceUrls::get_instance(None).remoting_server_endpoint(),
                token_getter,
                url_loader_factory,
                task_queue,
            ),
        }
    }

    /// `DeleteHost`.
    pub fn delete_host(&mut self, host_id: &str, callback: DeleteHostCallback) {
        const PATH: &str = "/v1/directory:deletehost";

        let request = DeleteHostRequest {
            host_id: Some(host_id.to_string()),
            ..Default::default()
        };
        self.execute_request(
            &DELETE_HOST_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ true,
            Box::new(request),
            callback,
        );
    }

    /// `GetHostList`.
    pub fn get_host_list(&mut self, callback: GetHostListCallback) {
        const PATH: &str = "/v1/directory:gethostlist";

        self.execute_request(
            &GET_HOST_LIST_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ true,
            Box::new(GetHostListRequest::default()),
            callback,
        );
    }

    /// `GetManagedChromeOsHost`.
    pub fn get_managed_chrome_os_host(
        &mut self,
        support_id: &str,
        callback: GetManagedChromeOsHostCallback,
    ) {
        const PATH: &str = "/v1/remotesupport:getManagedChromeOsHost";

        let request = GetManagedChromeOsHostRequest {
            support_id: Some(support_id.to_string()),
            client_os_version: Some(self.version.clone()),
            ..Default::default()
        };
        // As in the C++, the annotation of `GetHostList` is used here.
        self.execute_request(
            &GET_HOST_LIST_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ true,
            Box::new(request),
            callback,
        );
    }

    /// `LegacyHeartbeat`. The signaling ID, offline reason and FQDN are sent when
    /// present. The FQDN is sent only when `set_fqdn` is true and it is not
    /// empty.
    #[allow(clippy::too_many_arguments)]
    pub fn legacy_heartbeat(
        &mut self,
        directory_id: &str,
        signaling_id: Option<String>,
        offline_reason: Option<String>,
        is_initial_heartbeat: bool,
        set_fqdn: bool,
        os_name: &str,
        os_version: &str,
        callback: LegacyHeartbeatCallback,
    ) {
        const PATH: &str = "/v1/directory:heartbeat";

        let mut request = HeartbeatRequest {
            host_id: Some(directory_id.to_string()),
            host_version: Some(self.version.clone()),
            host_os_name: Some(os_name.to_string()),
            host_os_version: Some(os_version.to_string()),
            host_cpu_type: Some(self.cpu_type.clone()),
            is_initial_heartbeat: Some(is_initial_heartbeat),
            ..Default::default()
        };
        if let Some(signaling) = signaling_id {
            request.tachyon_id = Some(signaling);
        }
        if let Some(reason) = offline_reason {
            request.host_offline_reason = Some(reason);
        }
        if set_fqdn {
            let fqdn = get_fqdn();
            if !fqdn.is_empty() {
                request.hostname = Some(fqdn);
            }
        }
        // HeartbeatSender has its own retry logic, so retries are disabled here.
        self.execute_request(
            &LEGACY_HEARTBEAT_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ false,
            Box::new(request),
            callback,
        );
    }

    /// `RegisterHost`. An empty `host_id` is not sent.
    pub fn register_host(
        &mut self,
        host_id: &str,
        host_name: &str,
        public_key: &str,
        host_client_id: &str,
        callback: RegisterHostCallback,
    ) {
        const PATH: &str = "/v1/directory:registerhost";

        let mut request = RegisterHostRequest {
            host_name: Some(host_name.to_string()),
            public_key: Some(public_key.to_string()),
            host_client_id: Some(host_client_id.to_string()),
            host_version: Some(self.version.clone()),
            ..Default::default()
        };
        if !host_id.is_empty() {
            request.host_id = Some(host_id.to_string());
        }
        // RegisterHost is not idempotent, so retries may not be safe.
        self.execute_request(
            &REGISTER_HOST_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ false,
            Box::new(request),
            callback,
        );
    }

    /// `SendHeartbeat`.
    pub fn send_heartbeat(&mut self, directory_id: &str, callback: SendHeartbeatCallback) {
        const PATH: &str = "/v1/directory:sendheartbeat";

        let request = SendHeartbeatRequest {
            host_id: Some(directory_id.to_string()),
            ..Default::default()
        };
        // HeartbeatSender has its own retry logic, so retries are disabled here.
        self.execute_request(
            &SEND_HEARTBEAT_TRAFFIC_ANNOTATION,
            PATH,
            /*enable_retries=*/ false,
            Box::new(request),
            callback,
        );
    }

    /// `CancelPendingRequests`.
    pub fn cancel_pending_requests(&mut self) {
        self.http_client.cancel_pending_requests();
    }

    /// `ExecuteRequest`: an authenticated POST with a 30 second timeout.
    fn execute_request<R: Message + 'static>(
        &mut self,
        traffic_annotation: &NetworkTrafficAnnotationTag,
        path: &str,
        enable_retries: bool,
        request_message: Box<dyn MessageLite>,
        callback: ResponseCallback<R>,
    ) {
        let mut request_config = ProtobufHttpRequestConfig::new(*traffic_annotation);
        request_config.path = path.to_string();
        request_config.method = String::from_utf8_lossy(POST_METHOD).into_owned();
        request_config.request_message = Some(request_message);
        // Debug builds default to sandbox endpoints, which require client
        // certificate authentication (mTLS) at the edge.
        request_config.provide_certificate = cfg!(debug_assertions);
        if enable_retries {
            request_config.retry_policy = Some(get_simple_retry_policy());
        }
        let mut request = ProtobufHttpRequest::new(Box::new(request_config));
        request.set_timeout_duration(TimeDelta::from_secs(30));
        request.set_response_callback(callback);
        self.http_client
            .execute_request(Rc::new(RefCell::new(request)));
    }
}
