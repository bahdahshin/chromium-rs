// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_registration_manager.{h,cc}`, without the
//! HTTP client.
//!
//! [`FtlRegistrationManager`] signs the host in to the FTL service with a
//! `SignInGaia` request, and refreshes the auth token before it expires. The
//! C++ sends the request through a `RegistrationClient`. That is the interface
//! the C++ declares, and it is ported here as a trait. The C++
//! `RegistrationClientImpl`, which sends the request with a `ProtobufHttpClient`
//! and a `SharedURLLoaderFactory`, is not ported: see `lib.rs`.
//!
//! The C++ uses two `OneShotTimer`s and a `net::BackoffEntry`. The timers are
//! delayed tasks on the task queue that the caller passes in, and the backoff
//! entry reads the clock that the caller passes in.
//!
//! The C++ callbacks use `base::Unretained(this)`. Here the state is in an
//! `Rc<RefCell<Inner>>`, and the callbacks hold a `Weak` to it. A callback that
//! runs after the manager is dropped does nothing.
//!
//! The registration ID and the auth token are `bytes` in the protobuf, so they
//! are kept as `Vec<u8>`, and [`FtlRegistrationManager::registration_id_bytes`]
//! and [`FtlRegistrationManager::ftl_auth_token_bytes`] return them exactly. The
//! `RegistrationManager` trait returns `String`, so its getters convert the
//! bytes with `String::from_utf8_lossy`. The trait is in another crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta};
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
    ChromotingCapability_Feature, FtlCapability_Feature, RegisterData, SignInGaiaMode_Value,
    SignInGaiaRequest, SignInGaiaResponse,
};
use net_base_s3::backoff_entry::BackoffEntry;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;
use remoting_base_s4::protobuf_http_client::ProtobufHttpClient;
use remoting_host_s11::signaling::ftl_services_context::{
    create_request_header, get_backoff_policy, get_chromoting_app_identifier, get_server_endpoint,
    BuildInfo,
};
use remoting_host_s12::registration_manager::{DoneCallback, RegistrationManager};
use remoting_host_s3::signaling::ftl_device_id_provider::FtlDeviceIdProvider;
use remoting_host_s9::base::protobuf_http_request::ProtobufHttpRequest;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `kRefreshBufferTime`: the auth token is refreshed this long before it
/// expires.
const REFRESH_BUFFER_TIME: TimeDelta = TimeDelta::from_hours(1);

/// `kChromotingCapabilities`.
const CHROMOTING_CAPABILITIES: [i32; 1] =
    [ChromotingCapability_Feature::SERIALIZED_XMPP_SIGNALING.0];

/// `kFtlCapabilities`.
const FTL_CAPABILITIES: [i32; 2] = [
    FtlCapability_Feature::RECEIVE_CALLS_FROM_GAIA.0,
    FtlCapability_Feature::GAIA_REACHABLE.0,
];

/// `SignInGaiaResponseCallback`. A response of `None` is what the C++ passes
/// as a null `unique_ptr`.
pub type SignInGaiaResponseCallback = Box<dyn FnOnce(&HttpStatus, Option<Box<SignInGaiaResponse>>)>;

/// `FtlRegistrationManager::RegistrationClient`: sends the `SignInGaia` request
/// and cancels the pending ones.
pub trait RegistrationClient {
    /// Sends `request`. `on_done` runs with the status and the response.
    fn sign_in_gaia(&mut self, request: &SignInGaiaRequest, on_done: SignInGaiaResponseCallback);

    /// Cancels the pending requests. Their callbacks are not run.
    fn cancel_pending_requests(&mut self);
}

/// `kSignInGaiaPath`.
const SIGN_IN_GAIA_PATH: &str = "/v1/registration:signingaia";

/// `kTrafficAnnotation` of `ftl_registration_manager`.
fn sign_in_gaia_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(StringLiteralToHash::new("ftl_registration_manager"), "")
}

/// `FtlRegistrationManager::RegistrationClientImpl`: sends the requests with a
/// `ProtobufHttpClient` to the server endpoint.
struct RegistrationClientImpl {
    http_client: ProtobufHttpClient,
}

impl RegistrationClientImpl {
    /// Makes the client. `token_getter` must outlive it.
    fn new(
        token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            http_client: ProtobufHttpClient::new(
                &get_server_endpoint(),
                Some(token_getter),
                Some(url_loader_factory),
                task_queue,
            ),
        }
    }
}

