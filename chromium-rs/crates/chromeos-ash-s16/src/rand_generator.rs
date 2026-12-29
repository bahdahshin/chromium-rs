// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::RandGenerator` and `base::RandUint64`, which `chromium-base` does not
//! have.
//!
//! The numbers come from a per-process random seed of the standard library
//! (`RandomState`), mixed with a per-thread counter. They are not
//! cryptographically strong. The callers use them only to pick a port number.

use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

thread_local! {
    static COUNTER: Cell<u64> = const { Cell::new(0) };
}

/// `base::RandUint64()`: a random 64-bit number.
pub fn rand_uint64() -> u64 {
    let count = COUNTER.with(|counter| {
        let next = counter.get().wrapping_add(1);
        counter.set(next);
        next
    });
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(count);
    hasher.finish()
}

/// `base::RandGenerator(range)`: a random number in `[0, range)`.
///
/// # Panics
///
/// Panics when `range` is 0, as the C++ `DCHECK` does not allow an empty range.
pub fn rand_generator(range: u64) -> u64 {
    assert!(range > 0, "rand_generator needs a range above 0");
    rand_uint64() % range
}
