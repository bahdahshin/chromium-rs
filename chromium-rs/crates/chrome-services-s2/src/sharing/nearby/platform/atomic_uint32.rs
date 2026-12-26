// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/atomic_uint32.{h,cc}`.

use std::sync::atomic::{AtomicU32, Ordering};

/// `nearby::chrome::AtomicUint32`.
#[derive(Debug, Default)]
pub struct AtomicUint32 {
    value: AtomicU32,
}

impl AtomicUint32 {
    /// `AtomicUint32(initial_value)`.
    pub fn new(initial_value: u32) -> Self {
        Self {
            value: AtomicU32::new(initial_value),
        }
    }

    /// `Get()`.
    pub fn get(&self) -> u32 {
        self.value.load(Ordering::SeqCst)
    }

    /// `Set(value)`.
    pub fn set(&self, value: u32) {
        self.value.store(value, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INITIAL_VALUE: u32 = 8964;

    #[test]
    fn get_on_same_thread() {
        let atomic = AtomicUint32::new(INITIAL_VALUE);
        assert_eq!(atomic.get(), INITIAL_VALUE);
    }

    #[test]
    fn set_get_on_same_thread() {
        let atomic = AtomicUint32::new(INITIAL_VALUE);
        atomic.set(51);
        assert_eq!(atomic.get(), 51);
    }

    #[test]
    fn set_on_new_thread() {
        let atomic = AtomicUint32::new(INITIAL_VALUE);
        std::thread::scope(|s| {
            s.spawn(|| atomic.set(51));
        });
        assert_eq!(atomic.get(), 51);
    }

    #[test]
    fn get_on_new_thread() {
        let atomic = AtomicUint32::new(INITIAL_VALUE);
        atomic.set(51);
        let seen = std::thread::scope(|s| s.spawn(|| atomic.get()).join().unwrap_or(0));
        assert_eq!(seen, 51);
    }
}
