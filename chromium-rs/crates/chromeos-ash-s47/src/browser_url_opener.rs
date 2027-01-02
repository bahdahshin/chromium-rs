// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/net/browser_url_opener.cc`.
//!
//! The C++ class is a process-wide singleton that the constructor registers
//! and the destructor clears. Here the registered opener is held as a `Weak`
//! reference, so it stops being returned once its owner has been dropped.

use std::sync::{Arc, Mutex, Weak};

use url_s2::gurl::GURL;

/// Opens URLs in the browser. Implementations are the owners of the singleton.
pub trait BrowserUrlOpener: Send + Sync {
    /// Opens the specified `url` in a new browser tab.
    fn open_url(&self, url: GURL);
}

static INSTANCE: Mutex<Option<Weak<dyn BrowserUrlOpener>>> = Mutex::new(None);

/// Makes `opener` the singleton returned by [`get`]. Replaces an earlier one.
pub fn register(opener: &Arc<dyn BrowserUrlOpener>) {
    let mut instance = INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *instance = Some(Arc::downgrade(opener));
}

/// Returns the singleton, or `None` when none is registered or its owner has
/// been dropped. The C++ `Get()` DCHECKs that an instance exists.
pub fn get() -> Option<Arc<dyn BrowserUrlOpener>> {
    let instance = INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    instance.as_ref().and_then(Weak::upgrade)
}
