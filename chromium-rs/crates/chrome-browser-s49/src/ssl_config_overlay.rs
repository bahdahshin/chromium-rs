// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ssl/ssl_config_overlay.{h,cc}`.
//!
//! The overlay sits between the global `SSLConfigClient` and a `NetworkContext`.
//! It applies its override settings to each config that passes through, and it
//! sends the overridden config to the downstream client.
//!
//! The C++ class is itself the `SSLConfigClient` of its receiver. Here the
//! receiver is bound to a small target that holds a `Weak` reference to the
//! overlay's state, so that the state does not own the receiver that it owns.
//!
//! The C++ constructor takes no task runner, because the current thread is the
//! runner. The port takes the [`TaskQueue`] that the pipes run on, in
//! [`SSLConfigOverlay::new`].
//!
//! Difference: [`SSLConfigOverlay::update`] does nothing while no global config is known.
//! The C++ `Update()` passes a null config to the override callback, which a Rust
//! `SSLConfig` value cannot hold.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::network_context::NetworkContextParams;
use chromium_mojom::services::network::public::mojom::ssl_config::{SSLConfig, SSLConfigClient};

/// `SSLConfigOverlay::OverrideConfigCallback`: sets the override settings on a
/// config. It runs many times, so it is a `Fn`.
pub type OverrideConfigCallback = Box<dyn Fn(&mut SSLConfig)>;

/// The state of the overlay. The target of the receiver holds a `Weak` reference
/// to it.
///
/// The fields are in the order of the C++ members, which are destroyed in
/// reverse order: `last_global_config_` first, `override_callback_` last.
struct OverlayState {
    /// `last_global_config_`: a copy of the last global config.
    last_global_config: RefCell<Option<SSLConfig>>,
    /// `ssl_config_client_`: the downstream client.
    ssl_config_client: RefCell<Option<Remote<dyn SSLConfigClient>>>,
    /// `receiver_`: receives the global updates.
    receiver: RefCell<Option<Receiver<dyn SSLConfigClient>>>,
    /// `override_callback_`.
    override_callback: OverrideConfigCallback,
    /// The queue that the pipes of the overlay run on.
    task_queue: TaskQueue,
}

impl OverlayState {
    /// `IsBound()`: both Mojo pipes are bound.
    fn is_bound(&self) -> bool {
        self.ssl_config_client.borrow().is_some() && self.receiver.borrow().is_some()
    }

    /// `Update()`: applies the overrides to the last global config, and sends the
    /// result downstream. Does nothing before a global config is known.
    fn update(&self) {
        let config = self.last_global_config.borrow().clone();
        if let Some(config) = config {
            self.apply_overrides_and_notify(config);
        }
    }

    /// `OnSSLConfigUpdated(ssl_config)`: caches the global config, then applies the
    /// overrides and sends the result downstream.
    fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
        *self.last_global_config.borrow_mut() = Some(ssl_config.clone());
        self.apply_overrides_and_notify(ssl_config);
    }

    /// `ApplyOverridesAndNotify(config)`.
    fn apply_overrides_and_notify(&self, mut config: SSLConfig) {
        (self.override_callback)(&mut config);
        if let Some(client) = self.ssl_config_client.borrow().as_ref() {
            client.call(move |downstream| downstream.on_ssl_config_updated(config));
        }
    }

    /// `OnDisconnect()`: resets both Mojo pipes. The pipes are dropped after the
    /// borrows end, since dropping a pipe can run its handlers.
    fn on_disconnect(&self) {
        let client = self.ssl_config_client.borrow_mut().take();
        let receiver = self.receiver.borrow_mut().take();
        drop(client);
        drop(receiver);
    }
}

/// The target of the overlay's receiver. It forwards the calls to the overlay,
/// if the overlay still exists.
struct ReceiverTarget {
    state: Weak<OverlayState>,
}

impl SSLConfigClient for ReceiverTarget {
    fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
        if let Some(state) = self.state.upgrade() {
            state.on_ssl_config_updated(ssl_config);
        }
    }
}

/// `SSLConfigOverlay`: applies the override settings to the SSL config of a
/// network context.
pub struct SSLConfigOverlay {
    state: Rc<OverlayState>,
}

