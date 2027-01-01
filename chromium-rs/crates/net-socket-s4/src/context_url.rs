// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/service/context_url.h` and `.cc`.
//!
//! `ContextUrl` is the URL of a context that the GPU process works for. The
//! URL goes into crash keys, so that a crash in the GPU process can be tied to
//! its active context. The crash keys are set in the GPU main thread only, as
//! in the C++.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use components_crash_s1::crash_key::CrashKeyString;
use url_s2::gurl::GURL;

/// The crash key for a `chrome:` URL. The C++ allows 128 bytes.
static CHROME_URL_CRASH_KEY: CrashKeyString<128> = CrashKeyString::new("gpu-url-chunk-chrome");

/// The crash key for the other URLs. The C++ allows 1024 bytes.
static URL_CRASH_KEY: CrashKeyString<1024> = CrashKeyString::new("gpu-url-chunk");

/// The hash of the last URL that set the crash key. Zero until a URL sets it,
/// as the C++ `last_url_hash` starts at zero.
static LAST_URL_HASH: AtomicU64 = AtomicU64::new(0);

/// The URL of a context.
#[derive(Clone, Debug)]
pub struct ContextUrl {
    url: GURL,
    url_hash: u64,
}

impl ContextUrl {
    /// `ContextUrl(GURL url)`. The hash is of the URL spec, and it identifies
    /// the URL for the crash key.
    pub fn new(url: GURL) -> Self {
        let url_hash = hash_spec(url.possibly_invalid_spec());
        Self { url, url_hash }
    }

    /// `url()`.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// `hash()`. Only comparable with the hashes of other `ContextUrl`s in this
    /// process.
    pub fn hash(&self) -> u64 {
        self.url_hash
    }

    /// `is_empty()`: the URL is empty.
    pub fn is_empty(&self) -> bool {
        self.url.is_empty()
    }

    /// `SetActiveUrl(active_url)`: sets the crash keys to the URL. The URL of a
    /// `chrome:` scheme goes in its own key, and the others are set only when
    /// their hash has changed since the last call.
    pub fn set_active_url(active_url: &ContextUrl) {
        let is_chrome = active_url.url().scheme() == b"chrome";
        // The C++ sets the key to the URL for `chrome:`, and to the empty
        // string otherwise.
        let chrome_value: &[u8] = if is_chrome {
            active_url.url().possibly_invalid_spec()
        } else {
            b""
        };
        CHROME_URL_CRASH_KEY.set(chrome_value);
        if is_chrome {
            return;
        }

        // Skip setting crash key when URL hash hasn't changed.
        if active_url.hash() == LAST_URL_HASH.load(Ordering::Relaxed) {
            return;
        }
        LAST_URL_HASH.store(active_url.hash(), Ordering::Relaxed);

        // The URL is intentionally excluded from WebView crash dumps using an
        // allowlist for privacy reasons. See kWebViewCrashKeyAllowList.
        URL_CRASH_KEY.set(active_url.url().possibly_invalid_spec());
    }
}

/// The hash of a URL spec. The C++ uses `base::Hash`. The value only has to be
/// the same for the same spec within this process, which a std hasher gives.
fn hash_spec(spec: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    spec.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::Url;

    /// A URL from its spec. The parser is `url-parse-s1`, which the GURL needs.
    fn gurl(spec: &str) -> GURL {
        GURL::from_bytes(&Url::default(), spec.as_bytes())
    }

    #[test]
    fn hash_is_of_the_spec() {
        let a = ContextUrl::new(gurl("https://example.com/a"));
        let b = ContextUrl::new(gurl("https://example.com/a"));
        let c = ContextUrl::new(gurl("https://example.com/b"));
        assert_eq!(a.hash(), b.hash());
        assert_ne!(a.hash(), c.hash());
    }

    #[test]
    fn empty_url() {
        assert!(ContextUrl::new(GURL::default()).is_empty());
        assert!(!ContextUrl::new(gurl("https://example.com/")).is_empty());
    }

    #[test]
    fn set_active_url_accepts_all_urls() {
        // The crash keys are process-wide, so the test only checks that the
        // calls run for each kind of URL.
        ContextUrl::set_active_url(&ContextUrl::new(gurl("chrome://gpu/")));
        ContextUrl::set_active_url(&ContextUrl::new(gurl("https://example.com/")));
        ContextUrl::set_active_url(&ContextUrl::new(gurl("https://example.com/")));
    }
}
