// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/connectors/analysis/content_analysis_sdk_manager.{h,cc}`.
//!
//! The manager keeps one SDK client per [`ClientConfig`], and shares it with
//! every caller. The SDK itself (`content_analysis::sdk::Client`) is not in
//! the tree. It is a [`SdkClient`] trait here, created by a [`SdkClientFactory`]
//! that the caller supplies. The C++ virtual methods `CreateClient`,
//! `ResetClient` and `ResetAllClients` that the tests override are the
//! factory and the methods of this type; a test that needs to observe resets
//! wraps the manager.
//!
//! The C++ `CHECK_CURRENTLY_ON(BrowserThread::UI)` checks are not ported: the
//! Rust type has no thread identity. The manager is used from one thread only,
//! and the singleton is per thread (see [`get`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The part of `content_analysis::sdk::Client::Config` that the manager uses.
///
/// The order is the C++ `CompareConfig`: by name, and for equal names a config
/// that is not user specific comes before one that is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClientConfig {
    /// `name`: the name of the service provider.
    pub name: String,
    /// `user_specific`.
    pub user_specific: bool,
}

/// `content_analysis::sdk::Client`: one connection to a content analysis agent.
pub trait SdkClient {
    /// `GetConfig()`: the configuration that the client was created with.
    fn config(&self) -> ClientConfig;
}

/// `content_analysis::sdk::Client::Create`: creates the SDK clients.
pub trait SdkClientFactory {
    /// Creates a client for `config`, or returns `None` if it cannot be
    /// created.
    fn create_client(&self, config: &ClientConfig) -> Option<Box<dyn SdkClient>>;
}

/// The factory of the default manager. The SDK is not in the tree, so it
/// creates no clients.
struct NoSdkFactory;

impl SdkClientFactory for NoSdkFactory {
    fn create_client(&self, _config: &ClientConfig) -> Option<Box<dyn SdkClient>> {
        None
    }
}

/// `ContentAnalysisSdkManager::WrappedClient`: an SDK client that many callers
/// hold. The client stays alive while any of them holds it, even after the
/// manager has reset it.
pub struct WrappedClient {
    client: Box<dyn SdkClient>,
}

impl WrappedClient {
    /// `WrappedClient(client)`.
    pub fn new(client: Box<dyn SdkClient>) -> Self {
        Self { client }
    }

    /// `client()`: the SDK client.
    pub fn client(&self) -> &dyn SdkClient {
        self.client.as_ref()
    }
}

/// `enterprise_connectors::ContentAnalysisSdkManager`.
pub struct ContentAnalysisSdkManager {
    factory: Box<dyn SdkClientFactory>,
    clients: RefCell<BTreeMap<ClientConfig, Rc<WrappedClient>>>,
}

thread_local! {
    /// `sdk_manager_for_testing`: set by [`set_manager_for_testing`].
    static MANAGER_FOR_TESTING: RefCell<Option<Rc<ContentAnalysisSdkManager>>> =
        const { RefCell::new(None) };
    /// The manager that [`get`] returns when no test manager is set.
    static DEFAULT_MANAGER: Rc<ContentAnalysisSdkManager> =
        Rc::new(ContentAnalysisSdkManager::new(Box::new(NoSdkFactory)));
}

/// `ContentAnalysisSdkManager::Get()`: the test manager if one is set, else the
/// default manager of this thread.
pub fn get() -> Rc<ContentAnalysisSdkManager> {
    if let Some(manager) = MANAGER_FOR_TESTING.with(|manager| manager.borrow().clone()) {
        return manager;
    }
    DEFAULT_MANAGER.with(Rc::clone)
}

/// `ContentAnalysisSdkManager::SetManagerForTesting(manager)`: makes
/// [`get`] return `manager`, or the default manager again for `None`.
pub fn set_manager_for_testing(manager: Option<Rc<ContentAnalysisSdkManager>>) {
    MANAGER_FOR_TESTING.with(|slot| *slot.borrow_mut() = manager);
}

