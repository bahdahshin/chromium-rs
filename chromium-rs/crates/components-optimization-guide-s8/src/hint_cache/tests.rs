// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/hint_cache_unittest.cc`.
//!
//! The C++ tests use a real database in a temporary directory. Here the
//! database is an in-memory fake. It answers each call with a callback that
//! runs later, when the test runs the pending work, as the task environment
//! does in C++. The data stays in the fake when the store is created again,
//! as it stays on disk.
//!
//! Every test of the C++ `TEST_P` runs with and without a store, as the
//! `WithPersistentStore` instantiation does. Tests that need a store return at
//! once without one.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::optimization_guide::proto::common_types::Duration as ProtoDuration;
use chromium_proto::components::optimization_guide::proto::hint_cache::StoreEntry;
use chromium_proto::components::optimization_guide::proto::hints::{
    GetHintsResponse, Hint, KeyRepresentation, Optimization, OptimizationType, PageHint,
};
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};
use components_omnibox_s1::store_update_data::StoreUpdateData;
use components_update_client_s1::version::Version;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::HintCache;
use crate::optimization_guide_store::{OptimizationGuideStore, WeakOptimizationGuideStore};

/// The entries of the fake database, by key.
type EntryMap = BTreeMap<Vec<u8>, StoreEntry>;

/// The state of the fake database.
#[derive(Default)]
struct DbState {
    entries: EntryMap,
    /// The callbacks of the calls that are not answered yet, in order.
    pending: VecDeque<Box<dyn FnOnce()>>,
}

type Handle = Rc<RefCell<DbState>>;

/// The fake database. It writes at once, and answers later.
struct FakeDb(Handle);

impl FakeDb {
    /// Runs `callback` when the test runs the pending work.
    fn defer(&self, callback: impl FnOnce() + 'static) {
        self.0.borrow_mut().pending.push_back(Box::new(callback));
    }

    /// The entries whose keys pass `filter`.
    fn matching(&self, filter: &KeyFilter) -> EntryMap {
        self.0
            .borrow()
            .entries
            .iter()
            .filter(|(key, _)| filter(key))
            .map(|(key, entry)| (key.clone(), entry.clone()))
            .collect()
    }
}

impl ProtoDatabase<StoreEntry, StoreEntry> for FakeDb {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.defer(move || callback(InitStatus::Ok));
    }

    fn init_with_options(&mut self, _options: &SimpleOptions, callback: InitStatusCallback) {
        self.defer(move || callback(InitStatus::Ok));
    }

    fn update_entries(
        &mut self,
        save: KeyEntryVector<StoreEntry>,
        remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        {
            let mut state = self.0.borrow_mut();
            for key in remove {
                state.entries.remove(&key);
            }
            state.entries.extend(save);
        }
        self.defer(move || callback(true));
    }

    fn update_entries_with_remove_filter(
        &mut self,
        save: KeyEntryVector<StoreEntry>,
        filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        {
            let mut state = self.0.borrow_mut();
            state.entries.retain(|key, _| !filter(key));
            state.entries.extend(save);
        }
        self.defer(move || callback(true));
    }

    fn load_entries(&mut self, _callback: InternalLoadCallback<StoreEntry>) {
        panic!("the store does not load entries without keys");
    }

    fn load_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadCallback<StoreEntry>,
    ) {
        panic!("the store does not load entries without keys");
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        _key_filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadCallback<StoreEntry>,
    ) {
        panic!("the store does not load entries without keys");
    }

    fn load_keys_and_entries(&mut self, _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>) {
        panic!("the store uses a filter");
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
    ) {
        let data = self.matching(filter);
        self.defer(move || callback(true, Some(data)));
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        _filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
    ) {
        panic!("the store does not pass a prefix");
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        _start: &[u8],
        _end: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
    ) {
        panic!("the store does not load ranges");
    }

    fn load_keys_and_entries_while(
        &mut self,
        _start: &[u8],
        _controller: &KeyIteratorController,
        _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
    ) {
        panic!("the store does not iterate");
    }

    fn load_keys(&mut self, _callback: LoadKeysCallback) {
        panic!("the store uses load_keys_and_entries_with_filter");
    }

    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<StoreEntry>) {
        let entry = self.0.borrow().entries.get(key).cloned();
        self.defer(move || callback(true, entry));
    }

    fn destroy(&mut self, callback: DestroyCallback) {
        self.0.borrow_mut().entries.clear();
        self.defer(move || callback(true));
    }
}

