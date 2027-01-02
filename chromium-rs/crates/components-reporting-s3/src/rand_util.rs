// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Random numbers for `base::RandGenerator` and `base::RandBytes`.
//!
//! The standard library has no random number generator. Each value is the
//! hash of a freshly seeded `RandomState` with a counter and the time, which
//! is random enough for key ids and for tests. Nothing here is used for key
//! material.

use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns a pseudo-random `u64`.
pub fn random_u64() -> u64 {
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.write_u128(nanos);
    hasher.finish()
}

/// `base::RandGenerator(max)`: a value in `[0, max)`. Returns 0 when `max` is 0.
pub fn random_below(max: u64) -> u64 {
    if max == 0 {
        0
    } else {
        random_u64() % max
    }
}

/// `base::RandBytes`: fills `bytes` with pseudo-random values.
pub fn random_bytes(bytes: &mut [u8]) {
    for chunk in bytes.chunks_mut(8) {
        let value = random_u64().to_le_bytes();
        chunk.copy_from_slice(&value[..chunk.len()]);
    }
}
