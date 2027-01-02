// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/resource_broker_service_impl.h`
//! and `.cc`.
//!
//! The mojom `resource_broker.ResourceBrokerService` and `BrokerConfig` are
//! generated from `content/services/resource_broker/public/mojom/`. They are
//! written here, as the trait [`ResourceBrokerService`] with its one method
//! `Initialize`. The pipe is the one of `chromium_mojom::bindings`.
//!
//! The receiver is bound to a [`ReceiverTarget`], which holds a `Weak` pointer
//! to the service. The service owns the receiver, so the pipe must not own the
//! service: that would be a reference cycle.

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `resource_broker::mojom::BrokerConfig`. The nonce is `None` where the C++
/// token is empty, since an [`UnguessableToken`] is never zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrokerConfig {
    pub session_nonce: Option<UnguessableToken>,
}

/// `mojom::ResourceBrokerService`: the interface that the receiver delivers
/// calls to.
pub trait ResourceBrokerService {
    /// `Initialize(BrokerConfig config)`. `config` is `None` where the mojom
    /// message carries a null pointer.
    fn initialize(&self, config: Option<BrokerConfig>);
}

/// The target of a bound receiver. It passes the calls on to the service, if
/// the service still exists.
pub struct ReceiverTarget {
    service: Weak<RefCell<ResourceBrokerServiceImpl>>,
}

impl ResourceBrokerService for ReceiverTarget {
    fn initialize(&self, config: Option<BrokerConfig>) {
        // A call that arrives after the service is gone is dropped.
        if let Some(service) = self.service.upgrade() {
            service.borrow_mut().initialize(config);
        }
    }
}

/// `resource_broker::ResourceBrokerServiceImpl`.
#[derive(Default)]
pub struct ResourceBrokerServiceImpl {
    /// The receiver of the service. It is `None` for a service made with
    /// [`ResourceBrokerServiceImpl::new`], which is not bound to a pipe.
    receiver: Option<Receiver<dyn ResourceBrokerService>>,
    initialized: bool,
    config: Option<BrokerConfig>,
}

impl ResourceBrokerServiceImpl {
    /// Creates a service that has not been initialized and is not bound to a
    /// pipe.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ResourceBrokerServiceImpl(PendingReceiver)`: creates a service and binds
    /// `receiver` to it. The calls of the pipe reach the service through a
    /// [`ReceiverTarget`] that holds a weak pointer.
    pub fn with_receiver(
        receiver: PendingReceiver<dyn ResourceBrokerService>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|service| {
            let target: Rc<dyn ResourceBrokerService> = Rc::new(ReceiverTarget {
                service: Weak::clone(service),
            });
            RefCell::new(Self {
                receiver: Some(receiver.bind(target)),
                initialized: false,
                config: None,
            })
        })
    }

    /// `mojom::ResourceBrokerService::Initialize`. `config` is `None` where the
    /// C++ message carries a null pointer.
    ///
    /// # Panics
    ///
    /// Panics if the service is already initialized, if `config` is `None`, or
    /// if its nonce is empty (the `CHECK`s of the C++ code).
    pub fn initialize(&mut self, config: Option<BrokerConfig>) {
        assert!(!self.initialized, "Initialize was called twice");
        let config = config.expect("BrokerConfig must not be null");
        assert!(
            config.session_nonce.is_some(),
            "session_nonce must not be empty"
        );
        self.initialized = true;
        self.config = Some(config);
    }

    /// Whether the service is bound to a pipe, that is whether it was made with
    /// [`ResourceBrokerServiceImpl::with_receiver`]. This accessor is not in the
    /// C++ class.
    pub fn is_receiver_bound(&self) -> bool {
        self.receiver.is_some()
    }

    /// `config_for_testing()`.
    pub fn config_for_testing(&self) -> Option<&BrokerConfig> {
        self.config.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::token::TestRandom;
    use chromium_mojom::bindings::pipe;

    /// `ValidInitialization`: the call reaches the service through the pipe,
    /// and `FlushForTesting` runs the queue until it has arrived.
    #[test]
    fn valid_initialization() {
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) = pipe::<dyn ResourceBrokerService>(&queue);
        let service = ResourceBrokerServiceImpl::with_receiver(pending_receiver);
        let remote = pending_remote.bind();

        let random = TestRandom::default();
        let token = UnguessableToken::create(&random);
        remote.call(move |target| {
            target.initialize(Some(BrokerConfig {
                session_nonce: Some(token),
            }));
        });

        queue.run_until_idle();
        assert!(remote.is_connected());
        let service = service.borrow();
        assert!(service.is_receiver_bound());
        let config = service.config_for_testing();
        assert!(config.is_some());
        assert_eq!(config.and_then(|c| c.session_nonce), Some(token));
    }

    #[test]
    fn valid_initialization_direct() {
        let random = TestRandom::default();
        let token = UnguessableToken::create(&random);
        let mut service = ResourceBrokerServiceImpl::new();
        service.initialize(Some(BrokerConfig {
            session_nonce: Some(token),
        }));
        let config = service.config_for_testing();
        assert!(config.is_some());
        assert_eq!(config.and_then(|c| c.session_nonce), Some(token));
    }

    /// `DoubleInitializeCrashes`: the second call hits the `CHECK`.
    #[test]
    #[should_panic(expected = "Initialize was called twice")]
    fn double_initialize_crashes() {
        let random = TestRandom::default();
        let mut service = ResourceBrokerServiceImpl::new();
        service.initialize(Some(BrokerConfig {
            session_nonce: Some(UnguessableToken::create(&random)),
        }));
        service.initialize(Some(BrokerConfig {
            session_nonce: Some(UnguessableToken::create(&random)),
        }));
    }

    /// `InvalidConfigCrashes`, the null config.
    #[test]
    #[should_panic(expected = "BrokerConfig must not be null")]
    fn null_config_crashes() {
        ResourceBrokerServiceImpl::new().initialize(None);
    }

    /// `InvalidConfigCrashes`, the config with an empty nonce.
    #[test]
    #[should_panic(expected = "session_nonce must not be empty")]
    fn empty_nonce_crashes() {
        ResourceBrokerServiceImpl::new().initialize(Some(BrokerConfig::default()));
    }
}