/// The fixture of `HintCacheTest`.
struct Fixture {
    clock: TestClock,
    db: Handle,
    store: Option<OptimizationGuideStore>,
    hint_cache: Option<HintCache>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            clock: TestClock::default(),
            db: Handle::default(),
            store: None,
            hint_cache: None,
        }
    }

    /// `RunUntilIdle`: runs the pending database work until none is left.
    fn run_until_idle(&self) {
        loop {
            let next = self.db.borrow_mut().pending.pop_front();
            match next {
                Some(callback) => callback(),
                None => break,
            }
        }
    }

    /// Runs the pending database work, one callback at a time, until `done`
    /// holds. Fails if the work runs out first.
    fn wait_for(&self, done: impl Fn() -> bool) {
        loop {
            if done() {
                return;
            }
            let next = self.db.borrow_mut().pending.pop_front();
            match next {
                Some(callback) => callback(),
                None => panic!("the operation did not finish"),
            }
        }
    }

    fn hint_cache(&self) -> &HintCache {
        self.hint_cache
            .as_ref()
            .expect("the hint cache was not created")
    }

    /// `CreateAndInitializeHintCache`: creates the store, if the test has one,
    /// and the cache, and waits for the cache to be initialized.
    fn create_and_initialize_hint_cache(
        &mut self,
        backed: bool,
        memory_cache_size: usize,
        purge_existing_data: bool,
    ) {
        self.store = backed.then(|| {
            OptimizationGuideStore::new(
                Box::new(FakeDb(self.db.clone())),
                Histograms::default(),
                Rc::new(self.clock.clone()),
            )
        });
        let store_weak: Option<WeakOptimizationGuideStore> =
            self.store.as_ref().map(OptimizationGuideStore::as_weak);
        self.hint_cache = Some(HintCache::new(store_weak, memory_cache_size));

        let initialized = Rc::new(Cell::new(false));
        let flag = initialized.clone();
        self.hint_cache()
            .initialize(purge_existing_data, Box::new(move || flag.set(true)));
        self.wait_for(|| initialized.get());
        self.hint_cache()
            .set_clock_for_testing(Rc::new(self.clock.clone()));
    }

    /// `DestroyHintCache`: destroys the cache and the store. The data stays in
    /// the fake database.
    fn destroy_hint_cache(&mut self) {
        self.hint_cache = None;
        self.store = None;
        self.run_until_idle();
    }

    /// `UpdateComponentHints`: writes the component data, and waits for it.
    fn update_component_hints(&self, component_data: Option<Box<StoreUpdateData>>) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        self.hint_cache()
            .update_component_hints(component_data, Box::new(move || flag.set(true)));
        self.wait_for(|| done.get());
    }

    /// `UpdateFetchedHintsAndWait`.
    fn update_fetched_hints_and_wait(
        &self,
        get_hints_response: GetHintsResponse,
        stored_time: Time,
        hosts_fetched: &BTreeSet<String>,
        urls_fetched: &BTreeSet<GURL>,
    ) {
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        self.hint_cache().update_fetched_hints(
            get_hints_response,
            stored_time,
            hosts_fetched,
            urls_fetched,
            Box::new(move || flag.set(true)),
        );
        self.wait_for(|| done.get());
    }

    /// `LoadHint`: loads the hint for `host`, and waits for the callback. Returns
    /// the hint that the callback got.
    fn load_hint(&self, host: &str) -> Option<Hint> {
        let loaded: Rc<RefCell<Option<Hint>>> = Rc::new(RefCell::new(None));
        let called = Rc::new(Cell::new(false));
        let (loaded_in_callback, called_in_callback) = (loaded.clone(), called.clone());
        self.hint_cache().load_hint(
            host,
            Box::new(move |hint| {
                *loaded_in_callback.borrow_mut() = hint.cloned();
                called_in_callback.set(true);
            }),
        );
        self.wait_for(|| called.get());
        let result = loaded.borrow_mut().take();
        result
    }

    /// `MoveClockForwardBy`.
    fn move_clock_forward_by(&self, delta: TimeDelta) {
        self.clock.advance(delta);
        self.run_until_idle();
    }
}

/// Runs `case` with and without a persistent store.
fn both(case: fn(bool)) {
    case(true);
    case(false);
}

/// `GetHostDomainOrg`.
fn get_host_domain_org(index: usize) -> String {
    format!("host.domain{index}.org")
}

/// The spec of `url`, which is ASCII.
fn spec(url: &GURL) -> String {
    String::from_utf8(url.spec().to_vec()).expect("a URL spec is ASCII")
}