impl SSLConfigOverlay {
    /// `SSLConfigOverlay(callback)`. The pipes of the overlay run on `task_queue`.
    pub fn new(override_callback: OverrideConfigCallback, task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(OverlayState {
                last_global_config: RefCell::new(None),
                ssl_config_client: RefCell::new(None),
                receiver: RefCell::new(None),
                override_callback,
                task_queue,
            }),
        }
    }

    /// `Init(network_context_params)`: applies the overrides to the initial config,
    /// and takes the client pipe of `network_context_params` so that the overlay
    /// sits in the middle. May only be called once. Returns whether both Mojo
    /// pipes are bound.
    ///
    /// # Panics
    ///
    /// Panics if the overlay was initialized before, as the C++ `CHECK`s do.
    pub fn init(&mut self, network_context_params: &mut NetworkContextParams) -> bool {
        assert!(
            self.state.last_global_config.borrow().is_none(),
            "the overlay is initialized once"
        );
        assert!(
            self.state.receiver.borrow().is_none(),
            "the receiver is not bound"
        );
        assert!(
            self.state.ssl_config_client.borrow().is_none(),
            "the client is not bound"
        );

        if let Some(initial) = network_context_params.initial_ssl_config.as_mut() {
            *self.state.last_global_config.borrow_mut() = Some(initial.clone());
            (self.state.override_callback)(initial);
        }
        if let Some(receiver) = network_context_params.ssl_config_client_receiver.take() {
            let target: Rc<dyn SSLConfigClient> = Rc::new(ReceiverTarget {
                state: Rc::downgrade(&self.state),
            });
            *self.state.receiver.borrow_mut() = Some(receiver.bind(target));

            let (client_pending, client_receiver) =
                pipe::<dyn SSLConfigClient>(&self.state.task_queue);
            network_context_params.ssl_config_client_receiver = Some(client_receiver);
            let client = client_pending.bind();

            // Propagate a disconnect on either end of the pipe to the other end.
            let weak = Rc::downgrade(&self.state);
            if let Some(receiver) = self.state.receiver.borrow().as_ref() {
                let weak = weak.clone();
                receiver.set_disconnect_handler(move || {
                    if let Some(state) = weak.upgrade() {
                        state.on_disconnect();
                    }
                });
            }
            client.set_disconnect_handler(move || {
                if let Some(state) = weak.upgrade() {
                    state.on_disconnect();
                }
            });
            *self.state.ssl_config_client.borrow_mut() = Some(client);
        }
        self.is_bound()
    }

    /// `Update()`: recomputes the overridden config from the last global config,
    /// and notifies the downstream client.
    pub fn update(&self) {
        self.state.update();
    }

    /// `IsBound()`: whether both Mojo pipes are bound. Once they are unbound, the
    /// overlay does not relay updates any more.
    pub fn is_bound(&self) -> bool {
        self.state.is_bound()
    }

    /// `FlushForTesting()`: runs the messages that wait on both pipes.
    pub fn flush_for_testing(&self) {
        self.state.task_queue.run_until_idle();
    }
}

impl SSLConfigClient for SSLConfigOverlay {
    /// `OnSSLConfigUpdated(ssl_config)`.
    fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
        self.state.on_ssl_config_updated(ssl_config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use chromium_mojom::bindings::RemoteSet;
    use chromium_mojom::services::network::public::mojom::ssl_config::SSLConfig as Config;

    /// The state that a downstream client records, as `MockSSLConfigClient` does.
    #[derive(Default)]
    struct ClientState {
        connected: Cell<bool>,
        calls: RefCell<Vec<SSLConfig>>,
    }

    /// The target of the client's receiver. It records the calls.
    struct ClientTarget {
        state: Rc<ClientState>,
    }

    impl SSLConfigClient for ClientTarget {
        fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
            self.state.calls.borrow_mut().push(ssl_config);
        }
    }

    /// `MockSSLConfigClient`. The receiver is kept here, not in the state that
    /// the target holds.
    struct MockSslConfigClient {
        state: Rc<ClientState>,
        receiver: Option<Receiver<dyn SSLConfigClient>>,
    }

    impl MockSslConfigClient {
        fn new() -> Self {
            Self {
                state: Rc::new(ClientState::default()),
                receiver: None,
            }
        }

        /// `Bind(params)`: takes the receiver of the client pipe.
        fn bind(&mut self, params: &mut NetworkContextParams) {
            let Some(pending) = params.ssl_config_client_receiver.take() else {
                panic!("the params hold a client receiver");
            };
            let target: Rc<dyn SSLConfigClient> = Rc::new(ClientTarget {
                state: Rc::clone(&self.state),
            });
            let receiver = pending.bind(target);
            self.state.connected.set(true);
            let state = Rc::clone(&self.state);
            receiver.set_disconnect_handler(move || state.connected.set(false));
            self.receiver = Some(receiver);
        }

