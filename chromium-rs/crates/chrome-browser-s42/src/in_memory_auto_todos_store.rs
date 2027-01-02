// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/context_hub/auto_todos/in_memory_auto_todos_store.{h,cc}.
//!
//! ## Differences from the C++
//!
//! - `base::Time::Now()` is the clock that the caller passes in. The feature
//!   parameter for the TTL is read once, in [`InMemoryAutoTodosStore::new`], from
//!   the [`FeatureList`] that the caller passes in, as the C++ reads it from the
//!   global feature list in its constructor.
//! - The C++ `base::LRUCache` is [`crate::lru_cache::LruCache`].
//! - A C++ operation callback that is null is not possible here, so the
//!   `if (callback)` checks of the C++ are not needed.

use std::rc::Rc;

use chrome_browser_s24::auto_todo_entry::{AutoTodoData, AutoTodoEntry};
use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, Time, TimeDelta};

use crate::auto_todos_store::{
    AutoTodosStore, AutoTodosStoreObserver, GetAllItemsCallback, OperationCallback,
};
use crate::lru_cache::LruCache;

/// `kMaxEntries`.
const MAX_ENTRIES: usize = 150;

/// `IsExpired()`. An entry without a timestamp never expires.
fn is_expired(entry: &AutoTodoEntry, now: Time, ttl: TimeDelta) -> bool {
    if entry.last_modified_timestamp.is_null() {
        return false;
    }
    (now - entry.last_modified_timestamp) > ttl
}

/// `InMemoryAutoTodosStore`: an in-memory implementation of [`AutoTodosStore`],
/// backed by an LRU cache of 150 entries.
pub struct InMemoryAutoTodosStore {
    observers: ObserverList<dyn AutoTodosStoreObserver>,
    entries: LruCache<String, AutoTodoEntry>,
    next_item_id: i64,
    ttl: TimeDelta,
    clock: Rc<dyn Clock>,
}

impl InMemoryAutoTodosStore {
    /// The C++ default constructor. The TTL comes from `features`, and the
    /// timestamps come from `clock`.
    pub fn new(features: &FeatureList, clock: Rc<dyn Clock>) -> Self {
        Self {
            observers: ObserverList::default(),
            entries: LruCache::new(MAX_ENTRIES),
            next_item_id: 1,
            ttl: chrome_browser_s4::context_hub_features::AUTO_TODOS_CACHE_TTL.get(features),
            clock,
        }
    }

    /// `DeleteExpiredEntriesInternal()`. Returns whether an entry was deleted.
    fn delete_expired_entries_internal(&mut self) -> bool {
        let now = self.clock.now();
        let ttl = self.ttl;
        let before = self.entries.len();
        self.entries.retain(|_, entry| !is_expired(entry, now, ttl));
        self.entries.len() != before
    }

    /// `NotifyAutoTodosChanged()`: the observers get all entries, from the most
    /// recently used one.
    fn notify_auto_todos_changed(&self) {
        let result: Vec<AutoTodoEntry> = self
            .entries
            .iter()
            .map(|(_, entry)| entry.clone())
            .collect();
        self.observers
            .notify(|observer| observer.on_auto_todos_changed(&result));
    }

    /// Gives an id of the form `todo_<n>` to an entry without one.
    fn assign_id_if_empty(&mut self, item: &mut AutoTodoEntry) {
        if item.id.is_empty() {
            item.id = format!("todo_{}", self.next_item_id);
            self.next_item_id += 1;
        }
    }
}

impl AutoTodosStore for InMemoryAutoTodosStore {
    fn add_observer(&mut self, observer: &Rc<dyn AutoTodosStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&mut self, observer: &Rc<dyn AutoTodosStoreObserver>) {
        self.observers.remove(observer);
    }

    fn add_or_update_item(&mut self, mut item: AutoTodoEntry, callback: OperationCallback) {
        self.delete_expired_entries_internal();
        self.assign_id_if_empty(&mut item);
        item.last_modified_timestamp = self.clock.now();
        let id = item.id.clone();
        self.entries.put(id, item);
        self.notify_auto_todos_changed();
        callback(true);
    }

