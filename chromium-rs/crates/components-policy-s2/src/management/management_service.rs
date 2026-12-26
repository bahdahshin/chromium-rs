// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/management/management_service.{h,cc}`,
//! for Linux.
//!
//! The C++ `ManagementStatusProvider` is a base class with a virtual
//! `FetchAuthority()`. Here it is a trait: the provided methods hold the cache
//! logic, and each provider implements `provider_cache()` and
//! `fetch_authority()`. Providers are shared with `Rc`, so the service and
//! its pending fetches can refer to them.
//!
//! The C++ `ManagementService` is a class whose virtual methods have empty
//! base implementations. It is a struct here, and the base behaviour is the
//! method body.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use components_prefs_s1::persistent_pref_store::PersistentPrefStore;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::Value;
use components_prefs_s2::pref_service::PrefService;
use ui_base_s1::image_model::ImageModel;
use ui_gfx_s1::image::Image;

/// `policy::ManagementAuthorityTrustworthiness`. The values are logged, so the
/// order of the variants is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ManagementAuthorityTrustworthiness {
    /// No management authority found.
    None = 0,
    /// Local device management authority.
    Low = 1,
    /// Non-local management authority.
    Trusted = 2,
    /// Cryptographically verifiable policy source, e.g. CBCM, ChromeOS.
    FullyTrusted = 3,
}

impl ManagementAuthorityTrustworthiness {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FullyTrusted;
}

/// `policy::EnterpriseManagementAuthority`: a set of bit flags. C++ stores it
/// in an `int` and can convert any `int` to it, so this is a wrapper and not
/// an enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct EnterpriseManagementAuthority(pub i32);

impl EnterpriseManagementAuthority {
    pub const NONE: Self = Self(0);
    /// Local GPO or registry, /etc files, local root profile.
    pub const COMPUTER_LOCAL: Self = Self(1 << 0);
    /// AD joined.
    pub const DOMAIN_LOCAL: Self = Self(1 << 1);
    /// MDM, GSuite user.
    pub const CLOUD: Self = Self(1 << 2);
    /// Azure AD, CBCM, CrosEnrolled.
    pub const CLOUD_DOMAIN: Self = Self(1 << 3);
}

/// `policy::CacheRefreshCallback`: receives the previous and the new
/// trustworthiness.
pub type CacheRefreshCallback =
    Box<dyn FnOnce(ManagementAuthorityTrustworthiness, ManagementAuthorityTrustworthiness)>;

/// The result of one provider: the provider and the authority it fetched.
pub type ProviderAuthority = (
    Rc<dyn ManagementStatusProvider>,
    EnterpriseManagementAuthority,
);

/// The callback of `FetchAuthorityAsync`.
pub type FetchAuthorityCallback = Box<dyn FnOnce(ProviderAuthority)>;

/// Where a provider's cached authority is kept.
enum CacheStore {
    /// A read-write cache, in a `PrefService` that the caller owns. The
    /// reference is not owning, as the C++ `raw_ptr` is not.
    PrefService(Option<Weak<PrefService>>),
    /// A read-only cache, used before a `PrefService` is available.
    PrefStore(Rc<dyn PersistentPrefStore>),
}

/// The cache state that the C++ `ManagementStatusProvider` base class holds.
pub struct ProviderCache {
    cache_pref_name: String,
    cache: RefCell<CacheStore>,
    /// Authority fetched by `get_authority_or_fetch_blocking` before a
    /// `PrefService` was available to cache it.
    fetched_authority: Cell<Option<EnterpriseManagementAuthority>>,
}

impl ProviderCache {
    /// `ManagementStatusProvider(cache_pref_name)`. An empty name means the
    /// provider has no cache.
    pub fn new(cache_pref_name: &str) -> Self {
        ProviderCache {
            cache_pref_name: cache_pref_name.to_owned(),
            cache: RefCell::new(CacheStore::PrefService(None)),
            fetched_authority: Cell::new(None),
        }
    }

    /// `ManagementStatusProvider::cache_pref_name()`.
    pub fn cache_pref_name(&self) -> &str {
        &self.cache_pref_name
    }

    /// `ManagementStatusProvider::RequiresCache()`.
    pub fn requires_cache(&self) -> bool {
        !self.cache_pref_name.is_empty()
    }

