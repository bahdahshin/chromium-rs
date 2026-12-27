// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::PathService` that `dbus_paths` uses. `chromium-base` has
//! no path service, so the providers and the overrides are kept for each
//! thread here, as the C++ keeps them for the process.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A provider of the paths in `[start, end)`. It returns `None` for a key that
/// it does not know.
type Provider = fn(key: i32) -> Option<PathBuf>;

thread_local! {
    static PROVIDERS: RefCell<Vec<(i32, i32, Provider)>> = const { RefCell::new(Vec::new()) };
    static OVERRIDES: RefCell<BTreeMap<i32, PathBuf>> = const { RefCell::new(BTreeMap::new()) };
}

/// `base::PathService::RegisterProvider`: `provider` answers for the keys in
/// `[start, end)`.
/// `PathService::RegisterProvider`. The keys `[start, end)` of a provider must
/// not overlap the keys of another provider.
pub fn register_provider(provider: Provider, start: i32, end: i32) {
    debug_assert!(end > start, "the key range of a provider is empty");
    PROVIDERS.with(|providers| {
        let mut providers = providers.borrow_mut();
        debug_assert!(
            providers
                .iter()
                .all(|(other_start, other_end, _)| start >= *other_end || end <= *other_start),
            "the key ranges of two providers overlap"
        );
        providers.push((start, end, provider));
    });
}

/// `base::PathService::Override`: `key` gives `path` from now on, before the
/// providers are asked.
pub fn override_path(key: i32, path: PathBuf) {
    OVERRIDES.with(|overrides| {
        overrides.borrow_mut().insert(key, path);
    });
}

/// `base::PathService::Get`: the overridden path, or the path that a provider
/// gives, or `None`.
pub fn get(key: i32) -> Option<PathBuf> {
    if let Some(path) = OVERRIDES.with(|overrides| overrides.borrow().get(&key).cloned()) {
        return Some(path);
    }
    // As in C++, every provider is asked, and the newest one first. The key
    // range is only for the check at registration.
    let providers: Vec<(i32, i32, Provider)> =
        PROVIDERS.with(|providers| providers.borrow().clone());
    providers
        .into_iter()
        .rev()
        .find_map(|(_, _, provider)| provider(key))
}
