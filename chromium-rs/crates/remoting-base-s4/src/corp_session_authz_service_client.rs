// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/corp_session_authz_service_client.h` and
//! `remoting/base/corp_session_authz_service_client.cc`.
//!
//! The client talks to the SessionAuthz service of the Corp API. The protobuf
//! messages and the API key come from [`crate::internal_headers`], which holds
//! the stubs of the build without `REMOTING_INTERNAL`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_proto::remoting::proto::do_nothing::DoNothing;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::{
    get_simple_retry_policy, MessageLite, ProtobufHttpRequestConfig, RetryPolicy,
};
use remoting_base_s3::session_authz_service::{
    GenerateHostTokenRequestStruct, GenerateHostTokenResponseStruct, ReauthorizeHostRequestStruct,
    ReauthorizeHostResponseStruct, VerifySessionTokenRequestStruct,
    VerifySessionTokenResponseStruct,
};
use remoting_base_s3::session_authz_service_client::{
    get_reauth_retry_policy, GenerateHostTokenCallback, ReauthorizeHostCallback,
    SessionAuthzServiceClient, VerifySessionTokenCallback,
};
use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::internal_headers;
use crate::protobuf_http_client::ProtobufHttpClient;
use crate::service_urls::{self, ServiceUrls};

/// A helper class that communicates with the SessionAuthz service using the
/// Corp API. For internal details, see go/crd-sessionauthz.
pub struct CorpSessionAuthzServiceClient {
    // The C++ client owns the token getter, and the HTTP client borrows it. The
    // field is only held, so that the getter lives as long as the client.
    _oauth_token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
    http_client: ProtobufHttpClient,
    support_id: String,
    session_authz_path: &'static str,
}

/// The traffic annotation of one call, as `DefineNetworkTrafficAnnotation`
/// makes it. The semantics text of the C++ is not kept.
fn annotation(unique_id: &str) -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new(unique_id), "")
}

impl CorpSessionAuthzServiceClient {
    /// `support_id` is the 7-digit support ID. It is empty when the connection
    /// is a remote access. `task_queue` is the sequence of the client, which the
    /// C++ takes from the current default sequence.
    pub fn new(
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        oauth_token_getter: Rc<RefCell<dyn OAuthTokenGetter>>,
        support_id: &str,
        task_queue: TaskQueue,
    ) -> Self {
        // The Corp endpoint is empty in this build.
        let command_line = service_urls::for_current_process();
        let endpoint = ServiceUrls::get_instance(Some(&command_line)).remoting_corp_endpoint();
        let http_client = ProtobufHttpClient::new(
            endpoint,
            Some(Rc::downgrade(&oauth_token_getter)),
            Some(url_loader_factory),
            task_queue,
        );
        let session_authz_path = if support_id.is_empty() {
            internal_headers::get_remote_access_session_authz_path()
        } else {
            internal_headers::get_remote_support_session_authz_path()
        };
        Self {
            _oauth_token_getter: oauth_token_getter,
            http_client,
            support_id: support_id.to_string(),
            session_authz_path,
        }
    }

    /// Sends a request. `callback` receives the status and the converted response.
    fn execute_request<R, S>(
        &mut self,
        traffic_annotation: NetworkTrafficAnnotationTag,
        verb: &str,
        request_message: Box<DoNothing>,
        retry_policy: Rc<RetryPolicy>,
        callback: Box<dyn FnOnce(HttpStatus, Option<S>)>,
        convert: fn(&R) -> S,
    ) where
        R: chromium_proto::wire::Message,
        S: 'static,
    {
        let mut request_config = Box::new(ProtobufHttpRequestConfig::new(traffic_annotation));
        request_config.path = format!("{}:{}", self.session_authz_path, verb);
        request_config.api_key = internal_headers::get_remoting_corp_api_key();
        request_config.authenticated = true;
        request_config.provide_certificate = true;
        request_config.request_message = Some(request_message as Box<dyn MessageLite>);
        request_config.retry_policy = Some(retry_policy);

        let mut request = ProtobufHttpRequest::new(request_config);
        request.set_response_callback::<R>(Box::new(move |status: &HttpStatus, response| {
            let response = response.map(|response| convert(&response));
            callback(status.clone(), response);
        }));
        self.http_client
            .execute_request(Rc::new(RefCell::new(request)));
    }
}

impl SessionAuthzServiceClient for CorpSessionAuthzServiceClient {
    fn generate_host_token(&mut self, callback: GenerateHostTokenCallback) {
        let traffic_annotation = annotation("remoting_corp_session_authz_generate_host_token");
        let request =
            internal_headers::get_generate_host_token_request(&GenerateHostTokenRequestStruct {
                support_id: self.support_id.clone(),
            });
        self.execute_request::<DoNothing, GenerateHostTokenResponseStruct>(
            traffic_annotation,
            internal_headers::get_generate_host_token_request_verb(),
            request,
            get_simple_retry_policy(),
            callback,
            internal_headers::get_generate_host_token_response_struct,
        );
    }

    fn verify_session_token(&mut self, session_token: &str, callback: VerifySessionTokenCallback) {
        let traffic_annotation = annotation("remoting_corp_session_authz_verify_session_token");
        let request =
            internal_headers::get_verify_session_token_request(&VerifySessionTokenRequestStruct {
                session_token: session_token.to_string(),
                support_id: self.support_id.clone(),
            });
        self.execute_request::<DoNothing, VerifySessionTokenResponseStruct>(
            traffic_annotation,
            internal_headers::get_verify_session_token_request_verb(),
            request,
            get_simple_retry_policy(),
            callback,
            internal_headers::get_verify_session_token_response_struct,
        );
    }

    fn reauthorize_host(
        &mut self,
        session_reauth_token: &str,
        session_id: &str,
        token_expire_time: TimeTicks,
        callback: ReauthorizeHostCallback,
    ) {
        let traffic_annotation = annotation("remoting_corp_session_reauthorize_host");
        let request =
            internal_headers::get_reauthorize_host_request(&ReauthorizeHostRequestStruct {
                session_reauth_token: session_reauth_token.to_string(),
                session_id: session_id.to_string(),
                support_id: self.support_id.clone(),
            });
        self.execute_request::<DoNothing, ReauthorizeHostResponseStruct>(
            traffic_annotation,
            internal_headers::get_reauthorize_host_request_verb(),
            request,
            get_reauth_retry_policy(token_expire_time),
            callback,
            internal_headers::get_reauthorize_host_response_struct,
        );
    }
}
