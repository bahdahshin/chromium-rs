// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/cloud_session_authz_service_client_factory.h` and
//! `.cc`.
//!
//! The C++ factory keeps raw pointers to the OAuth token getter and to the
//! instance identity token getter, which its owner keeps alive. The OAuth
//! getter is held as a `Weak`, as `CloudServiceClient` takes it. The instance
//! identity getter is held as an `Rc`, so that a token request cannot find it
//! gone. The C++ `CloudServiceClient::CreateForChromotingRobotAccount()` takes
//! the current task runner and the build version from the sequence and the
//! build. Here they are passed to the factory.
//!
//! The C++ `CloudSessionAuthzServiceClient` binds its callbacks to a
//! `WeakPtr` to itself. Here the state lives in an `Rc<Inner>`, and the
//! callbacks hold a `Weak` to it. A callback whose client is gone drops the
//! caller's callback without running it, as the C++ does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::google::internal::remoting::cloud::v1alpha::{
    duration::Duration, session_authz_service::GenerateHostTokenResponse,
    session_authz_service::ReauthorizeHostResponse,
    session_authz_service::VerifySessionTokenResponse, session_policies::SessionPolicies_AudioMode,
};
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::instance_identity_token_getter::InstanceIdentityTokenGetter;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::port_range::PortRange;
use remoting_base_s1::session_policies::{AudioMode, SessionPolicies};
use remoting_base_s3::session_authz_service::{
    GenerateHostTokenResponseStruct, ReauthorizeHostResponseStruct,
    VerifySessionTokenResponseStruct,
};
use remoting_base_s3::session_authz_service_client::{
    get_reauth_retry_policy, GenerateHostTokenCallback, ReauthorizeHostCallback,
    SessionAuthzServiceClient, VerifySessionTokenCallback,
};
use remoting_base_s3::session_authz_service_client_factory::SessionAuthzServiceClientFactory;
use remoting_base_s5::cloud_service_client::CloudServiceClient;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `base::TimeDelta` of a proto duration: `base::Seconds(seconds()) +
/// base::Nanoseconds(nanos())`. Nanoseconds are cut to whole microseconds, as
/// `base::TimeDelta` has microsecond precision.
fn from_proto_duration(duration: &Duration) -> TimeDelta {
    TimeDelta::from_secs(duration.seconds)
        + TimeDelta::from_micros(i64::from(duration.nanos) / 1000)
}

/// `FromProtoAudioMode()`. An unknown value gives `kUnspecified`.
fn from_proto_audio_mode(audio_mode: SessionPolicies_AudioMode) -> AudioMode {
    match audio_mode {
        SessionPolicies_AudioMode::AUDIO_MODE_NONE => AudioMode::None,
        SessionPolicies_AudioMode::AUDIO_MODE_CLIENT_TO_HOST => AudioMode::ClientToHost,
        SessionPolicies_AudioMode::AUDIO_MODE_HOST_TO_CLIENT => AudioMode::HostToClient,
        SessionPolicies_AudioMode::AUDIO_MODE_BOTH => AudioMode::Both,
        _ => AudioMode::Unspecified,
    }
}

/// `CloudSessionAuthzServiceClient::OnGenerateHostTokenResponse()`, without
/// the callback. With no response, no struct is given; the C++ reads the
/// response without checking it.
fn generate_host_token_response(
    status: &HttpStatus,
    response: Option<Box<GenerateHostTokenResponse>>,
) -> (HttpStatus, Option<GenerateHostTokenResponseStruct>) {
    let response_struct = response.map(|response| GenerateHostTokenResponseStruct {
        host_token: response.host_token,
        session_id: response.session_id,
    });
    (status.clone(), response_struct)
}

