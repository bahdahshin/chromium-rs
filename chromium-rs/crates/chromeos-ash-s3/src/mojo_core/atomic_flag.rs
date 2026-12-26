// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/atomic_flag.h`
//! and `.cc`.

use std::sync::atomic::{AtomicBool, Ordering};

/// `mojo_legacy::core::AtomicFlag`: a boolean that can be set and read
/// atomically. It is for fast-path checks that would otherwise take a lock
/// just to look at the flag. The flag starts as false.
#[derive(Debug, Default)]
pub struct AtomicFlag {
    flag: AtomicBool,
}

impl AtomicFlag {
    /// The constructor. The flag is false.
    pub fn new() -> Self {
        Self {
            flag: AtomicBool::new(false),
        }
    }

    /// `Set(value)`, with release ordering.
    pub fn set(&self, value: bool) {
        self.flag.store(value, Ordering::Release);
    }

    /// `Get()`, with acquire ordering.
    pub fn get(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_false_and_sets() {
        let flag = AtomicFlag::new();
        assert!(!flag.get());
        flag.set(true);
        assert!(flag.get());
        flag.set(false);
        assert!(!flag.get());
    }
}
