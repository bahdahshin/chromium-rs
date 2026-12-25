// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/gurl_debug.h` and `url/gurl_debug.cc`: a crash key that holds a URL.
//!
//! The C++ class sets a `base::debug::CrashKeyString` for as long as it lives.
//! Crash keys are not in `chromium-base`, so the caller supplies the crash key
//! through [`CrashKeyString`]. The `DEBUG_ALIAS_FOR_GURL` macro is not ported:
//! it only keeps a value in a crash dump.

use crate::gurl::GURL;

/// A crash key that holds one string. The C++ `base::debug::CrashKeyString` is
/// set while a `ScopedCrashKeyString` for it is alive, and cleared after.
pub trait CrashKeyString {
    /// Sets the value of the key.
    fn set(&mut self, value: &str);

    /// Clears the value of the key.
    fn clear(&mut self);
}

/// `url::debug::ScopedUrlCrashKey`: sets a crash key to a URL for as long as
/// this value lives, and clears it when it is dropped.
#[derive(Debug)]
pub struct ScopedUrlCrashKey<'a, K: CrashKeyString> {
    crash_key: &'a mut K,
}

impl<'a, K: CrashKeyString> ScopedUrlCrashKey<'a, K> {
    /// Sets `crash_key` to `url`, or to `<empty url>` when the URL is empty.
    pub fn new(crash_key: &'a mut K, url: &GURL) -> Self {
        if url.is_empty() {
            crash_key.set("<empty url>");
        } else {
            crash_key.set(&String::from_utf8_lossy(url.possibly_invalid_spec()));
        }
        Self { crash_key }
    }
}

impl<K: CrashKeyString> Drop for ScopedUrlCrashKey<'_, K> {
    fn drop(&mut self) {
        self.crash_key.clear();
    }
}
