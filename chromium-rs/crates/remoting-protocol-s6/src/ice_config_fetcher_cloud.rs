// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/ice_config_fetcher_cloud.{h,cc}`.
//!
//! The fetcher gets an identity token, asks the cloud service for the ICE
//! configuration, and converts the response to an [`IceConfig`].
//!
//! The C++ `WeakPtrFactory` is a shared state here: the callbacks hold a `Weak`
//! to the state of the fetcher. A callback that is still pending when the
//! fetcher is dropped does not run, as it does not in the C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_proto::remoting::proto::google::internal::remoting::cloud::v1alpha::network_traversal_service::GenerateIceConfigResponse;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::instance_identity_token_getter::InstanceIdentityTokenGetter;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher;
use remoting_base_s5::cloud_service_client::{CloudServiceClient, GenerateIceConfigCallback};
use remoting_protocol_s1::ice_config::IceConfig;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::system_clock::SystemClock;

/// The callback that gets the ICE configuration, or `None` on error.
pub type OnIceConfigCallback = Box<dyn FnOnce(Option<IceConfig>)>;

/// The calls of the cloud service that the fetcher makes. The
/// [`CloudServiceClient`] implements it.
pub trait GenerateIceConfigService {
    /// `CloudServiceClient::GenerateIceConfig`. `callback` gets the response,
    /// which may come after this call returns.
    fn generate_ice_config(
        &mut self,
        instance_identity_token: &str,
        callback: GenerateIceConfigCallback,
    );
}

impl GenerateIceConfigService for CloudServiceClient {
    fn generate_ice_config(
        &mut self,
        instance_identity_token: &str,
        callback: GenerateIceConfigCallback,
    ) {
        CloudServiceClient::generate_ice_config(self, instance_identity_token, callback);
    }
}

/// The state that the callbacks of a request reach through a `Weak`.
struct Inner {
    service_client: Box<dyn GenerateIceConfigService>,
    /// Not owned: the caller keeps the token getter alive.
    instance_identity_token_getter: Weak<RefCell<dyn InstanceIdentityTokenGetter>>,
    clock: Rc<dyn Clock>,
}

/// `remoting::protocol::IceConfigFetcherCloud`.
pub struct IceConfigFetcherCloud {
    inner: Rc<RefCell<Inner>>,
}

impl IceConfigFetcherCloud {
    /// Creates a fetcher that uses the robot account of the cloud service, as
    /// `CloudServiceClient::CreateForChromotingRobotAccount` does. The C++
    /// constructor takes the current sequence; here the caller gives
    /// `task_queue` and the `version` that the requests carry.
    pub fn new(
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        oauth_token_getter: Option<Weak<RefCell<dyn OAuthTokenGetter>>>,
        task_queue: TaskQueue,
        version: &str,
        instance_identity_token_getter: Weak<RefCell<dyn InstanceIdentityTokenGetter>>,
    ) -> Self {
        let service_client = CloudServiceClient::create_for_chromoting_robot_account(
            oauth_token_getter,
            url_loader_factory,
            task_queue,
            version,
        );
        Self::new_with_service(
            service_client,
            instance_identity_token_getter,
            Rc::new(SystemClock),
        )
    }

    /// Creates a fetcher that sends its requests to `service_client` and reads
    /// `clock` for the expiration time of the configuration.
    pub fn new_with_service(
        service_client: Box<dyn GenerateIceConfigService>,
        instance_identity_token_getter: Weak<RefCell<dyn InstanceIdentityTokenGetter>>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                service_client,
                instance_identity_token_getter,
                clock,
            })),
        }
    }
}

