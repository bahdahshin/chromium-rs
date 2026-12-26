// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/atomic_boolean.{h,cc}`.

use std::sync::atomic::{AtomicBool, Ordering};

/// `nearby::chrome::AtomicBoolean`.
#[derive(Debug, Default)]
pub struct AtomicBoolean {
    value: AtomicBool,
}

impl AtomicBoolean {
    /// `AtomicBoolean(initial_value)`.
    pub fn new(initial_value: bool) -> Self {
        Self {
            value: AtomicBool::new(initial_value),
        }
    }

    /// `Get()`.
    pub fn get(&self) -> bool {
        self.value.load(Ordering::SeqCst)
    }

    /// `Set(value)`. Returns the previous value, as `exchange` does.
    pub fn set(&self, value: bool) -> bool {
        self.value.swap(value, Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_on_same_thread() {
        let atomic = AtomicBoolean::new(false);
        assert!(!atomic.get());
        atomic.set(true);
        assert!(atomic.get());
    }

    #[test]
    fn multiple_set_get_on_same_thread() {
        let atomic = AtomicBoolean::new(false);
        assert!(!atomic.get());
        atomic.set(true);
        assert!(atomic.get());
        atomic.set(true);
        assert!(atomic.get());
        atomic.set(false);
        assert!(!atomic.get());
        atomic.set(true);
        assert!(atomic.get());
    }

    #[test]
    fn set_on_new_thread() {
        let atomic = AtomicBoolean::new(false);
        assert!(!atomic.get());
        std::thread::scope(|s| {
            s.spawn(|| {
                atomic.set(true);
            });
        });
        assert!(atomic.get());
    }

    #[test]
    fn get_on_new_thread() {
        let atomic = AtomicBoolean::new(false);
        atomic.set(true);
        assert!(atomic.get());
        let seen = std::thread::scope(|s| s.spawn(|| atomic.get()).join().unwrap_or(false));
        assert!(seen);
    }
}