/// A set of the hosts.
fn hosts(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

/// A set of the URLs.
fn urls(items: &[GURL]) -> BTreeSet<GURL> {
    items.iter().cloned().collect()
}

/// A host hint without page hints.
fn host_hint(key: &str) -> Hint {
    Hint {
        key: Some(key.to_owned()),
        key_representation: Some(KeyRepresentation::HOST),
        ..Default::default()
    }
}

/// A host hint with one page hint.
fn host_hint_with_page_hint(key: &str) -> Hint {
    Hint {
        page_hints: vec![PageHint {
            page_pattern: Some("page pattern".to_owned()),
            ..Default::default()
        }],
        ..host_hint(key)
    }
}

/// `CreateHintForURL`: a URL-keyed hint, with an optional cache duration.
fn create_hint_for_url(url: &GURL, cache_duration_in_secs: Option<i64>) -> Hint {
    Hint {
        key: Some(spec(url)),
        key_representation: Some(KeyRepresentation::FULL_URL),
        max_cache_duration: cache_duration_in_secs.map(|seconds| ProtoDuration {
            seconds: Some(seconds),
            ..Default::default()
        }),
        page_hints: vec![PageHint {
            page_pattern: Some("whatever/*".to_owned()),
            allowlisted_optimizations: vec![Optimization {
                optimization_type: Some(OptimizationType::PERFORMANCE_HINTS),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A response with the given hints.
fn response(hints: Vec<Hint>) -> GetHintsResponse {
    GetHintsResponse {
        hints,
        ..Default::default()
    }
}

/// The update data of the cache, for the test that passes it when there is a
/// store. Without a store the cache gets no update data.
fn update_data_for(
    backed: bool,
    update: &mut Option<Box<StoreUpdateData>>,
) -> Option<&mut StoreUpdateData> {
    if backed {
        update.as_deref_mut()
    } else {
        None
    }
}

/// Moves a host hint for each of `keys` into `update`.
fn move_host_hints(update: &mut StoreUpdateData, clock: &TestClock, keys: &[&str]) {
    for key in keys {
        update.move_hint_into_update_data(host_hint(key), clock);
    }
}

/// The three hints of most tests, in one component version.
const DOMAIN_KEYS: [&str; 3] = [
    "subdomain.domain.org",
    "host.domain.org",
    "otherhost.subdomain.domain.org",
];

/// A component version for the tests.
fn version(text: &str) -> Version {
    Version::parse(text)
}

#[test]
fn component_update() {
    both(case_component_update);
}

fn case_component_update(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, 5, false);

    let mut update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("2.0.0"))
        .expect("the update data");
    move_host_hints(&mut update_data, &fixture.clock, &DOMAIN_KEYS);
    fixture.update_component_hints(Some(update_data));

    // Not matched
    assert!(!fixture.hint_cache().has_hint("domain.org"));
    assert!(!fixture.hint_cache().has_hint("othersubdomain.domain.org"));

    // Matched
    assert!(fixture
        .hint_cache()
        .has_hint("otherhost.subdomain.domain.org"));
    assert!(fixture.hint_cache().has_hint("host.domain.org"));
    assert!(fixture.hint_cache().has_hint("subdomain.domain.org"));
}

#[test]
fn component_update_with_same_version_ignored() {
    both(case_component_update_with_same_version_ignored);
}

fn case_component_update_with_same_version_ignored(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, 5, false);

    let update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("2.0.0"))
        .expect("the update data");
    fixture.update_component_hints(Some(update_data));

    assert!(fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("2.0.0"))
        .is_none());
}

#[test]
fn component_update_with_earlier_version_ignored() {
    both(case_component_update_with_earlier_version_ignored);
}

fn case_component_update_with_earlier_version_ignored(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, 5, false);

    let update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("2.0.0"))
        .expect("the update data");
    fixture.update_component_hints(Some(update_data));

    assert!(fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("1.0.0"))
        .is_none());
}

#[test]
fn component_update_with_later_version_processed() {
    both(case_component_update_with_later_version_processed);
}

fn case_component_update_with_later_version_processed(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, 5, false);

    let mut update_data_1 = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("1.0.0"))
        .expect("the update data");
    move_host_hints(&mut update_data_1, &fixture.clock, &DOMAIN_KEYS);
    fixture.update_component_hints(Some(update_data_1));

    // Not matched
    assert!(!fixture.hint_cache().has_hint("domain.org"));
    assert!(!fixture.hint_cache().has_hint("othersubdomain.domain.org"));

    // Matched
    assert!(fixture
        .hint_cache()
        .has_hint("otherhost.subdomain.domain.org"));
    assert!(fixture.hint_cache().has_hint("host.domain.org"));
    assert!(fixture.hint_cache().has_hint("subdomain.domain.org"));

    let mut update_data_2 = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("2.0.0"))
        .expect("the update data");
    move_host_hints(
        &mut update_data_2,
        &fixture.clock,
        &[
            "subdomain.domain2.org",
            "host.domain2.org",
            "otherhost.subdomain.domain2.org",
        ],
    );
    fixture.update_component_hints(Some(update_data_2));

    // Not matched
    assert!(!fixture
        .hint_cache()
        .has_hint("otherhost.subdomain.domain.org"));
    assert!(!fixture.hint_cache().has_hint("host.subdomain.domain.org"));
    assert!(!fixture
        .hint_cache()
        .has_hint("subhost.host.subdomain.domain.org"));
    assert!(!fixture.hint_cache().has_hint("domain2.org"));
    assert!(!fixture.hint_cache().has_hint("othersubdomain.domain2.org"));

    // Matched
    assert!(fixture
        .hint_cache()
        .has_hint("otherhost.subdomain.domain2.org"));
    assert!(fixture.hint_cache().has_hint("subdomain.domain2.org"));
    assert!(fixture.hint_cache().has_hint("host.domain2.org"));
}

