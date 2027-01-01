// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/memory_bank/in_memory_memory_bank.h` and
//! `in_memory_memory_bank.cc`.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::SystemTime;

use chrome_browser_s14::memory_bank_entry::MemoryBankEntry;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};

use crate::memory_bank::{
    GetEntriesCallback, GetStringsCallback, MemoryBank, MemoryBankObserver,
    OperationCompleteCallback,
};

/// `kMaxEntries`: the number of entries that the memory bank keeps. The least
/// recently used entry is dropped when a new one would go over it.
const MAX_ENTRIES: usize = 50;

/// `base::Time::Now()`: the only clock call of the memory bank.
pub trait Now {
    fn now(&self) -> Time;
}

/// `base::Time::Now()` of the system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Now for SystemClock {
    fn now(&self) -> Time {
        let micros = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_micros())
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
    }
}

/// `base::RandGenerator(range)`: a uniform number in `[0, range)`.
fn rand_generator(random: &dyn Random, range: u64) -> u64 {
    assert!(range > 0, "the range of RandGenerator must be positive");
    // Numbers past the last full range would make the first ones likelier.
    let limit = u64::MAX - u64::MAX % range;
    loop {
        let number = random.next_u64();
        if number < limit {
            return number % range;
        }
    }
}

/// `base::LRUCache<int64_t, MemoryBankEntry>`, as the memory bank uses it.
/// Iteration starts with the most recently used entry. `peek` and `iter` do not
/// change the order, and `put` of a new key drops the least recently used entry
/// when the cache is full.
#[derive(Debug)]
struct EntryCache {
    /// Most recently used first.
    items: Vec<(i64, MemoryBankEntry)>,
    capacity: usize,
}

impl EntryCache {
    fn new(capacity: usize) -> Self {
        Self {
            items: Vec::new(),
            capacity,
        }
    }

    fn position(&self, id: i64) -> Option<usize> {
        self.items.iter().position(|(key, _)| *key == id)
    }

    /// `Put`: stores `entry` under `id` as the most recently used entry.
    fn put(&mut self, id: i64, entry: MemoryBankEntry) {
        if let Some(index) = self.position(id) {
            self.items.remove(index);
        }
        self.items.insert(0, (id, entry));
        self.items.truncate(self.capacity);
    }

    /// `Peek`: the entry under `id`, without changing the order.
    fn peek(&self, id: i64) -> Option<&MemoryBankEntry> {
        self.position(id)
            .and_then(|index| self.items.get(index))
            .map(|(_, entry)| entry)
    }

    /// `Peek`, for changing the entry under `id`.
    fn peek_mut(&mut self, id: i64) -> Option<&mut MemoryBankEntry> {
        let index = self.position(id)?;
        self.items.get_mut(index).map(|(_, entry)| entry)
    }

    /// `Erase`: removes the entry under `id`. True if there was one.
    fn erase(&mut self, id: i64) -> bool {
        match self.position(id) {
            Some(index) => {
                self.items.remove(index);
                true
            }
            None => false,
        }
    }

    /// The entries, most recently used first.
    fn iter(&self) -> impl Iterator<Item = &MemoryBankEntry> {
        self.items.iter().map(|(_, entry)| entry)
    }
}

/// `context_hub::InMemoryMemoryBank`: keeps the most recent entries in memory.
pub struct InMemoryMemoryBank {
    observers: ObserverList<dyn MemoryBankObserver>,
    /// LRU cache to store the entries in the memory bank.
    entries: EntryCache,
    clock: Box<dyn Now>,
    random: Box<dyn Random>,
}

impl Default for InMemoryMemoryBank {
    fn default() -> Self {
        Self::with_clock_and_random(Box::new(SystemClock), Box::new(SystemRandom))
    }
}

impl InMemoryMemoryBank {
    /// `InMemoryMemoryBank()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// A memory bank that takes the time and the IDs from the caller, so that
    /// tests can fix them.
    pub fn with_clock_and_random(clock: Box<dyn Now>, random: Box<dyn Random>) -> Self {
        Self {
            observers: ObserverList::default(),
            entries: EntryCache::new(MAX_ENTRIES),
            clock,
            random,
        }
    }
}

impl MemoryBank for InMemoryMemoryBank {
    fn add_observer(&mut self, observer: &Rc<dyn MemoryBankObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&mut self, observer: &Rc<dyn MemoryBankObserver>) {
        self.observers.remove(observer);
    }

