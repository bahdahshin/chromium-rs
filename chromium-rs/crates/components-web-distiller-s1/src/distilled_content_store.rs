// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_distiller/core/distilled_content_store.h` and `.cc`: the
//! store of distilled articles, and an in-memory store with a least recently
//! used limit.
//!
//! Differences from the C++:
//!
//! - `DistilledArticleProto` is generated from `distilled_article.proto`, which
//!   chromium-proto does not generate. The store is generic over the article
//!   type [`DistilledArticle`], which has the one call the store makes: the URLs
//!   of its pages.
//! - `base::SingleThreadTaskRunner::GetCurrentDefault()` is the
//!   [`TaskQueue`] that the store is given. The callbacks are posted to it.
//! - `base::LRUCache` is the private [`LruCache`] of this module. It has the
//!   same `Put` and `Get` order, and it drops an evicted value at once.
//! - `CacheDeletor` is the `Drop` of the cached article. It removes the URL
//!   mappings that still point to its entry, as the deleter does. The URL map is
//!   shared with the article through an `Rc`, so the map stays alive while the
//!   cache is cleared.
//! - The URL keys are byte strings. A GURL spec is ASCII, and the URLs of a
//!   proto are its `url` strings.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_payments_s3::article_entry::ArticleEntry;

/// `kDefaultMaxNumCachedEntries`.
pub const DEFAULT_MAX_NUM_CACHED_ENTRIES: usize = 32;

/// The part of `DistilledArticleProto` that the store uses.
pub trait DistilledArticle: Clone + Default + PartialEq {
    /// The `url()` of each page, in order, or `None` for a page without one
    /// (`!page.has_url()`).
    fn page_urls(&self) -> Vec<Option<&str>>;
}

/// `DistilledContentStore::SaveCallback`.
pub type SaveCallback = Box<dyn FnOnce(bool)>;

/// `DistilledContentStore::LoadCallback`. The article is always given, and it
/// is empty when the load failed.
pub type LoadCallback<T> = Box<dyn FnOnce(bool, Box<T>)>;

/// `DistilledContentStore`.
pub trait DistilledContentStore<T: DistilledArticle> {
    /// `SaveContent`. The callback, if any, runs later on the task queue.
    fn save_content(&mut self, entry: &ArticleEntry, proto: &T, callback: Option<SaveCallback>);

    /// `LoadContent`. Does nothing without a callback. Otherwise the callback
    /// runs later on the task queue.
    fn load_content(&mut self, entry: &ArticleEntry, callback: Option<LoadCallback<T>>);
}

/// `base::LRUCache`: the most recently used entry is first. A `Put` of a
/// new key evicts the least recently used entry when the cache is full.
struct LruCache<V> {
    capacity: usize,
    /// The keys, the most recently used first.
    order: VecDeque<Vec<u8>>,
    entries: HashMap<Vec<u8>, V>,
}

impl<V> LruCache<V> {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            order: VecDeque::new(),
            entries: HashMap::new(),
        }
    }

    /// `Put(key, value)`. An existing entry with the key is replaced, and its
    /// value is dropped. Otherwise the least recently used entries are evicted
    /// to make room.
    fn put(&mut self, key: Vec<u8>, value: V) {
        self.erase(&key);
        while self.capacity > 0 && self.order.len() >= self.capacity {
            let Some(oldest) = self.order.pop_back() else {
                break;
            };
            self.entries.remove(&oldest);
        }
        if self.capacity == 0 {
            return;
        }
        self.order.push_front(key.clone());
        self.entries.insert(key, value);
    }

    /// `Get(key)`: the entry, made the most recently used one.
    fn get(&mut self, key: &[u8]) -> Option<&mut V> {
        let position = self.order.iter().position(|k| k.as_slice() == key)?;
        let key = self.order.remove(position)?;
        self.order.push_front(key.clone());
        self.entries.get_mut(&key)
    }

    /// Removes the entry of `key`, if any, and drops its value.
    fn erase(&mut self, key: &[u8]) {
        if let Some(position) = self.order.iter().position(|k| k.as_slice() == key) {
            self.order.remove(position);
            self.entries.remove(key);
        }
    }

    /// `Clear()`: drops every value, most recently used first.
    fn clear(&mut self) {
        while let Some(key) = self.order.pop_front() {
            self.entries.remove(&key);
        }
    }
}