impl RegistrationClient for RegistrationClientImpl {
    fn sign_in_gaia(&mut self, request: &SignInGaiaRequest, on_done: SignInGaiaResponseCallback) {
        let mut config = ProtobufHttpRequestConfig::new(sign_in_gaia_traffic_annotation());
        config.path = SIGN_IN_GAIA_PATH.to_string();
        config.request_message = Some(Box::new(request.clone()));
        // Debug builds default to sandbox endpoints which require client
        // certificate authentication (mTLS) at the edge.
        config.provide_certificate = cfg!(debug_assertions);
        let mut http_request = ProtobufHttpRequest::new(Box::new(config));
        http_request.set_response_callback::<SignInGaiaResponse>(on_done);
        self.http_client
            .execute_request(Rc::new(RefCell::new(http_request)));
    }

    fn cancel_pending_requests(&mut self) {
        self.http_client.cancel_pending_requests();
    }
}

/// The state of the manager, which the callbacks share.
struct Inner {
    /// `registration_client_`. It is shared so that the call into the client
    /// is made without a borrow of this state, since the client may call back
    /// synchronously.
    registration_client: Rc<RefCell<dyn RegistrationClient>>,
    device_id_provider: Box<dyn FtlDeviceIdProvider>,
    build_info: BuildInfo,
    queue: TaskQueue,
    /// `sign_in_backoff_timer_`.
    sign_in_backoff_timer: Option<TaskId>,
    /// `sign_in_refresh_timer_`.
    sign_in_refresh_timer: Option<TaskId>,
    /// `registration_id_`.
    registration_id: Vec<u8>,
    /// `ftl_auth_token_`.
    ftl_auth_token: Vec<u8>,
    /// `sign_in_backoff_`.
    sign_in_backoff: BackoffEntry<'static>,
}

/// `FtlRegistrationManager`.
pub struct FtlRegistrationManager {
    inner: Rc<RefCell<Inner>>,
}

impl FtlRegistrationManager {
    /// The constructor, with the `RegistrationClient` that the caller made. The
    /// C++ constructor with a token getter is [`Self::with_token_getter`].
    pub fn new(
        registration_client: Rc<RefCell<dyn RegistrationClient>>,
        device_id_provider: Box<dyn FtlDeviceIdProvider>,
        build_info: BuildInfo,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                registration_client,
                device_id_provider,
                build_info,
                queue,
                sign_in_backoff_timer: None,
                sign_in_refresh_timer: None,
                registration_id: Vec::new(),
                ftl_auth_token: Vec::new(),
                sign_in_backoff: BackoffEntry::with_shared_clock(get_backoff_policy(), clock),
            })),
        }
    }

    /// The C++ constructor that makes a `RegistrationClientImpl` from a token
    /// getter and a URL loader factory. The token getter must outlive the
    /// manager.
    pub fn with_token_getter(
        token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        device_id_provider: Box<dyn FtlDeviceIdProvider>,
        build_info: BuildInfo,
        queue: TaskQueue,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let registration_client: Rc<RefCell<dyn RegistrationClient>> = Rc::new(RefCell::new(
            RegistrationClientImpl::new(token_getter, url_loader_factory, queue.clone()),
        ));
        Self::new(
            registration_client,
            device_id_provider,
            build_info,
            queue,
            clock,
        )
    }

    /// The time until the next sign-in is allowed, for the tests. It is the
    /// `sign_in_backoff_` of the C++ test fixture.
    pub fn backoff_time_until_release(&self) -> TimeDelta {
        self.inner.borrow().sign_in_backoff.get_time_until_release()
    }

    /// `sign_in_backoff_.failure_count()`, for the tests.
    pub fn backoff_failure_count(&self) -> i32 {
        self.inner.borrow().sign_in_backoff.failure_count()
    }

    /// `GetRegistrationId()` as the exact bytes that the server sent. The
    /// `RegistrationManager` getter converts them to text.
    pub fn registration_id_bytes(&self) -> Vec<u8> {
        self.inner.borrow().registration_id.clone()
    }

    /// `GetFtlAuthToken()` as the exact bytes that the server sent. The
    /// `RegistrationManager` getter converts them to text.
    pub fn ftl_auth_token_bytes(&self) -> Vec<u8> {
        self.inner.borrow().ftl_auth_token.clone()
    }
}

