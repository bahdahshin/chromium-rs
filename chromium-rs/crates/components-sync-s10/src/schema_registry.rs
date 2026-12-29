// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/policy/core/common/schema_registry.h` and `.cc`.
//!
//! The C++ classes are a base class with virtual methods and three subclasses
//! that observe each other. Here:
//!
//! - [`SchemaRegistry`] is the base class. Its observers are held as `Weak`
//!   pointers, so an observer that is dropped is simply not notified.
//! - [`SchemaRegistryApi`] is the virtual part of the C++ interface.
//!   `register_components` and `unregister_component` are its methods, and the
//!   subclasses override them.
//! - [`CombinedSchemaRegistry`] and [`ForwardingSchemaRegistry`] are created
//!   behind an `Rc`, because they register themselves as observers.
//!
//! The observers are called from a copy of the observer list, so an observer can
//! add or remove observers while it is notified. The C++ `ObserverList` gives
//! the same behaviour.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use components_policy_s1::policy_namespace::{PolicyDomain, PolicyNamespace};
use components_policy_s3::schema::Schema;

use crate::schema_map::{ComponentMap, DomainMap, SchemaMap};

/// `POLICY_DOMAIN_SIZE`: the number of policy domains.
const POLICY_DOMAIN_SIZE: usize = 4;

/// Every policy domain, in the order of their values.
const ALL_DOMAINS: [PolicyDomain; POLICY_DOMAIN_SIZE] = [
    PolicyDomain::Chrome,
    PolicyDomain::Extensions,
    PolicyDomain::SigninExtensions,
    PolicyDomain::ExtensionInstall,
];

/// `SchemaRegistry::Observer`.
pub trait SchemaRegistryObserver {
    /// `OnSchemaRegistryUpdated(has_new_schemas)`.
    fn on_schema_registry_updated(&self, has_new_schemas: bool);

    /// `OnSchemaRegistryReady()`: the registry became ready.
    fn on_schema_registry_ready(&self) {}
}

/// `SchemaRegistry::InternalObserver`.
pub trait SchemaRegistryInternalObserver {
    /// `OnSchemaRegistryShuttingDown(registry)`: `registry` is being destroyed.
    fn on_schema_registry_shutting_down(&self, registry: &SchemaRegistry);
}

/// The virtual methods of `SchemaRegistry`, and the methods that the subclasses
/// override.
pub trait SchemaRegistryApi {
    /// The base class part of this registry.
    fn registry(&self) -> &SchemaRegistry;

    /// `RegisterComponents(domain, components)`.
    fn register_components(&self, domain: PolicyDomain, components: &ComponentMap) {
        self.registry().register_components_base(domain, components);
    }

    /// `UnregisterComponent(ns)`.
    fn unregister_component(&self, ns: &PolicyNamespace) {
        self.registry().unregister_component_base(ns);
    }

    /// `RegisterComponent(ns, schema)`: registers one component through
    /// [`SchemaRegistryApi::register_components`].
    fn register_component(&self, ns: &PolicyNamespace, schema: &Schema) {
        let mut map = ComponentMap::new();
        map.insert(ns.component_id.clone(), schema.clone());
        self.register_components(ns.domain, &map);
    }
}

/// `SchemaRegistry`: the schemas of the components, and which domains are
/// ready.
pub struct SchemaRegistry {
    /// `schema_map_`.
    schema_map: RefCell<Arc<SchemaMap>>,
    /// `domains_ready_`, indexed by the domain.
    domains_ready: Cell<[bool; POLICY_DOMAIN_SIZE]>,
    observers: RefCell<Vec<Weak<dyn SchemaRegistryObserver>>>,
    internal_observers: RefCell<Vec<Weak<dyn SchemaRegistryInternalObserver>>>,
}

/// The live observers of a list. Dead ones are removed. The list is copied, so
/// that the borrow ends before any observer is called.
fn live_observers<T: ?Sized>(list: &RefCell<Vec<Weak<T>>>) -> Vec<Rc<T>> {
    let mut list = list.borrow_mut();
    list.retain(|observer| observer.strong_count() > 0);
    list.iter().filter_map(Weak::upgrade).collect()
}