    fn save_memory_bank_entry(
        &mut self,
        mut entry: MemoryBankEntry,
        callback: OperationCompleteCallback,
    ) {
        if entry.id == 0 {
            entry.id = i64::try_from(rand_generator(self.random.as_ref(), i64::MAX as u64))
                .unwrap_or(i64::MAX);
        }
        if entry.timestamp.is_null() {
            entry.timestamp = self.clock.now();
        }
        let entry_id = entry.id;
        let Self {
            observers, entries, ..
        } = self;
        entries.put(entry_id, entry);
        if let Some(stored) = entries.peek(entry_id) {
            observers.notify(|observer| observer.on_memory_bank_entry_added(stored));
        }
        if let Some(callback) = callback {
            callback(true);
        }
    }

    fn update_entry_annotations(
        &mut self,
        id: i64,
        tags: Vec<String>,
        note: Option<String>,
        collection: Option<String>,
        callback: OperationCompleteCallback,
    ) {
        let Self {
            observers, entries, ..
        } = self;
        let Some(entry) = entries.peek_mut(id) else {
            if let Some(callback) = callback {
                callback(false);
            }
            return;
        };
        entry.tags = tags;
        entry.note = note;
        entry.collection = collection;
        observers.notify(|observer| {
            observer.on_memory_bank_entry_updated(
                id,
                &entry.tags,
                entry.note.as_deref(),
                entry.collection.as_deref(),
            )
        });
        if let Some(callback) = callback {
            callback(true);
        }
    }

    fn get_all_entries(&self, callback: GetEntriesCallback) {
        let result: Vec<MemoryBankEntry> = self.entries.iter().cloned().collect();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    fn get_entries_by_ids(&self, ids: &[i64], callback: GetEntriesCallback) {
        let result: Vec<MemoryBankEntry> = ids
            .iter()
            .filter_map(|&id| self.entries.peek(id).cloned())
            .collect();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    fn delete_entries(&mut self, ids: &[i64], callback: OperationCompleteCallback) {
        let mut deleted_ids = Vec::new();
        for &id in ids {
            if self.entries.erase(id) {
                deleted_ids.push(id);
            }
        }
        if !deleted_ids.is_empty() {
            self.observers
                .notify(|observer| observer.on_memory_bank_entries_deleted(&deleted_ids));
        }
        if let Some(callback) = callback {
            callback(true);
        }
    }

    fn get_all_tags(&self, callback: GetStringsCallback) {
        let unique_tags: BTreeSet<&String> = self
            .entries
            .iter()
            .flat_map(|entry| entry.tags.iter())
            .collect();
        let result: Vec<String> = unique_tags.into_iter().cloned().collect();
        if let Some(callback) = callback {
            callback(&result);
        }
    }

    fn get_all_collections(&self, callback: GetStringsCallback) {
        let unique_collections: BTreeSet<&String> = self
            .entries
            .iter()
            .filter_map(|entry| entry.collection.as_ref())
            .filter(|collection| !collection.is_empty())
            .collect();
        let result: Vec<String> = unique_collections.into_iter().cloned().collect();
        if let Some(callback) = callback {
            callback(&result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s14::memory_bank_entry::MemoryBankType;
    use chromium_base::token::TestRandom;
    use std::cell::{Cell, RefCell};
    use url_parse_s1::gurl;

    /// A clock that always says the same time.
    struct FixedNow;

    impl Now for FixedNow {
        fn now(&self) -> Time {
            Time::UNIX_EPOCH + TimeDelta::from_secs(1_000)
        }
    }

    fn bank() -> InMemoryMemoryBank {
        InMemoryMemoryBank::with_clock_and_random(
            Box::new(FixedNow),
            Box::new(TestRandom(Cell::new(7))),
        )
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

    fn all_entries(bank: &InMemoryMemoryBank) -> Vec<MemoryBankEntry> {
        let recorder = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&recorder);
        bank.get_all_entries(Some(Box::new(move |entries| {
            *sink.borrow_mut() = entries;
        })));
        recorder.take()
    }

    fn operation_result(run: impl FnOnce(OperationCompleteCallback)) -> Option<bool> {
        let result = Rc::new(Cell::new(None));
        let sink = Rc::clone(&result);
        run(Some(Box::new(move |ok| sink.set(Some(ok)))));
        result.get()
    }

    #[test]
    fn save_memory_bank_entry_tab() {
        let mut memory_bank = bank();
        assert!(all_entries(&memory_bank).is_empty());
        let url = "https://www.google.com";
        memory_bank.save_memory_bank_entry(tab(url, "Google", "Page text"), None);
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].id > 0);
        assert_eq!(entries[0].r#type, MemoryBankType::Tab);
        assert_eq!(entries[0].url, gurl(url));
        assert_eq!(entries[0].tab_title, "Google");
        assert_eq!(entries[0].selected_text.as_deref(), Some("Page text"));
        assert_eq!(entries[0].timestamp, FixedNow.now());
    }

    #[test]
    fn update_entry_annotations() {
        let mut memory_bank = bank();
        let url = "https://www.google.com";
        memory_bank.save_memory_bank_entry(tab(url, "Google", "Page text"), None);
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 1);
        let id = entries[0].id;

        let result = operation_result(|callback| {
            memory_bank.update_entry_annotations(
                id,
                vec!["tag1".into(), "tag2".into()],
                Some("New Note".into()),
                Some("Work".into()),
                callback,
            )
        });
        assert_eq!(result, Some(true));

        let updated = all_entries(&memory_bank);
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].tab_title, "Google");
        assert_eq!(updated[0].note.as_deref(), Some("New Note"));
        assert_eq!(updated[0].collection.as_deref(), Some("Work"));
        assert_eq!(updated[0].tags, ["tag1", "tag2"]);
    }

    #[test]
    fn update_entry_annotations_not_found() {
        let mut memory_bank = bank();
        let result = operation_result(|callback| {
            memory_bank.update_entry_annotations(
                999_999,
                vec!["tag1".into()],
                Some("Note".into()),
                Some("Work".into()),
                callback,
            )
        });
        assert_eq!(result, Some(false));
    }

    #[test]
    fn save_memory_bank_entry_with_text() {
        let mut memory_bank = bank();
        assert!(all_entries(&memory_bank).is_empty());
        let url = "https://www.google.com";
        memory_bank.save_memory_bank_entry(tab(url, "Google", "Page Content"), None);
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].id > 0);
        assert_eq!(entries[0].r#type, MemoryBankType::Tab);
        assert_eq!(entries[0].url, gurl(url));
        assert_eq!(entries[0].tab_title, "Google");
        assert_eq!(entries[0].selected_text.as_deref(), Some("Page Content"));
    }