#[test]
fn component_hints_available_after_restart() {
    both(case_component_hints_available_after_restart);
}

fn case_component_hints_available_after_restart(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    for i in 0..2 {
        fixture.create_and_initialize_hint_cache(backed, 5, false);

        let update_data = fixture
            .hint_cache()
            .maybe_create_update_data_for_component_hints(&version("2.0.0"));
        if i == 0 {
            let mut update_data = update_data.expect("the update data");
            move_host_hints(&mut update_data, &fixture.clock, &DOMAIN_KEYS);
            fixture.update_component_hints(Some(update_data));
        } else {
            assert!(update_data.is_none());
        }

        // Not matched
        assert!(!fixture.hint_cache().has_hint("domain.org"));
        assert!(!fixture.hint_cache().has_hint("othersubdomain.domain.org"));

        // Matched
        assert!(fixture
            .hint_cache()
            .has_hint("otherhost.subdomain.domain.org"));
        assert!(fixture.hint_cache().has_hint("host.domain.org"));
        assert!(fixture.hint_cache().has_hint("subdomain.domain.org"));

        fixture.destroy_hint_cache();
    }
}

#[test]
fn component_hints_updatable_after_restart_with_purge() {
    both(case_component_hints_updatable_after_restart_with_purge);
}

fn case_component_hints_updatable_after_restart_with_purge(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    for _ in 0..2 {
        fixture.create_and_initialize_hint_cache(backed, 5, true);

        let mut update_data = fixture
            .hint_cache()
            .maybe_create_update_data_for_component_hints(&version("2.0.0"))
            .expect("the update data");
        move_host_hints(&mut update_data, &fixture.clock, &DOMAIN_KEYS);
        fixture.update_component_hints(Some(update_data));

        // Not matched
        assert!(!fixture.hint_cache().has_hint("domain.org"));
        assert!(!fixture.hint_cache().has_hint("othersubdomain.domain.org"));

        // Matched
        assert!(fixture
            .hint_cache()
            .has_hint("otherhost.subdomain.domain.org"));
        assert!(fixture.hint_cache().has_hint("host.domain.org"));
        assert!(fixture.hint_cache().has_hint("subdomain.domain.org"));

        fixture.destroy_hint_cache();
    }
}

#[test]
fn component_hints_not_retained_after_restart_with_purge() {
    both(case_component_hints_not_retained_after_restart_with_purge);
}

fn case_component_hints_not_retained_after_restart_with_purge(backed: bool) {
    if !backed {
        return;
    }

    let mut fixture = Fixture::new();
    for i in 0..2 {
        fixture.create_and_initialize_hint_cache(backed, 5, true);

        let update_data = fixture
            .hint_cache()
            .maybe_create_update_data_for_component_hints(&version("2.0.0"));
        if i == 0 {
            let mut update_data = update_data.expect("the update data");
            move_host_hints(&mut update_data, &fixture.clock, &DOMAIN_KEYS);
            fixture.update_component_hints(Some(update_data));
        } else {
            assert!(update_data.is_some());
        }

        // Not matched
        assert!(!fixture.hint_cache().has_hint("domain.org"));
        assert!(!fixture.hint_cache().has_hint("othersubdomain.domain.org"));

        // Maybe matched
        let should_match = i == 0;
        assert_eq!(
            fixture
                .hint_cache()
                .has_hint("otherhost.subdomain.domain.org"),
            should_match
        );
        assert_eq!(
            fixture.hint_cache().has_hint("subdomain.domain.org"),
            should_match
        );
        assert_eq!(
            fixture.hint_cache().has_hint("host.domain.org"),
            should_match
        );

        fixture.destroy_hint_cache();
    }
}

#[test]
fn test_memory_cache_least_recently_used_purge() {
    both(case_test_memory_cache_least_recently_used_purge);
}

fn case_test_memory_cache_least_recently_used_purge(backed: bool) {
    if !backed {
        return;
    }

    const TEST_HINT_COUNT: usize = 10;
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("1.0.0"))
        .expect("the update data");
    for i in 0..TEST_HINT_COUNT {
        update_data.move_hint_into_update_data(host_hint(&get_host_domain_org(i)), &fixture.clock);
    }
    fixture.update_component_hints(Some(update_data));

    for i in (0..TEST_HINT_COUNT).rev() {
        let host = get_host_domain_org(i);
        assert!(fixture.hint_cache().has_hint(&host));
        let loaded = fixture.load_hint(&host).expect("the loaded hint");
        assert_eq!(loaded.key(), host);
    }

    for i in 0..TEST_HINT_COUNT {
        let host = get_host_domain_org(i);
        if i < MEMORY_CACHE_SIZE {
            let hint = fixture
                .hint_cache()
                .get_host_keyed_hint_if_loaded(&host)
                .expect("the hint is in memory");
            assert_eq!(get_host_domain_org(i), hint.key());
        } else {
            assert!(fixture
                .hint_cache()
                .get_host_keyed_hint_if_loaded(&host)
                .is_none());
        }
        assert!(fixture.hint_cache().has_hint(&host));
    }
}

