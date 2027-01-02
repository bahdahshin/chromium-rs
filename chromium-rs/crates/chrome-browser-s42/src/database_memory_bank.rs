// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/context_hub/memory_bank/database_memory_bank.{h,cc}.
//!
//! [`DatabaseMemoryBank`] is a [`MemoryBank`] that delegates to a
//! [`ContextHubBackend`]. The backend is a trait here, because its
//! implementation (the SQLite database) is not in any crate.
//!
//! ## Differences from the C++
//!
//! - The C++ bank holds the backend as a `raw_ref`, and its methods are const.
//!   Here the backend is borrowed through a `RefCell`, and the bank methods take
//!   `&self`. The backend methods take `&mut self`, as in the trait.
//! - `base::Time::Now()` is the clock that the caller passes in.
//! - The C++ `base::WeakPtr` is a `Weak` of the state that the bank shares with
//!   its callbacks. A callback whose bank has been dropped is dropped without
//!   running, as a `WeakPtr`-bound C++ callback is.
//! - A backend callback runs inside the backend method that takes it, while the
//!   `RefCell` of the backend is borrowed. An observer that calls the bank from
//!   such a callback panics. The observers of this crate do not do that.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s14::memory_bank_entry::MemoryBankEntry;
use chrome_browser_s24::context_hub_backend::ContextHubBackend;
use chrome_browser_s33::memory_bank::{
    GetEntriesCallback, GetStringsCallback, MemoryBank, MemoryBankObserver,
    OperationCompleteCallback,
};
use chromium_base::observers::ObserverList;
use chromium_base::time::Clock;

/// The state that the bank shares with its callbacks.
struct Shared {
    observers: ObserverList<dyn MemoryBankObserver>,
    clock: Rc<dyn Clock>,
}

/// `DatabaseMemoryBank`: a memory bank that is stored by a [`ContextHubBackend`]
/// whose entries are [`MemoryBankEntry`].
pub struct DatabaseMemoryBank<'a, B: ContextHubBackend<Entry = MemoryBankEntry>> {
    backend: &'a RefCell<B>,
    shared: Rc<Shared>,
}

impl<'a, B: ContextHubBackend<Entry = MemoryBankEntry>> DatabaseMemoryBank<'a, B> {
    /// `DatabaseMemoryBank(ContextHubBackend&)`. `clock` gives the timestamps of
    /// entries that have none.
    pub fn new(backend: &'a RefCell<B>, clock: Rc<dyn Clock>) -> Self {
        Self {
            backend,
            shared: Rc::new(Shared {
                observers: ObserverList::default(),
                clock,
            }),
        }
    }
}

/// `DatabaseMemoryBank::OnEntrySaved`.
fn on_entry_saved(
    shared: &Shared,
    mut entry: MemoryBankEntry,
    callback: OperationCompleteCallback,
    id: Option<i64>,
) {
    let Some(id) = id else {
        callback(false);
        return;
    };
    entry.id = id;
    shared
        .observers
        .notify(|observer| observer.on_memory_bank_entry_added(&entry));
    callback(true);
}

/// `DatabaseMemoryBank::OnEntryAnnotationsUpdated`.
fn on_entry_annotations_updated(
    shared: &Shared,
    id: i64,
    tags: &[String],
    note: Option<&str>,
    collection: Option<&str>,
    callback: OperationCompleteCallback,
    success: bool,
) {
    if success {
        shared.observers.notify(|observer| {
            observer.on_memory_bank_entry_updated(id, tags, note, collection);
        });
    }
    callback(success);
}

/// `DatabaseMemoryBank::OnEntriesDeleted`.
fn on_entries_deleted(
    shared: &Shared,
    ids: &[i64],
    callback: OperationCompleteCallback,
    success: bool,
) {
    if success && !ids.is_empty() {
        shared
            .observers
            .notify(|observer| observer.on_memory_bank_entries_deleted(ids));
    }
    callback(success);
}