    /// Whether a `PrefService` cache is set and still alive.
    fn has_live_pref_service(&self) -> bool {
        matches!(
            &*self.cache.borrow(),
            CacheStore::PrefService(Some(weak)) if weak.strong_count() > 0
        )
    }

    /// `ManagementStatusProvider::GetCachedAuthority()`.
    pub fn get_cached_authority(&self) -> Option<EnterpriseManagementAuthority> {
        if let Some(authority) = self.fetched_authority.get() {
            return Some(authority);
        }
        // The borrow ends before the service is read.
        let prefs = match &*self.cache.borrow() {
            CacheStore::PrefService(weak) => weak.as_ref().and_then(Weak::upgrade),
            CacheStore::PrefStore(_) => None,
        };
        if let Some(prefs) = prefs {
            if prefs.has_pref_path(&self.cache_pref_name) {
                return Some(EnterpriseManagementAuthority(
                    prefs.get_integer(&self.cache_pref_name),
                ));
            }
        }
        let store = match &*self.cache.borrow() {
            CacheStore::PrefStore(store) => Some(store.clone()),
            CacheStore::PrefService(_) => None,
        };
        if let Some(store) = store {
            if let Some(Value::Int(value)) = store.get_value(&self.cache_pref_name) {
                return Some(EnterpriseManagementAuthority(value));
            }
        }
        None
    }

    /// `ManagementStatusProvider::UpdateCache()`. Needs a `PrefService` cache,
    /// as the C++ `DCHECK` does. Without one, nothing is written.
    pub fn update_cache(&self, authority: EnterpriseManagementAuthority) {
        let prefs = match &*self.cache.borrow() {
            CacheStore::PrefService(Some(weak)) => weak.upgrade(),
            _ => None,
        };
        match prefs {
            Some(prefs) => prefs.set_integer(&self.cache_pref_name, authority.0),
            None => debug_assert!(
                false,
                "A PrefService is required to refresh the management status provider cache."
            ),
        }
    }
}

/// `policy::ManagementStatusProvider`: one source of management information.
pub trait ManagementStatusProvider {
    /// The cache state of the base class.
    fn provider_cache(&self) -> &ProviderCache;

    /// `FetchAuthority()`: the authority now, which may block on I/O. It is
    /// never cached.
    fn fetch_authority(&self) -> EnterpriseManagementAuthority;

    /// `FetchAuthorityAsync()`. The default runs `fetch_authority` now and
    /// posts the reply to `task_queue`, so the reply runs later on the same
    /// queue, as in C++. The reply is skipped if `this` is gone by then.
    ///
    /// Providers that hold state of their own can override it.
    fn fetch_authority_async(
        &self,
        this: Weak<dyn ManagementStatusProvider>,
        task_queue: &TaskQueue,
        callback: FetchAuthorityCallback,
    ) {
        let authority = self.fetch_authority();
        task_queue.post(move || {
            if let Some(provider) = this.upgrade() {
                callback((provider, authority));
            }
        });
    }

    /// `ManagementStatusProvider::cache_pref_name()`.
    fn cache_pref_name(&self) -> &str {
        self.provider_cache().cache_pref_name()
    }

    /// `ManagementStatusProvider::RequiresCache()`.
    fn requires_cache(&self) -> bool {
        self.provider_cache().requires_cache()
    }

    /// `ManagementStatusProvider::GetAuthority()`: the cached value if the
    /// provider has a cache, else the fetched value.
    fn get_authority(&self) -> EnterpriseManagementAuthority {
        if !self.requires_cache() {
            return self.fetch_authority();
        }
        self.provider_cache()
            .get_cached_authority()
            .unwrap_or(EnterpriseManagementAuthority::NONE)
    }

    /// `ManagementStatusProvider::GetAuthorityOrFetchBlocking()`. If the
    /// provider has a cache and no value is cached yet, the authority is
    /// fetched now and cached. This may block.
    fn get_authority_or_fetch_blocking(&self) -> EnterpriseManagementAuthority {
        if !self.requires_cache() {
            return self.fetch_authority();
        }
        if let Some(cached) = self.provider_cache().get_cached_authority() {
            return cached;
        }
        let authority = self.fetch_authority();
        let cache = self.provider_cache();
        if cache.has_live_pref_service() {
            cache.update_cache(authority);
        } else {
            // Cached by `use_pref_service_as_cache` once a service is set.
            cache.fetched_authority.set(Some(authority));
        }
        authority
    }