impl IceConfigFetcher<IceConfig> for IceConfigFetcherCloud {
    /// `IceConfigFetcherCloud::GetIceConfig`. The C++ `CHECK(callback)` cannot
    /// fail here, since the callback is a required argument.
    fn get_ice_config(&mut self, callback: Box<dyn FnOnce(Option<IceConfig>)>) {
        let getter = self.inner.borrow().instance_identity_token_getter.upgrade();
        let Some(getter) = getter else {
            // Without the token getter the caller gets the error result.
            eprintln!("The instance identity token getter has been destroyed.");
            callback(None);
            return;
        };
        let weak_inner = Rc::downgrade(&self.inner);
        let on_token: Box<dyn FnOnce(&str)> = Box::new(move |token: &str| {
            if let Some(inner) = weak_inner.upgrade() {
                get_ice_config_with_id_token(&inner, callback, token);
            }
        });
        getter.borrow_mut().retrieve_token(on_token);
    }
}

/// `IceConfigFetcherCloud::GetIceConfigWithIdToken`.
fn get_ice_config_with_id_token(
    inner: &Rc<RefCell<Inner>>,
    callback: OnIceConfigCallback,
    instance_identity_token: &str,
) {
    // The clock is read now, so that the callback does not borrow `inner`: the
    // service may answer during the call below, while `inner` is borrowed.
    let clock = inner.borrow().clock.clone();
    let weak_inner = Rc::downgrade(inner);
    let on_ice_config_response: GenerateIceConfigCallback = Box::new(move |status, response| {
        // A response for a fetcher that has been dropped is not delivered.
        if weak_inner.strong_count() > 0 {
            on_response(callback, status, response, clock.as_ref());
        }
    });
    inner
        .borrow_mut()
        .service_client
        .generate_ice_config(instance_identity_token, on_ice_config_response);
}

