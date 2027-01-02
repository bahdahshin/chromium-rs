// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/media/glic_media_page_cache.{h,cc}`.
//!
//! The cache is an ordered list of entries, with the most recent one first.
//! Each [`Entry`] belongs to at most one cache. The C++ entries are nodes of an
//! intrusive list, and they unlink themselves when they are destroyed. The Rust
//! entries keep a `Weak` link to their cache, and the cache keeps shared handles
//! ([`EntryHandle`]) to its entries. Handles are compared with `Rc::ptr_eq`, as
//! the C++ compares pointers.
//!
//! The C++ `UnsafeLinkNode` sentinel is not ported. `head()` is the first entry,
//! or `None` when the cache is empty; `end()` is always `None`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

/// Gives each cache a number, which the entries use to name their cache.
static NEXT_CACHE_ID: AtomicU64 = AtomicU64::new(1);

/// The state of one cache: its number and its entries, most recent first.
struct CacheState {
    id: u64,
    order: VecDeque<Rc<EntryNode>>,
}

/// The state of one entry: the cache it belongs to, if any.
pub struct EntryNode {
    cache: RefCell<Weak<RefCell<CacheState>>>,
}

/// A shared handle to an entry of a cache, as [`GlicMediaPageCache::front`]
/// returns. Two handles are the same entry when `Rc::ptr_eq` holds.
pub type EntryHandle = Rc<EntryNode>;

impl EntryNode {
    /// `next()`: the entry after this one in its cache, if any.
    pub fn next(&self) -> Option<EntryHandle> {
        let cache = self.cache.borrow().upgrade()?;
        let state = cache.borrow();
        let index = state
            .order
            .iter()
            .position(|node| std::ptr::eq(Rc::as_ptr(node), self))?;
        state.order.get(index + 1).map(Rc::clone)
    }
}

/// `GlicMediaPageCache::Entry`: a cache entry, owned by the caller.
///
/// Dropping the entry removes it from its cache.
pub struct Entry {
    node: EntryHandle,
}

impl Default for Entry {
    fn default() -> Self {
        Self::new()
    }
}

impl Entry {
    /// `Entry()`: an entry that is not in any cache.
    pub fn new() -> Self {
        Self {
            node: Rc::new(EntryNode {
                cache: RefCell::new(Weak::new()),
            }),
        }
    }

    /// `cache()`: the number of the cache that this entry belongs to, or `None`
    /// if it is not cached. The number is the one of [`GlicMediaPageCache::id`].
    pub fn cache_id(&self) -> Option<u64> {
        let cache = self.node.cache.borrow().upgrade()?;
        let id = cache.borrow().id;
        Some(id)
    }

    /// `OnCached(cache)`: notes that the entry was added to `cache`.
    ///
    /// # Panics
    ///
    /// Panics if the entry is already in a cache.
    pub fn on_cached(&self, cache: &GlicMediaPageCache) {
        assert!(
            self.cache_id().is_none(),
            "Entry::on_cached: entry is already cached"
        );
        *self.node.cache.borrow_mut() = Rc::downgrade(&cache.state);
    }

    /// `OnUncached()`: notes that the entry was removed from its cache.
    ///
    /// # Panics
    ///
    /// Panics if the entry is not in a cache.
    pub fn on_uncached(&self) {
        assert!(
            self.cache_id().is_some(),
            "Entry::on_uncached: entry is not cached"
        );
        *self.node.cache.borrow_mut() = Weak::new();
    }

    /// `next() != nullptr`: true if the entry is in the list of its cache.
    fn is_in_list(&self) -> bool {
        let Some(cache) = self.node.cache.borrow().upgrade() else {
            return false;
        };
        let state = cache.borrow();
        state.order.iter().any(|node| Rc::ptr_eq(node, &self.node))
    }

    /// `next()`: the entry after this one in its cache, if any.
    pub fn next(&self) -> Option<EntryHandle> {
        self.node.next()
    }

    /// The handle of this entry, for the cache.
    pub fn handle(&self) -> EntryHandle {
        Rc::clone(&self.node)
    }
}

impl Drop for Entry {
    /// `~Entry()`: removes the entry from its cache, if it is in one.
    fn drop(&mut self) {
        let Some(cache) = self.node.cache.borrow().upgrade() else {
            return;
        };
        // The removed handle is dropped after the borrow ends.
        let removed = {
            let mut state = cache.borrow_mut();
            let index = state
                .order
                .iter()
                .position(|node| Rc::ptr_eq(node, &self.node));
            index.and_then(|index| state.order.remove(index))
        };
        drop(removed);
        *self.node.cache.borrow_mut() = Weak::new();
    }
}

/// `GlicMediaPageCache`: the pages with media, most recent first.
pub struct GlicMediaPageCache {
    state: Rc<RefCell<CacheState>>,
}

