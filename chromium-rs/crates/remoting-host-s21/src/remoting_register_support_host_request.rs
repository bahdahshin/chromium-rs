// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remoting_register_support_host_request.h` and
//! `remoting/host/remoting_register_support_host_request.cc`.
//!
//! The request goes to the Remoting server endpoint, with the token of the
//! user. The C++ `RegisterSupportHostClient` is the trait
//! [`RegisterSupportHostClient`], so that the tests can replace the HTTP client.
//!
//! ## Differences from the C++
//!
//! - The C++ debug build sets `provide_certificate` with `#if !defined(NDEBUG)`.
//!   Here it is `cfg!(debug_assertions)`.
//! - The token getter is shared, as an `Rc<RefCell<dyn OAuthTokenGetter>>`, and
//!   the HTTP client holds a `Weak` to it. The C++ owns it with a `unique_ptr`.
//! - The C++ `ProtobufHttpClient` runs on the current sequence. Here the task
//!   queue is passed to the constructor.
//! - The C++ network traffic annotation text is not kept. Only its unique ID is.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::remoting::v1::chrome_os_enterprise_options::ChromeOsEnterpriseOptions;
use chromium_proto::remoting::proto::remoting::v1::remote_support_host_messages::{
    RegisterSupportHostRequest as RegisterSupportHostRequestProto, RegisterSupportHostResponse,
};
use crypto_s2::keypair::KeyLibrary;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::{MessageLite, ProtobufHttpRequestConfig};
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_base_s4::service_urls::{self, ServiceUrls};
use remoting_host_s20::register_support_host_request::RegisterSupportHostRequest;
use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
use remoting_protocol_s3::remote_support_service::RemoteSupportHostStruct;
use remoting_signaling_4::signaling_address::SignalingAddress;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::register_support_host_request_base::{
    HostEnvironment, RegisterHostBackend, RegisterHostCallback, RegisterSignalStrategy,
    RegisterSupportHostRequestBase,
};

/// `kRegisterSupportHostPath`.
const REGISTER_SUPPORT_HOST_PATH: &str = "/v1/remotesupport:registersupporthost";

/// The callback of [`RegisterSupportHostClient::register_support_host`].
pub type RegisterSupportHostResponseCallback =
    Box<dyn FnOnce(&HttpStatus, Option<Box<RegisterSupportHostResponse>>)>;

/// `RemotingRegisterSupportHostRequest::RegisterSupportHostClient`: sends the
/// request and calls back with the response.
pub trait RegisterSupportHostClient {
    /// Sends `request`, and runs `callback` with the response.
    fn register_support_host(
        &mut self,
        request: Box<RegisterSupportHostRequestProto>,
        callback: RegisterSupportHostResponseCallback,
    );

    /// Cancels the requests that are still running.
    fn cancel_pending_requests(&mut self);
}

/// `RegisterSupportHostClientImpl`: the client that sends the requests over
/// HTTP.
pub struct RegisterSupportHostClientImpl {
    http_client: ProtobufHttpClient,
}

impl RegisterSupportHostClientImpl {
    fn new(
        token_getter: std::rc::Weak<RefCell<dyn OAuthTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
    ) -> Self {
        let command_line = service_urls::for_current_process();
        let endpoint = ServiceUrls::get_instance(Some(&command_line)).remoting_server_endpoint();
        Self {
            http_client: ProtobufHttpClient::new(
                endpoint,
                Some(token_getter),
                Some(url_loader_factory),
                task_queue,
            ),
        }
    }
}

impl RegisterSupportHostClient for RegisterSupportHostClientImpl {
    fn register_support_host(
        &mut self,
        request: Box<RegisterSupportHostRequestProto>,
        callback: RegisterSupportHostResponseCallback,
    ) {
        let annotation: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
            StringLiteralToHash::new("remoting_register_support_host_request"),
            "",
        );
        let mut request_config = ProtobufHttpRequestConfig::new(annotation);
        request_config.path = REGISTER_SUPPORT_HOST_PATH.to_string();
        request_config.request_message = Some(request as Box<dyn MessageLite>);
        // Debug builds default to sandbox endpoints which require client
        // certificate authentication (mTLS) at the edge.
        request_config.provide_certificate = cfg!(debug_assertions);

        let mut http_request = ProtobufHttpRequest::new(Box::new(request_config));
        http_request.set_response_callback::<RegisterSupportHostResponse>(Box::new(
            move |status: &HttpStatus, response: Option<Box<RegisterSupportHostResponse>>| {
                callback(status, response)
            },
        ));
        self.http_client
            .execute_request(Rc::new(RefCell::new(http_request)));
    }

    fn cancel_pending_requests(&mut self) {
        self.http_client.cancel_pending_requests();
    }
}

/// The backend of the request: it builds the proto message and sends it with
/// the client.
pub struct RemotingRegisterBackend {
    // The client holds a `Weak` to the getter, so the getter is kept here.
    _token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
    client: Box<dyn RegisterSupportHostClient>,
}