    /// `ManagementStatusProvider::UpdateCache()`.
    fn update_cache(&self, authority: EnterpriseManagementAuthority) {
        self.provider_cache().update_cache(authority);
    }

    /// `ManagementStatusProvider::UsePrefStoreAsCache()`.
    fn use_pref_store_as_cache(&self, pref_store: Rc<dyn PersistentPrefStore>) {
        debug_assert!(
            self.requires_cache(),
            "This management status provider does not support caching"
        );
        *self.provider_cache().cache.borrow_mut() = CacheStore::PrefStore(pref_store);
    }

    /// `ManagementStatusProvider::UsePrefServiceAsCache()`. `None` detaches the
    /// cache, and forgets the value fetched without one.
    fn use_pref_service_as_cache(&self, prefs: Option<&Rc<PrefService>>) {
        debug_assert!(
            self.requires_cache(),
            "This management status provider does not support caching"
        );
        let cache = self.provider_cache();
        *cache.cache.borrow_mut() = CacheStore::PrefService(prefs.map(Rc::downgrade));
        match prefs {
            Some(_) => {
                if let Some(authority) = cache.fetched_authority.get() {
                    cache.update_cache(authority);
                    cache.fetched_authority.set(None);
                }
            }
            None => cache.fetched_authority.set(None),
        }
    }
}

/// `policy::ManagementService::Observer`. Both methods do nothing by default.
pub trait ManagementServiceObserver {
    /// `OnEnterpriseLabelUpdated()`.
    fn on_enterprise_label_updated(&self) {}
    /// `OnEnterpriseLogoUpdatedForBrowser()`.
    fn on_enterprise_logo_updated_for_browser(&self) {}
}

/// The results of the providers of one refresh, and the function that runs
/// once all of them have replied.
struct BarrierState {
    remaining: usize,
    results: Vec<ProviderAuthority>,
    done: Option<Box<dyn FnOnce(Vec<ProviderAuthority>)>>,
}

/// `base::BarrierCallback`: runs `done` with all results, once `count` of
/// them have arrived.
#[derive(Clone)]
struct Barrier(Rc<RefCell<BarrierState>>);

impl Barrier {
    fn new(count: usize, done: Box<dyn FnOnce(Vec<ProviderAuthority>)>) -> Self {
        Barrier(Rc::new(RefCell::new(BarrierState {
            remaining: count,
            results: Vec::new(),
            done: Some(done),
        })))
    }

    fn add(&self, result: ProviderAuthority) {
        let finished = {
            let mut state = self.0.borrow_mut();
            state.results.push(result);
            state.remaining = state.remaining.saturating_sub(1);
            if state.remaining == 0 {
                state
                    .done
                    .take()
                    .map(|done| (done, std::mem::take(&mut state.results)))
            } else {
                None
            }
        };
        // Runs with no borrow held, since `done` may call back in.
        if let Some((done, results)) = finished {
            done(results);
        }
    }
}

/// `policy::ManagementService`: reports how the entity is managed.
pub struct ManagementService {
    observers: ObserverList<dyn ManagementServiceObserver>,
    management_authorities_for_testing: Cell<Option<i32>>,
    management_status_providers: RefCell<Vec<Rc<dyn ManagementStatusProvider>>>,
    /// Where the replies of `fetch_authority_async` run.
    task_queue: TaskQueue,
    weak_self: Weak<ManagementService>,
}