impl ContentAnalysisSdkManager {
    /// `ContentAnalysisSdkManager()`: a manager with no clients.
    pub fn new(factory: Box<dyn SdkClientFactory>) -> Self {
        Self {
            factory,
            clients: RefCell::new(BTreeMap::new()),
        }
    }

    /// `GetClient(config)`: the client for `config`. The same client is returned
    /// for the same config, until it is reset. Returns `None` if the factory
    /// cannot create one.
    ///
    /// The map is not borrowed while the factory runs, so the factory may call
    /// back into the manager.
    pub fn get_client(&self, config: ClientConfig) -> Option<Rc<WrappedClient>> {
        if let Some(existing) = self.clients.borrow().get(&config) {
            return Some(Rc::clone(existing));
        }
        let client = self.factory.create_client(&config)?;
        let wrapped = Rc::new(WrappedClient::new(client));
        self.clients
            .borrow_mut()
            .insert(config, Rc::clone(&wrapped));
        Some(wrapped)
    }

    /// `ResetClient(config)`: forgets the client for `config`. New calls to
    /// [`ContentAnalysisSdkManager::get_client`] create a new one. Holders of the
    /// old client keep using it.
    pub fn reset_client(&self, config: &ClientConfig) {
        // The removed client is dropped after the borrow ends.
        let removed = self.clients.borrow_mut().remove(config);
        drop(removed);
    }

    /// `ResetAllClients()`: forgets every client, as [`ContentAnalysisSdkManager::reset_client`] does.
    pub fn reset_all_clients(&self) {
        let removed = std::mem::take(&mut *self.clients.borrow_mut());
        drop(removed);
    }

