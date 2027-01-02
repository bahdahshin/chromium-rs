// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/keyed_service/core/simple_key_map.h` and `.cc`.
//!
//! The C++ map holds pointers to browser contexts and to factory keys. Here
//! each is given as an identity number, which the caller chooses. The map is
//! per thread, as the C++ map is used on the UI thread.

use std::cell::RefCell;
use std::collections::BTreeMap;

/// The identity of a `content::BrowserContext`.
pub type BrowserContextId = usize;

/// The identity of a `SimpleFactoryKey`.
pub type SimpleFactoryKeyId = usize;

thread_local! {
    static INSTANCE: RefCell<SimpleKeyMap> = RefCell::new(SimpleKeyMap::new());
}

/// `SimpleKeyMap`: which factory key belongs to which browser context.
#[derive(Debug, Default)]
pub struct SimpleKeyMap {
    mapping: BTreeMap<BrowserContextId, SimpleFactoryKeyId>,
}

impl SimpleKeyMap {
    fn new() -> Self {
        Self {
            mapping: BTreeMap::new(),
        }
    }

    /// `SimpleKeyMap::GetInstance()`: runs `f` on the map of this thread.
    pub fn with_instance<R>(f: impl FnOnce(&mut SimpleKeyMap) -> R) -> R {
        INSTANCE.with(|map| f(&mut map.borrow_mut()))
    }

    /// `Associate`: a browser context that creates or takes ownership of a
    /// factory key registers it here.
    pub fn associate(&mut self, browser_context: BrowserContextId, key: SimpleFactoryKeyId) {
        debug_assert!(
            !self.mapping.contains_key(&browser_context),
            "browser context is associated twice"
        );
        self.mapping.insert(browser_context, key);
    }

    /// `Dissociate`: a browser context that is destroyed, or that loses the
    /// factory key, removes the association.
    pub fn dissociate(&mut self, browser_context: BrowserContextId) {
        debug_assert!(
            self.mapping.contains_key(&browser_context),
            "browser context is not associated"
        );
        self.mapping.remove(&browser_context);
    }

    /// `GetForBrowserContext`: the factory key of the browser context. `None`
    /// if there is none, which the C++ `DCHECK`s on.
    pub fn get_for_browser_context(
        &self,
        browser_context: BrowserContextId,
    ) -> Option<SimpleFactoryKeyId> {
        let key = self.mapping.get(&browser_context).copied();
        debug_assert!(key.is_some(), "browser context has no factory key");
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associate_get_and_dissociate() {
        SimpleKeyMap::with_instance(|map| {
            map.associate(1, 10);
            map.associate(2, 20);
            assert_eq!(map.get_for_browser_context(1), Some(10));
            assert_eq!(map.get_for_browser_context(2), Some(20));
            map.dissociate(1);
            assert!(!map.mapping.contains_key(&1));
            assert_eq!(map.mapping.len(), 1);
        });
    }

    #[test]
    fn the_map_is_per_thread() {
        SimpleKeyMap::with_instance(|map| map.associate(7, 70));
        let other_thread =
            std::thread::spawn(|| SimpleKeyMap::with_instance(|map| map.mapping.is_empty()));
        assert!(other_thread.join().unwrap_or(false));
        SimpleKeyMap::with_instance(|map| map.dissociate(7));
    }
}
