// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ui/frame/immersive/immersive_revealed_lock.{h,cc}`.
//!
//! An [`ImmersiveRevealedLock`] keeps the top-of-window views revealed for as
//! long as it lives. It holds its delegate weakly.

use std::rc::Weak;

/// `ImmersiveRevealedLock::Delegate::AnimateReveal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimateReveal {
    Yes,
    No,
}

/// `ImmersiveRevealedLock::Delegate`: the window that is revealed.
pub trait Delegate {
    /// Locks the revealed state. The views animate according to `animate_reveal`.
    fn lock_revealed_state(&self, animate_reveal: AnimateReveal);

    /// Unlocks the revealed state.
    fn unlock_revealed_state(&self);
}

/// `ImmersiveRevealedLock`.
pub struct ImmersiveRevealedLock {
    delegate: Weak<dyn Delegate>,
}

impl ImmersiveRevealedLock {
    /// Locks the revealed state of `delegate`, if it still exists. If it is gone,
    /// no lock is taken, and dropping this does nothing.
    pub fn new(delegate: Weak<dyn Delegate>, animate_reveal: AnimateReveal) -> Self {
        if let Some(delegate) = delegate.upgrade() {
            delegate.lock_revealed_state(animate_reveal);
        }
        Self { delegate }
    }
}

impl Drop for ImmersiveRevealedLock {
    fn drop(&mut self) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.unlock_revealed_state();
        }
    }
}