/// The address of the object that a pointer refers to. Used to find an
/// observer in a list, as the C++ compares the pointers.
fn address_of<T: ?Sized>(pointer: *const T) -> usize {
    pointer as *const () as usize
}

impl SchemaRegistry {
    /// `SchemaRegistry()`. Assumes that the extensions core is built in
    /// (`ENABLE_EXTENSIONS_CORE`), so the extension domains are not ready yet.
    pub fn new() -> Self {
        Self {
            schema_map: RefCell::new(Arc::new(SchemaMap::new())),
            domains_ready: Cell::new([false; POLICY_DOMAIN_SIZE]),
            observers: RefCell::new(Vec::new()),
            internal_observers: RefCell::new(Vec::new()),
        }
    }

    /// `schema_map()`: the current schemas. The C++ returns a reference to the
    /// `scoped_refptr`, and this returns a copy of it.
    pub fn schema_map(&self) -> Arc<SchemaMap> {
        self.schema_map.borrow().clone()
    }

    /// `IsReady()`: true if every domain is ready.
    pub fn is_ready(&self) -> bool {
        self.domains_ready.get().iter().all(|&ready| ready)
    }

    /// `SetDomainReady(domain)`.
    pub fn set_domain_ready(&self, domain: PolicyDomain) {
        let mut ready = self.domains_ready.get();
        let index = domain as usize;
        if ready[index] {
            return;
        }
        ready[index] = true;
        self.domains_ready.set(ready);
        if self.is_ready() {
            for observer in live_observers(&self.observers) {
                observer.on_schema_registry_ready();
            }
        }
    }

    /// `SetAllDomainsReady()`.
    pub fn set_all_domains_ready(&self) {
        for domain in ALL_DOMAINS {
            self.set_domain_ready(domain);
        }
    }

    /// `SetExtensionsDomainsReady()`.
    pub fn set_extensions_domains_ready(&self) {
        self.set_domain_ready(PolicyDomain::Extensions);
        self.set_domain_ready(PolicyDomain::SigninExtensions);
    }

