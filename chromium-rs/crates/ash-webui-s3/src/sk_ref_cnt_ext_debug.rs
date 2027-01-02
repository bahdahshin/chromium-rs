// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/config/sk_ref_cnt_ext_debug.h`: the debug build's `SkRefCnt` flags
//! that check adoption, for Blink's `WTF::RefPtr`.
//!
//! In Rust an `Rc` or an `Arc` is never adopted from a raw pointer, so the
//! adoption flags have no caller in this crate. The flag logic is kept, so that
//! the same checks hold for a reference count that is ported with this type.
//!
//! The C++ `SkASSERT` is a `debug_assert!` here. The C++ release configuration
//! that this header replaces is not ported.

use std::sync::atomic::{AtomicI32, Ordering};

/// `SkRefCnt::Adopted_Flag`.
pub const ADOPTED_FLAG: i32 = 0x1;
/// `SkRefCnt::AdoptionRequired_Flag`.
pub const ADOPTION_REQUIRED_FLAG: i32 = 0x2;

/// The flags of a debug `SkRefCnt`.
#[derive(Debug, Default)]
pub struct SkRefCnt {
    flags: AtomicI32,
}

impl SkRefCnt {
    /// `SkRefCnt::SkRefCnt()`: no flags.
    pub fn new() -> Self {
        Self {
            flags: AtomicI32::new(0),
        }
    }

    /// `SkRefCnt::ref()`: checks that the object is not waiting for adoption.
    pub fn ref_checked(&self) {
        debug_assert!(self.flags.load(Ordering::SeqCst) != ADOPTION_REQUIRED_FLAG);
    }

    /// `SkRefCnt::adopted()`: sets the adopted flag.
    pub fn adopted(&self) {
        self.flags.fetch_or(ADOPTED_FLAG, Ordering::SeqCst);
    }

    /// `SkRefCnt::requireAdoption()`: sets the flag that requires adoption.
    pub fn require_adoption(&self) {
        self.flags
            .fetch_or(ADOPTION_REQUIRED_FLAG, Ordering::SeqCst);
    }

    /// The current flags.
    pub fn flags(&self) -> i32 {
        self.flags.load(Ordering::SeqCst)
    }
}

/// `WTF::adopted`: does nothing for no object.
pub fn adopted(object: Option<&SkRefCnt>) {
    if let Some(object) = object {
        object.adopted();
    }
}

/// `WTF::requireAdoption`: does nothing for no object.
pub fn require_adoption(object: Option<&SkRefCnt>) {
    if let Some(object) = object {
        object.require_adoption();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adopted_sets_the_flag() {
        let object = SkRefCnt::new();
        assert_eq!(0, object.flags());
        adopted(Some(&object));
        assert_eq!(ADOPTED_FLAG, object.flags());
        adopted(None);
    }

    #[test]
    fn require_adoption_sets_the_flag() {
        let object = SkRefCnt::new();
        require_adoption(Some(&object));
        assert_eq!(ADOPTION_REQUIRED_FLAG, object.flags());
        require_adoption(None);
    }

    #[test]
    fn both_flags_can_be_set() {
        let object = SkRefCnt::new();
        require_adoption(Some(&object));
        adopted(Some(&object));
        assert_eq!(ADOPTED_FLAG | ADOPTION_REQUIRED_FLAG, object.flags());
    }
}
