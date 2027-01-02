// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/extension_paths.{h,cc}`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// `PATH_START`: the first key of the extensions path provider.
pub const PATH_START: i32 = 6000;
/// `DIR_TEST_DATA`: valid only in a development environment.
pub const DIR_TEST_DATA: i32 = 6001;
/// `PATH_END`: one past the last key of the provider.
pub const PATH_END: i32 = 6002;

/// The `base::PathService` calls that the provider makes.
pub trait PathLookup {
    /// `base::PathService::Get(DIR_SRC_TEST_DATA_ROOT, ...)`: `None` when the
    /// lookup fails.
    fn src_test_data_root(&self) -> Option<PathBuf>;
}

/// The `base::PathService::RegisterProvider` call of `RegisterPathProvider`.
pub trait PathProviderRegistry {
    /// Registers `provider` for the keys `start..end`.
    fn register_provider(&mut self, provider: PathProvider, start: i32, end: i32);
}

/// The type of a path provider: the key and the lookup service, and the path
/// for the key when the provider knows it.
pub type PathProvider = fn(i32, &dyn PathLookup) -> Option<PathBuf>;

/// `extensions::PathProvider`. Gives the test data directory of the source
/// tree for `DIR_TEST_DATA`, only if it exists. Returns `None` for other keys.
pub fn path_provider(key: i32, lookup: &dyn PathLookup) -> Option<PathBuf> {
    if key != DIR_TEST_DATA {
        return None;
    }
    let root = lookup.src_test_data_root()?;
    let cur = root.join("extensions").join("test").join("data");
    // The directory is not created here.
    if !cur.exists() {
        return None;
    }
    Some(cur)
}

/// Set once `register_path_provider` has run in this process.
static REGISTERED: AtomicBool = AtomicBool::new(false);

/// `extensions::RegisterPathProvider`. It must run only once per process.
pub fn register_path_provider(registry: &mut dyn PathProviderRegistry) {
    debug_assert!(!REGISTERED.load(Ordering::SeqCst));
    registry.register_provider(path_provider, PATH_START, PATH_END);
    REGISTERED.store(true, Ordering::SeqCst);
}