    /// `AddObserver(observer)`. An observer that is already there is not added
    /// again.
    pub fn add_observer<O: SchemaRegistryObserver + 'static>(&self, observer: &Rc<O>) {
        let weak = Rc::downgrade(observer) as Weak<dyn SchemaRegistryObserver>;
        let mut observers = self.observers.borrow_mut();
        let address = address_of(Weak::as_ptr(&weak));
        if !observers
            .iter()
            .any(|known| address_of(Weak::as_ptr(known)) == address)
        {
            observers.push(weak);
        }
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer<O: SchemaRegistryObserver + 'static>(&self, observer: &Rc<O>) {
        self.remove_observer_at(Rc::as_ptr(observer) as *const () as usize);
    }

    /// Removes the observer that lives at `address`. Used when the observer is
    /// being dropped, so that it can no longer be upgraded.
    fn remove_observer_at(&self, address: usize) {
        self.observers
            .borrow_mut()
            .retain(|known| address_of(Weak::as_ptr(known)) != address);
    }

    /// `AddInternalObserver(observer)`.
    pub fn add_internal_observer<O: SchemaRegistryInternalObserver + 'static>(
        &self,
        observer: &Rc<O>,
    ) {
        let weak = Rc::downgrade(observer) as Weak<dyn SchemaRegistryInternalObserver>;
        let mut observers = self.internal_observers.borrow_mut();
        let address = address_of(Weak::as_ptr(&weak));
        if !observers
            .iter()
            .any(|known| address_of(Weak::as_ptr(known)) == address)
        {
            observers.push(weak);
        }
    }

    /// `RemoveInternalObserver(observer)`.
    pub fn remove_internal_observer<O: SchemaRegistryInternalObserver + 'static>(
        &self,
        observer: &Rc<O>,
    ) {
        self.remove_internal_observer_at(Rc::as_ptr(observer) as *const () as usize);
    }

    fn remove_internal_observer_at(&self, address: usize) {
        self.internal_observers
            .borrow_mut()
            .retain(|known| address_of(Weak::as_ptr(known)) != address);
    }

    /// `Notify(has_new_schemas)`.
    fn notify(&self, has_new_schemas: bool) {
        for observer in live_observers(&self.observers) {
            observer.on_schema_registry_updated(has_new_schemas);
        }
    }

    /// The body of `SchemaRegistry::RegisterComponents`.
    pub(crate) fn register_components_base(&self, domain: PolicyDomain, components: &ComponentMap) {
        // Don't issue notifications if nothing is being registered.
        if components.is_empty() {
            return;
        }

        // Assume that a schema was updated if the namespace was already
        // registered before.
        let mut map: DomainMap = self.schema_map().get_domains().clone();
        let domain_map = map.entry(domain).or_default();
        for (component_id, schema) in components {
            domain_map.insert(component_id.clone(), schema.clone());
        }
        *self.schema_map.borrow_mut() = Arc::new(SchemaMap::with_domains(map));
        self.notify(true);
    }

    /// The body of `SchemaRegistry::UnregisterComponent`.
    pub(crate) fn unregister_component_base(&self, ns: &PolicyNamespace) {
        let mut map: DomainMap = self.schema_map().get_domains().clone();
        let removed = map
            .get_mut(&ns.domain)
            .is_some_and(|components| components.remove(&ns.component_id).is_some());
        if removed {
            *self.schema_map.borrow_mut() = Arc::new(SchemaMap::with_domains(map));
            self.notify(false);
        } else {
            // The extension might be uninstalled before it is installed, so its
            // policies can be unregistered before they are registered.
            debug_assert!(
                ns.domain != PolicyDomain::Chrome,
                "the Chrome domain has no component to unregister"
            );
        }
    }
}

impl Default for SchemaRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SchemaRegistry {
    /// `~SchemaRegistry()`: tells the internal observers.
    fn drop(&mut self) {
        for observer in live_observers(&self.internal_observers) {
            observer.on_schema_registry_shutting_down(self);
        }
    }
}

impl SchemaRegistryApi for SchemaRegistry {
    fn registry(&self) -> &SchemaRegistry {
        self
    }
}

/// `CombinedSchemaRegistry`: publishes the components of all the registries
/// that it tracks, and its own.
pub struct CombinedSchemaRegistry {
    base: SchemaRegistry,
    /// `registries_`: the tracked registries, in the order they were tracked.
    /// Each one is also kept by its address, so that a registry that is being
    /// dropped can be found.
    registries: RefCell<Vec<TrackedRegistry>>,
    /// `own_schema_map_`: the components registered at this registry.
    own_schema_map: RefCell<Arc<SchemaMap>>,
}

struct TrackedRegistry {
    registry: Weak<dyn SchemaRegistryApi>,
    address: usize,
}

impl CombinedSchemaRegistry {
    /// `CombinedSchemaRegistry()`. Always ready, because it can track a registry
    /// that is not ready yet, and a registry cannot go from ready to not ready.
    pub fn new() -> Rc<Self> {
        let combined = Rc::new(Self {
            base: SchemaRegistry::new(),
            registries: RefCell::new(Vec::new()),
            own_schema_map: RefCell::new(Arc::new(SchemaMap::new())),
        });
        combined.base.set_all_domains_ready();
        combined
    }

    /// `Track(registry)`. Tracking a registry that is already tracked does
    /// nothing.
    pub fn track<R: SchemaRegistryApi + 'static>(self: &Rc<Self>, registry: &Rc<R>) {
        let address = address_of(registry.registry() as *const SchemaRegistry);
        if self
            .registries
            .borrow()
            .iter()
            .any(|tracked| tracked.address == address)
        {
            return;
        }
        let weak = Rc::downgrade(registry) as Weak<dyn SchemaRegistryApi>;
        self.registries.borrow_mut().push(TrackedRegistry {
            registry: weak,
            address,
        });
        registry.registry().add_observer(self);
        registry.registry().add_internal_observer(self);