    fn add_all_todos(&mut self, items: &[AutoTodoEntry], callback: OperationCallback) {
        self.delete_expired_entries_internal();
        let now = self.clock.now();
        for item in items {
            let mut item = item.clone();
            self.assign_id_if_empty(&mut item);
            item.last_modified_timestamp = now;
            let id = item.id.clone();
            self.entries.put(id, item);
        }
        self.notify_auto_todos_changed();
        callback(true);
    }

    fn delete_item(&mut self, id: &str, callback: OperationCallback) {
        self.delete_expired_entries_internal();
        if self.entries.erase(&id.to_string()).is_none() {
            callback(false);
            return;
        }
        self.notify_auto_todos_changed();
        callback(true);
    }

    fn delete_item_by_tab_id(&mut self, tab_id: i64, callback: OperationCallback) {
        self.delete_expired_entries_internal();
        let before = self.entries.len();
        self.entries.retain(|_, entry| match &entry.data {
            AutoTodoData::ThirdParty(third_party) => third_party.tab_id != tab_id,
            AutoTodoData::FirstParty(_) => true,
        });
        let deleted = self.entries.len() != before;
        if deleted {
            self.notify_auto_todos_changed();
        }
        callback(deleted);
    }

    fn clear(&mut self, callback: Box<dyn FnOnce()>) {
        self.entries.clear();
        self.next_item_id = 1;
        self.notify_auto_todos_changed();
        callback();
    }

    fn clear_first_party_todos(&mut self, callback: OperationCallback) {
        self.delete_expired_entries_internal();
        let before = self.entries.len();
        self.entries.retain(|_, entry| !entry.is_first_party());
        if self.entries.len() != before {
            self.notify_auto_todos_changed();
        }
        callback(true);
    }

    fn clear_third_party_todos(&mut self, callback: OperationCallback) {
        self.delete_expired_entries_internal();
        let before = self.entries.len();
        self.entries.retain(|_, entry| !entry.is_third_party());
        if self.entries.len() != before {
            self.notify_auto_todos_changed();
        }
        callback(true);
    }

    fn delete_expired_entries(&mut self, callback: OperationCallback) {
        let deleted = self.delete_expired_entries_internal();
        if deleted {
            self.notify_auto_todos_changed();
        }
        callback(true);
    }

    fn get_all_items(&self, callback: GetAllItemsCallback) {
        let result: Vec<AutoTodoEntry> = self
            .entries
            .iter()
            .map(|(_, entry)| entry.clone())
            .collect();
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chrome_browser_s24::auto_todo_entry::{
        AutoTodoData, AutoTodoEntry, AutoTodoStatus, FirstPartyData, GmailReference,
        SourceReference, ThirdPartyData,
    };
    use chromium_base::feature::FeatureList;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use url_parse_s1::gurl;

    use super::InMemoryAutoTodosStore;
    use crate::auto_todos_store::{
        AutoTodosStore, AutoTodosStoreObserver, GetAllItemsCallback, OperationCallback,
    };

    /// Records the number of entries of each notification.
    #[derive(Default)]
    struct MockStoreObserver {
        notified_sizes: RefCell<Vec<usize>>,
    }

    impl AutoTodosStoreObserver for MockStoreObserver {
        fn on_auto_todos_changed(&self, entries: &[AutoTodoEntry]) {
            self.notified_sizes.borrow_mut().push(entries.len());
        }
    }

    struct Fixture {
        clock: TestClock,
        store: InMemoryAutoTodosStore,
    }

    fn fixture() -> Fixture {
        let clock = TestClock::default();
        let store = InMemoryAutoTodosStore::new(&FeatureList::default(), Rc::new(clock.clone()));
        Fixture { clock, store }
    }

    /// A callback that records its result. `None` means it was not called.
    fn bool_callback() -> (OperationCallback, Rc<Cell<Option<bool>>>) {
        let slot = Rc::new(Cell::new(None));
        let writer = Rc::clone(&slot);
        (Box::new(move |success| writer.set(Some(success))), slot)
    }

    type Items = Rc<RefCell<Option<Vec<AutoTodoEntry>>>>;

    fn items_callback() -> (GetAllItemsCallback, Items) {
        let slot: Items = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&slot);
        (
            Box::new(move |items| *writer.borrow_mut() = Some(items)),
            slot,
        )
    }