#[test]
fn test_host_not_in_cache() {
    both(case_test_host_not_in_cache);
}

fn case_test_host_not_in_cache(backed: bool) {
    if !backed {
        return;
    }

    const TEST_HINT_COUNT: usize = 10;
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("1.0.0"))
        .expect("the update data");
    for i in 0..TEST_HINT_COUNT {
        update_data.move_hint_into_update_data(host_hint(&get_host_domain_org(i)), &fixture.clock);
    }
    fixture.update_component_hints(Some(update_data));

    assert!(!fixture
        .hint_cache()
        .has_hint(&get_host_domain_org(TEST_HINT_COUNT)));
}

#[test]
fn test_memory_cache_load_callback() {
    both(case_test_memory_cache_load_callback);
}

fn case_test_memory_cache_load_callback(backed: bool) {
    if !backed {
        return;
    }

    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .maybe_create_update_data_for_component_hints(&version("1.0.0"))
        .expect("the update data");
    let hint_key = "subdomain.domain.org";
    update_data.move_hint_into_update_data(host_hint(hint_key), &fixture.clock);
    fixture.update_component_hints(Some(update_data));

    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("subdomain.domain.org")
        .is_none());
    let loaded = fixture.load_hint("subdomain.domain.org");
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("subdomain.domain.org")
        .is_some());

    let loaded = loaded.expect("the loaded hint");
    assert_eq!(hint_key, loaded.key());
}

#[test]
fn store_valid_fetched_hints() {
    both(case_store_valid_fetched_hints);
}

fn case_store_valid_fetched_hints(backed: bool) {
    if !backed {
        // Checking the fetched hints update time is not relevant when there is
        // no backing store.
        return;
    }

    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    // Default update time for empty optimization guide store is base::Time().
    assert_eq!(
        fixture.hint_cache().get_fetched_hints_update_time(),
        Time::default()
    );

    let get_hints_response = response(vec![host_hint_with_page_hint("host.domain.org")]);

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        stored_time,
        &hosts(&["host.domain.org"]),
        &BTreeSet::new(),
    );

    // Next update time for hints should be updated.
    assert_eq!(
        fixture.hint_cache().get_fetched_hints_update_time(),
        stored_time
    );
}

#[test]
fn parse_empty_fetched_hints() {
    both(case_parse_empty_fetched_hints);
}

fn case_parse_empty_fetched_hints(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let stored_time = fixture.clock.now() + TimeDelta::from_days(1);
    fixture.update_fetched_hints_and_wait(
        response(Vec::new()),
        stored_time,
        &hosts(&["host.domain.org"]),
        &BTreeSet::new(),
    );

    // Empty Fetched Hints causes the metadata entry to be updated if store is
    // available.
    if backed {
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            stored_time
        );
    } else {
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            Time::default()
        );
        // Fetched hosts should still have an entry despite not getting a hint
        // back for it.
        assert!(fixture.hint_cache().has_hint("host.domain.org"));
    }
}

#[test]
fn store_valid_fetched_hints_with_server_provided_expiry_time() {
    both(case_store_valid_fetched_hints_with_server_provided_expiry_time);
}

fn case_store_valid_fetched_hints_with_server_provided_expiry_time(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    const FETCHED_HINT_EXPIRATION_SECS: i64 = 60;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    // Default update time for empty optimization guide store is base::Time().
    assert_eq!(
        fixture.hint_cache().get_fetched_hints_update_time(),
        Time::default()
    );

    // Set server-provided expiration time.
    let hint = Hint {
        max_cache_duration: Some(ProtoDuration {
            seconds: Some(FETCHED_HINT_EXPIRATION_SECS),
            ..Default::default()
        }),
        ..host_hint_with_page_hint("host.domain.org")
    };

    let stored_time = fixture.clock.now();
    let navigation_url = gurl("https://foo.com");
    fixture.update_fetched_hints_and_wait(
        response(vec![hint]),
        stored_time,
        &hosts(&["host.domain.org"]),
        &urls(&[navigation_url]),
    );

    if backed {
        // Next update time for hints should be updated.
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            stored_time
        );
    } else {
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            Time::default()
        );
    }

    // Should be loaded right when response is received.
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("host.domain.org")
        .is_some());

    // Set time so hint should be expired.
    fixture.move_clock_forward_by(TimeDelta::from_secs(FETCHED_HINT_EXPIRATION_SECS + 1));
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("host.domain.org")
        .is_none());
}