    /// `HasClientForTesting(config)`: true if a client for `config` is kept.
    pub fn has_client_for_testing(&self, config: &ClientConfig) -> bool {
        self.clients.borrow().contains_key(config)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// A fake client. It records its config.
    struct FakeClient {
        config: ClientConfig,
    }

    impl SdkClient for FakeClient {
        fn config(&self) -> ClientConfig {
            self.config.clone()
        }
    }

    /// A fake factory. It records the configs of the clients that are alive,
    /// which stands in for the C++ `FakeContentAnalysisSdkManager`'s
    /// `fake_clients_` map. The test wrapper below keeps it in step with the
    /// resets of the manager.
    #[derive(Clone, Default)]
    struct FakeFactory {
        alive: Rc<RefCell<BTreeSet<ClientConfig>>>,
    }

    impl SdkClientFactory for FakeFactory {
        fn create_client(&self, config: &ClientConfig) -> Option<Box<dyn SdkClient>> {
            self.alive.borrow_mut().insert(config.clone());
            Some(Box::new(FakeClient {
                config: config.clone(),
            }))
        }
    }

    /// `FakeContentAnalysisSdkManager`: a manager whose resets are recorded.
    struct FakeManager {
        manager: ContentAnalysisSdkManager,
        alive: Rc<RefCell<BTreeSet<ClientConfig>>>,
    }

    impl FakeManager {
        fn new() -> Self {
            let factory = FakeFactory::default();
            let alive = Rc::clone(&factory.alive);
            Self {
                manager: ContentAnalysisSdkManager::new(Box::new(factory)),
                alive,
            }
        }

        fn reset_client(&self, config: &ClientConfig) {
            self.manager.reset_client(config);
            self.alive.borrow_mut().remove(config);
        }

        fn reset_all_clients(&self) {
            self.manager.reset_all_clients();
            self.alive.borrow_mut().clear();
        }

        fn no_connection_established(&self) -> bool {
            self.alive.borrow().is_empty()
        }
    }

    fn config(name: &str) -> ClientConfig {
        ClientConfig {
            name: name.to_owned(),
            user_specific: false,
        }
    }

    #[test]
    fn create() {
        let config = config("local_test");
        let manager = FakeManager::new();

        assert!(!manager.manager.has_client_for_testing(&config));

        let wrapped = manager.manager.get_client(config.clone());
        assert!(manager.manager.has_client_for_testing(&config));
        assert!(wrapped
            .as_ref()
            .is_some_and(|wrapped| Rc::strong_count(wrapped) >= 1));
    }

    #[test]
    fn same_config_gives_the_same_client() {
        let config = config("local_test");
        let manager = FakeManager::new();

        let first = manager.manager.get_client(config.clone());
        let second = manager.manager.get_client(config);
        assert!(matches!((&first, &second), (Some(a), Some(b)) if Rc::ptr_eq(a, b)));
    }

    #[test]
    fn user_specific_is_a_different_client() {
        let shared = config("local_test");
        let user = ClientConfig {
            name: "local_test".to_owned(),
            user_specific: true,
        };
        let manager = FakeManager::new();

        let first = manager.manager.get_client(shared.clone());
        let second = manager.manager.get_client(user.clone());
        assert!(matches!((&first, &second), (Some(a), Some(b)) if !Rc::ptr_eq(a, b)));
        assert!(shared < user);
    }

    #[test]
    fn reset_client() {
        let config = config("local_test");
        let manager = FakeManager::new();

        let wrapped = manager.manager.get_client(config.clone());

        manager.reset_client(&config);
        assert!(!manager.manager.has_client_for_testing(&config));

        // The existing reference is still valid.
        let wrapped = wrapped.expect_client_for_test();
        assert_eq!(Rc::strong_count(&wrapped), 1);
        assert_eq!(config.name, wrapped.client().config().name);
        assert_eq!(
            config.user_specific,
            wrapped.client().config().user_specific
        );
    }

    #[test]
    fn reset_all_clients() {
        let config1 = config("local_test1");
        let config2 = config("local_test2");
        let manager = FakeManager::new();

        let wrapped1 = manager
            .manager
            .get_client(config1.clone())
            .expect_client_for_test();
        let wrapped2 = manager
            .manager
            .get_client(config2.clone())
            .expect_client_for_test();

        manager.reset_all_clients();
        assert!(manager.no_connection_established());
        assert!(!manager.manager.has_client_for_testing(&config1));
        assert!(!manager.manager.has_client_for_testing(&config2));

        // The existing references are still valid.
        assert_eq!(Rc::strong_count(&wrapped1), 1);
        assert_eq!(config1.name, wrapped1.client().config().name);
        assert_eq!(
            config1.user_specific,
            wrapped1.client().config().user_specific
        );
        assert_eq!(Rc::strong_count(&wrapped2), 1);
        assert_eq!(config2.name, wrapped2.client().config().name);
        assert_eq!(
            config2.user_specific,
            wrapped2.client().config().user_specific
        );
    }

    #[test]
    fn default_manager_creates_no_clients_without_the_sdk() {
        let manager = get();
        assert!(manager.get_client(config("local_test")).is_none());
    }

    #[test]
    fn set_manager_for_testing_changes_get() {
        let test_manager = Rc::new(ContentAnalysisSdkManager::new(Box::new(NoSdkFactory)));
        set_manager_for_testing(Some(Rc::clone(&test_manager)));
        assert!(Rc::ptr_eq(&get(), &test_manager));
        set_manager_for_testing(None);
        assert!(!Rc::ptr_eq(&get(), &test_manager));
    }

    /// Test helper: the client of a `get_client` result, which must exist.
    trait ExpectClient {
        fn expect_client_for_test(self) -> Rc<WrappedClient>;
    }

    impl ExpectClient for Option<Rc<WrappedClient>> {
        fn expect_client_for_test(self) -> Rc<WrappedClient> {
            self.unwrap_or_else(|| panic!("the fake factory creates every client"))
        }
    }
}
