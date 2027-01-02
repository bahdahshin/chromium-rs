// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/corp_register_support_host_request.h` and
//! `remoting/host/corp_register_support_host_request.cc`.
//!
//! The request goes to the Corp endpoint, with the token of the user. The C++
//! `internal::` helpers that build the path, the message and the support ID are
//! the stubs of `remoting/proto/internal_stubs.cc`, which is in no slice. They
//! are written here with the values of those stubs.
//!
//! ## Differences from the C++
//!
//! - The token getter is shared, as an `Rc<RefCell<dyn OAuthTokenGetter>>`, and
//!   the HTTP client holds a `Weak` to it. The C++ owns it with a `unique_ptr`.
//! - The C++ `ProtobufHttpClient` runs on the current sequence. Here the task
//!   queue is passed to the constructor.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::do_nothing::DoNothing;
use crypto_s2::keypair::KeyLibrary;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::{MessageLite, ProtobufHttpRequestConfig};
use remoting_base_s4::internal_headers::get_remoting_corp_api_key;
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_base_s4::service_urls::{self, ServiceUrls};
use remoting_host_s20::register_support_host_request::RegisterSupportHostRequest;
use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
use remoting_protocol_s3::remote_support_service::RemoteSupportHostStruct;
use sandbox_linux_s1::chromeos_enterprise_params::ChromeOsEnterpriseParams;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::register_support_host_request_base::{
    HostEnvironment, RegisterHostBackend, RegisterHostCallback, RegisterSignalStrategy,
    RegisterSupportHostRequestBase,
};

/// `kSupportIdLifetime`: the lifetime of a support ID from the Corp endpoint.
const SUPPORT_ID_LIFETIME: TimeDelta = TimeDelta::from_minutes(5);

/// `internal::GetCreateRemoteSupportHostRequestPath()` of `internal_stubs.cc`.
fn get_create_remote_support_host_request_path() -> &'static str {
    ""
}

/// `internal::GetRemoteSupportHost()` of `internal_stubs.cc`: the stub message
/// of the request, which is empty.
fn get_remote_support_host(_host: &RemoteSupportHostStruct) -> DoNothing {
    DoNothing::default()
}

/// `internal::GetSupportId()` of `internal_stubs.cc`: empty in the stub.
fn get_support_id(_response: &DoNothing) -> &str {
    ""
}

/// The traffic annotation of the request, which the C++ defines with its
/// semantics text. The text is not kept here.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("corp_register_support_host_request"),
        "",
    )
}

/// The backend that registers the host with the Corp endpoint.
pub struct CorpRegisterBackend {
    // The HTTP client holds a `Weak` to the getter, so the getter is kept here.
    _token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
    http_client: ProtobufHttpClient,
}

impl RegisterHostBackend for CorpRegisterBackend {
    fn register_host(
        &mut self,
        host: &RemoteSupportHostStruct,
        _enterprise_params: Option<&ChromeOsEnterpriseParams>,
        callback: RegisterHostCallback,
    ) {
        let mut request_config = ProtobufHttpRequestConfig::new(traffic_annotation());
        request_config.path = get_create_remote_support_host_request_path().to_string();
        request_config.api_key = get_remoting_corp_api_key();
        request_config.provide_certificate = true;
        request_config.request_message =
            Some(Box::new(get_remote_support_host(host)) as Box<dyn MessageLite>);

        let mut http_request = ProtobufHttpRequest::new(Box::new(request_config));
        http_request.set_response_callback::<DoNothing>(Box::new(
            move |status: &HttpStatus, response: Option<Box<DoNothing>>| match response {
                Some(response) => callback(status, get_support_id(&response), SUPPORT_ID_LIFETIME),
                None => callback(status, "", TimeDelta::ZERO),
            },
        ));
        self.http_client
            .execute_request(Rc::new(RefCell::new(http_request)));
    }

    fn cancel_pending_requests(&mut self) {
        self.http_client.cancel_pending_requests();
    }
}

/// `CorpRegisterSupportHostRequest`: registers the host with the Corp endpoint.
pub struct CorpRegisterSupportHostRequest<S, L>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
{
    base: RegisterSupportHostRequestBase<S, L, CorpRegisterBackend>,
}

impl<S, L> CorpRegisterSupportHostRequest<S, L>
where
    S: RegisterSignalStrategy,
    L: KeyLibrary + 'static,
{
    /// Makes the request. `token_getter` is the token of the user, and
    /// `url_loader_factory` sends the requests.
    pub fn new(
        token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
        environment: HostEnvironment,
    ) -> Self {
        // The Corp endpoint is empty in this build.
        let command_line = service_urls::for_current_process();
        let endpoint = ServiceUrls::get_instance(Some(&command_line)).remoting_corp_endpoint();
        let http_client = ProtobufHttpClient::new(
            endpoint,
            Some(Rc::downgrade(&token_getter)),
            Some(url_loader_factory),
            task_queue,
        );
        let backend = CorpRegisterBackend {
            _token_getter: token_getter,
            http_client,
        };
        Self {
            base: RegisterSupportHostRequestBase::new(backend, environment),
        }
    }
}

impl<S, L> RegisterSupportHostRequest<S, L> for CorpRegisterSupportHostRequest<S, L>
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