#[test]
fn store_valid_fetched_hints_with_default_expiry_time() {
    both(case_store_valid_fetched_hints_with_default_expiry_time);
}

fn case_store_valid_fetched_hints_with_default_expiry_time(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    // Default update time for empty optimization guide store is base::Time().
    assert_eq!(
        fixture.hint_cache().get_fetched_hints_update_time(),
        Time::default()
    );

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        response(vec![host_hint_with_page_hint("host.domain.org")]),
        stored_time,
        &hosts(&["host.domain.org"]),
        &BTreeSet::new(),
    );

    if backed {
        // Next update time for hints should be updated.
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            stored_time
        );
    } else {
        assert_eq!(
            fixture.hint_cache().get_fetched_hints_update_time(),
            Time::default()
        );
    }

    // Should be loaded right when response is received.
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("host.domain.org")
        .is_some());

    // Set time so hint should be expired.
    fixture.move_clock_forward_by(
        components_omnibox_s1::store_update_data::MAX_STORE_DURATION + TimeDelta::from_secs(1),
    );
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded("host.domain.org")
        .is_none());
}

#[test]
fn cache_valid_url_keyed_hint() {
    both(case_cache_valid_url_keyed_hint);
}

fn case_cache_valid_url_keyed_hint(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let url = gurl("https://whatever.com/r/werd");

    let mut hints = vec![create_hint_for_url(&url, None)];

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    assert!(fixture.hint_cache().get_url_keyed_hint(&url).is_some());
}

#[test]
fn url_keyed_hint_expired() {
    both(case_url_keyed_hint_expired);
}

fn case_url_keyed_hint_expired(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let url = gurl("https://whatever.com/r/werd");
    let cache_duration_in_secs = 60;

    let mut hints = vec![create_hint_for_url(&url, Some(cache_duration_in_secs))];

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    assert!(fixture.hint_cache().get_url_keyed_hint(&url).is_some());

    fixture.move_clock_forward_by(TimeDelta::from_secs(cache_duration_in_secs + 1));
    assert!(fixture.hint_cache().get_url_keyed_hint(&url).is_none());
}

#[test]
fn purge_expired_fetched_hints() {
    both(case_purge_expired_fetched_hints);
}

fn case_purge_expired_fetched_hints(backed: bool) {
    if !backed {
        // Purging expired fetched hints is only really relevant for when there
        // is a backing store.
        return;
    }

    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let _update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default())
        .expect("the update data");

    let cache_duration_in_secs = 60;

    let host = "shouldpurge.com";
    let host2 = "notpurged.com";
    let get_hints_response = response(vec![
        Hint {
            max_cache_duration: Some(ProtoDuration {
                seconds: Some(cache_duration_in_secs),
                ..Default::default()
            }),
            ..host_hint_with_page_hint(host)
        },
        Hint {
            max_cache_duration: Some(ProtoDuration {
                seconds: Some(cache_duration_in_secs * 2),
                ..Default::default()
            }),
            ..host_hint_with_page_hint(host2)
        },
    ]);

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        stored_time,
        &hosts(&["shouldpurge.com", "notpurged.com"]),
        &BTreeSet::new(),
    );
    assert!(fixture.hint_cache().has_hint("shouldpurge.com"));
    assert!(fixture.hint_cache().has_hint("notpurged.com"));

    fixture.move_clock_forward_by(TimeDelta::from_secs(cache_duration_in_secs + 1));

    fixture.hint_cache().purge_expired_fetched_hints();
    fixture.run_until_idle();

    assert!(!fixture.hint_cache().has_hint("shouldpurge.com"));
    assert!(fixture.hint_cache().has_hint("notpurged.com"));
}

#[test]
fn clear_fetched_hints() {
    both(case_clear_fetched_hints);
}

fn case_clear_fetched_hints(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let url = gurl("https://whatever.com/r/werd");
    let cache_duration_in_secs = 60;

    let mut hints = vec![create_hint_for_url(&url, Some(cache_duration_in_secs))];

    let host = "host.com";
    let get_hints_response = response(vec![host_hint_with_page_hint(host)]);

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        stored_time,
        &hosts(&["host.com"]),
        &BTreeSet::new(),
    );
    assert!(fixture.load_hint(host).is_some());

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    assert!(fixture.hint_cache().get_url_keyed_hint(&url).is_some());
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded(host)
        .is_some());

    fixture.hint_cache().clear_fetched_hints();
    assert!(fixture.hint_cache().get_url_keyed_hint(&url).is_none());
    assert!(fixture
        .hint_cache()
        .get_host_keyed_hint_if_loaded(host)
        .is_none());
}

#[test]
fn unsupported_urls_for_url_keyed_hints() {
    both(case_unsupported_urls_for_url_keyed_hints);
}

