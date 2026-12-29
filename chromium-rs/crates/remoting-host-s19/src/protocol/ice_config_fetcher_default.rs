// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/ice_config_fetcher_default.{h,cc}`: fetches the
//! ICE configuration (STUN and TURN servers) from the remoting service.
//!
//! The C++ class takes the current time from `base::Time` when it parses the
//! response. Here the task queue is also the clock, since `TaskQueue` gives the
//! time of the queue.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::remoting::v1::network_traversal_messages::{
    GetIceConfigRequest, GetIceConfigResponse,
};
use google_apis_gaia_s1::google_api_keys::{get_remoting_api_key, ApiKeyCache};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher;
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_base_s4::service_urls::ServiceUrls;
use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
use remoting_protocol_s1::ice_config::IceConfig;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// The callback that receives the configuration, or `None` on error.
pub type OnIceConfigCallback = Box<dyn FnOnce(Option<IceConfig>)>;

/// The path of the request: `/v1/networktraversal:geticeconfig`.
const GET_ICE_CONFIG_PATH: &str = "/v1/networktraversal:geticeconfig";

/// The description of the request for the traffic annotation.
const TRAFFIC_ANNOTATION_PROTO: &str = r#"
        semantics {
          sender: "Chrome Remote Desktop"
          description:
            "Request used by Chrome Remote Desktop to fetch ICE (Interactive "
            "Connectivity Establishment) configuration, which contains list of "
            "STUN (Session Traversal Utilities for NAT) & TURN (Traversal "
            "Using Relay NAT) servers and TURN credentials. Please refer to "
            "https://tools.ietf.org/html/rfc5245 for more details."
          trigger:
            "When a Chrome Remote Desktop session is being connected and "
            "periodically (less frequent than once per hour) while a session "
            "is active, if the configuration is expired."
          user_data {
            type: ACCESS_TOKEN
          }
          data:
            "OAuth token for the following use cases:"
            " 1) Human user (for consumer It2Me) "
            " 2) ChromeOS Enterprise robot (for commercial It2Me) "
            " 3) Chromoting robot (for remote access, aka Me2Me) "
          destination: GOOGLE_OWNED_SERVICE
          api_service_name: "remotedesktop-pa.googleapis.com"
          internal {
            contacts { owners: "//remoting/OWNERS" }
          }
          last_reviewed: "2023-07-28"
        }
        policy {
          cookies_allowed: NO
          setting:
            "This request cannot be stopped in settings, but will not be sent "
            "if the user does not use Chrome Remote Desktop."
          chrome_policy {
            RemoteAccessHostFirewallTraversal {
              RemoteAccessHostFirewallTraversal: false
            }
          }
        })"#;

/// `kTrafficAnnotation`.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_ice_config_request"),
        TRAFFIC_ANNOTATION_PROTO,
    )
}

/// `IceConfigFetcherDefault`: fetches the ICE configuration over HTTP.
pub struct IceConfigFetcherDefault {
    /// `make_authenticated_requests_`: false when there is no token getter.
    make_authenticated_requests: bool,
    /// `on_ice_config_callback_`: set while a request is pending.
    on_ice_config_callback: Rc<RefCell<Option<OnIceConfigCallback>>>,
    /// The key of the remoting API, used by the requests that are not
    /// authenticated.
    api_key_cache: Rc<dyn ApiKeyCache>,
    /// The time source for the response, which is the queue's clock.
    task_queue: TaskQueue,
    http_client: ProtobufHttpClient,
}

impl IceConfigFetcherDefault {
    /// `IceConfigFetcherDefault(url_loader_factory, oauth_token_getter)`.
    /// `oauth_token_getter` may be `None` if the requests are not
    /// authenticated. It must outlive this object. The C++ pointer is a `Weak`
    /// here.
    pub fn new(
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        oauth_token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        api_key_cache: Rc<dyn ApiKeyCache>,
        task_queue: TaskQueue,
    ) -> Self {
        let make_authenticated_requests = oauth_token_getter.is_some();
        let server_endpoint = ServiceUrls::get_instance(None)
            .remoting_server_endpoint()
            .to_string();
        Self {
            make_authenticated_requests,
            on_ice_config_callback: Rc::new(RefCell::new(None)),
            api_key_cache,
            http_client: ProtobufHttpClient::new(
                &server_endpoint,
                oauth_token_getter,
                Some(url_loader_factory),
                task_queue.clone(),
            ),
            task_queue,
        }
    }

    /// `OnResponse(status, response)`: passes the configuration to the callback
    /// that was set by `get_ice_config`.
    fn on_response(
        callback: &Rc<RefCell<Option<OnIceConfigCallback>>>,
        queue: &TaskQueue,
        status: &HttpStatus,
        response: Option<Box<GetIceConfigResponse>>,
    ) {
        let on_ice_config_callback = callback.borrow_mut().take();
        debug_assert!(on_ice_config_callback.is_some());
        let Some(on_ice_config_callback) = on_ice_config_callback else {
            return;
        };
        if !status.ok() {
            // The C++ logs the error code and message here.
            on_ice_config_callback(None);
            return;
        }
        // The response is absent only when the status is not OK, so an absent
        // response here is not a configuration.
        let Some(response) = response else {
            on_ice_config_callback(None);
            return;
        };
        let ice_config = IceConfig::parse_response(&response, queue);
        if !ice_config.is_null() {
            on_ice_config_callback(Some(ice_config));
        } else {
            on_ice_config_callback(None);
        }
    }
}

impl IceConfigFetcher<IceConfig> for IceConfigFetcherDefault {
    /// `GetIceConfig(OnIceConfigCallback callback)`: sends the request. The
    /// callback is called with the result, or with `None` on error.
    fn get_ice_config(&mut self, callback: OnIceConfigCallback) {
        debug_assert!(self.on_ice_config_callback.borrow().is_none());
        *self.on_ice_config_callback.borrow_mut() = Some(callback);

        let mut request_config = ProtobufHttpRequestConfig::new(traffic_annotation());
        request_config.path = GET_ICE_CONFIG_PATH.to_string();
        request_config.request_message = Some(Box::new(GetIceConfigRequest::default()));
        if !self.make_authenticated_requests {
            // The unauthenticated form of this API is still used by some clients
            // and hosts, so it is kept.
            request_config.authenticated = false;
            request_config.api_key = get_remoting_api_key(self.api_key_cache.as_ref()).to_string();
        }
        // Debug builds default to sandbox endpoints, which require client
        // certificate authentication (mTLS) at the edge.
        if cfg!(debug_assertions) {
            request_config.provide_certificate = true;
        }
        request_config.use_simple_retry_policy();

        let mut request = ProtobufHttpRequest::new(Box::new(request_config));
        let callback = self.on_ice_config_callback.clone();
        let queue = self.task_queue.clone();
        request.set_response_callback::<GetIceConfigResponse>(Box::new(
            move |status: &HttpStatus, response: Option<Box<GetIceConfigResponse>>| {
                Self::on_response(&callback, &queue, status, response);
            },
        ));
        self.http_client
            .execute_request(Rc::new(RefCell::new(request)));
    }
}

#[cfg(test)]
mod tests;
