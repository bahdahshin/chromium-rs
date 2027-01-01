// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/projector/projector_session.h` and `.cc`.

use std::rc::Rc;

/// Observes the state of the projector session.
pub trait ProjectorSessionObserver {
    /// Called when the active state of the session changes.
    fn on_projector_session_active_state_changed(&self, _active: bool) {}
}

/// Maintains the projector session in ash. Only one active session is allowed.
pub trait ProjectorSession {
    /// Whether a session is active. The implementation keeps this state as
    /// a member.
    fn active(&self) -> bool;

    /// Whether a session is active.
    fn is_active(&self) -> bool {
        self.active()
    }

    fn add_observer(&self, observer: &Rc<dyn ProjectorSessionObserver>);

    fn remove_observer(&self, observer: &Rc<dyn ProjectorSessionObserver>);
}

interface_singleton!(ProjectorSession, INSTANCE, debug_assert);