/// Starts `slot` as a delayed task, and cancels the task that it replaces.
fn start_timer(
    queue: &TaskQueue,
    slot: &mut Option<TaskId>,
    delay: TimeDelta,
    task: impl FnOnce() + 'static,
) {
    let id = queue.post_delayed(delay, task);
    if let Some(previous) = slot.replace(id) {
        queue.cancel(previous);
    }
}

/// `OneShotTimer::Stop()`: cancels the task, if it is running.
fn stop_timer(queue: &TaskQueue, slot: &mut Option<TaskId>) {
    if let Some(id) = slot.take() {
        queue.cancel(id);
    }
}

/// `SignInGaia(on_done)`: starts the sign-in after the backoff delay.
fn sign_in_gaia(this: &Rc<RefCell<Inner>>, on_done: DoneCallback) {
    let mut inner = this.borrow_mut();
    let delay = inner.sign_in_backoff.get_time_until_release();
    let queue = inner.queue.clone();
    let weak = Rc::downgrade(this);
    start_timer(&queue, &mut inner.sign_in_backoff_timer, delay, move || {
        if let Some(this) = weak.upgrade() {
            do_sign_in_gaia(&this, on_done);
        }
    });
}

/// `DoSignInGaia(on_done)`: builds the request and sends it.
fn do_sign_in_gaia(this: &Rc<RefCell<Inner>>, on_done: DoneCallback) {
    let (request, client) = {
        let mut inner = this.borrow_mut();
        let mut register_data = RegisterData {
            device_id: Some(inner.device_id_provider.get_device_id()),
            ..Default::default()
        };
        register_data
            .caps
            .extend(CHROMOTING_CAPABILITIES.iter().copied());
        register_data.caps.extend(FTL_CAPABILITIES.iter().copied());
        let request = SignInGaiaRequest {
            header: Some(create_request_header(&[], &inner.build_info)),
            register_data: Some(register_data),
            mode: SignInGaiaMode_Value::DEFAULT_CREATE_ACCOUNT,
            app: get_chromoting_app_identifier(),
            ..Default::default()
        };
        (request, Rc::clone(&inner.registration_client))
    };
    let weak = Rc::downgrade(this);
    let callback: SignInGaiaResponseCallback = Box::new(move |status, response| {
        if let Some(this) = weak.upgrade() {
            on_sign_in_gaia_response(&this, on_done, status, response);
        }
    });
    client.borrow_mut().sign_in_gaia(&request, callback);
}

/// `OnSignInGaiaResponse()`.
fn on_sign_in_gaia_response(
    this: &Rc<RefCell<Inner>>,
    on_done: DoneCallback,
    status: &HttpStatus,
    response: Option<Box<SignInGaiaResponse>>,
) {
    this.borrow_mut().registration_id.clear();
    if !status.ok() {
        // The C++ logs the error code and message here.
        this.borrow_mut().sign_in_backoff.inform_of_request(false);
        on_done(status);
        return;
    }
    this.borrow_mut().sign_in_backoff.reset();
    // A missing response is read as an empty one. That ends with the status for
    // an empty registration ID, so no sign-in succeeds with it.
    let response = response.unwrap_or_default();
    this.borrow_mut().registration_id = response.registration_id.clone();
    if response.registration_id.is_empty() {
        on_done(&HttpStatus::new(
            Code::UNKNOWN,
            "registration_id is empty.".to_string(),
        ));
        return;
    }

    // Caching the auth token is not done here, as in the C++ it is only planned.
    let auth_token = response.auth_token.unwrap_or_default();
    this.borrow_mut().ftl_auth_token = auth_token.payload.clone();

    let mut refresh_delay = TimeDelta::from_micros(auth_token.expires_in);
    if refresh_delay > REFRESH_BUFFER_TIME {
        refresh_delay -= REFRESH_BUFFER_TIME;
    }
    // Otherwise the C++ logs that the refresh time is too short, and the buffer
    // time is not applied.

    let mut inner = this.borrow_mut();
    let queue = inner.queue.clone();
    let weak = Rc::downgrade(this);
    start_timer(
        &queue,
        &mut inner.sign_in_refresh_timer,
        refresh_delay,
        move || {
            if let Some(this) = weak.upgrade() {
                sign_in_gaia(&this, Box::new(|_| {}));
            }
        },
    );
    drop(inner);
    on_done(status);
}