/// `OnVerifySessionTokenResponse()`, without the callback.
fn verify_session_token_response(
    status: &HttpStatus,
    response: Option<Box<VerifySessionTokenResponse>>,
) -> (HttpStatus, Option<VerifySessionTokenResponseStruct>) {
    let Some(response) = response else {
        return (status.clone(), None);
    };
    let mut response_struct = VerifySessionTokenResponseStruct {
        session_id: response.session_id.clone(),
        shared_secret: response.shared_secret.clone(),
        session_reauth_token: response.session_reauth_token.clone(),
        session_reauth_token_lifetime: from_proto_duration(
            response.session_reauth_token_lifetime(),
        ),
        session_policies: None,
    };
    if response.has_session_policies() {
        let proto = response.session_policies();
        let mut session_policies = SessionPolicies::default();
        if proto.has_allow_file_transfer() {
            session_policies.allow_file_transfer = Some(proto.allow_file_transfer());
        }
        if proto.has_allow_relayed_connections() {
            session_policies.allow_relayed_connections = Some(proto.allow_relayed_connections());
        }
        if proto.has_allow_stun_connections() {
            session_policies.allow_stun_connections = Some(proto.allow_stun_connections());
        }
        if proto.has_allow_uri_forwarding() {
            session_policies.allow_uri_forwarding = Some(proto.allow_uri_forwarding());
        }
        if proto.has_allow_web_authn_forwarding() {
            session_policies.allow_webauthn_forwarding = Some(proto.allow_web_authn_forwarding());
        }
        if proto.has_allow_security_key_forwarding() {
            session_policies.allow_security_key_forwarding =
                Some(proto.allow_security_key_forwarding());
        }
        if proto.has_allow_terminal_remoting() {
            session_policies.allow_terminal_mode = Some(proto.allow_terminal_remoting());
        }
        if proto.has_audio_mode() {
            session_policies.audio_mode = Some(from_proto_audio_mode(proto.audio_mode()));
        }
        if proto.has_clipboard_size_bytes() {
            // The C++ converts the int32 to size_t, which wraps a negative value.
            session_policies.clipboard_size_bytes = Some(proto.clipboard_size_bytes() as usize);
        }
        if proto.has_curtain_required() {
            session_policies.curtain_required = Some(proto.curtain_required());
        }
        if proto.has_host_udp_port_range() {
            let proto_port_range = proto.host_udp_port_range();
            // The C++ values are `int`, which the C++ narrows to uint16_t when
            // it calls `PortRange::Create()`. The same cast is used here.
            let min_port: i32 = if proto_port_range.has_start() {
                proto_port_range.start()
            } else {
                1
            };
            let max_port: i32 = if proto_port_range.has_end() {
                proto_port_range.end()
            } else {
                i32::from(u16::MAX)
            };
            // An invalid range is an error in the C++ (LOG(ERROR)): it is not
            // stored, and the default range stays.
            if let Some(port_range) = PortRange::create(min_port as u16, max_port as u16) {
                session_policies.host_udp_port_range = port_range;
            }
        }
        if proto.has_maximum_session_duration() {
            session_policies.maximum_session_duration = Some(TimeDelta::from_secs(
                proto.maximum_session_duration().seconds,
            ));
        }
        response_struct.session_policies = Some(session_policies);
    }
    (status.clone(), Some(response_struct))
}

/// `OnReauthorizeHostResponse()`, without the callback.
fn reauthorize_host_response(
    status: &HttpStatus,
    response: Option<Box<ReauthorizeHostResponse>>,
) -> (HttpStatus, Option<ReauthorizeHostResponseStruct>) {
    let response_struct = response.map(|response| ReauthorizeHostResponseStruct {
        session_reauth_token: response.session_reauth_token.clone(),
        session_reauth_token_lifetime: from_proto_duration(
            response.session_reauth_token_lifetime(),
        ),
    });
    (status.clone(), response_struct)
}

/// The state of a `CloudSessionAuthzServiceClient`. Callbacks hold a `Weak`
/// to it.
struct Inner {
    client: RefCell<Box<CloudServiceClient>>,
    instance_identity_token_getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>>,
}

/// `CloudSessionAuthzServiceClient`.
struct CloudSessionAuthzServiceClient {
    inner: Rc<Inner>,
}