        // Recombine the maps only if the registry has any components other
        // than those of the Chrome domain.
        if registry.registry().schema_map().has_components() {
            self.combine(true);
        }
    }

    /// `Combine(has_new_schemas)`.
    ///
    /// If two registries publish a schema for the same component, the combined
    /// registry gets one of them. The C++ does not define which one, and this
    /// port takes the one of the registry that was tracked last.
    fn combine(&self, has_new_schemas: bool) {
        let mut map: DomainMap = self.own_schema_map.borrow().get_domains().clone();
        let registries: Vec<Rc<dyn SchemaRegistryApi>> = self
            .registries
            .borrow()
            .iter()
            .filter_map(|tracked| tracked.registry.upgrade())
            .collect();
        for registry in registries {
            let registry_map = registry.registry().schema_map();
            for (domain, components) in registry_map.get_domains() {
                let domain_map = map.entry(*domain).or_default();
                for (component_id, schema) in components {
                    domain_map.insert(component_id.clone(), schema.clone());
                }
            }
        }
        *self.base.schema_map.borrow_mut() = Arc::new(SchemaMap::with_domains(map));
        self.base.notify(has_new_schemas);
    }
}

impl Deref for CombinedSchemaRegistry {
    type Target = SchemaRegistry;

    fn deref(&self) -> &SchemaRegistry {
        &self.base
    }
}

impl Drop for CombinedSchemaRegistry {
    /// `~CombinedSchemaRegistry()`: stops observing the tracked registries.
    fn drop(&mut self) {
        let address = address_of(self as *const Self);
        let registries: Vec<Rc<dyn SchemaRegistryApi>> = self
            .registries
            .get_mut()
            .iter()
            .filter_map(|tracked| tracked.registry.upgrade())
            .collect();
        for registry in registries {
            registry.registry().remove_observer_at(address);
            registry.registry().remove_internal_observer_at(address);
        }
    }
}

impl SchemaRegistryApi for CombinedSchemaRegistry {
    fn registry(&self) -> &SchemaRegistry {
        &self.base
    }

    fn register_components(&self, domain: PolicyDomain, components: &ComponentMap) {
        let mut map: DomainMap = self.own_schema_map.borrow().get_domains().clone();
        let domain_map = map.entry(domain).or_default();
        for (component_id, schema) in components {
            domain_map.insert(component_id.clone(), schema.clone());
        }
        *self.own_schema_map.borrow_mut() = Arc::new(SchemaMap::with_domains(map));
        self.combine(true);
    }

    fn unregister_component(&self, ns: &PolicyNamespace) {
        let mut map: DomainMap = self.own_schema_map.borrow().get_domains().clone();
        let removed = map
            .get_mut(&ns.domain)
            .is_some_and(|components| components.remove(&ns.component_id).is_some());
        if removed {
            *self.own_schema_map.borrow_mut() = Arc::new(SchemaMap::with_domains(map));
            self.combine(false);
        } else {
            // `NOTREACHED()` in the C++, which is fatal in every build.
            panic!("unregistering a component that is not registered");
        }
    }
}

impl SchemaRegistryObserver for CombinedSchemaRegistry {
    fn on_schema_registry_updated(&self, has_new_schemas: bool) {
        self.combine(has_new_schemas);
    }
}

impl SchemaRegistryInternalObserver for CombinedSchemaRegistry {
    fn on_schema_registry_shutting_down(&self, registry: &SchemaRegistry) {
        let own_address = address_of(self as *const Self);
        let address = address_of(registry as *const SchemaRegistry);
        registry.remove_observer_at(own_address);
        registry.remove_internal_observer_at(own_address);

        let removed = {
            let mut registries = self.registries.borrow_mut();
            let before = registries.len();
            registries.retain(|tracked| tracked.address != address);
            registries.len() != before
        };
        if removed {
            if registry.schema_map().has_components() {
                self.combine(false);
            }
        } else {
            // `NOTREACHED()` in the C++, which is fatal in every build.
            panic!("a registry that is not tracked is shutting down");
        }
    }
}

