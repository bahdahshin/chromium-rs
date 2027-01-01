// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The storage of the context hub: the memory bank table and its embeddings.
//!
//! Port of `chrome/browser/context_hub/storage/context_hub_backend.h`. The
//! header is an interface. Its implementation is in other files, which are not
//! part of this slice, so this module has the trait only.
//!
//! The types of the C++ header that are declared elsewhere are associated
//! types: `MemoryBankEntry` is [`ContextHubBackend::Entry`], and
//! `passage_embeddings::Embedding` is [`ContextHubBackend::Embedding`]. The
//! callbacks are boxed `FnOnce`s. A `const` method of the C++ is `&self`.

/// The callback of the string lists: `GetStringsCallback`.
pub type GetStringsCallback = Box<dyn FnOnce(&[String])>;

/// `ContextHubBackend`.
pub trait ContextHubBackend {
    /// `MemoryBankEntry`.
    type Entry;

    /// `passage_embeddings::Embedding`.
    type Embedding;

    /// `AddOrUpdateMemoryBankEntry`: adds or updates an entry of the memory
    /// bank table. The callback gets the id of the entry, or `None` on failure.
    fn add_or_update_memory_bank_entry(
        &mut self,
        entry: Self::Entry,
        callback: Box<dyn FnOnce(Option<i64>)>,
    );

