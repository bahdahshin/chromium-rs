// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/thread_local.h`.
//!
//! The C++ functions wrap `pthread_key`. Here a key is a number from a
//! process-wide counter, and each thread keeps its own values for the keys.
//! Values are the addresses that C++ stores, kept as `usize`; 0 is the null
//! pointer. Keys are never reused, so a value of a freed key cannot be read
//! again, as with `pthread_key_delete` for a key that is not used any more.
//! The Windows branch (`TlsAlloc`) is not ported.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// `gpu::ThreadLocalKey`: `pthread_key_t` on Linux.
pub type ThreadLocalKey = u32;

static NEXT_KEY: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static VALUES: RefCell<HashMap<ThreadLocalKey, usize>> = RefCell::new(HashMap::new());
}

/// `ThreadLocalAlloc()`: a new key, with null values in every thread.
pub fn thread_local_alloc() -> ThreadLocalKey {
    NEXT_KEY.fetch_add(1, Ordering::Relaxed)
}

/// `ThreadLocalFree(key)`: the key is no longer used. Its values are dropped in
/// the calling thread only.
pub fn thread_local_free(key: ThreadLocalKey) {
    VALUES.with(|values| {
        values.borrow_mut().remove(&key);
    });
}

/// `ThreadLocalSetValue(key, value)`.
pub fn thread_local_set_value(key: ThreadLocalKey, value: usize) {
    VALUES.with(|values| {
        values.borrow_mut().insert(key, value);
    });
}

/// `ThreadLocalGetValue(key)`: the value in this thread, or 0 (null) if none is set.
pub fn thread_local_get_value(key: ThreadLocalKey) -> usize {
    VALUES.with(|values| values.borrow().get(&key).copied().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_per_thread() {
        let key = thread_local_alloc();
        assert_eq!(thread_local_get_value(key), 0);
        thread_local_set_value(key, 42);
        assert_eq!(thread_local_get_value(key), 42);
        let other = std::thread::spawn(move || thread_local_get_value(key))
            .join()
            .unwrap_or(1);
        assert_eq!(other, 0);
        thread_local_free(key);
        assert_eq!(thread_local_get_value(key), 0);
    }

    #[test]
    fn keys_are_distinct() {
        let a = thread_local_alloc();
        let b = thread_local_alloc();
        assert_ne!(a, b);
    }
}