/// `ForwardingSchemaRegistry`: publishes the schemas of one wrapped registry.
/// Registrations go to the wrapped registry, except those of the Chrome domain.
pub struct ForwardingSchemaRegistry {
    base: SchemaRegistry,
    /// `wrapped_`: `None` once the wrapped registry is shutting down.
    wrapped: RefCell<Option<Weak<dyn SchemaRegistryApi>>>,
}

impl ForwardingSchemaRegistry {
    /// `ForwardingSchemaRegistry(wrapped)`.
    pub fn new<R: SchemaRegistryApi + 'static>(wrapped: &Rc<R>) -> Rc<Self> {
        let weak = Rc::downgrade(wrapped) as Weak<dyn SchemaRegistryApi>;
        let forwarding = Rc::new(Self {
            base: SchemaRegistry::new(),
            wrapped: RefCell::new(Some(weak)),
        });
        *forwarding.base.schema_map.borrow_mut() = wrapped.registry().schema_map();
        wrapped.registry().add_observer(&forwarding);
        wrapped.registry().add_internal_observer(&forwarding);
        forwarding.update_readiness();
        forwarding
    }

    fn wrapped(&self) -> Option<Rc<dyn SchemaRegistryApi>> {
        self.wrapped.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `UpdateReadiness()`.
    fn update_readiness(&self) {
        let wrapped_is_ready = self
            .wrapped()
            .is_some_and(|wrapped| wrapped.registry().is_ready());
        if wrapped_is_ready {
            self.base.set_all_domains_ready();
        }
    }
}

impl Deref for ForwardingSchemaRegistry {
    type Target = SchemaRegistry;

    fn deref(&self) -> &SchemaRegistry {
        &self.base
    }
}

impl Drop for ForwardingSchemaRegistry {
    /// `~ForwardingSchemaRegistry()`: stops observing the wrapped registry.
    fn drop(&mut self) {
        let address = address_of(self as *const Self);
        if let Some(wrapped) = self.wrapped.get_mut().as_ref().and_then(Weak::upgrade) {
            wrapped.registry().remove_observer_at(address);
            wrapped.registry().remove_internal_observer_at(address);
        }
    }
}

impl SchemaRegistryApi for ForwardingSchemaRegistry {
    fn registry(&self) -> &SchemaRegistry {
        &self.base
    }

    fn register_components(&self, domain: PolicyDomain, components: &ComponentMap) {
        // The Chrome domain is skipped, to avoid spurious updates when a new
        // profile is created.
        if domain == PolicyDomain::Chrome {
            return;
        }
        if let Some(wrapped) = self.wrapped() {
            wrapped.register_components(domain, components);
        }
    }

    fn unregister_component(&self, ns: &PolicyNamespace) {
        if let Some(wrapped) = self.wrapped() {
            wrapped.unregister_component(ns);
        }
    }
}

impl SchemaRegistryObserver for ForwardingSchemaRegistry {
    fn on_schema_registry_updated(&self, has_new_schemas: bool) {
        if let Some(wrapped) = self.wrapped() {
            *self.base.schema_map.borrow_mut() = wrapped.registry().schema_map();
        }
        self.base.notify(has_new_schemas);
    }

    fn on_schema_registry_ready(&self) {
        self.update_readiness();
    }
}