    /// `UpdateMemoryBankEntryAnnotations`: updates the tags, note and
    /// collection of an existing entry.
    fn update_memory_bank_entry_annotations(
        &mut self,
        id: i64,
        tags: Vec<String>,
        note: Option<String>,
        collection: Option<String>,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `DeleteMemoryBankEntries`: deletes the entries with the given ids.
    fn delete_memory_bank_entries(&mut self, ids: &[i64], callback: Box<dyn FnOnce(bool)>);

    /// `GetAllMemoryBankEntries`: all entries of the memory bank table.
    fn get_all_memory_bank_entries(&self, callback: Box<dyn FnOnce(Vec<Self::Entry>)>);

    /// `GetMemoryBankEntriesByIds`: the entries with the given ids.
    fn get_memory_bank_entries_by_ids(
        &self,
        ids: &[i64],
        callback: Box<dyn FnOnce(Vec<Self::Entry>)>,
    );

    /// `GetAllMemoryBankTags`: all unique tags of the memory bank table.
    fn get_all_memory_bank_tags(&self, callback: GetStringsCallback);

    /// `GetAllMemoryBankCollections`: all unique collections of the memory
    /// bank table.
    fn get_all_memory_bank_collections(&self, callback: GetStringsCallback);

    /// `AddOrUpdateMemoryBankEmbeddings`: sets the passage embeddings of an
    /// entry.
    fn add_or_update_memory_bank_embeddings(
        &mut self,
        entry_id: i64,
        embeddings: Vec<Self::Embedding>,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `SearchMemoryBankEntriesByEmbedding`: up to `max_results` entries whose
    /// best passage embedding scores at least `min_score` against
    /// `query_embedding`, in descending order of similarity. The scoring runs on
    /// the database sequence.
    fn search_memory_bank_entries_by_embedding(
        &mut self,
        query_embedding: Self::Embedding,
        min_score: f32,
        max_results: usize,
        callback: Box<dyn FnOnce(Vec<Self::Entry>)>,
    );

    /// `GetMemoryBankEntryIdsWithoutEmbeddings`: the ids of the entries that
    /// have no embeddings yet.
    fn get_memory_bank_entry_ids_without_embeddings(&mut self, callback: Box<dyn FnOnce(Vec<i64>)>);

    /// `SetMemoryBankEmbeddingsVersion`: records the embedder model version.
    /// When it differs from the stored version, all stored embeddings are
    /// deleted, so that
    /// [`get_memory_bank_entry_ids_without_embeddings`](Self::get_memory_bank_entry_ids_without_embeddings)
    /// returns every entry.
    fn set_memory_bank_embeddings_version(&mut self, version: i64, callback: Box<dyn FnOnce(bool)>);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// A backend that keeps its entries in a list, with no embeddings.
    #[derive(Default)]
    struct FakeBackend {
        entries: Vec<(i64, String)>,
        next_id: i64,
        embeddings_version: Option<i64>,
    }

    impl ContextHubBackend for FakeBackend {
        type Entry = (i64, String);
        type Embedding = Vec<f32>;

        fn add_or_update_memory_bank_entry(
            &mut self,
            entry: Self::Entry,
            callback: Box<dyn FnOnce(Option<i64>)>,
        ) {
            self.next_id += 1;
            self.entries.push((self.next_id, entry.1));
            callback(Some(self.next_id));
        }

        fn update_memory_bank_entry_annotations(
            &mut self,
            _id: i64,
            _tags: Vec<String>,
            _note: Option<String>,
            _collection: Option<String>,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(true);
        }

        fn delete_memory_bank_entries(&mut self, ids: &[i64], callback: Box<dyn FnOnce(bool)>) {
            self.entries.retain(|(id, _)| !ids.contains(id));
            callback(true);
        }

        fn get_all_memory_bank_entries(&self, callback: Box<dyn FnOnce(Vec<Self::Entry>)>) {
            callback(self.entries.clone());
        }

        fn get_memory_bank_entries_by_ids(
            &self,
            ids: &[i64],
            callback: Box<dyn FnOnce(Vec<Self::Entry>)>,
        ) {
            callback(
                self.entries
                    .iter()
                    .filter(|(id, _)| ids.contains(id))
                    .cloned()
                    .collect(),
            );
        }

        fn get_all_memory_bank_tags(&self, callback: GetStringsCallback) {
            callback(&[]);
        }

        fn get_all_memory_bank_collections(&self, callback: GetStringsCallback) {
            callback(&[]);
        }

        fn add_or_update_memory_bank_embeddings(
            &mut self,
            _entry_id: i64,
            _embeddings: Vec<Self::Embedding>,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(true);
        }

        fn search_memory_bank_entries_by_embedding(
            &mut self,
            _query_embedding: Self::Embedding,
            _min_score: f32,
            _max_results: usize,
            callback: Box<dyn FnOnce(Vec<Self::Entry>)>,
        ) {
            callback(Vec::new());
        }

        fn get_memory_bank_entry_ids_without_embeddings(
            &mut self,
            callback: Box<dyn FnOnce(Vec<i64>)>,
        ) {
            callback(self.entries.iter().map(|(id, _)| *id).collect());
        }

        fn set_memory_bank_embeddings_version(
            &mut self,
            version: i64,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            self.embeddings_version = Some(version);
            callback(true);
        }
    }

    #[test]
    fn added_entries_get_ids_and_can_be_deleted() {
        let mut backend = FakeBackend::default();
        let id = Rc::new(Cell::new(None));
        let sink = Rc::clone(&id);
        backend.add_or_update_memory_bank_entry(
            (0, "note".to_string()),
            Box::new(move |assigned| sink.set(assigned)),
        );
        assert_eq!(id.get(), Some(1));

        let deleted = Rc::new(Cell::new(false));
        let sink = Rc::clone(&deleted);
        backend.delete_memory_bank_entries(&[1], Box::new(move |ok| sink.set(ok)));
        assert!(deleted.get());

        let remaining = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&remaining);
        backend.get_all_memory_bank_entries(Box::new(move |entries| *sink.borrow_mut() = entries));
        assert!(remaining.borrow().is_empty());
    }

    #[test]
    fn embeddings_version_is_recorded() {
        let mut backend = FakeBackend::default();
        backend.set_memory_bank_embeddings_version(3, Box::new(|_| {}));
        assert_eq!(backend.embeddings_version, Some(3));
    }
}
