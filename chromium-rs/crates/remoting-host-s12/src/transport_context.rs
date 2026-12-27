// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/transport_context.{h,cc}`.
//!
//! Differences from the C++:
//! - `TransportContext` is used through an `Rc`, as the port allocator factory
//!   takes an `Rc<TransportContext>`. Its mutable state is in `Cell` and
//!   `RefCell` fields.
//! - The socket factory is a type parameter `F`, and the port allocator type is
//!   a parameter `A`. The webrtc classes behind them are not ported.
//! - The C++ reads `base::Time::Now()`. Here the time comes from a `Clock`,
//!   because chromium-base has no global clock.
//! - The C++ `HOST_LOG` and `LOG` calls are not emitted. `format_ice_config`
//!   gives the text that `PrintIceConfig` logs.
//! - `TransportContext::ForTests` is not ported: it needs the webrtc thread
//!   wrapper and the Chromium port allocator factory, which are in no crate.

use std::cell::{Cell, RefCell, RefMut};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use remoting_base_s2::protocol::ice_config_fetcher::IceConfigFetcher;
use remoting_base_s2::protocol::transport::TransportRole;
use remoting_protocol_s1::ice_config::IceConfig;
use remoting_protocol_s1::port_allocator_factory::PortAllocatorFactory;
use remoting_protocol_s2::sdp_message::SdpVideoFormat;

/// Called with the ICE config once it is available (`OnIceConfigCallback`).
pub type OnIceConfigCallback = Box<dyn FnOnce(&IceConfig)>;

/// Use a cooldown period to prevent multiple service requests in case of a bug.
fn ice_config_request_cooldown() -> TimeDelta {
    TimeDelta::from_minutes(2)
}

/// Formats the ICE config as `PrintIceConfig` logs it.
///
/// The C++ prints the time of expiration with `base::Time`'s stream operator.
/// This prints the debug form of the time instead.
pub fn format_ice_config(ice_config: &IceConfig) -> String {
    let mut ss = String::new();
    ss.push_str("\nIceConfig: {\n");
    ss.push_str("  stun: [\n");
    for stun_server in &ice_config.stun_servers {
        ss.push_str(&format!("    {}:{},\n", stun_server.host, stun_server.port));
    }
    ss.push_str("  ]\n");
    ss.push_str("  turn: [\n");
    for turn_server in &ice_config.turn_servers {
        ss.push_str("    {\n");
        ss.push_str(&format!("      username: {}\n", turn_server.username));
        ss.push_str(&format!("      password: {}\n", turn_server.password));
        // The C++ prints each of `ports`. A RelayServerConfig here has one
        // host and port.
        ss.push_str(&format!(
            "      port: {}:{}\n",
            turn_server.host, turn_server.port
        ));
        ss.push_str("    },\n");
    }
    ss.push_str("  ]\n");
    ss.push_str(&format!(
        "  expiration time: {:?}\n",
        ice_config.expiration_time
    ));
    ss.push_str(&format!(
        "  max_bitrate_kbps: {}\n",
        ice_config.max_bitrate_kbps
    ));
    ss.push('}');
    ss
}

/// Stores the parameters required for P2P transport initialization, and fetches
/// the STUN and TURN configuration.
pub struct TransportContext<F, A> {
    port_allocator_factory:
        RefCell<Box<dyn PortAllocatorFactory<TransportContext<F, A>, Allocator = A>>>,
    socket_factory: F,
    role: TransportRole,
    preferred_video_format: RefCell<Option<SdpVideoFormat>>,
    ice_config: RefCell<IceConfig>,
    last_request_completion_time: Cell<Time>,
    ice_config_request_in_flight: Cell<bool>,
    ice_config_fetcher: RefCell<Option<Box<dyn IceConfigFetcher<IceConfig>>>>,
    // Called once the in-flight request completes.
    pending_ice_config_callbacks: RefCell<VecDeque<OnIceConfigCallback>>,
    clock: Rc<dyn Clock>,
}

impl<F: 'static, A: 'static> TransportContext<F, A> {
    /// Creates a transport context. The C++ DCHECKs the socket factory, which
    /// the type makes non-null here.
    pub fn new(
        port_allocator_factory: Box<dyn PortAllocatorFactory<Self, Allocator = A>>,
        socket_factory: F,
        ice_config_fetcher: Option<Box<dyn IceConfigFetcher<IceConfig>>>,
        role: TransportRole,
        clock: Rc<dyn Clock>,
    ) -> Rc<Self> {
        Rc::new(Self {
            port_allocator_factory: RefCell::new(port_allocator_factory),
            socket_factory,
            role,
            preferred_video_format: RefCell::new(None),
            ice_config: RefCell::new(IceConfig::default()),
            last_request_completion_time: Cell::new(Time::default()),
            ice_config_request_in_flight: Cell::new(false),
            ice_config_fetcher: RefCell::new(ice_config_fetcher),
            pending_ice_config_callbacks: RefCell::new(VecDeque::new()),
            clock,
        })
    }