/// `IceConfigFetcherCloud::OnResponse`.
fn on_response(
    callback: OnIceConfigCallback,
    status: &HttpStatus,
    response: Option<Box<GenerateIceConfigResponse>>,
    clock: &dyn Clock,
) {
    if !status.ok() {
        eprintln!(
            "GenerateIceConfig request failed.  Error code: {}, message: {}",
            status.error_code().0,
            status.error_message()
        );
        callback(None);
        return;
    }
    let Some(response) = response else {
        // The C++ reads the response without a check. An OK status without a
        // response is an error here.
        eprintln!("GenerateIceConfig request returned no response.");
        callback(None);
        return;
    };

    let mut ice_config = IceConfig::default();
    for server in &response.stun_servers {
        for url in &server.urls {
            ice_config.add_stun_server(url);
        }
    }

    // The lowest allowed bitrate of any TURN server is used, as there is no way
    // to know which server the P2P connection uses.
    let mut max_bitrate_kbps: Option<i64> = None;
    for server in &response.turn_servers {
        for url in &server.urls {
            ice_config.add_server(url, &server.username, &server.credential);
        }
        if server.has_max_rate_kbps() && server.max_rate_kbps() > 0 {
            let rate = server.max_rate_kbps();
            max_bitrate_kbps = Some(max_bitrate_kbps.map_or(rate, |current| current.min(rate)));
        }
    }
    if let Some(rate) = max_bitrate_kbps {
        match i32::try_from(rate) {
            Ok(rate) => ice_config.max_bitrate_kbps = rate,
            Err(_) => {
                // The C++ CheckedNumeric<int>::ValueOrDie() stops the process.
                // The request fails instead.
                eprintln!("The max bitrate of the TURN servers does not fit in an int.");
                callback(None);
                return;
            }
        }
    }

    let now = clock.now();
    ice_config.expiration_time =
        if ice_config.stun_servers.is_empty() && ice_config.turn_servers.is_empty() {
            now
        } else {
            let lifetime_duration = response.lifetime_duration();
            let lifetime = TimeDelta::from_secs(lifetime_duration.seconds)
                + TimeDelta::from_micros(i64::from(lifetime_duration.nanos) / 1000);
            now + lifetime
        };

    callback(Some(ice_config));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_proto::remoting::proto::google::internal::remoting::cloud::v1alpha::network_traversal_service::{
        StunServer, TurnServer,
    };
    use chromium_proto::remoting::proto::google::internal::remoting::cloud::v1alpha::duration::Duration;
    use std::cell::Cell;

    const K_LIFETIME_DURATION_SECONDS: i64 = 43200;

    /// An identity token getter that answers at once with a fixed token.
    struct FakeInstanceIdentityTokenGetter;

    impl InstanceIdentityTokenGetter for FakeInstanceIdentityTokenGetter {
        fn retrieve_token(&mut self, on_token: Box<dyn FnOnce(&str)>) {
            on_token("header.payload.signature");
        }
    }

    /// A cloud service that keeps the callback of the last request, so that the
    /// test can answer it. It records the token of each request.
    #[derive(Default)]
    struct FakeService {
        tokens: Rc<RefCell<Vec<String>>>,
        pending: Rc<RefCell<Option<GenerateIceConfigCallback>>>,
    }

    impl GenerateIceConfigService for FakeService {
        fn generate_ice_config(
            &mut self,
            instance_identity_token: &str,
            callback: GenerateIceConfigCallback,
        ) {
            self.tokens
                .borrow_mut()
                .push(instance_identity_token.to_string());
            *self.pending.borrow_mut() = Some(callback);
        }
    }

    struct Fixture {
        fetcher: IceConfigFetcherCloud,
        pending: Rc<RefCell<Option<GenerateIceConfigCallback>>>,
        tokens: Rc<RefCell<Vec<String>>>,
        clock: TestClock,
        _getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>>,
    }

    fn fixture() -> Fixture {
        let service = FakeService::default();
        let pending = service.pending.clone();
        let tokens = service.tokens.clone();
        let clock = TestClock::default();
        let getter: Rc<RefCell<dyn InstanceIdentityTokenGetter>> =
            Rc::new(RefCell::new(FakeInstanceIdentityTokenGetter));
        let fetcher = IceConfigFetcherCloud::new_with_service(
            Box::new(service),
            Rc::downgrade(&getter),
            Rc::new(clock.clone()),
        );
        Fixture {
            fetcher,
            pending,
            tokens,
            clock,
            _getter: getter,
        }
    }

    /// Sends a request and returns the slot that gets its result.
    fn send_request(fixture: &mut Fixture) -> Rc<RefCell<Option<Option<IceConfig>>>> {
        let result = Rc::new(RefCell::new(None));
        let slot = result.clone();
        fixture.fetcher.get_ice_config(Box::new(move |config| {
            *slot.borrow_mut() = Some(config);
        }));
        assert_eq!(
            fixture.tokens.borrow().as_slice(),
            &["header.payload.signature".to_string()],
            "the request must carry the identity token"
        );
        result
    }

    /// Answers the pending request with `response`.
    fn respond(fixture: &Fixture, response: GenerateIceConfigResponse) {
        let callback = fixture
            .pending
            .borrow_mut()
            .take()
            .expect("a request must be pending");
        callback(HttpStatus::ok_instance(), Some(Box::new(response)));
    }

    fn lifetime_response() -> GenerateIceConfigResponse {
        GenerateIceConfigResponse {
            lifetime_duration: Some(Duration {
                seconds: K_LIFETIME_DURATION_SECONDS,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn turn_server(urls: &[&str], rate: Option<i64>) -> TurnServer {
        TurnServer {
            urls: urls.iter().map(|u| u.to_string()).collect(),
            username: "123".to_string(),
            credential: "abc".to_string(),
            max_rate_kbps: rate,
            ..Default::default()
        }
    }

    #[test]
    fn stun_only_response() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let now = f.clock.now();
        let mut response = lifetime_response();
        response.stun_servers.push(StunServer {
            urls: vec!["stun:stun_server.com:18344".to_string()],
            ..Default::default()
        });
        respond(&f, response);

        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(config.turn_servers.len(), 0);
        assert_eq!(config.stun_servers.len(), 1);
        assert_eq!(config.max_bitrate_kbps, 0);
        assert!(config.expiration_time >= now + TimeDelta::from_secs(K_LIFETIME_DURATION_SECONDS));
    }

    #[test]
    fn turn_only_response() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let now = f.clock.now();
        let mut response = lifetime_response();
        response.turn_servers.push(turn_server(
            &["turn:the_server.com", "turn:the_server_1.com"],
            None,
        ));
        response.turn_servers.push(turn_server(
            &["turns:the_server.com", "turns:the_server_1.com"],
            Some(42),
        ));
        response
            .turn_servers
            .push(turn_server(&["turn:my_server.com"], None));
        respond(&f, response);

        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(config.turn_servers.len(), 5);
        assert_eq!(config.stun_servers.len(), 0);
        assert_eq!(config.max_bitrate_kbps, 42);
        assert!(config.expiration_time >= now + TimeDelta::from_secs(K_LIFETIME_DURATION_SECONDS));
    }

    #[test]
    fn max_bitrate_test() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let mut response = lifetime_response();
        response
            .turn_servers
            .push(turn_server(&["turn:the_server.com"], Some(10)));
        // The lowest value should be chosen.
        response
            .turn_servers
            .push(turn_server(&["turns:the_server.com"], Some(5)));
        response
            .turn_servers
            .push(turn_server(&["turn:my_server.com"], Some(7)));
        respond(&f, response);

        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(config.max_bitrate_kbps, 5);
    }

    #[test]
    fn stun_and_turn_servers_in_response() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let now = f.clock.now();
        let mut response = lifetime_response();
        response
            .turn_servers
            .push(turn_server(&["turns:the_server.com"], None));
        response.stun_servers.push(StunServer {
            urls: vec!["stun:stun_server.com:18344".to_string()],
            ..Default::default()
        });
        respond(&f, response);

        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(config.turn_servers.len(), 1);
        assert_eq!(config.stun_servers.len(), 1);
        assert!(config.expiration_time >= now + TimeDelta::from_secs(K_LIFETIME_DURATION_SECONDS));
    }

    #[test]
    fn empty_response() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let now = f.clock.now();
        respond(&f, lifetime_response());

        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(config.turn_servers.len(), 0);
        assert_eq!(config.stun_servers.len(), 0);
        assert!(config.expiration_time < now + TimeDelta::from_secs(K_LIFETIME_DURATION_SECONDS));
    }

    #[test]
    fn failed_request() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let callback = f.pending.borrow_mut().take().expect("pending request");
        callback(
            &HttpStatus::new(
                remoting_base_s1::http_status::Code::INVALID_ARGUMENT,
                String::new(),
            ),
            None,
        );
        assert_eq!(result.borrow().clone(), Some(None));
    }

    #[test]
    fn callback_does_not_run_after_fetcher_is_dropped() {
        let mut f = fixture();
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        f.fetcher.get_ice_config(Box::new(move |_| flag.set(true)));
        let callback = f.pending.borrow_mut().take().expect("pending request");
        let Fixture { fetcher, .. } = f;
        drop(fetcher);
        callback(
            HttpStatus::ok_instance(),
            Some(Box::new(lifetime_response())),
        );
        assert!(!ran.get());
    }

    #[test]
    fn lifetime_with_nanoseconds_is_added() {
        let mut f = fixture();
        let result = send_request(&mut f);
        let now = f.clock.now();
        let mut response = GenerateIceConfigResponse {
            lifetime_duration: Some(Duration {
                seconds: 2,
                nanos: 500_000_000,
                ..Default::default()
            }),
            ..Default::default()
        };
        response.stun_servers.push(StunServer {
            urls: vec!["stun:stun_server.com:18344".to_string()],
            ..Default::default()
        });
        respond(&f, response);
        let config = result.borrow().clone().flatten().expect("a config");
        assert_eq!(
            config.expiration_time,
            now + TimeDelta::from_micros(2_500_000)
        );
    }
}
