// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sets a crash key to an origin while a scope is alive: `url/origin_debug.cc`.
//!
//! `base::debug::CrashKeyString` is not in `chromium-base`, so the key is the
//! [`url_s2::gurl_debug::CrashKeyString`] trait, which the caller supplies.
//! `DEBUG_ALIAS_FOR_ORIGIN` is not ported: it only keeps a value in a crash dump.

use url_s2::gurl_debug::CrashKeyString;

use crate::origin::Origin;

/// `url::debug::ScopedOriginCrashKey`: sets the key to the debug string of an
/// origin, and clears it when this value is dropped.
pub struct ScopedOriginCrashKey<'a, K: CrashKeyString> {
    crash_key: &'a mut K,
}

impl<'a, K: CrashKeyString> ScopedOriginCrashKey<'a, K> {
    /// Sets `crash_key` to the origin's debug string, without the nonce. An
    /// absent origin sets the key to `nullptr`.
    pub fn new(crash_key: &'a mut K, value: Option<&Origin>) -> Self {
        let text = match value {
            Some(origin) => origin.get_debug_string(false),
            None => b"nullptr".to_vec(),
        };
        crash_key.set(&String::from_utf8_lossy(&text));
        Self { crash_key }
    }
}

impl<K: CrashKeyString> Drop for ScopedOriginCrashKey<'_, K> {
    fn drop(&mut self) {
        self.crash_key.clear();
    }
}
