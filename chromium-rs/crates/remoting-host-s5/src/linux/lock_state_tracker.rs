// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/lock_state_tracker.h`.

/// `remoting::LockStateTracker`: tracks the Caps Lock and Num Lock states.
pub trait LockStateTracker {
    fn start(&mut self);

    fn get_caps_lock_state(&self) -> bool;

    fn get_num_lock_state(&self) -> bool;

    /// Sets the Caps Lock state that is expected after a change. The change is
    /// asynchronous in the underlying mechanism, so the state is preloaded.
    fn set_expected_caps_lock_state(&mut self, state: bool);

    /// Sets the Num Lock state that is expected after a change, as
    /// `set_expected_caps_lock_state()` does for Caps Lock.
    fn set_expected_num_lock_state(&mut self, state: bool);
}