    fn add(store: &mut impl AutoTodosStore, item: AutoTodoEntry) -> Option<bool> {
        let (callback, result) = bool_callback();
        store.add_or_update_item(item, callback);
        result.get()
    }

    fn get_all(store: &impl AutoTodosStore) -> Vec<AutoTodoEntry> {
        let (callback, result) = items_callback();
        store.get_all_items(callback);
        let taken = result.borrow_mut().take();
        taken.unwrap_or_default()
    }

    fn first_party_entry(id: &str) -> AutoTodoEntry {
        AutoTodoEntry {
            id: id.to_string(),
            data: AutoTodoData::FirstParty(FirstPartyData::default()),
            ..Default::default()
        }
    }

    fn third_party_entry(id: &str, tab_id: i64) -> AutoTodoEntry {
        AutoTodoEntry {
            id: id.to_string(),
            data: AutoTodoData::ThirdParty(ThirdPartyData {
                tab_id,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn entry_with_id(id: &str) -> AutoTodoEntry {
        AutoTodoEntry {
            id: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn add_and_get_single_item() {
        let mut fx = fixture();
        assert!(get_all(&fx.store).is_empty());

        let item = AutoTodoEntry {
            id: "todo_1".to_string(),
            data: AutoTodoData::FirstParty(FirstPartyData {
                source_references: vec![SourceReference::Gmail(GmailReference {
                    url: gurl("https://mail.google.com/123"),
                    subject: "Test Subject".to_string(),
                })],
                actionable_url: Some(gurl("https://example.com/checkin")),
            }),
            ..Default::default()
        };
        assert_eq!(add(&mut fx.store, item), Some(true));

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        let first = items.first().cloned().unwrap_or_default();
        assert_eq!(first.id, "todo_1");
        assert_eq!(first.status, AutoTodoStatus::Active);
        assert!(first.is_first_party());
        assert!(!first.is_third_party());
    }

    #[test]
    fn add_item_generates_id_if_empty() {
        let mut fx = fixture();
        let item = AutoTodoEntry {
            title: "No ID Todo".to_string(),
            ..Default::default()
        };
        assert_eq!(add(&mut fx.store, item), Some(true));

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        let first = items.first().cloned().unwrap_or_default();
        assert_eq!(first.id, "todo_1");
        assert_eq!(first.title, "No ID Todo");
    }

    #[test]
    fn add_all_todos() {
        let mut fx = fixture();
        let items_to_add = vec![entry_with_id("1"), entry_with_id("2")];
        let (callback, result) = bool_callback();
        fx.store.add_all_todos(&items_to_add, callback);
        assert_eq!(result.get(), Some(true));

        assert_eq!(get_all(&fx.store).len(), 2);
    }

    #[test]
    fn add_all_todos_generates_id_if_empty() {
        let mut fx = fixture();
        let items_to_add = vec![
            AutoTodoEntry {
                title: "Item 1".to_string(),
                ..Default::default()
            },
            AutoTodoEntry {
                title: "Item 2".to_string(),
                ..Default::default()
            },
        ];
        let (callback, result) = bool_callback();
        fx.store.add_all_todos(&items_to_add, callback);
        assert_eq!(result.get(), Some(true));

        // The most recently used entry comes first.
        let items = get_all(&fx.store);
        assert_eq!(items.len(), 2);
        let first = items.first().cloned().unwrap_or_default();
        let second = items.get(1).cloned().unwrap_or_default();
        assert_eq!(first.id, "todo_2");
        assert_eq!(first.title, "Item 2");
        assert_eq!(second.id, "todo_1");
        assert_eq!(second.title, "Item 1");
    }

    #[test]
    fn add_all_todos_replaces_existing_items() {
        let mut fx = fixture();
        let initial_items = vec![AutoTodoEntry {
            id: "1".to_string(),
            title: "Original Title".to_string(),
            description: "Original Description".to_string(),
            importance_score: 0.9,
            ..Default::default()
        }];
        let (callback, result) = bool_callback();
        fx.store.add_all_todos(&initial_items, callback);
        assert_eq!(result.get(), Some(true));

        // Replace item 1 with a new entry that only has its title set.
        let replacement = vec![AutoTodoEntry {
            id: "1".to_string(),
            title: "Replaced Title".to_string(),
            ..Default::default()
        }];
        let (callback, result) = bool_callback();
        fx.store.add_all_todos(&replacement, callback);
        assert_eq!(result.get(), Some(true));

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        let first = items.first().cloned().unwrap_or_default();
        assert_eq!(first.id, "1");
        assert_eq!(first.title, "Replaced Title");
        assert_eq!(first.description, "");
        assert_eq!(first.importance_score, 0.0);
    }

    #[test]
    fn delete_item() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, entry_with_id("del_1")), Some(true));

        let (callback, result) = bool_callback();
        fx.store.delete_item("del_1", callback);
        assert_eq!(result.get(), Some(true));
        assert!(get_all(&fx.store).is_empty());

        let (callback, result) = bool_callback();
        fx.store.delete_item("del_1", callback);
        assert_eq!(result.get(), Some(false));
    }

    #[test]
    fn delete_item_by_tab_id() {
        let mut fx = fixture();
        assert_eq!(
            add(&mut fx.store, third_party_entry("tp_1", 123)),
            Some(true)
        );

        let (callback, result) = bool_callback();
        fx.store.delete_item_by_tab_id(123, callback);
        assert_eq!(result.get(), Some(true));
        assert!(get_all(&fx.store).is_empty());

        let (callback, result) = bool_callback();
        fx.store.delete_item_by_tab_id(123, callback);
        assert_eq!(result.get(), Some(false));
    }

    #[test]
    fn clear_store() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, entry_with_id("1")), Some(true));
        assert_eq!(add(&mut fx.store, entry_with_id("2")), Some(true));

        let cleared = Rc::new(Cell::new(false));
        let writer = Rc::clone(&cleared);
        fx.store.clear(Box::new(move || writer.set(true)));
        assert!(cleared.get());
        assert!(get_all(&fx.store).is_empty());
    }