impl RegistrationManager for FtlRegistrationManager {
    /// `SignInGaia()`.
    fn sign_in_gaia(&mut self, on_done: DoneCallback) {
        sign_in_gaia(&self.inner, on_done);
    }

    /// `SignOut()`.
    fn sign_out(&mut self) {
        if !self.is_signed_in() {
            return;
        }
        let client = Rc::clone(&self.inner.borrow().registration_client);
        // The client is already borrowed when a synchronous response runs
        // sign_out() from its own sign_in_gaia(). No request is left to cancel
        // then, so the cancel is skipped rather than panicking.
        if let Ok(mut client) = client.try_borrow_mut() {
            client.cancel_pending_requests();
        }
        let mut inner = self.inner.borrow_mut();
        let queue = inner.queue.clone();
        stop_timer(&queue, &mut inner.sign_in_refresh_timer);
        inner.registration_id.clear();
        inner.ftl_auth_token.clear();
    }

    /// `IsSignedIn()`.
    fn is_signed_in(&self) -> bool {
        !self.inner.borrow().ftl_auth_token.is_empty()
    }

    /// `GetRegistrationId()`.
    fn get_registration_id(&self) -> String {
        String::from_utf8_lossy(&self.inner.borrow().registration_id).into_owned()
    }

    /// `GetFtlAuthToken()`.
    fn get_ftl_auth_token(&self) -> String {
        String::from_utf8_lossy(&self.inner.borrow().ftl_auth_token).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use chromium_base::token::SystemRandom;
    use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{
        AuthToken, SignInGaiaRequest, SignInGaiaResponse,
    };
    use remoting_base_s1::http_status::{Code, HttpStatus};
    use remoting_host_s12::registration_manager::RegistrationManager;
    use remoting_host_s3::signaling::ftl_client_uuid_device_id_provider::FtlClientUuidDeviceIdProvider;

    use super::{FtlRegistrationManager, RegistrationClient, SignInGaiaResponseCallback};
    use remoting_host_s11::signaling::ftl_services_context::BuildInfo;
    use remoting_host_s12::registration_manager::DoneCallback;

    const AUTH_TOKEN: &[u8] = b"auth_token";
    /// One day, in microseconds.
    const AUTH_TOKEN_EXPIRES_IN_MICROSECONDS: i64 = 86_400_000_000;

    /// One step of the mock: it receives the request and runs the callback.
    type Responder = Box<dyn FnMut(&SignInGaiaRequest, SignInGaiaResponseCallback)>;

    /// `MockRegistrationClient`: each `sign_in_gaia` call takes the next
    /// responder.
    #[derive(Default)]
    struct MockRegistrationClient {
        responders: VecDeque<Responder>,
        cancel_count: usize,
    }

    impl RegistrationClient for MockRegistrationClient {
        fn sign_in_gaia(
            &mut self,
            request: &SignInGaiaRequest,
            on_done: SignInGaiaResponseCallback,
        ) {
            let mut responder = self
                .responders
                .pop_front()
                .expect("an unexpected SignInGaia call");
            responder(request, on_done);
        }

        fn cancel_pending_requests(&mut self) {
            self.cancel_count += 1;
        }
    }

    /// Whether `id` is a UUID in the canonical form, in either case.
    fn is_uuid(id: &str) -> bool {
        let bytes = id.as_bytes();
        bytes.len() == 36
            && bytes.iter().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    *byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
    }

    /// `VerifySignInGaiaRequest()`.
    fn verify_sign_in_gaia_request(request: &SignInGaiaRequest) {
        assert_eq!(
            request.mode,
            chromium_proto::remoting::proto::ftl::v1::ftl_messages::SignInGaiaMode_Value::DEFAULT_CREATE_ACCOUNT
        );
        let register_data = request
            .register_data
            .as_ref()
            .expect("register data is set");
        let device_id = register_data.device_id.as_ref().expect("device ID is set");
        assert!(
            is_uuid(&device_id.id),
            "the device ID is a UUID: {}",
            device_id.id
        );
        assert!(!register_data.caps.is_empty());
    }

    /// `RespondOkToSignInGaia()`: a responder that answers with `registration_id`.
    fn respond_ok_to_sign_in_gaia(registration_id: &'static str) -> Responder {
        respond_ok_with(registration_id, AUTH_TOKEN_EXPIRES_IN_MICROSECONDS)
    }

    /// A responder that answers OK with `registration_id` and an auth token
    /// that expires after `expires_in` microseconds.
    fn respond_ok_with(registration_id: &'static str, expires_in: i64) -> Responder {
        Box::new(move |request, on_done| {
            verify_sign_in_gaia_request(request);
            let response = SignInGaiaResponse {
                registration_id: registration_id.as_bytes().to_vec(),
                auth_token: Some(AuthToken {
                    payload: AUTH_TOKEN.to_vec(),
                    expires_in,
                    ..Default::default()
                }),
                ..Default::default()
            };
            on_done(HttpStatus::ok_instance(), Some(Box::new(response)));
        })
    }

    /// The statuses that the done callback of the tests received.
    type Statuses = Rc<RefCell<Vec<HttpStatus>>>;

    fn recording_done(statuses: &Statuses) -> DoneCallback {
        let statuses = Rc::clone(statuses);
        Box::new(move |status| statuses.borrow_mut().push(status.clone()))
    }

    /// `FtlRegistrationManagerTest`.
    struct Fixture {
        queue: TaskQueue,
        clock: TestClock,
        client: Rc<RefCell<MockRegistrationClient>>,
        manager: FtlRegistrationManager,
        done: Statuses,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let clock = TestClock::default();
            let client = Rc::new(RefCell::new(MockRegistrationClient::default()));
            let manager = FtlRegistrationManager::new(
                client.clone(),
                Box::new(FtlClientUuidDeviceIdProvider::new(&SystemRandom)),
                BuildInfo {
                    version_major: 1,
                    version_build: 0,
                    version_patch: 0,
                    platform_type: Default::default(),
                },
                queue.clone(),
                Rc::new(clock.clone()) as Rc<dyn Clock>,
            );
            Self {
                queue,
                clock,
                client,
                manager,
                done: Statuses::default(),
            }
        }

        /// `task_environment_.FastForwardBy()`: moves the backoff clock and the
        /// task queue together.
        fn fast_forward_by(&self, delta: TimeDelta) {
            self.clock.advance(delta);
            self.queue.fast_forward_by(delta);
        }

        fn sign_in(&mut self) {
            self.manager.sign_in_gaia(recording_done(&self.done));
        }

        fn last_status_code(&self) -> Option<Code> {
            self.done.borrow().last().map(|status| status.error_code())
        }
    }