fn case_unsupported_urls_for_url_keyed_hints(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let https_url = gurl("https://whatever.com/r/werd");
    let http_url = gurl("http://werd.com/werd/");
    let file_url = gurl("file://dog.png");
    let chrome_url = gurl("chrome://dog.png");
    let auth_url = gurl("https://username:password@www.example.com/");

    let mut hints = vec![
        create_hint_for_url(&https_url, None),
        create_hint_for_url(&http_url, None),
        create_hint_for_url(&file_url, None),
        create_hint_for_url(&chrome_url, None),
        create_hint_for_url(&auth_url, None),
    ];

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    assert!(fixture
        .hint_cache()
        .get_url_keyed_hint(&https_url)
        .is_some());
    assert!(fixture.hint_cache().get_url_keyed_hint(&http_url).is_some());
    assert!(fixture.hint_cache().get_url_keyed_hint(&file_url).is_none());
    assert!(fixture
        .hint_cache()
        .get_url_keyed_hint(&chrome_url)
        .is_none());
    assert!(fixture.hint_cache().get_url_keyed_hint(&auth_url).is_none());
}

#[test]
fn urls_with_no_url_keyed_hints() {
    both(case_urls_with_no_url_keyed_hints);
}

fn case_urls_with_no_url_keyed_hints(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let https_url_without_hint = gurl("https://whatever.com/r/nohint");
    let https_url_without_hint_has_fragment = gurl("https://whatever.com/r/nohint#123");
    let https_url_with_hint = gurl("https://whatever.com/r/hint");
    let https_url_unseen = gurl("https://unseen.com/new");
    let file_url = gurl("file://dog.png");
    let chrome_url = gurl("chrome://dog.png");
    let auth_url = gurl("https://username:password@www.example.com/");

    let mut hints = vec![create_hint_for_url(&https_url_with_hint, None)];

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    // Add the url without hint to the url-keyed cache via UpdateFetchedHints.
    let get_hints_response = response(vec![host_hint_with_page_hint("host.com")]);

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        stored_time,
        &hosts(&["host.com"]),
        &urls(&[https_url_without_hint]),
    );

    assert!(fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_with_hint));
    assert!(fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_without_hint_has_fragment));
    assert!(!fixture.hint_cache().has_url_keyed_entry_for_url(&file_url));
    assert!(!fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&chrome_url));
    assert!(!fixture.hint_cache().has_url_keyed_entry_for_url(&auth_url));
    assert!(!fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_unseen));
}

#[test]
fn process_hints_no_update_data() {
    both(case_process_hints_no_update_data);
}

fn case_process_hints_no_update_data(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let hint = Hint {
        page_hints: vec![PageHint {
            page_pattern: Some("foo.org/*/one/".to_owned()),
            ..Default::default()
        }],
        ..host_hint("whatever.com")
    };

    let mut hints = vec![hint];

    assert_eq!(
        fixture
            .hint_cache()
            .process_and_cache_hints(&mut hints, None),
        !backed
    );
}

#[test]
fn process_hints_with_no_page_hints_or_allowlisted_optimizations_and_update_data() {
    both(case_process_hints_with_no_page_hints_or_allowlisted_optimizations_and_update_data);
}

fn case_process_hints_with_no_page_hints_or_allowlisted_optimizations_and_update_data(
    backed: bool,
) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut hints = vec![host_hint("whatever.com")];

    let mut update_data = Some(StoreUpdateData::create_component_store_update_data(
        &version("1.0.0"),
    ));
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));
    if backed {
        // Verify there is 1 store entries: 1 for the metadata entry.
        let entries = update_data
            .as_mut()
            .and_then(|data| data.take_update_entries())
            .expect("the update entries");
        assert_eq!(entries.len(), 1);
    }
}

#[test]
fn process_hints_with_no_page_hints_but_has_allowlisted_optimizations_and_update_data() {
    both(case_process_hints_with_no_page_hints_but_has_allowlisted_optimizations_and_update_data);
}

fn case_process_hints_with_no_page_hints_but_has_allowlisted_optimizations_and_update_data(
    backed: bool,
) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let hint = Hint {
        allowlisted_optimizations: vec![Optimization {
            optimization_type: Some(OptimizationType::DEFER_ALL_SCRIPT),
            ..Default::default()
        }],
        ..host_hint("whatever.com")
    };

    let mut hints = vec![hint];

    let mut update_data = Some(StoreUpdateData::create_component_store_update_data(
        &version("1.0.0"),
    ));
    assert!(fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));
    if backed {
        // Verify there is 1 store entries: 1 for the metadata entry plus the 1
        // added hint entry.
        let entries = update_data
            .as_mut()
            .and_then(|data| data.take_update_entries())
            .expect("the update entries");
        assert_eq!(entries.len(), 2);
    }
}

#[test]
fn process_hints_with_page_hints_and_update_data() {
    both(case_process_hints_with_page_hints_and_update_data);
}