impl SchemaRegistryInternalObserver for ForwardingSchemaRegistry {
    fn on_schema_registry_shutting_down(&self, registry: &SchemaRegistry) {
        let own_address = address_of(self as *const Self);
        registry.remove_observer_at(own_address);
        registry.remove_internal_observer_at(own_address);
        *self.wrapped.borrow_mut() = None;
        // Keep serving the same schema map.
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    use components_policy_s1::policy_namespace::PolicyNamespaceList;
    use components_policy_s3::schema::{CompiledRegex, RegexEngine};

    use super::*;

    const TEST_SCHEMA: &str = r#"{
      "type": "object",
      "properties": {
        "string": { "type": "string" },
        "integer": { "type": "integer" },
        "boolean": { "type": "boolean" },
        "double": { "type": "number" },
        "list": {
          "type": "array",
          "items": { "type": "string" }
        },
        "object": {
          "type": "object",
          "properties": {
            "a": { "type": "string" },
            "b": { "type": "integer" }
          }
        }
      }
    }"#;

    /// The test schema has no patterns, so no regular expression is compiled.
    struct NoRegex;

    impl RegexEngine for NoRegex {
        fn compile(&self, _pattern: &str) -> Result<Arc<dyn CompiledRegex>, String> {
            Err("the tests use no patterns".to_owned())
        }
    }

    fn test_schema() -> Schema {
        Schema::parse(TEST_SCHEMA, Arc::new(NoRegex)).expect("the test schema is valid")
    }

    /// Records the notifications, in place of the gmock mock of the C++ tests.
    #[derive(Default)]
    struct RecordingObserver {
        /// The `has_new_schemas` of each update.
        updates: RefCell<Vec<bool>>,
        ready_calls: Cell<usize>,
    }

    impl RecordingObserver {
        /// Returns the updates since the last call, and clears them.
        fn take_updates(&self) -> Vec<bool> {
            std::mem::take(&mut *self.updates.borrow_mut())
        }
    }

    impl SchemaRegistryObserver for RecordingObserver {
        fn on_schema_registry_updated(&self, has_new_schemas: bool) {
            self.updates.borrow_mut().push(has_new_schemas);
        }

        fn on_schema_registry_ready(&self) {
            self.ready_calls.set(self.ready_calls.get() + 1);
        }
    }

    fn extension(id: &str) -> PolicyNamespace {
        PolicyNamespace::new(PolicyDomain::Extensions, id)
    }

    fn has_schema(map: &SchemaMap, ns: &PolicyNamespace) -> bool {
        map.get_schema(ns).is_some()
    }

    fn same_schema_map(first: &SchemaMap, second: &SchemaMap) -> bool {
        let mut added = PolicyNamespaceList::new();
        let mut removed = PolicyNamespaceList::new();
        first.get_changes(second, &mut removed, &mut added);
        added.is_empty() && removed.is_empty()
    }