    #[test]
    fn sign_in_gaia_and_autorefresh() {
        let mut fixture = Fixture::new();
        assert!(!fixture.manager.is_signed_in());
        assert!(fixture.manager.get_registration_id().is_empty());
        assert!(fixture.manager.get_ftl_auth_token().is_empty());

        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(respond_ok_to_sign_in_gaia("registration_id_1"));
        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(respond_ok_to_sign_in_gaia("registration_id_2"));
        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.done.borrow().len(), 1);
        assert!(fixture.done.borrow()[0].ok());

        assert!(fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id_1");
        assert_eq!(fixture.manager.get_ftl_auth_token(), "auth_token");

        fixture.fast_forward_by(TimeDelta::from_micros(AUTH_TOKEN_EXPIRES_IN_MICROSECONDS));
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id_2");
    }

    #[test]
    fn failed_to_sign_in_backoff() {
        let mut fixture = Fixture::new();
        assert_eq!(fixture.manager.backoff_failure_count(), 0);

        {
            let mut client = fixture.client.borrow_mut();
            client.responders.push_back(Box::new(|request, on_done| {
                verify_sign_in_gaia_request(request);
                on_done(
                    &HttpStatus::new(Code::UNAVAILABLE, "unavailable".to_string()),
                    None,
                );
            }));
            client.responders.push_back(Box::new(|request, on_done| {
                verify_sign_in_gaia_request(request);
                on_done(
                    &HttpStatus::new(Code::UNAUTHENTICATED, "unauthenticated".to_string()),
                    None,
                );
            }));
            client
                .responders
                .push_back(respond_ok_to_sign_in_gaia("registration_id"));
        }

        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.last_status_code(), Some(Code::UNAVAILABLE));
        assert!(!fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.backoff_failure_count(), 1);

        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.last_status_code(), Some(Code::UNAUTHENTICATED));
        assert!(!fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.backoff_failure_count(), 2);

        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert!(fixture.done.borrow().last().expect("a status").ok());
        assert!(fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id");
        assert_eq!(fixture.manager.backoff_failure_count(), 0);
    }

    #[test]
    fn sign_out() {
        let mut fixture = Fixture::new();
        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(respond_ok_to_sign_in_gaia("registration_id"));
        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert!(fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id");
        assert_eq!(fixture.manager.get_ftl_auth_token(), "auth_token");

        fixture.manager.sign_out();
        assert_eq!(fixture.client.borrow().cancel_count, 1);
        assert!(!fixture.manager.is_signed_in());
        assert!(fixture.manager.get_registration_id().is_empty());
        assert!(fixture.manager.get_ftl_auth_token().is_empty());

        // No refresh remains after sign-out.
        fixture.fast_forward_by(TimeDelta::from_days(365));
        assert!(!fixture.manager.is_signed_in());
    }

    #[test]
    fn sign_out_from_done_callback_of_synchronous_response() {
        let mut fixture = Fixture::new();
        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(respond_ok_to_sign_in_gaia("registration_id"));
        // The done callback signs out while the client is still inside its
        // sign_in_gaia() call, which is borrowed. This must not panic.
        let inner = Rc::clone(&fixture.manager.inner);
        fixture.manager.sign_in_gaia(Box::new(move |status| {
            assert!(status.ok());
            let mut manager = FtlRegistrationManager {
                inner: Rc::clone(&inner),
            };
            manager.sign_out();
        }));
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert!(!fixture.manager.is_signed_in());
        assert!(fixture.manager.get_registration_id().is_empty());
        assert!(fixture.manager.get_ftl_auth_token().is_empty());
    }

    #[test]
    fn sign_in_gaia_empty_registration_id() {
        let mut fixture = Fixture::new();
        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(Box::new(|_request, on_done| {
                let response = SignInGaiaResponse {
                    registration_id: Vec::new(),
                    auth_token: Some(AuthToken {
                        payload: AUTH_TOKEN.to_vec(),
                        expires_in: AUTH_TOKEN_EXPIRES_IN_MICROSECONDS,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                on_done(HttpStatus::ok_instance(), Some(Box::new(response)));
            }));
        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.last_status_code(), Some(Code::UNKNOWN));
        assert!(!fixture.manager.is_signed_in());
    }

    #[test]
    fn sign_in_gaia_short_refresh_time() {
        let mut fixture = Fixture::new();
        {
            let mut client = fixture.client.borrow_mut();
            // Shorter than the refresh buffer time of one hour.
            client
                .responders
                .push_back(respond_ok_with("registration_id", 1_800_000_000));
            client
                .responders
                .push_back(respond_ok_to_sign_in_gaia("registration_id_2"));
        }
        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert!(fixture.manager.is_signed_in());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id");

        // The refresh is due in 30 minutes.
        fixture.fast_forward_by(TimeDelta::from_minutes(30));
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert_eq!(fixture.manager.get_registration_id(), "registration_id_2");
    }

    #[test]
    fn non_utf8_registration_id_and_token_kept_as_bytes() {
        let mut fixture = Fixture::new();
        fixture
            .client
            .borrow_mut()
            .responders
            .push_back(Box::new(|_request, on_done| {
                let response = SignInGaiaResponse {
                    registration_id: vec![0xff, 0x00, b'i', b'd'],
                    auth_token: Some(AuthToken {
                        payload: vec![0x80, 0xfe, b't'],
                        expires_in: AUTH_TOKEN_EXPIRES_IN_MICROSECONDS,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                on_done(HttpStatus::ok_instance(), Some(Box::new(response)));
            }));
        fixture.sign_in();
        fixture.fast_forward_by(fixture.manager.backoff_time_until_release());
        assert!(fixture.manager.is_signed_in());
        assert_eq!(
            fixture.manager.registration_id_bytes(),
            vec![0xff, 0x00, b'i', b'd']
        );
        assert_eq!(
            fixture.manager.ftl_auth_token_bytes(),
            vec![0x80, 0xfe, b't']
        );
    }
}