    /// Requests fresh STUN and TURN information, and calls `callback` with the
    /// configuration once it is known.
    pub fn get_ice_config(self: &Rc<Self>, callback: OnIceConfigCallback) {
        self.ensure_fresh_ice_config();

        // If there is a pending request, delay the callback until the request is
        // finished.
        if self.ice_config_request_in_flight.get() {
            self.pending_ice_config_callbacks
                .borrow_mut()
                .push_back(callback);
        } else {
            let ice_config = self.ice_config.borrow().clone();
            callback(&ice_config);
        }
    }

    /// The port allocator factory of this context.
    pub fn port_allocator_factory(
        &self,
    ) -> RefMut<'_, Box<dyn PortAllocatorFactory<TransportContext<F, A>, Allocator = A>>> {
        self.port_allocator_factory.borrow_mut()
    }

    /// The socket factory of this context.
    pub fn socket_factory(&self) -> &F {
        &self.socket_factory
    }

    /// The role of this transport.
    pub fn role(&self) -> TransportRole {
        self.role
    }

    /// The video format that the client prefers, if one is set. The default
    /// video codec (VP8) is used otherwise.
    pub fn preferred_video_format(&self) -> Option<SdpVideoFormat> {
        self.preferred_video_format.borrow().clone()
    }

    /// Modifies the SDP messages sent from the client to prefer a specific video
    /// format. Only a client may set it.
    ///
    /// # Panics
    ///
    /// Panics if the role is not the client, as the C++ CHECK does.
    pub fn set_preferred_video_format(&self, format: SdpVideoFormat) {
        assert!(
            self.role == TransportRole::Client,
            "Preferred video format can only be set by the client"
        );
        *self.preferred_video_format.borrow_mut() = Some(format);
    }

    /// Returns the suggested bandwidth cap for TURN relay connections, or 0 if no
    /// rate-limit is set in the IceConfig.
    pub fn get_turn_max_rate_kbps(&self) -> i32 {
        self.ice_config.borrow().max_bitrate_kbps
    }

    /// Starts a request for a fresh ICE config, unless one is pending, there is
    /// no fetcher, or the last successful request is within the cooldown.
    fn ensure_fresh_ice_config(self: &Rc<Self>) {
        // Check if a request is already pending.
        if self.ice_config_request_in_flight.get() {
            return;
        }
        if self.ice_config_fetcher.borrow().is_none() {
            return;
        }
        if self.clock.now()
            > self.last_request_completion_time.get() + ice_config_request_cooldown()
        {
            self.ice_config_request_in_flight.set(true);
            // The fetcher is taken out while it runs, so that a callback that
            // runs during the call does not borrow it again.
            let fetcher = self.ice_config_fetcher.borrow_mut().take();
            if let Some(mut fetcher) = fetcher {
                let weak = Rc::downgrade(self);
                fetcher.get_ice_config(Box::new(move |ice_config| {
                    if let Some(context) = weak.upgrade() {
                        context.on_ice_config(ice_config);
                    }
                }));
                *self.ice_config_fetcher.borrow_mut() = Some(fetcher);
            }
        }
    }

    /// Stores the result of a request, and runs the callbacks that waited for it.
    fn on_ice_config(&self, ice_config: Option<IceConfig>) {
        *self.ice_config.borrow_mut() = ice_config.unwrap_or_default();
        self.ice_config_request_in_flight.set(false);

        // Only reset the completion time if a valid config was received. An empty
        // config could mean a problem in the backend, a network issue, or some
        // other error, so a new config should be requested next time.
        if !self.ice_config.borrow().is_null() {
            self.last_request_completion_time.set(self.clock.now());
        }

        loop {
            let callback = self.pending_ice_config_callbacks.borrow_mut().pop_front();
            let Some(callback) = callback else {
                break;
            };
            let ice_config = self.ice_config.borrow().clone();
            callback(&ice_config);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TestClock;

    use super::*;

    /// A fetcher whose requests are answered by the test, in order.
    /// The requests that the fake fetcher has been given, in order.
    type PendingRequests = Rc<RefCell<Vec<Box<dyn FnOnce(Option<IceConfig>)>>>>;

    struct FakeFetcher {
        requests: Rc<Cell<usize>>,
        pending: PendingRequests,
    }

    impl IceConfigFetcher<IceConfig> for FakeFetcher {
        fn get_ice_config(&mut self, callback: Box<dyn FnOnce(Option<IceConfig>)>) {
            self.requests.set(self.requests.get() + 1);
            self.pending.borrow_mut().push(callback);
        }
    }

    /// A port allocator factory that makes no allocator.
    struct NoAllocatorFactory;

    impl<TC: ?Sized> PortAllocatorFactory<TC> for NoAllocatorFactory {
        type Allocator = ();

        fn create_port_allocator(
            &mut self,
            _transport_context: Rc<TC>,
            _session_options_provider: std::rc::Weak<
                dyn remoting_protocol_s1::session_options_provider::SessionOptionsProvider,
            >,
        ) -> remoting_protocol_s1::port_allocator_factory::CreatePortAllocatorResult<()> {
            Default::default()
        }
    }

    type TestContext = TransportContext<(), ()>;

    struct Fixture {
        context: Rc<TestContext>,
        clock: TestClock,
        requests: Rc<Cell<usize>>,
        pending: PendingRequests,
    }

    impl Fixture {
        fn new(role: TransportRole) -> Self {
            let clock = TestClock::default();
            let requests = Rc::new(Cell::new(0));
            let pending = Rc::new(RefCell::new(Vec::new()));
            let fetcher = FakeFetcher {
                requests: requests.clone(),
                pending: pending.clone(),
            };
            let context = TestContext::new(
                Box::new(NoAllocatorFactory),
                (),
                Some(Box::new(fetcher)),
                role,
                Rc::new(clock.clone()),
            );
            Self {
                context,
                clock,
                requests,
                pending,
            }
        }

        /// Answers the oldest request with `ice_config`.
        fn complete(&self, ice_config: Option<IceConfig>) {
            let callback = self.pending.borrow_mut().remove(0);
            callback(ice_config);
        }
    }

    /// A config that is not null, as it has an expiration time.
    fn config_with_bitrate(max_bitrate_kbps: i32) -> IceConfig {
        IceConfig {
            expiration_time: Time::UNIX_EPOCH + TimeDelta::from_days(2),
            max_bitrate_kbps,
            ..IceConfig::default()
        }
    }

    fn collect(ice_configs: &Rc<RefCell<Vec<i32>>>) -> OnIceConfigCallback {
        let ice_configs = ice_configs.clone();
        Box::new(move |ice_config| ice_configs.borrow_mut().push(ice_config.max_bitrate_kbps))
    }

    #[test]
    fn callback_waits_for_the_request() {
        let f = Fixture::new(TransportRole::Server);
        let received = Rc::new(RefCell::new(Vec::new()));
        f.context.get_ice_config(collect(&received));
        assert_eq!(f.requests.get(), 1);
        assert!(received.borrow().is_empty());

        f.complete(Some(config_with_bitrate(500)));
        assert_eq!(*received.borrow(), vec![500]);
        assert_eq!(f.context.get_turn_max_rate_kbps(), 500);
    }

    #[test]
    fn cached_config_is_used_during_the_cooldown() {
        let f = Fixture::new(TransportRole::Server);
        let received = Rc::new(RefCell::new(Vec::new()));
        f.context.get_ice_config(collect(&received));
        f.complete(Some(config_with_bitrate(500)));

        f.clock.advance(TimeDelta::from_minutes(1));
        f.context.get_ice_config(collect(&received));
        assert_eq!(f.requests.get(), 1);
        assert_eq!(*received.borrow(), vec![500, 500]);

        f.clock.advance(TimeDelta::from_minutes(2));
        f.context.get_ice_config(collect(&received));
        assert_eq!(f.requests.get(), 2);
    }

    #[test]
    fn empty_config_does_not_start_the_cooldown() {
        let f = Fixture::new(TransportRole::Server);
        let received = Rc::new(RefCell::new(Vec::new()));
        f.context.get_ice_config(collect(&received));
        f.complete(None);
        assert_eq!(*received.borrow(), vec![0]);

        f.context.get_ice_config(collect(&received));
        assert_eq!(f.requests.get(), 2);
    }

    #[test]
    fn concurrent_callbacks_share_one_request() {
        let f = Fixture::new(TransportRole::Server);
        let received = Rc::new(RefCell::new(Vec::new()));
        f.context.get_ice_config(collect(&received));
        f.context.get_ice_config(collect(&received));
        assert_eq!(f.requests.get(), 1);

        f.complete(Some(config_with_bitrate(7)));
        assert_eq!(*received.borrow(), vec![7, 7]);
    }

    #[test]
    #[should_panic(expected = "Preferred video format can only be set by the client")]
    fn only_a_client_sets_the_preferred_video_format() {
        let f = Fixture::new(TransportRole::Server);
        f.context.set_preferred_video_format(SdpVideoFormat {
            name: "VP9".to_string(),
            parameters: Default::default(),
        });
    }

    #[test]
    fn client_sets_the_preferred_video_format() {
        let f = Fixture::new(TransportRole::Client);
        assert_eq!(f.context.preferred_video_format(), None);
        let format = SdpVideoFormat {
            name: "VP9".to_string(),
            parameters: Default::default(),
        };
        f.context.set_preferred_video_format(format.clone());
        assert_eq!(f.context.preferred_video_format(), Some(format));
    }
}