impl RemotingRegisterBackend {
    /// `RemotingRegisterSupportHostRequest::RegisterHost`: builds the message
    /// for `host` and `enterprise_params`, and sends it.
    pub fn register_host_with(
        &mut self,
        host: &RemoteSupportHostStruct,
        enterprise_params: Option<&ChromeOsEnterpriseParams>,
        callback: RegisterHostCallback,
    ) {
        let mut request = RegisterSupportHostRequestProto {
            public_key: Some(host.public_key.clone()),
            tachyon_id: Some(
                SignalingAddress::create_ftl_signaling_address(
                    &host.tachyon_account_info.account_id,
                    &host.tachyon_account_info.registration_id,
                )
                .id()
                .to_string(),
            ),
            host_version: Some(host.version.clone()),
            host_os_name: Some(host.operating_system_info.name.clone()),
            host_os_version: Some(host.operating_system_info.version.clone()),
            ..Default::default()
        };
        if let Some(params) = enterprise_params {
            let mut options = ChromeOsEnterpriseOptions {
                allow_troubleshooting_tools: Some(params.allow_troubleshooting_tools),
                show_troubleshooting_tools: Some(params.show_troubleshooting_tools),
                allow_reconnections: Some(params.allow_reconnections),
                allow_file_transfer: Some(params.allow_file_transfer),
                connection_dialog_required: Some(params.connection_dialog_required),
                allow_remote_input: Some(params.allow_remote_input),
                allow_clipboard_sync: Some(params.allow_clipboard_sync),
                ..Default::default()
            };
            if params.connection_auto_accept_timeout != TimeDelta::ZERO {
                options.connection_auto_accept_timeout = Some(
                    chromium_proto::remoting::proto::remoting::v1::duration::Duration {
                        seconds: Some(params.connection_auto_accept_timeout.in_secs()),
                        ..Default::default()
                    },
                );
            }
            request.chrome_os_enterprise_options = Some(options);
        }
        if !host.authorized_helper_email.is_empty() {
            request.authorized_helper = Some(host.authorized_helper_email.clone());
        }

        self.client.register_support_host(
            Box::new(request),
            Box::new(
                move |status: &HttpStatus, response: Option<Box<RegisterSupportHostResponse>>| {
                    match response {
                        Some(response) => {
                            let lifetime = TimeDelta::from_secs(i64::from(
                                response.support_id_lifetime_seconds.unwrap_or(0),
                            ));
                            callback(status, response.support_id(), lifetime);
                        }
                        None => callback(status, "", TimeDelta::ZERO),
                    }
                },
            ),
        );
    }
}

impl RegisterHostBackend for RemotingRegisterBackend {
    fn register_host(
        &mut self,
        host: &RemoteSupportHostStruct,
        enterprise_params: Option<&ChromeOsEnterpriseParams>,
        callback: RegisterHostCallback,
    ) {
        self.register_host_with(host, enterprise_params, callback);
    }

    fn cancel_pending_requests(&mut self) {
        self.client.cancel_pending_requests();
    }
}

/// `RemotingRegisterSupportHostRequest`: registers the host with the Remoting
/// server.
pub struct RemotingRegisterSupportHostRequest<S, L>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
{
    base: RegisterSupportHostRequestBase<S, L, RemotingRegisterBackend>,
}

impl<S, L> RemotingRegisterSupportHostRequest<S, L>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
{
    /// Makes the request with the HTTP client of the Remoting server.
    pub fn new(
        token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
        environment: HostEnvironment,
    ) -> Self {
        let client = RegisterSupportHostClientImpl::new(
            Rc::downgrade(&token_getter),
            url_loader_factory,
            task_queue,
        );
        Self::with_client(token_getter, Box::new(client), environment)
    }

    /// Makes the request with `client`, which replaces the HTTP client. The
    /// tests use it.
    pub fn with_client(
        token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
        client: Box<dyn RegisterSupportHostClient>,
        environment: HostEnvironment,
    ) -> Self {
        let backend = RemotingRegisterBackend {
            _token_getter: token_getter,
            client,
        };
        Self {
            base: RegisterSupportHostRequestBase::new(backend, environment),
        }
    }

    /// Runs `f` with the backend, which the tests use to call `RegisterHost`
    /// directly.
    pub fn with_backend<R>(&self, f: impl FnOnce(&mut RemotingRegisterBackend) -> R) -> R {
        self.base.with_backend(f)
    }
}

impl<S, L> RegisterSupportHostRequest<S, L> for RemotingRegisterSupportHostRequest<S, L>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
{
    fn start_request(
        &mut self,
        signal_strategy: Rc<RefCell<S>>,
        key_pair: Rc<remoting_base_s1::rsa_key_pair::RsaKeyPair<L>>,
        authorized_helper: &str,
        params: Option<ChromeOsEnterpriseParams>,
        callback: crate::register_support_host_request_base::RegisterCallback,
    ) {
        self.base.start_request(
            signal_strategy,
            key_pair,
            authorized_helper,
            params,
            callback,
        );
    }
}

#[cfg(test)]
mod tests;
