// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browsing_data/content/canonical_cookie_hash.{h,cc}`.
//!
//! `base::PersistentHash` is `SuperFastHash` over the bytes, with the fixed
//! little-endian reads of the C++ code. Its value must not change, because it
//! is persisted. The C++ `FastHash` sums `uint32_t` values, so it wraps at 32
//! bits; the same arithmetic is used here.

use std::collections::HashSet;

use net_cookies_s1::canonical_cookie::CanonicalCookie;
use url_parse_s1::Url;

/// `base::PersistentHash` on `data`.
pub fn persistent_hash(data: &[u8]) -> u32 {
    let mut len = data.len() as u32;
    let mut hash: u32 = len;
    let rem = len & 3;
    let mut pos = 0usize;
    len >>= 2;
    for _ in 0..len {
        let b = &data[pos..pos + 4];
        hash = hash.wrapping_add(u16::from_le_bytes([b[0], b[1]]) as u32);
        let tmp = ((u16::from_le_bytes([b[2], b[3]]) as u32) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        pos += 4;
        hash = hash.wrapping_add(hash >> 11);
    }
    let rest = &data[pos..];
    match rem {
        3 => {
            hash = hash.wrapping_add(u16::from_le_bytes([rest[0], rest[1]]) as u32);
            hash ^= hash << 16;
            hash ^= (rest[2] as i8 as i32 as u32) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(u16::from_le_bytes([rest[0], rest[1]]) as u32);
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(rest[0] as i8 as i32 as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `canonical_cookie::FastHash`.
pub fn fast_hash(cookie: &CanonicalCookie) -> u32 {
    let partition_term = if cookie.is_partitioned() {
        // `PartitionKey()->site().GetURL().GetHost()`: the host of the top-level site.
        let host = cookie
            .partition_key()
            .map(|key| key.site().get_url(&Url::default()).host().to_vec())
            .unwrap_or_default();
        13u32.wrapping_mul(persistent_hash(&host))
    } else {
        0
    };
    persistent_hash(cookie.name().as_bytes())
        .wrapping_add(3u32.wrapping_mul(persistent_hash(cookie.domain().as_bytes())))
        .wrapping_add(7u32.wrapping_mul(persistent_hash(cookie.path().as_bytes())))
        .wrapping_add(partition_term)
}

/// `canonical_cookie::CanonicalCookieComparer`: two cookies are the same when
/// their name, domain, path and partition key are the same.
pub fn canonical_cookies_equal(cookie1: &CanonicalCookie, cookie2: &CanonicalCookie) -> bool {
    cookie1.name() == cookie2.name()
        && cookie1.domain() == cookie2.domain()
        && cookie1.path() == cookie2.path()
        && cookie1.partition_key() == cookie2.partition_key()
}

/// A cookie that hashes and compares as `canonical_cookie` does, for use in a
/// hash set.
#[derive(Clone, Debug)]
pub struct HashedCookie(pub CanonicalCookie);

impl PartialEq for HashedCookie {
    fn eq(&self, other: &Self) -> bool {
        canonical_cookies_equal(&self.0, &other.0)
    }
}

impl Eq for HashedCookie {}

impl std::hash::Hash for HashedCookie {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u32(fast_hash(&self.0));
    }
}

/// `canonical_cookie::CookieHashSet`.
pub type CookieHashSet = HashSet<HashedCookie>;