impl ManagementService {
    /// `ManagementService(providers)`. `task_queue` is the sequence that the
    /// replies of the providers run on.
    pub fn new(
        providers: Vec<Rc<dyn ManagementStatusProvider>>,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| ManagementService {
            observers: ObserverList::default(),
            management_authorities_for_testing: Cell::new(None),
            management_status_providers: RefCell::new(providers),
            task_queue,
            weak_self: weak.clone(),
        })
    }

    /// `UsePrefServiceAsCache()`: sets `prefs` as a read-write cache for each
    /// provider that has one.
    pub fn use_pref_service_as_cache(&self, prefs: Option<&Rc<PrefService>>) {
        for provider in self.management_status_providers.borrow().iter() {
            if provider.requires_cache() {
                provider.use_pref_service_as_cache(prefs);
            }
        }
    }

    /// `UsePrefStoreAsCache()`: sets `pref_store` as a read-only cache, for
    /// use before a `PrefService` is available.
    pub fn use_pref_store_as_cache(&self, pref_store: Rc<dyn PersistentPrefStore>) {
        for provider in self.management_status_providers.borrow().iter() {
            if provider.requires_cache() {
                provider.use_pref_store_as_cache(pref_store.clone());
            }
        }
    }

    /// `RefreshCache()`: fetches the authority of each provider that has a
    /// cache, updates the caches, and calls `callback` with the trustworthiness
    /// before and after. The service must outlive the callback.
    pub fn refresh_cache(&self, callback: Option<CacheRefreshCallback>) {
        let caching: Vec<Rc<dyn ManagementStatusProvider>> = self
            .management_status_providers
            .borrow()
            .iter()
            .filter(|provider| provider.requires_cache())
            .cloned()
            .collect();
        if caching.is_empty() {
            // If no providers require a cache, the state remains unchanged.
            if let Some(callback) = callback {
                let previous = self.get_management_authority_trustworthiness();
                callback(previous, previous);
            }
            return;
        }
        let previous = self.get_management_authority_trustworthiness();
        let weak = self.weak_self.clone();
        let barrier = Barrier::new(
            caching.len(),
            Box::new(move |results| {
                if let Some(service) = weak.upgrade() {
                    service.on_auth_fetched(callback, previous, results);
                }
            }),
        );
        for provider in caching {
            let barrier = barrier.clone();
            provider.fetch_authority_async(
                Rc::downgrade(&provider),
                &self.task_queue,
                Box::new(move |result| barrier.add(result)),
            );
        }
    }

    /// `OnAuthFetched()`: updates the caches with the fetched authorities, then
    /// reports the trustworthiness.
    fn on_auth_fetched(
        &self,
        callback: Option<CacheRefreshCallback>,
        previous: ManagementAuthorityTrustworthiness,
        results: Vec<ProviderAuthority>,
    ) {
        for (provider, authority) in results {
            provider.update_cache(authority);
        }
        let next = self.get_management_authority_trustworthiness();
        if let Some(callback) = callback {
            callback(previous, next);
        }
    }

    /// `GetManagementIconForProfile()`. The base class has no icon.
    pub fn get_management_icon_for_profile(&self) -> Option<&ImageModel> {
        None
    }

    /// `GetManagementIconForBrowser()`. The base class has no icon.
    pub fn get_management_icon_for_browser(&self) -> Option<&Image> {
        None
    }

    /// `HasManagementAuthority()`: whether `authority` is actively managed.
    pub fn has_management_authority(&self, authority: EnterpriseManagementAuthority) -> bool {
        (self.get_management_authorities() & authority.0) != 0
    }

    /// `GetManagementAuthorityTrustworthiness()`: the highest trustworthiness
    /// of the active management authorities.
    pub fn get_management_authority_trustworthiness(&self) -> ManagementAuthorityTrustworthiness {
        if self.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN) {
            return ManagementAuthorityTrustworthiness::FullyTrusted;
        }
        if self.has_management_authority(EnterpriseManagementAuthority::CLOUD) {
            return ManagementAuthorityTrustworthiness::Trusted;
        }
        if self.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL) {
            return ManagementAuthorityTrustworthiness::Trusted;
        }
        if self.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL) {
            return ManagementAuthorityTrustworthiness::Low;
        }
        ManagementAuthorityTrustworthiness::None
    }

    /// `GetManagementAuthorityTrustworthinessForPolicyLoading()`. The Windows
    /// branch of C++ that skips the Azure AD provider is not ported, so this
    /// is the general trustworthiness.
    pub fn get_management_authority_trustworthiness_for_policy_loading(
        &self,
    ) -> ManagementAuthorityTrustworthiness {
        self.get_management_authority_trustworthiness_for_policy_loading_impl(false)
    }

    /// `GetOrFetchManagementAuthorityTrustworthinessForPolicyLoading()`. The
    /// C++ `AssertBlockingAllowed()` check is not ported.
    pub fn get_or_fetch_management_authority_trustworthiness_for_policy_loading(
        &self,
    ) -> ManagementAuthorityTrustworthiness {
        self.get_management_authority_trustworthiness_for_policy_loading_impl(true)
    }

    /// `GetManagementAuthorityTrustworthinessForPolicyLoadingImpl()`. On Linux
    /// C++ returns the general trustworthiness, whatever `fetch_if_not_cached`
    /// is: the Windows branch that uses it is not ported.
    fn get_management_authority_trustworthiness_for_policy_loading_impl(
        &self,
        _fetch_if_not_cached: bool,
    ) -> ManagementAuthorityTrustworthiness {
        self.get_management_authority_trustworthiness()
    }

    /// `GetManagementAuthorities()`: the bit set of the active authorities.
    fn get_management_authorities(&self) -> i32 {
        if let Some(authorities) = self.management_authorities_for_testing.get() {
            return authorities;
        }
        let mut result = 0;
        for provider in self.management_status_providers.borrow().iter() {
            result |= provider.get_authority().0;
        }
        result
    }

    /// `IsManaged()`: whether there is any management authority at all.
    pub fn is_managed(&self) -> bool {
        self.get_management_authority_trustworthiness() > ManagementAuthorityTrustworthiness::None
    }

    /// `IsAccountManaged()`: whether the signed in account is managed.
    pub fn is_account_managed(&self) -> bool {
        self.has_management_authority(EnterpriseManagementAuthority::CLOUD)
    }

    /// `IsBrowserManaged()`: whether the whole browser is managed.
    pub fn is_browser_managed(&self) -> bool {
        self.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN)
            || self.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL)
            || self.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL)
    }

    /// `management_authorities_for_testing()`.
    pub fn management_authorities_for_testing(&self) -> Option<i32> {
        self.management_authorities_for_testing.get()
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn ManagementServiceObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn ManagementServiceObserver>) {
        self.observers.remove(observer);
    }

    /// `SetManagementAuthoritiesForTesting()`.
    pub fn set_management_authorities_for_testing(&self, management_authorities: i32) {
        self.management_authorities_for_testing
            .set(Some(management_authorities));
    }

    /// `ClearManagementAuthoritiesForTesting()`.
    pub fn clear_management_authorities_for_testing(&self) {
        self.management_authorities_for_testing.set(None);
    }

    /// `SetManagementStatusProviderForTesting()`.
    pub fn set_management_status_provider_for_testing(
        &self,
        providers: Vec<Rc<dyn ManagementStatusProvider>>,
    ) {
        self.set_management_status_provider(providers);
    }

    /// `TriggerPolicyStatusChangedForTesting()`. The base class does nothing.
    pub fn trigger_policy_status_changed_for_testing(&self) {}

    /// `SetBrowserManagementIconForTesting()`. The base class does nothing.
    pub fn set_browser_management_icon_for_testing(&self, _management_icon: &Image) {}

    /// `RegisterLocalStatePrefs()`. On Linux no preference is registered: the
    /// C++ code registers names for Windows, macOS and Android only.
    pub fn register_local_state_prefs(_registry: &PrefRegistrySimple) {}

    /// `SetManagementStatusProvider()`. Protected in C++, public here for
    /// subclasses in other crates.
    pub fn set_management_status_provider(&self, providers: Vec<Rc<dyn ManagementStatusProvider>>) {
        *self.management_status_providers.borrow_mut() = providers;
    }

    /// `AddManagementStatusProvider()`.
    pub fn add_management_status_provider(&self, provider: Rc<dyn ManagementStatusProvider>) {
        self.management_status_providers.borrow_mut().push(provider);
    }

    /// `NotifyEnterpriseLabelUpdated()`.
    pub fn notify_enterprise_label_updated(&self) {
        self.observers
            .notify(|observer| observer.on_enterprise_label_updated());
    }

    /// `NotifyEnterpriseLogoForBrowserUpdated()`.
    pub fn notify_enterprise_logo_for_browser_updated(&self) {
        self.observers
            .notify(|observer| observer.on_enterprise_logo_updated_for_browser());
    }

    /// `management_status_providers()`.
    pub fn management_status_providers(&self) -> Ref<'_, Vec<Rc<dyn ManagementStatusProvider>>> {
        self.management_status_providers.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::persistent_pref_store::{PrefReadError, ReadErrorDelegate};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s1::Dict;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::collections::BTreeMap;

    const PREF_NAME: &str = "pref_name";

    /// An in-memory user pref store that the tests read and write.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            self.values
                .borrow_mut()
                .retain(|key, _| !key.starts_with(prefix));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A `PrefService` whose user store is `store`, with `PREF_NAME` registered.
    fn make_prefs(store: Rc<MemoryPrefStore>) -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(PREF_NAME, Value::Int(0), 0, RegisteredPrefType::Other);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        factory.create(registry)
    }

    /// A provider whose fetched authority is fixed.
    struct TestManagementStatusProvider {
        cache: ProviderCache,
        authority: EnterpriseManagementAuthority,
    }

    impl TestManagementStatusProvider {
        fn new(cache_pref_name: &str, authority: EnterpriseManagementAuthority) -> Rc<Self> {
            Rc::new(TestManagementStatusProvider {
                cache: ProviderCache::new(cache_pref_name),
                authority,
            })
        }
    }

    impl ManagementStatusProvider for TestManagementStatusProvider {
        fn provider_cache(&self) -> &ProviderCache {
            &self.cache
        }

        fn fetch_authority(&self) -> EnterpriseManagementAuthority {
            self.authority
        }
    }

    /// A provider that keeps its async fetch until `run_callback` is called.
    struct AsyncTestManagementStatusProvider {
        cache: ProviderCache,
        authority: EnterpriseManagementAuthority,
        pending: RefCell<Option<(Weak<dyn ManagementStatusProvider>, FetchAuthorityCallback)>>,
    }

    impl AsyncTestManagementStatusProvider {
        fn new(cache_pref_name: &str, authority: EnterpriseManagementAuthority) -> Rc<Self> {
            Rc::new(AsyncTestManagementStatusProvider {
                cache: ProviderCache::new(cache_pref_name),
                authority,
                pending: RefCell::new(None),
            })
        }

        fn run_callback(&self) {
            let pending = self.pending.borrow_mut().take();
            if let Some((this, callback)) = pending {
                if let Some(provider) = this.upgrade() {
                    callback((provider, self.authority));
                }
            }
        }
    }

    impl ManagementStatusProvider for AsyncTestManagementStatusProvider {
        fn provider_cache(&self) -> &ProviderCache {
            &self.cache
        }

        fn fetch_authority(&self) -> EnterpriseManagementAuthority {
            self.authority
        }

        fn fetch_authority_async(
            &self,
            this: Weak<dyn ManagementStatusProvider>,
            _task_queue: &TaskQueue,
            callback: FetchAuthorityCallback,
        ) {
            *self.pending.borrow_mut() = Some((this, callback));
        }
    }

    /// `ScopedManagementServiceOverrideForTesting`: sets the authorities and
    /// restores the previous setting when dropped.
    struct ScopedOverride<'a> {
        service: &'a ManagementService,
        previous: Option<i32>,
    }

    impl<'a> ScopedOverride<'a> {
        fn new(service: &'a ManagementService, authorities: EnterpriseManagementAuthority) -> Self {
            let previous = service.management_authorities_for_testing();
            service.set_management_authorities_for_testing(authorities.0);
            ScopedOverride { service, previous }
        }
    }

    impl Drop for ScopedOverride<'_> {
        fn drop(&mut self) {
            match self.previous {
                Some(authorities) => self
                    .service
                    .set_management_authorities_for_testing(authorities),
                None => self.service.clear_management_authorities_for_testing(),
            }
        }
    }

    /// The result of a refresh: the trustworthiness before and after.
    type RefreshResult = Rc<
        RefCell<
            Option<(
                ManagementAuthorityTrustworthiness,
                ManagementAuthorityTrustworthiness,
            )>,
        >,
    >;

    fn refresh_callback(result: &RefreshResult) -> CacheRefreshCallback {
        let result = result.clone();
        Box::new(move |previous, next| {
            *result.borrow_mut() = Some((previous, next));
        })
    }

    #[test]
    fn scoped_management_service_override_for_testing() {
        let service = ManagementService::new(vec![], TaskQueue::default());
        assert!(!service.is_managed());
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::CLOUD));
        assert_eq!(
            ManagementAuthorityTrustworthiness::None,
            service.get_management_authority_trustworthiness()
        );

        {
            let _override_1 =
                ScopedOverride::new(&service, EnterpriseManagementAuthority::CLOUD_DOMAIN);
            assert!(service.is_managed());
            assert!(service.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN));
            assert_eq!(
                ManagementAuthorityTrustworthiness::FullyTrusted,
                service.get_management_authority_trustworthiness()
            );
            {
                let _override_2 =
                    ScopedOverride::new(&service, EnterpriseManagementAuthority::CLOUD);
                assert!(service.is_managed());
                assert!(service.has_management_authority(EnterpriseManagementAuthority::CLOUD));
                assert_eq!(
                    ManagementAuthorityTrustworthiness::Trusted,
                    service.get_management_authority_trustworthiness()
                );
            }
            assert!(service.is_managed());
            assert!(service.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN));
            assert_eq!(
                ManagementAuthorityTrustworthiness::FullyTrusted,
                service.get_management_authority_trustworthiness()
            );
        }

        assert!(!service.is_managed());
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::CLOUD));
        assert_eq!(
            ManagementAuthorityTrustworthiness::None,
            service.get_management_authority_trustworthiness()
        );
    }

    #[test]
    fn load_cached_values() {
        let queue = TaskQueue::default();
        let store = Rc::new(MemoryPrefStore::default());
        let prefs = make_prefs(store.clone());
        prefs.set_integer(PREF_NAME, EnterpriseManagementAuthority::CLOUD.0);

        let providers: Vec<Rc<dyn ManagementStatusProvider>> = vec![
            TestManagementStatusProvider::new(
                PREF_NAME,
                EnterpriseManagementAuthority::CLOUD_DOMAIN,
            ),
            TestManagementStatusProvider::new("", EnterpriseManagementAuthority::COMPUTER_LOCAL),
        ];
        let service = ManagementService::new(providers, queue.clone());
        service.use_pref_store_as_cache(store);
        assert!(service.has_management_authority(EnterpriseManagementAuthority::CLOUD));
        assert!(service.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL));
        assert_eq!(
            service.get_management_authority_trustworthiness(),
            ManagementAuthorityTrustworthiness::Trusted
        );

        service.use_pref_service_as_cache(Some(&prefs));
        let result: RefreshResult = Rc::new(RefCell::new(None));
        service.refresh_cache(Some(refresh_callback(&result)));
        queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some((
                ManagementAuthorityTrustworthiness::Trusted,
                ManagementAuthorityTrustworthiness::FullyTrusted
            ))
        );
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::CLOUD));
        assert!(service.has_management_authority(EnterpriseManagementAuthority::COMPUTER_LOCAL));
        assert!(service.has_management_authority(EnterpriseManagementAuthority::CLOUD_DOMAIN));
        assert!(!service.has_management_authority(EnterpriseManagementAuthority::DOMAIN_LOCAL));
        assert_eq!(
            service.get_management_authority_trustworthiness(),
            ManagementAuthorityTrustworthiness::FullyTrusted
        );
    }

    #[test]
    fn async_refresh_cache() {
        let queue = TaskQueue::default();
        let prefs = make_prefs(Rc::new(MemoryPrefStore::default()));
        prefs.set_integer(PREF_NAME, EnterpriseManagementAuthority::NONE.0);

        let provider1 =
            AsyncTestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        let providers: Vec<Rc<dyn ManagementStatusProvider>> = vec![provider1.clone()];
        let service = ManagementService::new(providers, queue.clone());
        service.use_pref_service_as_cache(Some(&prefs));

        let result: RefreshResult = Rc::new(RefCell::new(None));
        service.refresh_cache(Some(refresh_callback(&result)));
        assert_eq!(
            service.get_management_authority_trustworthiness(),
            ManagementAuthorityTrustworthiness::None
        );
        assert_eq!(*result.borrow(), None);

        provider1.run_callback();
        queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some((
                ManagementAuthorityTrustworthiness::None,
                ManagementAuthorityTrustworthiness::Trusted
            ))
        );
        assert_eq!(
            service.get_management_authority_trustworthiness(),
            ManagementAuthorityTrustworthiness::Trusted
        );
    }

    #[test]
    fn refresh_cache_weak_ptr_safety() {
        let queue = TaskQueue::default();
        let prefs = make_prefs(Rc::new(MemoryPrefStore::default()));
        prefs.set_integer(PREF_NAME, EnterpriseManagementAuthority::NONE.0);

        let provider1 =
            AsyncTestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        let providers: Vec<Rc<dyn ManagementStatusProvider>> = vec![provider1];
        let service = ManagementService::new(providers, queue.clone());
        service.use_pref_service_as_cache(Some(&prefs));

        let result: RefreshResult = Rc::new(RefCell::new(None));
        service.refresh_cache(Some(refresh_callback(&result)));
        drop(service);
        queue.run_until_idle();
        assert_eq!(*result.borrow(), None);
    }

    #[test]
    fn get_authority_or_fetch_blocking_uses_cache() {
        let store = Rc::new(MemoryPrefStore::default());
        store.set_value(
            PREF_NAME,
            Value::Int(EnterpriseManagementAuthority::NONE.0),
            0,
        );
        let provider =
            TestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        provider.use_pref_store_as_cache(store);
        // The cached value is used, even if it is stale.
        assert_eq!(
            provider.get_authority_or_fetch_blocking(),
            EnterpriseManagementAuthority::NONE
        );
    }

    #[test]
    fn get_authority_or_fetch_blocking_updates_cache() {
        let prefs = make_prefs(Rc::new(MemoryPrefStore::default()));
        let provider =
            TestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        provider.use_pref_service_as_cache(Some(&prefs));
        assert_eq!(
            provider.get_authority_or_fetch_blocking(),
            EnterpriseManagementAuthority::CLOUD
        );
        assert_eq!(
            prefs.get_integer(PREF_NAME),
            EnterpriseManagementAuthority::CLOUD.0
        );
    }

    #[test]
    fn get_authority_or_fetch_blocking_updates_cache_once_pref_service_is_set() {
        let prefs = make_prefs(Rc::new(MemoryPrefStore::default()));
        let provider =
            TestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        // Nothing is cached, e.g. on first run before Local State is created.
        assert_eq!(
            provider.get_authority_or_fetch_blocking(),
            EnterpriseManagementAuthority::CLOUD
        );
        assert!(!prefs.has_pref_path(PREF_NAME));

        // The fetched authority is cached in memory until a `PrefService` is set.
        assert_eq!(
            provider.get_authority(),
            EnterpriseManagementAuthority::CLOUD
        );
        assert_eq!(
            provider.get_authority_or_fetch_blocking(),
            EnterpriseManagementAuthority::CLOUD
        );
        provider.use_pref_service_as_cache(Some(&prefs));
        assert_eq!(
            prefs.get_integer(PREF_NAME),
            EnterpriseManagementAuthority::CLOUD.0
        );
    }

    #[test]
    fn status_provider_clear_cache_without_prefs() {
        let provider =
            TestManagementStatusProvider::new(PREF_NAME, EnterpriseManagementAuthority::CLOUD);
        assert_eq!(
            provider.get_authority_or_fetch_blocking(),
            EnterpriseManagementAuthority::CLOUD
        );
        assert_eq!(
            provider.get_authority(),
            EnterpriseManagementAuthority::CLOUD
        );
        // Detaching or clearing the cache resets the in-memory fetched authority.
        provider.use_pref_service_as_cache(None);
        assert_eq!(
            provider.get_authority(),
            EnterpriseManagementAuthority::NONE
        );
    }

    #[test]
    fn observers_are_notified() {
        struct Counting(Cell<i32>);
        impl ManagementServiceObserver for Counting {
            fn on_enterprise_label_updated(&self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let service = ManagementService::new(vec![], TaskQueue::default());
        let observer: Rc<dyn ManagementServiceObserver> = Rc::new(Counting(Cell::new(0)));
        service.add_observer(&observer);
        service.notify_enterprise_label_updated();
        service.remove_observer(&observer);
        service.notify_enterprise_label_updated();
        assert!(service.get_management_icon_for_profile().is_none());
        assert!(service.get_management_icon_for_browser().is_none());
    }

    #[test]
    fn barrier_runs_done_once_with_all_results() {
        let seen: Rc<RefCell<BTreeMap<usize, i32>>> = Rc::new(RefCell::new(BTreeMap::new()));
        let sink = seen.clone();
        let barrier = Barrier::new(
            2,
            Box::new(move |results| {
                sink.borrow_mut().insert(0, results.len() as i32);
            }),
        );
        let provider: Rc<dyn ManagementStatusProvider> =
            TestManagementStatusProvider::new("", EnterpriseManagementAuthority::NONE);
        barrier.add((provider.clone(), EnterpriseManagementAuthority::NONE));
        assert!(seen.borrow().is_empty());
        barrier.add((provider, EnterpriseManagementAuthority::CLOUD));
        assert_eq!(seen.borrow().get(&0), Some(&2));
    }
}