    #[test]
    fn save_memory_bank_entry_text_selection() {
        let mut memory_bank = bank();
        let url = "https://www.google.com";
        memory_bank.save_memory_bank_entry(
            MemoryBankEntry::new(
                MemoryBankType::TextSelection,
                gurl(url),
                "Google".into(),
                Some("Search".into()),
                None,
            ),
            None,
        );
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].id > 0);
        assert_eq!(entries[0].r#type, MemoryBankType::TextSelection);
        assert_eq!(entries[0].url, gurl(url));
        assert_eq!(entries[0].tab_title, "Google");
        assert_eq!(entries[0].selected_text.as_deref(), Some("Search"));
    }

    #[test]
    fn delete_entries() {
        let mut memory_bank = bank();
        memory_bank
            .save_memory_bank_entry(tab("https://www.google.com", "Google", "Page text 1"), None);
        memory_bank.save_memory_bank_entry(
            tab("https://www.youtube.com", "YouTube", "Page text 2"),
            None,
        );
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 2);
        let ids_to_delete = [entries[0].id, entries[1].id];
        memory_bank.delete_entries(&ids_to_delete, None);
        assert!(all_entries(&memory_bank).is_empty());
    }

    #[test]
    fn get_entries_by_ids() {
        let mut memory_bank = bank();
        memory_bank.save_memory_bank_entry(tab("https://www.google.com", "Google", "Text 1"), None);
        memory_bank
            .save_memory_bank_entry(tab("https://www.youtube.com", "YouTube", "Text 2"), None);
        let all = all_entries(&memory_bank);
        assert_eq!(all.len(), 2);

        let retrieved = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&retrieved);
        memory_bank.get_entries_by_ids(
            &[all[0].id],
            Some(Box::new(move |entries| *sink.borrow_mut() = entries)),
        );
        let retrieved = retrieved.borrow();
        assert_eq!(retrieved.len(), 1);
        assert_eq!(all[0].id, retrieved[0].id);
        assert_eq!(all[0].url, retrieved[0].url);
    }

    #[test]
    fn get_all_tags() {
        let mut memory_bank = bank();
        let mut entry1 = tab("https://example.com/1", "Tab 1", "Content 1");
        entry1.tags = vec!["tag1".into(), "tag2".into()];
        memory_bank.save_memory_bank_entry(entry1, None);
        let mut entry2 = tab("https://example.com/2", "Tab 2", "Content 2");
        entry2.tags = vec!["tag2".into(), "tag3".into()];
        memory_bank.save_memory_bank_entry(entry2, None);

        let tags = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&tags);
        memory_bank.get_all_tags(Some(Box::new(move |result: &[String]| {
            *sink.borrow_mut() = result.to_vec();
        })));
        let mut tags = tags.borrow().clone();
        tags.sort();
        assert_eq!(tags, ["tag1", "tag2", "tag3"]);
    }

    #[test]
    fn get_all_collections() {
        let mut memory_bank = bank();
        let mut entry1 = tab("https://example.com/1", "Tab 1", "Content 1");
        entry1.collection = Some("Research".into());
        memory_bank.save_memory_bank_entry(entry1, None);
        let mut entry2 = tab("https://example.com/2", "Tab 2", "Content 2");
        entry2.collection = Some("Recipes".into());
        memory_bank.save_memory_bank_entry(entry2, None);

        let collections = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&collections);
        memory_bank.get_all_collections(Some(Box::new(move |result: &[String]| {
            *sink.borrow_mut() = result.to_vec();
        })));
        assert_eq!(*collections.borrow(), ["Recipes", "Research"]);
    }

    /// One `on_memory_bank_entry_updated` call: id, tags, note and collection.
    type UpdateCall = (i64, Vec<String>, Option<String>, Option<String>);

    /// `MockMemoryBankObserver`: records each call.
    #[derive(Default)]
    struct MockObserver {
        added: RefCell<Vec<String>>,
        updated: RefCell<Vec<UpdateCall>>,
        deleted: RefCell<Vec<Vec<i64>>>,
    }

    impl MemoryBankObserver for MockObserver {
        fn on_memory_bank_entry_added(&self, entry: &MemoryBankEntry) {
            self.added.borrow_mut().push(entry.tab_title.clone());
        }

        fn on_memory_bank_entry_updated(
            &self,
            id: i64,
            tags: &[String],
            note: Option<&str>,
            collection: Option<&str>,
        ) {
            self.updated.borrow_mut().push((
                id,
                tags.to_vec(),
                note.map(str::to_string),
                collection.map(str::to_string),
            ));
        }

        fn on_memory_bank_entries_deleted(&self, ids: &[i64]) {
            self.deleted.borrow_mut().push(ids.to_vec());
        }
    }

    #[test]
    fn observer_notified_on_mutations() {
        let mut memory_bank = bank();
        let observer = Rc::new(MockObserver::default());
        let as_dyn: Rc<dyn MemoryBankObserver> = observer.clone();
        memory_bank.add_observer(&as_dyn);

        memory_bank
            .save_memory_bank_entry(tab("https://www.google.com", "Google", "Page text"), None);
        assert_eq!(*observer.added.borrow(), ["Google"]);
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), 1);
        let id = entries[0].id;

        memory_bank.update_entry_annotations(
            id,
            vec!["tag1".into()],
            Some("Note".into()),
            Some("Work".into()),
            None,
        );
        assert_eq!(
            *observer.updated.borrow(),
            [(
                id,
                vec!["tag1".to_string()],
                Some("Note".to_string()),
                Some("Work".to_string()),
            )]
        );

        // Updating a non-existent entry does not notify observers.
        memory_bank.update_entry_annotations(
            999_999,
            vec!["tag1".into()],
            Some("Note".into()),
            Some("Work".into()),
            None,
        );
        assert_eq!(observer.updated.borrow().len(), 1);

        // Deleting a non-existent entry does not notify observers.
        memory_bank.delete_entries(&[999_999], None);
        assert!(observer.deleted.borrow().is_empty());

        // Deleting an existing entry notifies observers with the deleted IDs.
        memory_bank.delete_entries(&[id, 999_999], None);
        assert_eq!(*observer.deleted.borrow(), [vec![id]]);

        memory_bank.remove_observer(&as_dyn);
        memory_bank
            .save_memory_bank_entry(tab("https://www.google.com", "Google", "Page text"), None);
        assert_eq!(observer.added.borrow().len(), 1);
    }

    #[test]
    fn evicts_least_recently_used_entry_past_capacity() {
        let mut memory_bank = bank();
        for n in 0..=MAX_ENTRIES {
            memory_bank.save_memory_bank_entry(
                tab(&format!("https://example.com/{n}"), "Tab", "Text"),
                None,
            );
        }
        let entries = all_entries(&memory_bank);
        assert_eq!(entries.len(), MAX_ENTRIES);
        // The first one saved is the least recently used, and it was dropped.
        assert!(entries
            .iter()
            .all(|e| e.url != gurl("https://example.com/0")));
        assert_eq!(
            entries[0].url,
            gurl(&format!("https://example.com/{MAX_ENTRIES}"))
        );
    }
}
