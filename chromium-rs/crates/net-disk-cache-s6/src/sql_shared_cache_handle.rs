// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_shared_cache_handle.h` and `.cc`.
//!
//! The C++ `SqlSharedCache` is not in any crate yet. The handle therefore uses
//! the two calls that it makes on the cache, `IncrementHandleCount` and
//! `DecrementHandleCount`, through [`SqlSharedCacheHandleOwner`]. The cache
//! implements that trait when it is ported. The `->` and `get()` accessors
//! return the cache as `dyn SqlSharedCacheHandleOwner`, so they expose only
//! what the trait exposes.

use std::rc::{Rc, Weak};

/// The part of `SqlSharedCache` that its handles use.
pub trait SqlSharedCacheHandleOwner {
    /// `SqlSharedCache::IncrementHandleCount`. Called once for each handle
    /// that is created.
    fn increment_handle_count(&self);

    /// `SqlSharedCache::DecrementHandleCount`. Called once for each handle
    /// that is destroyed while the cache is still alive.
    fn decrement_handle_count(&self);
}

/// `disk_cache::SqlSharedCacheHandle`: a reference to a shared cache that
/// counts the handles that are open. It does not keep the cache alive.
///
/// The C++ handle is reference counted and is created only by `SqlSharedCache`
/// (through a `base::PassKey`). Here it is created with [`Self::new`] and
/// shared with `Rc`, and any caller can create one. The C++ `NET_EXPORT_PRIVATE`
/// visibility is not expressed.
pub struct SqlSharedCacheHandle {
    weak_cache: Weak<dyn SqlSharedCacheHandleOwner>,
}

impl SqlSharedCacheHandle {
    /// Creates a handle associated with `weak_cache` and increments the
    /// handle count of the cache.
    ///
    /// # Panics
    ///
    /// Panics if the cache has already been destroyed. This is the C++
    /// `CHECK(weak_cache_)`.
    pub fn new(weak_cache: Weak<dyn SqlSharedCacheHandleOwner>) -> Rc<Self> {
        let cache = weak_cache
            .upgrade()
            .expect("SqlSharedCacheHandle needs a live SqlSharedCache");
        cache.increment_handle_count();
        Rc::new(Self { weak_cache })
    }

    /// Returns true if the underlying cache is still valid and alive. This is
    /// the C++ `explicit operator bool`.
    pub fn is_valid(&self) -> bool {
        self.weak_cache.strong_count() > 0
    }

    /// Returns the underlying cache, or `None` if it has been destroyed. This
    /// is the C++ `get()`. The C++ `operator->` gives the same pointer, so
    /// callers use the result the way they would use it in C++.
    pub fn get(&self) -> Option<Rc<dyn SqlSharedCacheHandleOwner>> {
        self.weak_cache.upgrade()
    }
}

impl Drop for SqlSharedCacheHandle {
    /// Decrements the handle count of the cache if it is still alive.
    fn drop(&mut self) {
        if let Some(cache) = self.weak_cache.upgrade() {
            cache.decrement_handle_count();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A cache that counts its handles.
    #[derive(Default)]
    struct FakeCache {
        handle_count: Cell<i32>,
        increments: Cell<i32>,
        decrements: Cell<i32>,
    }

    impl SqlSharedCacheHandleOwner for FakeCache {
        fn increment_handle_count(&self) {
            self.handle_count.set(self.handle_count.get() + 1);
            self.increments.set(self.increments.get() + 1);
        }
        fn decrement_handle_count(&self) {
            self.handle_count.set(self.handle_count.get() - 1);
            self.decrements.set(self.decrements.get() + 1);
        }
    }

    fn weak_of(cache: &Rc<FakeCache>) -> Weak<dyn SqlSharedCacheHandleOwner> {
        let dyn_cache: Rc<dyn SqlSharedCacheHandleOwner> = cache.clone();
        Rc::downgrade(&dyn_cache)
    }

    #[test]
    fn creating_and_dropping_handles_counts_them() {
        let cache = Rc::new(FakeCache::default());
        let first = SqlSharedCacheHandle::new(weak_of(&cache));
        let second = SqlSharedCacheHandle::new(weak_of(&cache));
        assert_eq!(2, cache.handle_count.get());
        assert!(first.is_valid());
        assert!(second.get().is_some());

        drop(first);
        assert_eq!(1, cache.handle_count.get());
        drop(second);
        assert_eq!(0, cache.handle_count.get());
        assert_eq!(2, cache.increments.get());
        assert_eq!(2, cache.decrements.get());
    }

    #[test]
    fn handle_reports_invalid_after_cache_is_destroyed() {
        let cache = Rc::new(FakeCache::default());
        let handle = SqlSharedCacheHandle::new(weak_of(&cache));
        drop(cache);
        assert!(!handle.is_valid());
        assert!(handle.get().is_none());
    }

    #[test]
    #[should_panic(expected = "live SqlSharedCache")]
    fn creating_handle_for_destroyed_cache_panics() {
        let cache = Rc::new(FakeCache::default());
        let weak = weak_of(&cache);
        drop(cache);
        let _ = SqlSharedCacheHandle::new(weak);
    }
}