    #[test]
    fn clear_first_party_todos() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, first_party_entry("fp_1")), Some(true));
        assert_eq!(
            add(&mut fx.store, third_party_entry("tp_1", 10)),
            Some(true)
        );

        let (callback, result) = bool_callback();
        fx.store.clear_first_party_todos(callback);
        assert_eq!(result.get(), Some(true));

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        assert_eq!(items.first().map(|item| item.id.as_str()), Some("tp_1"));
    }

    #[test]
    fn clear_third_party_todos() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, first_party_entry("fp_1")), Some(true));
        assert_eq!(
            add(&mut fx.store, third_party_entry("tp_1", 10)),
            Some(true)
        );

        let (callback, result) = bool_callback();
        fx.store.clear_third_party_todos(callback);
        assert_eq!(result.get(), Some(true));

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        assert_eq!(items.first().map(|item| item.id.as_str()), Some("fp_1"));
    }

    #[test]
    fn observer_notified_on_add() {
        let mut fx = fixture();
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);

        assert_eq!(add(&mut fx.store, entry_with_id("todo_1")), Some(true));
        assert_eq!(*observer.notified_sizes.borrow(), vec![1]);
    }

    #[test]
    fn observer_notified_on_add_all_todos() {
        let mut fx = fixture();
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);

        let items_to_add = vec![entry_with_id("1"), entry_with_id("2")];
        let (callback, result) = bool_callback();
        fx.store.add_all_todos(&items_to_add, callback);
        assert_eq!(result.get(), Some(true));
        assert_eq!(*observer.notified_sizes.borrow(), vec![2]);
    }

    #[test]
    fn observer_notified_on_delete() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, entry_with_id("todo_1")), Some(true));
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);

        let (callback, result) = bool_callback();
        fx.store.delete_item("todo_1", callback);
        assert_eq!(result.get(), Some(true));
        assert_eq!(*observer.notified_sizes.borrow(), vec![0]);

        // Deleting a non-existent item does not notify.
        let (callback, result) = bool_callback();
        fx.store.delete_item("non_existent", callback);
        assert_eq!(result.get(), Some(false));
        assert_eq!(*observer.notified_sizes.borrow(), vec![0]);
    }

    #[test]
    fn observer_notified_on_delete_by_tab_id() {
        let mut fx = fixture();
        assert_eq!(
            add(&mut fx.store, third_party_entry("tp_1", 42)),
            Some(true)
        );
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);

        let (callback, result) = bool_callback();
        fx.store.delete_item_by_tab_id(42, callback);
        assert_eq!(result.get(), Some(true));
        assert_eq!(*observer.notified_sizes.borrow(), vec![0]);

        // A tab ID that matches nothing does not notify.
        let (callback, result) = bool_callback();
        fx.store.delete_item_by_tab_id(999, callback);
        assert_eq!(result.get(), Some(false));
        assert_eq!(*observer.notified_sizes.borrow(), vec![0]);
    }

    #[test]
    fn observer_notified_on_clear() {
        let mut fx = fixture();
        assert_eq!(add(&mut fx.store, entry_with_id("todo_1")), Some(true));
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);

        fx.store.clear(Box::new(|| {}));
        assert_eq!(*observer.notified_sizes.borrow(), vec![0]);
    }

    #[test]
    fn observer_not_notified_after_removal() {
        let mut fx = fixture();
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);
        fx.store.remove_observer(&as_dyn);

        assert_eq!(add(&mut fx.store, entry_with_id("todo_1")), Some(true));
        assert!(observer.notified_sizes.borrow().is_empty());
    }

    #[test]
    fn delete_expired_entries_removes_old_items_and_notifies_observer() {
        let mut fx = fixture();
        assert_eq!(
            add(
                &mut fx.store,
                AutoTodoEntry {
                    id: "expired".to_string(),
                    title: "Expired Todo".to_string(),
                    ..Default::default()
                },
            ),
            Some(true)
        );

        // Fast forward by 5 days before adding the valid item.
        fx.clock.advance(TimeDelta::from_days(5));
        let observer = Rc::new(MockStoreObserver::default());
        let as_dyn: Rc<dyn AutoTodosStoreObserver> = observer.clone();
        fx.store.add_observer(&as_dyn);
        assert_eq!(
            add(
                &mut fx.store,
                AutoTodoEntry {
                    id: "valid".to_string(),
                    title: "Valid Todo".to_string(),
                    ..Default::default()
                },
            ),
            Some(true)
        );
        assert_eq!(*observer.notified_sizes.borrow(), vec![2]);

        // Fast forward by 26 days. `expired` is 31 days old and expired, with a
        // TTL of 30 days. `valid` is 26 days old.
        fx.clock.advance(TimeDelta::from_days(26));

        let (callback, result) = bool_callback();
        fx.store.delete_expired_entries(callback);
        assert_eq!(result.get(), Some(true));
        assert_eq!(*observer.notified_sizes.borrow(), vec![2, 1]);

        let items = get_all(&fx.store);
        assert_eq!(items.len(), 1);
        assert_eq!(items.first().map(|item| item.id.as_str()), Some("valid"));
    }

    #[test]
    fn update_existing_item_updates_last_modified_timestamp() {
        let mut fx = fixture();
        assert_eq!(
            add(
                &mut fx.store,
                AutoTodoEntry {
                    id: "item_1".to_string(),
                    title: "Initial Title".to_string(),
                    ..Default::default()
                },
            ),
            Some(true)
        );
        let items1 = get_all(&fx.store);
        assert_eq!(items1.len(), 1);
        let initial_timestamp = items1
            .first()
            .map(|item| item.last_modified_timestamp)
            .unwrap_or_default();

        fx.clock.advance(TimeDelta::from_days(5));

        // Update the item with an updated title, passing the existing item,
        // which has the previous timestamp.
        let mut update_item = items1.first().cloned().unwrap_or_default();
        update_item.title = "Updated Title".to_string();
        assert_eq!(add(&mut fx.store, update_item), Some(true));

        let items2 = get_all(&fx.store);
        assert_eq!(items2.len(), 1);
        let updated = items2.first().cloned().unwrap_or_default();
        assert_eq!(updated.title, "Updated Title");
        assert_eq!(updated.last_modified_timestamp, fx.clock.now());
        assert!(updated.last_modified_timestamp > initial_timestamp);
    }
}