impl Default for GlicMediaPageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl GlicMediaPageCache {
    /// `GlicMediaPageCache()`: an empty cache.
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(CacheState {
                id: NEXT_CACHE_ID.fetch_add(1, Ordering::Relaxed),
                order: VecDeque::new(),
            })),
        }
    }

    /// The number of this cache, as [`Entry::cache_id`] returns it.
    pub fn id(&self) -> u64 {
        self.state.borrow().id
    }

    /// `PlaceAtFront(entry)`: moves the entry to the front, or adds it there.
    ///
    /// # Panics
    ///
    /// Panics if the entry belongs to another cache.
    pub fn place_at_front(&self, entry: &Entry) {
        // It is fine if `entry` is in this cache already, or in no cache. It is
        // not fine if it is in some other cache.
        let cache_id = entry.cache_id();
        assert!(
            cache_id.is_none() || cache_id == Some(self.id()),
            "PlaceAtFront: entry belongs to another cache"
        );
        if entry.is_in_list() {
            self.remove_from_cache(entry);
        }
        self.state.borrow_mut().order.push_front(entry.handle());
        if entry.cache_id().is_none() {
            entry.on_cached(self);
        }
    }

    /// `RemoveFromCache(entry)`: removes the entry, which must be in this cache.
    ///
    /// # Panics
    ///
    /// Panics if the entry is not in this cache.
    pub fn remove_from_cache(&self, entry: &Entry) {
        assert!(
            entry.is_in_list(),
            "RemoveFromCache: entry is not in a list"
        );
        assert_eq!(
            entry.cache_id(),
            Some(self.id()),
            "RemoveFromCache: entry belongs to another cache"
        );
        let removed = {
            let mut state = self.state.borrow_mut();
            let index = state
                .order
                .iter()
                .position(|node| Rc::ptr_eq(node, &entry.node));
            index.and_then(|index| state.order.remove(index))
        };
        drop(removed);
        entry.on_uncached();
    }

    /// `front()`: the most recent entry, or `None` if the cache is empty.
    pub fn front(&self) -> Option<EntryHandle> {
        self.state.borrow().order.front().map(Rc::clone)
    }

    /// `head()`: the first entry, or `None` if the cache is empty.
    pub fn head(&self) -> Option<EntryHandle> {
        self.front()
    }

    /// `end()`: the end of the list, which is always `None` here.
    pub fn end(&self) -> Option<EntryHandle> {
        None
    }

    /// `cache_for_testing()`: the entries, most recent first.
    pub fn cache_for_testing(&self) -> Vec<EntryHandle> {
        self.state.borrow().order.iter().map(Rc::clone).collect()
    }
}

impl Drop for GlicMediaPageCache {
    /// `~GlicMediaPageCache()`: removes every entry, so that none of them
    /// belongs to this cache any more.
    fn drop(&mut self) {
        let entries: Vec<EntryHandle> = self.state.borrow_mut().order.drain(..).collect();
        for entry in &entries {
            *entry.cache.borrow_mut() = Weak::new();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_front(cache: &GlicMediaPageCache, entry: &Entry) -> bool {
        cache
            .front()
            .is_some_and(|front| Rc::ptr_eq(&front, &entry.node))
    }

    #[test]
    fn adds_in_order() {
        let cache = GlicMediaPageCache::new();
        let entry1 = Entry::new();
        let entry2 = Entry::new();

        // The first item goes at the front.
        cache.place_at_front(&entry1);
        assert!(is_front(&cache, &entry1));

        // The second item pushes the first one back.
        cache.place_at_front(&entry2);
        assert!(is_front(&cache, &entry2));
        assert!(cache
            .front()
            .and_then(|front| front.next())
            .is_some_and(|next| Rc::ptr_eq(&next, &entry1.node)));

        // Re-adding the first item moves it to the front again.
        cache.place_at_front(&entry1);
        assert!(is_front(&cache, &entry1));
        assert!(cache
            .front()
            .and_then(|front| front.next())
            .is_some_and(|next| Rc::ptr_eq(&next, &entry2.node)));
    }

    #[test]
    fn cache_clears_on_destruction() {
        let cache = Box::new(GlicMediaPageCache::new());
        let cache_id = cache.id();
        let entry = Entry::new();
        assert_eq!(entry.cache_id(), None);

        cache.place_at_front(&entry);
        assert!(entry.next().is_none());
        assert_eq!(entry.cache_id(), Some(cache_id));

        // Dropping the cache removes `entry` from it.
        drop(cache);
        assert!(entry.next().is_none());
        assert_eq!(entry.cache_id(), None);
    }

    #[test]
    fn entries_auto_remove_on_destruction() {
        let cache = GlicMediaPageCache::new();

        let entry = Box::new(Entry::new());
        cache.place_at_front(&entry);
        assert!(!cache.cache_for_testing().is_empty());

        drop(entry);
        assert!(cache.cache_for_testing().is_empty());
    }

    #[test]
    fn place_at_front_of_another_cache_panics() {
        let first = GlicMediaPageCache::new();
        let second = GlicMediaPageCache::new();
        let entry = Entry::new();
        first.place_at_front(&entry);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            second.place_at_front(&entry);
        }));
        assert!(result.is_err());
        assert_eq!(entry.cache_id(), Some(first.id()));
    }

    #[test]
    fn head_and_end() {
        let cache = GlicMediaPageCache::new();
        let entry = Entry::new();
        assert!(cache.head().is_none());
        assert!(cache.end().is_none());
        cache.place_at_front(&entry);
        assert!(cache
            .head()
            .is_some_and(|head| Rc::ptr_eq(&head, &entry.node)));
        cache.remove_from_cache(&entry);
        assert!(cache.head().is_none());
    }
}