impl CloudSessionAuthzServiceClient {
    fn new(
        oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        instance_identity_token_getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Self {
        let client = CloudServiceClient::create_for_chromoting_robot_account(
            Some(oauth_token_getter),
            Some(url_loader_factory),
            task_queue,
            version,
        );
        Self {
            inner: Rc::new(Inner {
                client: RefCell::new(client),
                instance_identity_token_getter,
            }),
        }
    }
}

/// `GenerateHostTokenWithIdToken()`.
fn generate_host_token_with_id_token(
    inner: &Rc<Inner>,
    callback: GenerateHostTokenCallback,
    instance_identity_token: &str,
) {
    let weak = Rc::downgrade(inner);
    inner.client.borrow_mut().generate_host_token(
        instance_identity_token,
        Box::new(move |status, response| {
            // The C++ binds the response handler to the client's WeakPtr.
            if weak.upgrade().is_none() {
                return;
            }
            let (status, response) = generate_host_token_response(status, response);
            callback(status, response);
        }),
    );
}

/// `VerifySessionTokenWithIdToken()`.
fn verify_session_token_with_id_token(
    inner: &Rc<Inner>,
    session_token: &str,
    callback: VerifySessionTokenCallback,
    instance_identity_token: &str,
) {
    let weak = Rc::downgrade(inner);
    inner.client.borrow_mut().verify_session_token(
        session_token,
        instance_identity_token,
        Box::new(move |status, response| {
            if weak.upgrade().is_none() {
                return;
            }
            let (status, response) = verify_session_token_response(status, response);
            callback(status, response);
        }),
    );
}

/// `ReauthorizeHostWithIdToken()`.
fn reauthorize_host_with_id_token(
    inner: &Rc<Inner>,
    session_reauth_token: &str,
    session_id: &str,
    token_expire_time: TimeTicks,
    callback: ReauthorizeHostCallback,
    instance_identity_token: &str,
) {
    let weak = Rc::downgrade(inner);
    inner.client.borrow_mut().reauthorize_host(
        session_reauth_token,
        session_id,
        instance_identity_token,
        Some(get_reauth_retry_policy(token_expire_time)),
        Box::new(move |status, response| {
            if weak.upgrade().is_none() {
                return;
            }
            let (status, response) = reauthorize_host_response(status, response);
            callback(status, response);
        }),
    );
}

impl SessionAuthzServiceClient for CloudSessionAuthzServiceClient {
    /// `GenerateHostToken()`: first retrieves the instance identity token.
    fn generate_host_token(&mut self, callback: GenerateHostTokenCallback) {
        // The C++ binds the token callback to the client's WeakPtr: when the
        // client is gone, the callback is dropped without running.
        let weak = Rc::downgrade(&self.inner);
        let getter = self.inner.instance_identity_token_getter.clone();
        getter
            .borrow_mut()
            .retrieve_token(Box::new(move |token: &str| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                generate_host_token_with_id_token(&inner, callback, token);
            }));
    }

    /// `VerifySessionToken()`: first retrieves the instance identity token.
    fn verify_session_token(&mut self, session_token: &str, callback: VerifySessionTokenCallback) {
        let weak = Rc::downgrade(&self.inner);
        let session_token = session_token.to_string();
        let getter = self.inner.instance_identity_token_getter.clone();
        getter
            .borrow_mut()
            .retrieve_token(Box::new(move |token: &str| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                verify_session_token_with_id_token(&inner, &session_token, callback, token);
            }));
    }

    /// `ReauthorizeHost()`: first retrieves the instance identity token.
    fn reauthorize_host(
        &mut self,
        session_reauth_token: &str,
        session_id: &str,
        token_expire_time: TimeTicks,
        callback: ReauthorizeHostCallback,
    ) {
        let weak = Rc::downgrade(&self.inner);
        let session_reauth_token = session_reauth_token.to_string();
        let session_id = session_id.to_string();
        let getter = self.inner.instance_identity_token_getter.clone();
        getter
            .borrow_mut()
            .retrieve_token(Box::new(move |token: &str| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                reauthorize_host_with_id_token(
                    &inner,
                    &session_reauth_token,
                    &session_id,
                    token_expire_time,
                    callback,
                    token,
                );
            }));
    }
}

/// `CloudSessionAuthzServiceClientFactory`.
pub struct CloudSessionAuthzServiceClientFactory {
    oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
    instance_identity_token_getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>>,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    task_queue: TaskQueue,
    version: String,
}

impl CloudSessionAuthzServiceClientFactory {
    /// The constructor. `task_queue` and `version` are the arguments that the
    /// C++ client creation takes from the current sequence and the build.
    pub fn new(
        oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        instance_identity_token_getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
        version: &str,
    ) -> Self {
        Self {
            oauth_token_getter,
            instance_identity_token_getter,
            url_loader_factory,
            task_queue,
            version: version.to_string(),
        }
    }
}

impl SessionAuthzServiceClientFactory for CloudSessionAuthzServiceClientFactory {
    /// `Create()`.
    fn create(&self) -> Box<dyn SessionAuthzServiceClient> {
        Box::new(CloudSessionAuthzServiceClient::new(
            self.oauth_token_getter.clone(),
            self.instance_identity_token_getter.clone(),
            self.url_loader_factory.clone(),
            self.task_queue.clone(),
            &self.version,
        ))
    }

    /// `method()`.
    fn method(&self) -> AuthenticationMethod {
        AuthenticationMethod::CloudSessionAuthzSpake2Curve25519
    }
}