    #[test]
    fn notifications() {
        let schema = test_schema();
        let observer = Rc::new(RecordingObserver::default());
        let registry = SchemaRegistry::new();
        registry.add_observer(&observer);

        assert!(!has_schema(&registry.schema_map(), &extension("abc")));

        registry.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), vec![true]);

        // Re-registering also notifies, because the schema might have changed.
        registry.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), vec![true]);
        assert!(has_schema(&registry.schema_map(), &extension("abc")));

        registry.unregister_component(&extension("abc"));
        assert_eq!(observer.take_updates(), vec![false]);
        assert!(!has_schema(&registry.schema_map(), &extension("abc")));

        // Registering several components at once issues only one notification.
        let mut components = ComponentMap::new();
        components.insert("abc".to_owned(), schema.clone());
        components.insert("def".to_owned(), schema.clone());
        components.insert("xyz".to_owned(), schema);
        registry.register_components(PolicyDomain::Extensions, &components);
        assert_eq!(observer.take_updates(), vec![true]);

        registry.remove_observer(&observer);
    }

    #[test]
    fn is_ready() {
        let registry = SchemaRegistry::new();
        let observer = Rc::new(RecordingObserver::default());
        registry.add_observer(&observer);

        assert!(!registry.is_ready());

        registry.set_extensions_domains_ready();
        registry.set_domain_ready(PolicyDomain::ExtensionInstall);
        assert_eq!(observer.ready_calls.get(), 0);
        assert!(!registry.is_ready());

        registry.set_domain_ready(PolicyDomain::Chrome);
        assert_eq!(observer.ready_calls.get(), 1);
        assert!(registry.is_ready());

        registry.set_domain_ready(PolicyDomain::Chrome);
        assert_eq!(observer.ready_calls.get(), 1);
        assert!(registry.is_ready());

        let combined = CombinedSchemaRegistry::new();
        assert!(combined.is_ready());

        registry.remove_observer(&observer);
    }

    #[test]
    fn combined() {
        let schema = test_schema();
        let observer = Rc::new(RecordingObserver::default());
        let registry1 = Rc::new(SchemaRegistry::new());
        let registry2 = Rc::new(SchemaRegistry::new());
        let combined = CombinedSchemaRegistry::new();
        combined.add_observer(&observer);

        registry1.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        // Starting to track a registry notifies when it comes with new schemas.
        combined.track(&registry1);
        assert_eq!(observer.take_updates(), vec![true]);

        // Adding a new empty registry does not notify.
        combined.track(&registry2);
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        // Adding the same component to the combined registry itself notifies.
        combined.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), vec![true]);

        // Adding components to the sub-registries notifies.
        registry2.register_component(&extension("def"), &schema);
        assert_eq!(observer.take_updates(), vec![true]);

        // If the same component is published in two sub-registries, the combined
        // registry publishes one of them.
        registry1.register_component(&extension("def"), &schema);
        assert_eq!(observer.take_updates(), vec![true]);

        let map = combined.schema_map();
        assert_eq!(map.get_domains().len(), 1);
        assert_eq!(
            map.get_components(PolicyDomain::Extensions)
                .map(|components| components.len()),
            Some(2)
        );
        assert!(has_schema(&map, &extension("abc")));
        assert!(has_schema(&map, &extension("def")));
        assert!(!has_schema(&map, &extension("xyz")));

        registry1.unregister_component(&extension("abc"));
        assert_eq!(observer.take_updates(), vec![false]);
        // Still registered at the combined registry.
        assert!(has_schema(&combined.schema_map(), &extension("abc")));

        combined.unregister_component(&extension("abc"));
        assert_eq!(observer.take_updates(), vec![false]);
        // Now it's gone.
        assert!(!has_schema(&combined.schema_map(), &extension("abc")));

        registry1.unregister_component(&extension("def"));
        assert_eq!(observer.take_updates(), vec![false]);
        // Still registered at registry2.
        assert!(has_schema(&combined.schema_map(), &extension("def")));

        registry2.unregister_component(&extension("def"));
        assert_eq!(observer.take_updates(), vec![false]);
        // Now it's gone.
        assert!(!has_schema(&combined.schema_map(), &extension("def")));

        registry1.register_component(&PolicyNamespace::new(PolicyDomain::Chrome, ""), &schema);
        registry2.register_component(&extension("hij"), &schema);
        assert_eq!(observer.take_updates(), vec![true, true]);

        // Untracking registry1 does not notify, because it contains no
        // components other than the Chrome one.
        drop(registry1);
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        drop(registry2);
        assert_eq!(observer.take_updates(), vec![false]);

        combined.remove_observer(&observer);
    }

    #[test]
    fn combined_destroyed_after_tracked() {
        let schema = test_schema();
        let observer = Rc::new(RecordingObserver::default());
        let combined = CombinedSchemaRegistry::new();
        let registry = Rc::new(SchemaRegistry::new());
        combined.add_observer(&observer);

        registry.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        combined.track(&registry);
        assert_eq!(observer.take_updates(), vec![true]);

        combined.remove_observer(&observer);

        // Destroy the tracked registry before the combined registry.
        drop(registry);
        drop(combined);
    }

    #[test]
    fn combined_destroyed_before_tracked() {
        let schema = test_schema();
        let observer = Rc::new(RecordingObserver::default());
        let registry = Rc::new(SchemaRegistry::new());
        let combined = CombinedSchemaRegistry::new();
        combined.add_observer(&observer);

        registry.register_component(&extension("abc"), &schema);
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        combined.track(&registry);
        assert_eq!(observer.take_updates(), vec![true]);

        combined.remove_observer(&observer);

        // Destroy the combined registry before the tracked registry.
        drop(combined);
        drop(registry);
    }

    #[test]
    fn forwarding_schema_registry() {
        let registry = Rc::new(SchemaRegistry::new());
        let forwarding = ForwardingSchemaRegistry::new(&registry);
        let observer = Rc::new(RecordingObserver::default());
        forwarding.add_observer(&observer);

        assert!(!registry.is_ready());
        assert!(!forwarding.is_ready());

        // They always have the same schema map.
        assert!(same_schema_map(
            &registry.schema_map(),
            &forwarding.schema_map()
        ));

        registry.register_component(&extension("abc"), &Schema::default());
        assert_eq!(observer.take_updates(), vec![true]);
        assert!(same_schema_map(
            &registry.schema_map(),
            &forwarding.schema_map()
        ));

        registry.unregister_component(&extension("abc"));
        assert_eq!(observer.take_updates(), vec![false]);
        assert!(same_schema_map(
            &registry.schema_map(),
            &forwarding.schema_map()
        ));

        // No notifications for these calls.
        assert!(!registry.is_ready());
        assert!(!forwarding.is_ready());

        registry.set_extensions_domains_ready();
        registry.set_domain_ready(PolicyDomain::ExtensionInstall);
        assert!(!registry.is_ready());
        assert!(!forwarding.is_ready());

        registry.set_domain_ready(PolicyDomain::Chrome);
        assert!(registry.is_ready());
        assert!(forwarding.is_ready());
        assert_eq!(observer.ready_calls.get(), 1);
        assert!(same_schema_map(
            &registry.schema_map(),
            &forwarding.schema_map()
        ));
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        forwarding.set_extensions_domains_ready();
        forwarding.set_domain_ready(PolicyDomain::Chrome);
        forwarding.set_domain_ready(PolicyDomain::ExtensionInstall);
        assert!(forwarding.is_ready());

        // The same schema map is kept when the wrapped registry is gone, and no
        // notifications are expected then either.
        let schema_map = registry.schema_map();
        drop(registry);
        assert!(same_schema_map(&schema_map, &forwarding.schema_map()));
        assert_eq!(observer.take_updates(), Vec::<bool>::new());

        forwarding.remove_observer(&observer);
    }

    #[test]
    fn forwarding_schema_registry_readiness() {
        let registry = Rc::new(SchemaRegistry::new());
        let forwarding_1 = ForwardingSchemaRegistry::new(&registry);
        assert!(!registry.is_ready());
        assert!(!forwarding_1.is_ready());

        // Once the wrapped registry is ready, the forwarding registry is too.
        registry.set_all_domains_ready();
        assert!(registry.is_ready());
        assert!(forwarding_1.is_ready());

        // The wrapped registry was ready when this forwarding registry was made,
        // so this one is ready at once.
        let forwarding_2 = ForwardingSchemaRegistry::new(&registry);
        assert!(forwarding_2.is_ready());

        // Destroying the wrapped registry does not change the readiness.
        drop(registry);
        assert!(forwarding_1.is_ready());
        assert!(forwarding_2.is_ready());
    }

    #[test]
    fn unregister_before_register() {
        let registry = SchemaRegistry::new();
        registry.unregister_component(&extension(""));
        registry.unregister_component(&PolicyNamespace::new(PolicyDomain::SigninExtensions, ""));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the Chrome domain has no component to unregister")]
    fn unregister_chrome_before_register_is_a_dcheck() {
        let registry = SchemaRegistry::new();
        registry.unregister_component(&PolicyNamespace::new(PolicyDomain::Chrome, ""));
    }

    #[test]
    #[should_panic(expected = "unregistering a component that is not registered")]
    fn combined_unregister_of_unknown_component_is_fatal() {
        // The C++ calls NOTREACHED() here, which is fatal in every build.
        let combined = CombinedSchemaRegistry::new();
        combined.unregister_component(&extension("never-registered"));
    }
}