        fn is_connected(&self) -> bool {
            self.state.connected.get()
        }

        fn calls(&self) -> Vec<SSLConfig> {
            self.state.calls.borrow().clone()
        }
    }

    /// Matcher: the config was overridden in this test. The override sets an
    /// arbitrary field to a non-default value.
    fn was_overridden(config: &SSLConfig) -> bool {
        config.tls13_cipher_prefer_aes_256
    }

    /// Matcher: the other arbitrary field of the tests has a non-default value.
    fn has_global_non_default_setting(config: &SSLConfig) -> bool {
        !config.ech_enabled
    }

    /// Checks the calls that a client received: there are `expected` of them,
    /// and each one matches `matcher`.
    fn assert_calls(
        client: &MockSslConfigClient,
        expected: usize,
        matcher: fn(&SSLConfig) -> bool,
    ) {
        let calls = client.calls();
        assert_eq!(expected, calls.len());
        assert!(calls.iter().all(matcher));
    }

    /// The fixture, `SSLConfigOverlayTest`.
    struct Fixture {
        queue: TaskQueue,
        /// Each of these is hooked up to an `SSLConfigOverlay`.
        clients: RemoteSet<dyn SSLConfigClient>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                clients: RemoteSet::default(),
            }
        }

        /// Sets up the params with a default config and a pending receiver, as
        /// `SSLConfigServiceManager::AddToNetworkContextParams()` does.
        fn set_up_network_context_params(&self, params: &mut NetworkContextParams) {
            params.initial_ssl_config = Some(Config::default());
            let initial = params.initial_ssl_config.as_ref();
            assert!(initial.is_some_and(|config| !was_overridden(config)));
            let (client_pending, client_receiver) = pipe::<dyn SSLConfigClient>(&self.queue);
            params.ssl_config_client_receiver = Some(client_receiver);
            self.clients.add(client_pending);
        }

        /// `BroadcastGlobalUpdate(new_config)`.
        fn broadcast_global_update(&self, new_config: SSLConfig) {
            self.clients.call_all(move |client| {
                client.on_ssl_config_updated(new_config.clone());
            });
            self.flush();
        }

        fn flush(&self) {
            self.queue.run_until_idle();
        }

        /// The override of the tests: it sets an arbitrary field to true, so that
        /// the override can be seen.
        fn override_callback() -> OverrideConfigCallback {
            Box::new(|config: &mut SSLConfig| {
                config.tls13_cipher_prefer_aes_256 = true;
            })
        }

        /// Sets a different arbitrary field to a non-default value, for the tests
        /// that mark the global config.
        fn set_global_non_default_field(config: &mut SSLConfig) {
            assert!(config.ech_enabled);
            config.ech_enabled = false;
        }

        fn new_overlay(&self) -> SSLConfigOverlay {
            SSLConfigOverlay::new(Self::override_callback(), self.queue.clone())
        }
    }

    #[test]
    fn init_and_override() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);
        let initial = params.initial_ssl_config.as_mut();
        let Some(initial) = initial else {
            panic!("the initial config is set");
        };
        Fixture::set_global_non_default_field(initial);
        assert!(!was_overridden(initial) && has_global_non_default_setting(initial));

        let mut overlay = fixture.new_overlay();
        assert!(overlay.init(&mut params));

        // The overlay connected its Mojo pipes.
        assert!(overlay.is_bound());
        // The initial config picked up the override settings, and pre-existing
        // values in the global settings were preserved.
        match params.initial_ssl_config.as_ref() {
            Some(config) => {
                assert!(was_overridden(config) && has_global_non_default_setting(config));
            }
            None => panic!("the initial config is set"),
        }

        // Hook up the downstream client. This mimics creating the NetworkContext
        // from params.
        let mut client = MockSslConfigClient::new();
        client.bind(&mut params);

        // Check that the downstream client is notified when the overlay is updated.
        overlay.update();
        overlay.flush_for_testing();
        assert_calls(&client, 1, was_overridden);
    }

    #[test]
    fn global_update() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);

        let mut overlay = fixture.new_overlay();
        assert!(overlay.init(&mut params));

        let mut client = MockSslConfigClient::new();
        client.bind(&mut params);

        // Broadcast a global update and check that the downstream client gets it.
        let mut new_config = Config::default();
        // Set an arbitrary field of the config so we can tell it apart from the old
        // config.
        Fixture::set_global_non_default_field(&mut new_config);
        assert!(has_global_non_default_setting(&new_config) && !was_overridden(&new_config));

        fixture.broadcast_global_update(new_config);
        overlay.flush_for_testing();
        assert_calls(&client, 1, |config| {
            has_global_non_default_setting(config) && was_overridden(config)
        });
    }

    #[test]
    fn override_update_uses_last_global_config() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);

        let mut overlay = fixture.new_overlay();
        assert!(overlay.init(&mut params));

        let mut client = MockSslConfigClient::new();
        client.bind(&mut params);

        // Broadcast a global update so the overlay caches the latest global config,
        // then update the override settings.
        let mut new_config = Config::default();
        // Set an arbitrary field of the config so we can tell it apart from the
        // original config.
        Fixture::set_global_non_default_field(&mut new_config);
        assert!(has_global_non_default_setting(&new_config) && !was_overridden(&new_config));

        fixture.broadcast_global_update(new_config);
        overlay.update();
        overlay.flush_for_testing();
        // Both updates (one for the global update, and one for the override
        // update) should derive from the latest global config.
        assert_calls(&client, 2, |config| {
            has_global_non_default_setting(config) && was_overridden(config)
        });
    }

    #[test]
    fn multiple_overlays_receive_global_update() {
        let fixture = Fixture::new();
        let mut params1 = NetworkContextParams::default();
        let mut params2 = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params1);
        fixture.set_up_network_context_params(&mut params2);

        let mut overlay1 = fixture.new_overlay();
        assert!(overlay1.init(&mut params1));

        let mut overlay2 = fixture.new_overlay();
        assert!(overlay2.init(&mut params2));

        let mut client1 = MockSslConfigClient::new();
        let mut client2 = MockSslConfigClient::new();
        client1.bind(&mut params1);
        client2.bind(&mut params2);

        // Broadcast a global update and check that both downstream clients get it.
        let new_config = Config::default();
        assert!(!was_overridden(&new_config));
        fixture.broadcast_global_update(new_config);
        overlay1.flush_for_testing();
        overlay2.flush_for_testing();
        assert_calls(&client1, 1, was_overridden);
        assert_calls(&client2, 1, was_overridden);
    }

    #[test]
    fn multiple_overlays_individually_updateable() {
        let fixture = Fixture::new();
        let mut params1 = NetworkContextParams::default();
        let mut params2 = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params1);
        fixture.set_up_network_context_params(&mut params2);

        let mut overlay1 = fixture.new_overlay();
        assert!(overlay1.init(&mut params1));

        let mut overlay2 = fixture.new_overlay();
        assert!(overlay2.init(&mut params2));

        let mut client1 = MockSslConfigClient::new();
        let mut client2 = MockSslConfigClient::new();
        client1.bind(&mut params1);
        client2.bind(&mut params2);

        // Overlays can be updated individually for changes in the specific
        // override settings.
        overlay1.update();
        overlay1.flush_for_testing();
        overlay2.flush_for_testing();
        assert_calls(&client1, 1, was_overridden);
        assert_calls(&client2, 0, was_overridden);
    }

    #[test]
    fn init_no_client() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);
        params.ssl_config_client_receiver = None;

        let mut overlay = fixture.new_overlay();
        assert!(!overlay.init(&mut params));
        assert!(!overlay.is_bound());
    }

    #[test]
    fn disconnect_receiver() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);

        let mut overlay = fixture.new_overlay();
        assert!(overlay.init(&mut params));
        assert!(overlay.is_bound());

        let mut client = MockSslConfigClient::new();
        client.bind(&mut params);

        // Disconnect the overlay's receiver pipe.
        fixture.clients.clear();
        fixture.flush();

        overlay.flush_for_testing();
        assert!(!overlay.is_bound());

        // The other end also got the message.
        fixture.flush();
        assert!(!client.is_connected());
    }

    #[test]
    fn disconnect_remote() {
        let fixture = Fixture::new();
        let mut params = NetworkContextParams::default();
        fixture.set_up_network_context_params(&mut params);

        let mut overlay = fixture.new_overlay();
        assert!(overlay.init(&mut params));
        assert!(overlay.is_bound());

        {
            let mut client = MockSslConfigClient::new();
            client.bind(&mut params);
        }

        // The overlay loses its remote connection when `client` goes out of scope.
        overlay.flush_for_testing();
        assert!(!overlay.is_bound());

        // The other end also got the message. The set drops a remote whose pipe
        // is closed, so none is left.
        fixture.flush();
        assert!(fixture.clients.is_empty());
    }
}