/// The URL keys of the pages of `proto` that have a URL.
fn url_keys<T: DistilledArticle>(proto: &T) -> Vec<Vec<u8>> {
    proto
        .page_urls()
        .into_iter()
        .flatten()
        .map(|url| url.as_bytes().to_vec())
        .collect()
}

/// `InMemoryContentStore::EraseUrlToIdMapping`: removes the mappings of the
/// pages of `proto` that still point to `entry_id`.
fn erase_url_to_id_mapping<T: DistilledArticle>(
    url_to_id: &mut HashMap<Vec<u8>, String>,
    proto: &T,
    entry_id: &str,
) {
    for key in url_keys(proto) {
        if url_to_id.get(&key).is_some_and(|id| id == entry_id) {
            url_to_id.remove(&key);
        }
    }
}

/// A cached article with its entry ID and the URL map. Dropping it is the
/// `CacheDeletor`.
struct CachedArticle<T: DistilledArticle> {
    article: T,
    entry_id: String,
    url_to_id: Rc<RefCell<HashMap<Vec<u8>, String>>>,
}

impl<T: DistilledArticle> Drop for CachedArticle<T> {
    fn drop(&mut self) {
        erase_url_to_id_mapping(
            &mut self.url_to_id.borrow_mut(),
            &self.article,
            &self.entry_id,
        );
    }
}

/// `InMemoryContentStore`.
pub struct InMemoryContentStore<T: DistilledArticle> {
    task_queue: TaskQueue,
    cache: LruCache<CachedArticle<T>>,
    url_to_id: Rc<RefCell<HashMap<Vec<u8>, String>>>,
}

impl<T: DistilledArticle> Drop for InMemoryContentStore<T> {
    /// `~InMemoryContentStore`: clears the cache first, so that every cached
    /// article removes its URL mappings.
    fn drop(&mut self) {
        self.cache.clear();
    }
}

impl<T: DistilledArticle + 'static> InMemoryContentStore<T> {
    /// `InMemoryContentStore(max_num_entries)`. The callbacks are posted to
    /// `task_queue`.
    pub fn new(max_num_entries: usize, task_queue: TaskQueue) -> Self {
        Self {
            task_queue,
            cache: LruCache::new(max_num_entries),
            url_to_id: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    /// `InjectContent`: saves the content synchronously.
    pub fn inject_content(&mut self, entry: &ArticleEntry, proto: &T) {
        self.cache.put(
            entry.entry_id.as_bytes().to_vec(),
            CachedArticle {
                article: proto.clone(),
                entry_id: entry.entry_id.clone(),
                url_to_id: Rc::clone(&self.url_to_id),
            },
        );
        self.add_url_to_id_mapping(entry, proto);
    }

    /// `AddUrlToIdMapping`.
    fn add_url_to_id_mapping(&mut self, entry: &ArticleEntry, proto: &T) {
        let mut url_to_id = self.url_to_id.borrow_mut();
        for key in url_keys(proto) {
            url_to_id.insert(key, entry.entry_id.clone());
        }
    }
}

impl<T: DistilledArticle + 'static> DistilledContentStore<T> for InMemoryContentStore<T> {
    fn save_content(&mut self, entry: &ArticleEntry, proto: &T, callback: Option<SaveCallback>) {
        self.inject_content(entry, proto);
        if let Some(callback) = callback {
            self.task_queue.post(move || callback(true));
        }
    }

    fn load_content(&mut self, entry: &ArticleEntry, callback: Option<LoadCallback<T>>) {
        let Some(callback) = callback else {
            return;
        };

        let mut found = self
            .cache
            .get(entry.entry_id.as_bytes())
            .map(|cached| cached.article.clone());
        if found.is_none() {
            // Could not find the article by entry ID, so look it up by URL.
            for page in &entry.pages {
                let Some(id) = self.url_to_id.borrow().get(page.spec()).cloned() else {
                    continue;
                };
                found = self
                    .cache
                    .get(id.as_bytes())
                    .map(|cached| cached.article.clone());
                if found.is_some() {
                    break;
                }
            }
        }

        let success = found.is_some();
        let distilled_article = Box::new(found.unwrap_or_default());
        self.task_queue
            .post(move || callback(success, distilled_article));
    }
}

#[cfg(test)]
mod tests;