impl<B: ContextHubBackend<Entry = MemoryBankEntry>> MemoryBank for DatabaseMemoryBank<'_, B> {
    fn add_observer(&self, observer: &Rc<dyn MemoryBankObserver>) {
        self.shared.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn MemoryBankObserver>) {
        self.shared.observers.remove(observer);
    }

    fn save_memory_bank_entry(
        &self,
        mut entry: MemoryBankEntry,
        callback: OperationCompleteCallback,
    ) {
        if entry.timestamp.is_null() {
            entry.timestamp = self.shared.clock.now();
        }
        let saved_entry = entry.clone();
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        self.backend.borrow_mut().add_or_update_memory_bank_entry(
            entry,
            Box::new(move |id| {
                if let Some(shared) = weak.upgrade() {
                    on_entry_saved(&shared, saved_entry, callback, id);
                }
            }),
        );
    }

    fn update_entry_annotations(
        &self,
        id: i64,
        tags: Vec<String>,
        note: Option<String>,
        collection: Option<String>,
        callback: OperationCompleteCallback,
    ) {
        let updated_tags = tags.clone();
        let updated_note = note.clone();
        let updated_collection = collection.clone();
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        self.backend
            .borrow_mut()
            .update_memory_bank_entry_annotations(
                id,
                tags,
                note,
                collection,
                Box::new(move |success| {
                    if let Some(shared) = weak.upgrade() {
                        on_entry_annotations_updated(
                            &shared,
                            id,
                            &updated_tags,
                            updated_note.as_deref(),
                            updated_collection.as_deref(),
                            callback,
                            success,
                        );
                    }
                }),
            );
    }

    fn delete_entries(&self, ids: &[i64], callback: OperationCompleteCallback) {
        let requested_ids = ids.to_vec();
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        self.backend.borrow_mut().delete_memory_bank_entries(
            ids,
            Box::new(move |success| {
                if let Some(shared) = weak.upgrade() {
                    on_entries_deleted(&shared, &requested_ids, callback, success);
                }
            }),
        );
    }

    fn get_all_entries(&self, callback: GetEntriesCallback) {
        self.backend.borrow().get_all_memory_bank_entries(callback);
    }

    fn get_entries_by_ids(&self, ids: &[i64], callback: GetEntriesCallback) {
        self.backend
            .borrow()
            .get_memory_bank_entries_by_ids(ids, callback);
    }

    fn get_all_tags(&self, callback: GetStringsCallback) {
        self.backend.borrow().get_all_memory_bank_tags(callback);
    }

    fn get_all_collections(&self, callback: GetStringsCallback) {
        self.backend
            .borrow()
            .get_all_memory_bank_collections(callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chrome_browser_s14::memory_bank_entry::{MemoryBankEntry, MemoryBankType};
    use chrome_browser_s24::context_hub_backend::ContextHubBackend;
    use chrome_browser_s33::memory_bank::{
        GetEntriesCallback, GetStringsCallback, MemoryBank, MemoryBankObserver,
        OperationCompleteCallback,
    };
    use chromium_base::time::TestClock;
    use url_parse_s1::gurl;

    use super::DatabaseMemoryBank;

    /// An in-memory stand-in for the context hub database. It gives ids from 1
    /// in the order of insertion, and keeps every annotation that is saved.
    /// Tags and collections are returned sorted and without duplicates, as the
    /// tests of the database expect.
    ///
    /// The embedding methods are not called by `DatabaseMemoryBank`. This fake
    /// keeps no embeddings and reports that nothing was stored.
    #[derive(Default)]
    struct FakeBackend {
        entries: Vec<MemoryBankEntry>,
        next_id: i64,
    }

    impl FakeBackend {
        fn find_mut(&mut self, id: i64) -> Option<&mut MemoryBankEntry> {
            self.entries.iter_mut().find(|entry| entry.id == id)
        }
    }

    impl ContextHubBackend for FakeBackend {
        type Entry = MemoryBankEntry;
        type Embedding = Vec<f32>;

        fn add_or_update_memory_bank_entry(
            &mut self,
            mut entry: MemoryBankEntry,
            callback: Box<dyn FnOnce(Option<i64>)>,
        ) {
            if entry.id == 0 {
                self.next_id += 1;
                entry.id = self.next_id;
                let id = entry.id;
                self.entries.push(entry);
                callback(Some(id));
                return;
            }
            let id = entry.id;
            match self.find_mut(id) {
                Some(stored) => {
                    *stored = entry;
                    callback(Some(id));
                }
                None => callback(None),
            }
        }

        fn update_memory_bank_entry_annotations(
            &mut self,
            id: i64,
            tags: Vec<String>,
            note: Option<String>,
            collection: Option<String>,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            let success = match self.find_mut(id) {
                Some(stored) => {
                    stored.tags = tags;
                    stored.note = note;
                    stored.collection = collection;
                    true
                }
                None => false,
            };
            callback(success);
        }

        fn delete_memory_bank_entries(&mut self, ids: &[i64], callback: Box<dyn FnOnce(bool)>) {
            self.entries.retain(|entry| !ids.contains(&entry.id));
            callback(true);
        }

        fn get_all_memory_bank_entries(&self, callback: Box<dyn FnOnce(Vec<MemoryBankEntry>)>) {
            callback(self.entries.clone());
        }

        fn get_memory_bank_entries_by_ids(
            &self,
            ids: &[i64],
            callback: Box<dyn FnOnce(Vec<MemoryBankEntry>)>,
        ) {
            let selected = self
                .entries
                .iter()
                .filter(|entry| ids.contains(&entry.id))
                .cloned()
                .collect();
            callback(selected);
        }

        fn get_all_memory_bank_tags(&self, callback: GetStringsCallback) {
            let tags: BTreeSet<String> = self
                .entries
                .iter()
                .flat_map(|entry| entry.tags.iter().cloned())
                .collect();
            let tags: Vec<String> = tags.into_iter().collect();
            callback(&tags);
        }

        fn get_all_memory_bank_collections(&self, callback: GetStringsCallback) {
            let collections: BTreeSet<String> = self
                .entries
                .iter()
                .filter_map(|entry| entry.collection.clone())
                .collect();
            let collections: Vec<String> = collections.into_iter().collect();
            callback(&collections);
        }

        fn add_or_update_memory_bank_embeddings(
            &mut self,
            _entry_id: i64,
            _embeddings: Vec<Vec<f32>>,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(false);
        }

        fn search_memory_bank_entries_by_embedding(
            &mut self,
            _query_embedding: Vec<f32>,
            _min_score: f32,
            _max_results: usize,
            callback: Box<dyn FnOnce(Vec<MemoryBankEntry>)>,
        ) {
            callback(Vec::new());
        }

        fn get_memory_bank_entry_ids_without_embeddings(
            &mut self,
            callback: Box<dyn FnOnce(Vec<i64>)>,
        ) {
            callback(Vec::new());
        }

        fn set_memory_bank_embeddings_version(
            &mut self,
            _version: i64,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(false);
        }
    }

    #[derive(Debug, PartialEq)]
    enum Event {
        Added {
            id: i64,
            url: String,
            tab_title: String,
        },
        Updated {
            id: i64,
            tags: Vec<String>,
            note: Option<String>,
            collection: Option<String>,
        },
        Deleted(Vec<i64>),
    }

    /// Records the notifications that it gets, in order.
    #[derive(Default)]
    struct MockMemoryBankObserver {
        events: RefCell<Vec<Event>>,
    }

    impl MemoryBankObserver for MockMemoryBankObserver {
        fn on_memory_bank_entry_added(&self, entry: &MemoryBankEntry) {
            self.events.borrow_mut().push(Event::Added {
                id: entry.id,
                url: String::from_utf8_lossy(entry.url.spec()).into_owned(),
                tab_title: entry.tab_title.clone(),
            });
        }

        fn on_memory_bank_entry_updated(
            &self,
            id: i64,
            tags: &[String],
            note: Option<&str>,
            collection: Option<&str>,
        ) {
            self.events.borrow_mut().push(Event::Updated {
                id,
                tags: tags.to_vec(),
                note: note.map(str::to_string),
                collection: collection.map(str::to_string),
            });
        }

        fn on_memory_bank_entries_deleted(&self, ids: &[i64]) {
            self.events.borrow_mut().push(Event::Deleted(ids.to_vec()));
        }
    }

    struct Harness {
        backend: RefCell<FakeBackend>,
        clock: TestClock,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                backend: RefCell::new(FakeBackend::default()),
                clock: TestClock::default(),
            }
        }

        fn bank(&self) -> DatabaseMemoryBank<'_, FakeBackend> {
            DatabaseMemoryBank::new(&self.backend, Rc::new(self.clock.clone()))
        }
    }

    fn tab(url: &str, title: &str, text: &str) -> MemoryBankEntry {
        MemoryBankEntry::new(
            MemoryBankType::Tab,
            gurl(url),
            title.to_string(),
            Some(text.to_string()),
            None,
        )
    }

    /// Saves an entry and returns the result of its callback.
    fn save(bank: &impl MemoryBank, entry: MemoryBankEntry) -> Option<bool> {
        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: OperationCompleteCallback =
            Box::new(move |ok| *writer.borrow_mut() = Some(ok));
        bank.save_memory_bank_entry(entry, callback);
        let value = *result.borrow();
        value
    }

    fn get_all(bank: &impl MemoryBank) -> Vec<MemoryBankEntry> {
        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: GetEntriesCallback =
            Box::new(move |entries| *writer.borrow_mut() = Some(entries));
        bank.get_all_entries(callback);
        let value = result.borrow_mut().take();
        value.unwrap_or_default()
    }

    fn strings(call: impl FnOnce(GetStringsCallback)) -> Option<Vec<String>> {
        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: GetStringsCallback = Box::new(move |strings| {
            *writer.borrow_mut() = Some(strings.to_vec());
        });
        call(callback);
        let value = result.borrow_mut().take();
        value
    }

    /// Runs `UpdateEntryAnnotations` and returns the result of its callback.
    fn update(
        bank: &impl MemoryBank,
        id: i64,
        tags: Vec<String>,
        note: Option<&str>,
        collection: Option<&str>,
    ) -> Option<bool> {
        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: OperationCompleteCallback =
            Box::new(move |ok| *writer.borrow_mut() = Some(ok));
        bank.update_entry_annotations(
            id,
            tags,
            note.map(str::to_string),
            collection.map(str::to_string),
            callback,
        );
        let value = *result.borrow();
        value
    }

    /// Runs `DeleteEntries` and returns the result of its callback.
    fn delete(bank: &impl MemoryBank, ids: &[i64]) -> Option<bool> {
        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: OperationCompleteCallback =
            Box::new(move |ok| *writer.borrow_mut() = Some(ok));
        bank.delete_entries(ids, callback);
        let value = *result.borrow();
        value
    }

    #[test]
    fn save_memory_bank_entry_and_retrieve() {
        let h = Harness::new();
        let bank = h.bank();
        assert_eq!(
            save(&bank, tab("https://example.com", "Example", "Page content")),
            Some(true)
        );

        let entries = get_all(&bank);
        assert_eq!(entries.len(), 1);
        let entry = entries.first().cloned().unwrap_or_default();
        assert_eq!(entry.r#type, MemoryBankType::Tab);
        assert_eq!(entry.url, gurl("https://example.com"));
        assert_eq!(entry.tab_title, "Example");
        assert_eq!(entry.selected_text.as_deref(), Some("Page content"));
    }

    #[test]
    fn update_entry_annotations() {
        let h = Harness::new();
        let bank = h.bank();
        assert_eq!(
            save(&bank, tab("https://example.com", "Example", "Page content")),
            Some(true)
        );

        let entries = get_all(&bank);
        assert_eq!(entries.len(), 1);
        let id = entries.first().map(|entry| entry.id).unwrap_or_default();

        assert_eq!(
            update(
                &bank,
                id,
                vec!["tag1".to_string()],
                Some("Updated Note"),
                Some("Updated Collection")
            ),
            Some(true)
        );

        let updated = get_all(&bank);
        assert_eq!(updated.len(), 1);
        let entry = updated.first().cloned().unwrap_or_default();
        assert_eq!(entry.tab_title, "Example");
        assert_eq!(entry.note.as_deref(), Some("Updated Note"));
        assert_eq!(entry.collection.as_deref(), Some("Updated Collection"));
        assert_eq!(entry.tags, vec!["tag1".to_string()]);
    }

    #[test]
    fn save_memory_bank_entry_and_delete() {
        let h = Harness::new();
        let bank = h.bank();
        let entry = MemoryBankEntry::new(
            MemoryBankType::TextSelection,
            gurl("https://google.com"),
            "Google".to_string(),
            Some("Search text".to_string()),
            None,
        );
        assert_eq!(save(&bank, entry), Some(true));

        let entries = get_all(&bank);
        assert_eq!(entries.len(), 1);
        let first = entries.first().cloned().unwrap_or_default();
        assert_eq!(first.r#type, MemoryBankType::TextSelection);

        assert_eq!(delete(&bank, &[first.id]), Some(true));
        assert!(get_all(&bank).is_empty());
    }

    #[test]
    fn get_entries_by_ids() {
        let h = Harness::new();
        let bank = h.bank();
        assert_eq!(
            save(&bank, tab("https://example.com/1", "Tab 1", "Content 1")),
            Some(true)
        );
        assert_eq!(
            save(&bank, tab("https://example.com/2", "Tab 2", "Content 2")),
            Some(true)
        );

        let all_entries = get_all(&bank);
        assert_eq!(all_entries.len(), 2);
        let first = all_entries.first().cloned().unwrap_or_default();

        let result = Rc::new(RefCell::new(None));
        let writer = Rc::clone(&result);
        let callback: GetEntriesCallback =
            Box::new(move |entries| *writer.borrow_mut() = Some(entries));
        bank.get_entries_by_ids(&[first.id], callback);
        let selected = result.borrow_mut().take().unwrap_or_default();

        assert_eq!(selected.len(), 1);
        let selected_first = selected.first().cloned().unwrap_or_default();
        assert_eq!(selected_first.id, first.id);
        assert_eq!(selected_first.tab_title, first.tab_title);
    }

    #[test]
    fn get_all_tags() {
        let h = Harness::new();
        let bank = h.bank();
        let mut entry1 = tab("https://example.com/1", "Tab 1", "Content 1");
        entry1.tags = vec!["tag1".to_string(), "tag2".to_string()];
        assert_eq!(save(&bank, entry1), Some(true));

        let mut entry2 = tab("https://example.com/2", "Tab 2", "Content 2");
        entry2.tags = vec!["tag2".to_string(), "tag3".to_string()];
        assert_eq!(save(&bank, entry2), Some(true));

        let mut tags = strings(|callback| bank.get_all_tags(callback)).unwrap_or_default();
        tags.sort();
        assert_eq!(
            tags,
            vec!["tag1".to_string(), "tag2".to_string(), "tag3".to_string()]
        );
    }

    #[test]
    fn get_all_collections() {
        let h = Harness::new();
        let bank = h.bank();
        let mut entry1 = tab("https://example.com/1", "Tab 1", "Content 1");
        entry1.collection = Some("Research".to_string());
        assert_eq!(save(&bank, entry1), Some(true));

        let mut entry2 = tab("https://example.com/2", "Tab 2", "Content 2");
        entry2.collection = Some("Recipes".to_string());
        assert_eq!(save(&bank, entry2), Some(true));

        let collections = strings(|callback| bank.get_all_collections(callback));
        assert_eq!(
            collections,
            Some(vec!["Recipes".to_string(), "Research".to_string()])
        );
    }

    #[test]
    fn observer_notified_on_mutations() {
        let h = Harness::new();
        let bank = h.bank();
        let observer = Rc::new(MockMemoryBankObserver::default());
        let as_dyn: Rc<dyn MemoryBankObserver> = observer.clone();
        bank.add_observer(&as_dyn);

        assert_eq!(
            save(&bank, tab("https://example.com", "Example", "Page content")),
            Some(true)
        );
        let added_id = match observer.events.borrow().first() {
            Some(Event::Added { id, .. }) => *id,
            _ => 0,
        };
        assert!(added_id > 0);

        assert_eq!(
            update(
                &bank,
                added_id,
                vec!["tag1".to_string()],
                Some("Updated Note"),
                Some("Updated Collection")
            ),
            Some(true)
        );
        assert_eq!(delete(&bank, &[added_id]), Some(true));

        assert_eq!(
            *observer.events.borrow(),
            vec![
                Event::Added {
                    id: added_id,
                    url: "https://example.com/".to_string(),
                    tab_title: "Example".to_string(),
                },
                Event::Updated {
                    id: added_id,
                    tags: vec!["tag1".to_string()],
                    note: Some("Updated Note".to_string()),
                    collection: Some("Updated Collection".to_string()),
                },
                Event::Deleted(vec![added_id]),
            ]
        );
    }
}
