// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/me2me_heartbeat_service_client.{h,cc}`.
//!
//! [`Me2MeHeartbeatServiceClient`] sends the heartbeats of a host to the
//! directory service, through the legacy heartbeat and the lite heartbeat API.
//!
//! The C++ class takes the build version, the CPU type and the Linux distribution
//! from macros and `base::` helpers that no crate ports. They are passed in
//! through [`Me2MeHeartbeatServiceClientParams`]. The operating system name is
//! the Linux one, which is the side this port covers.
//!
//! The C++ response callbacks are bound to a `WeakPtr` of the client. Here the
//! callbacks hold the response callback only. The directory client owns the
//! pending requests, so dropping the client drops them without running them,
//! as the C++ cancels them.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::remoting::v1::directory_messages::{
    HeartbeatResponse, SendHeartbeatResponse,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s5::directory_service_client::DirectoryServiceClient;
use remoting_base_s6::environment_details::{
    get_operating_system_name, get_operating_system_version,
};
use remoting_host_s2::heartbeat_service_client::{
    on_error, HeartbeatResponseCallback, HeartbeatServiceClient,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// The settings of a [`Me2MeHeartbeatServiceClient`].
pub struct Me2MeHeartbeatServiceClientParams {
    /// The entity to update in the directory service.
    pub directory_id: String,
    /// `set_fqdn`: whether the legacy heartbeat sends the FQDN of the host.
    pub set_fqdn: bool,
    /// The OAuth token getter, which the C++ takes as a raw pointer.
    pub oauth_token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
    /// The loader of the requests. A null one in C++ is `None`.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// The sequence that the requests run on.
    pub task_queue: TaskQueue,
    /// The version of this build, `STRINGIZE(VERSION)` in C++.
    pub build_version: String,
    /// The CPU type, as `base::SysInfo` reports it.
    pub cpu_type: String,
    /// The Linux distribution, as `base::GetLinuxDistro()` reports it.
    pub linux_distro: String,
}

/// `Me2MeHeartbeatServiceClient`.
pub struct Me2MeHeartbeatServiceClient {
    /// The entity to update in the directory service.
    directory_id: String,
    set_fqdn: bool,
    client: DirectoryServiceClient,
    linux_distro: String,
}

impl Me2MeHeartbeatServiceClient {
    /// The constructor.
    pub fn new(params: Me2MeHeartbeatServiceClientParams) -> Self {
        let client = DirectoryServiceClient::new(
            params.oauth_token_getter,
            params.url_loader_factory,
            params.task_queue,
            &params.build_version,
            &params.cpu_type,
        );
        Self {
            directory_id: params.directory_id,
            set_fqdn: params.set_fqdn,
            client,
            linux_distro: params.linux_distro,
        }
    }

    /// `OnLegacyHeartbeatResponse()`: turns the legacy response into the
    /// callback arguments.
    fn on_legacy_heartbeat_response(
        callback: HeartbeatResponseCallback,
        status: &HttpStatus,
        response: Option<Box<HeartbeatResponse>>,
    ) {
        if !status.ok() {
            on_error(callback, status);
            return;
        }
        let Some(response) = response else {
            on_error(callback, &missing_response_status());
            return;
        };
        let wait_interval = TimeDelta::from_secs(i64::from(response.set_interval_seconds()));
        let use_lite_heartbeat = response.use_lite_heartbeat();
        let primary_email = response.primary_user_email.clone().unwrap_or_default();
        let require_session_auth = response.require_session_authorization();
        callback(
            status,
            Some(wait_interval),
            primary_email,
            Some(require_session_auth),
            Some(use_lite_heartbeat),
        );
    }

    /// `OnSendHeartbeatResponse()`: turns the lite response into the callback
    /// arguments.
    fn on_send_heartbeat_response(
        callback: HeartbeatResponseCallback,
        status: &HttpStatus,
        response: Option<Box<SendHeartbeatResponse>>,
    ) {
        if !status.ok() {
            on_error(callback, status);
            return;
        }
        let Some(response) = response else {
            on_error(callback, &missing_response_status());
            return;
        };
        let wait_interval = TimeDelta::from_secs(i64::from(response.wait_interval_seconds()));
        callback(status, Some(wait_interval), String::new(), None, None);
    }
}

/// The status for a successful request that has no body. It is reported as an
/// internal error.
fn missing_response_status() -> HttpStatus {
    HttpStatus::new(
        Code::INTERNAL,
        "The directory service returned no response.".to_string(),
    )
}

impl HeartbeatServiceClient for Me2MeHeartbeatServiceClient {
    /// `SendFullHeartbeat()`: uses the legacy heartbeat API.
    fn send_full_heartbeat(
        &mut self,
        is_initial_heartbeat: bool,
        signaling_id: Option<String>,
        offline_reason: Option<String>,
        callback: HeartbeatResponseCallback,
    ) {
        let os_name = get_operating_system_name(false);
        let os_version = get_operating_system_version(&self.linux_distro);
        self.client.legacy_heartbeat(
            &self.directory_id,
            signaling_id,
            offline_reason,
            is_initial_heartbeat,
            self.set_fqdn,
            &os_name,
            &os_version,
            Box::new(move |status, response| {
                Self::on_legacy_heartbeat_response(callback, status, response);
            }),
        );
    }

    /// `SendLiteHeartbeat()`: uses the send heartbeat API.
    fn send_lite_heartbeat(&mut self, callback: HeartbeatResponseCallback) {
        self.client.send_heartbeat(
            &self.directory_id,
            Box::new(move |status, response| {
                Self::on_send_heartbeat_response(callback, status, response);
            }),
        );
    }

    /// `CancelPendingRequests()`.
    fn cancel_pending_requests(&mut self) {
        self.client.cancel_pending_requests();
    }
}