fn case_process_hints_with_page_hints_and_update_data(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let hint = Hint {
        page_hints: vec![PageHint {
            page_pattern: Some("foo.org/*/one/".to_owned()),
            ..Default::default()
        }],
        ..host_hint("foo.org")
    };
    let no_page_hints_hint = host_hint("nopagehints.com");

    let mut hints = vec![hint, no_page_hints_hint];

    let mut update_data = Some(StoreUpdateData::create_component_store_update_data(
        &version("1.0.0"),
    ));
    assert!(fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));
    if backed {
        // Verify there are 2 store entries: 1 for the metadata entry plus
        // the 1 added hint entry.
        let entries = update_data
            .as_mut()
            .and_then(|data| data.take_update_entries())
            .expect("the update entries");
        assert_eq!(entries.len(), 2);
    }
}

#[test]
fn remove_hints_for_urls() {
    both(case_remove_hints_for_urls);
}

fn case_remove_hints_for_urls(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let cache_duration_in_secs = 60;
    let host = "host.com";
    let url = gurl("https://bar.com/r/baz");

    let get_hints_response = response(vec![
        create_hint_for_url(&url, Some(cache_duration_in_secs)),
        host_hint_with_page_hint(host),
    ]);

    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        fixture.clock.now(),
        &hosts(&[host]),
        &urls(std::slice::from_ref(&url)),
    );
    assert!(fixture.hint_cache().has_hint(host));
    assert!(fixture.hint_cache().has_url_keyed_entry_for_url(&url));

    fixture
        .hint_cache()
        .remove_hints_for_urls(&urls(&[url.clone(), gurl(host)]));
    assert!(fixture.hint_cache().has_hint(host));
    assert!(!fixture.hint_cache().has_url_keyed_entry_for_url(&url));
}

#[test]
fn remove_hints_for_hosts() {
    both(case_remove_hints_for_hosts);
}

fn case_remove_hints_for_hosts(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let cache_duration_in_secs = 60;
    let host = "host.com";
    let url = gurl("https://bar.com/r/baz");

    let get_hints_response = response(vec![
        create_hint_for_url(&url, Some(cache_duration_in_secs)),
        host_hint_with_page_hint(host),
    ]);

    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        fixture.clock.now(),
        &hosts(&[host]),
        &urls(std::slice::from_ref(&url)),
    );
    assert!(fixture.hint_cache().has_hint(host));
    assert!(fixture.hint_cache().has_url_keyed_entry_for_url(&url));

    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    fixture.hint_cache().remove_hints_for_hosts(
        Box::new(move || flag.set(true)),
        &hosts(&[spec(&url).as_str(), host]),
    );
    fixture.wait_for(|| done.get());

    assert!(!fixture.hint_cache().has_hint(host));
    assert!(fixture.hint_cache().has_url_keyed_entry_for_url(&url));
}

#[test]
fn urls_with_no_url_keyed_hints_fetched_url_was_fragment() {
    both(case_urls_with_no_url_keyed_hints_fetched_url_was_fragment);
}

fn case_urls_with_no_url_keyed_hints_fetched_url_was_fragment(backed: bool) {
    const MEMORY_CACHE_SIZE: usize = 5;
    let mut fixture = Fixture::new();
    fixture.create_and_initialize_hint_cache(backed, MEMORY_CACHE_SIZE, false);

    let mut update_data = fixture
        .hint_cache()
        .create_update_data_for_fetched_hints(Time::default());
    assert_eq!(update_data.is_some(), backed);

    let https_url_without_hint = gurl("https://whatever.com/r/nohint");
    let https_url_without_hint_has_fragment = gurl("https://whatever.com/r/nohint#123");
    let https_url_unseen = gurl("https://unseen.com/new");
    let file_url = gurl("file://dog.png");
    let chrome_url = gurl("chrome://dog.png");
    let auth_url = gurl("https://username:password@www.example.com/");

    let mut hints = vec![create_hint_for_url(
        &https_url_without_hint_has_fragment,
        None,
    )];

    // Only URL-keyed hint included so there are no hints to store within the
    // update data.
    assert!(!fixture
        .hint_cache()
        .process_and_cache_hints(&mut hints, update_data_for(backed, &mut update_data)));

    // Add the url without hint to the url-keyed cache via UpdateFetchedHints.
    let get_hints_response = response(vec![host_hint_with_page_hint("host.com")]);

    let stored_time = fixture.clock.now();
    fixture.update_fetched_hints_and_wait(
        get_hints_response,
        stored_time,
        &hosts(&["host.com"]),
        &urls(std::slice::from_ref(&https_url_without_hint_has_fragment)),
    );

    assert!(fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_without_hint));
    assert!(fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_without_hint_has_fragment));
    assert!(!fixture.hint_cache().has_url_keyed_entry_for_url(&file_url));
    assert!(!fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&chrome_url));
    assert!(!fixture.hint_cache().has_url_keyed_entry_for_url(&auth_url));
    assert!(!fixture
        .hint_cache()
        .has_url_keyed_entry_for_url(&https_url_unseen));
}
