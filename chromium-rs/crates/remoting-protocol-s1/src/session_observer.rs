// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_observer.h`.
//!
//! The C++ class derives from `base::CheckedObserver`. The observer list of
//! `chromium-base` holds observers through weak pointers, so that is not
//! needed here.

use remoting_base_s2::protocol::session::State;

/// The subscription that removes an observer when it is dropped.
pub use chromium_base::observers::Subscription;

/// Is told after the state of a session has changed. `S` is the session type.
pub trait SessionObserver<S: ?Sized> {
    /// Called after session state has changed. The observer must not destroy
    /// the session from within the method.
    fn on_session_state_change(&self, session: &S, state: State);
}
