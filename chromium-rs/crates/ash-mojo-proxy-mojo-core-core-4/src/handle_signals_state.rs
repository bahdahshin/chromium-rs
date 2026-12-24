// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `handle_signals_state.h`: a pair of signal sets, and predicates on
//! them.

use crate::types::*;

/// The C++ `HandleSignalsState` is a `MojoHandleSignalsState` with methods.
/// The default is no signals on either side, as in the C++ default constructor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandleSignalsState {
    pub satisfied_signals: MojoHandleSignals,
    pub satisfiable_signals: MojoHandleSignals,
}

impl HandleSignalsState {
    pub fn new(satisfied: MojoHandleSignals, satisfiable: MojoHandleSignals) -> Self {
        Self {
            satisfied_signals: satisfied,
            satisfiable_signals: satisfiable,
        }
    }

    /// Same as `==`. The C++ header keeps it only for old callers.
    pub fn equals(&self, other: &Self) -> bool {
        self == other
    }

    /// True if any of `signals` is satisfied. For an empty set this is false.
    pub fn satisfies_any(&self, signals: MojoHandleSignals) -> bool {
        self.satisfied_signals & signals != 0
    }

    /// True if all of `signals` are satisfied. For an empty set this is true.
    pub fn satisfies_all(&self, signals: MojoHandleSignals) -> bool {
        self.satisfied_signals & signals == signals
    }

    pub fn can_satisfy_any(&self, signals: MojoHandleSignals) -> bool {
        self.satisfiable_signals & signals != 0
    }

    /// Currently readable. May apply to a message pipe or a data pipe consumer.
    pub fn readable(&self) -> bool {
        self.satisfies_any(MOJO_HANDLE_SIGNAL_READABLE)
    }

    /// Currently writable. May apply to a message pipe or a data pipe producer.
    pub fn writable(&self) -> bool {
        self.satisfies_any(MOJO_HANDLE_SIGNAL_WRITABLE)
    }

    /// The peer is closed. May apply to any message pipe or data pipe.
    pub fn peer_closed(&self) -> bool {
        self.satisfies_any(MOJO_HANDLE_SIGNAL_PEER_CLOSED)
    }

    /// The peer exists in another execution context, such as another process.
    pub fn peer_remote(&self) -> bool {
        self.satisfies_any(MOJO_HANDLE_SIGNAL_PEER_REMOTE)
    }

    /// Some quota limit is exceeded.
    pub fn quota_exceeded(&self) -> bool {
        self.satisfies_any(MOJO_HANDLE_SIGNAL_QUOTA_EXCEEDED)
    }

    /// The handle can never be readable again.
    pub fn never_readable(&self) -> bool {
        !self.can_satisfy_any(MOJO_HANDLE_SIGNAL_READABLE)
    }

    /// The handle can never be writable again.
    pub fn never_writable(&self) -> bool {
        !self.can_satisfy_any(MOJO_HANDLE_SIGNAL_WRITABLE)
    }

    /// The handle can never report a closed peer. Message and data pipes can
    /// always do so, so this is only true for other handle types.
    pub fn never_peer_closed(&self) -> bool {
        !self.can_satisfy_any(MOJO_HANDLE_SIGNAL_PEER_CLOSED)
    }

    /// The handle can never report a remote peer again.
    pub fn never_peer_remote(&self) -> bool {
        !self.can_satisfy_any(MOJO_HANDLE_SIGNAL_PEER_REMOTE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_signals() {
        let state = HandleSignalsState::default();
        assert_eq!(state.satisfied_signals, MOJO_HANDLE_SIGNAL_NONE);
        assert_eq!(state.satisfiable_signals, MOJO_HANDLE_SIGNAL_NONE);
        assert!(!state.readable());
        assert!(state.never_readable());
        assert!(state.never_peer_closed());
    }

    #[test]
    fn empty_set_is_satisfied_by_all_but_not_any() {
        let state = HandleSignalsState::new(0, 0);
        assert!(state.satisfies_all(MOJO_HANDLE_SIGNAL_NONE));
        assert!(!state.satisfies_any(MOJO_HANDLE_SIGNAL_NONE));
        assert!(!state.can_satisfy_any(MOJO_HANDLE_SIGNAL_NONE));
    }

    #[test]
    fn satisfies_all_needs_every_bit() {
        let both = MOJO_HANDLE_SIGNAL_READABLE | MOJO_HANDLE_SIGNAL_WRITABLE;
        let state = HandleSignalsState::new(MOJO_HANDLE_SIGNAL_READABLE, both);
        assert!(state.satisfies_any(both));
        assert!(!state.satisfies_all(both));
        assert!(state.satisfies_all(MOJO_HANDLE_SIGNAL_READABLE));
    }

    #[test]
    fn named_predicates_read_their_bit() {
        let all = MOJO_HANDLE_SIGNAL_READABLE
            | MOJO_HANDLE_SIGNAL_WRITABLE
            | MOJO_HANDLE_SIGNAL_PEER_CLOSED
            | MOJO_HANDLE_SIGNAL_PEER_REMOTE
            | MOJO_HANDLE_SIGNAL_QUOTA_EXCEEDED;
        let state = HandleSignalsState::new(all, all);
        assert!(state.readable());
        assert!(state.writable());
        assert!(state.peer_closed());
        assert!(state.peer_remote());
        assert!(state.quota_exceeded());
        assert!(!state.never_readable());
        assert!(!state.never_writable());
        assert!(!state.never_peer_closed());
        assert!(!state.never_peer_remote());
    }

    #[test]
    fn never_predicates_follow_satisfiable_not_satisfied() {
        // Satisfied is set, but the signal can no longer be satisfied.
        let state = HandleSignalsState::new(MOJO_HANDLE_SIGNAL_READABLE, 0);
        assert!(state.readable());
        assert!(state.never_readable());
        assert!(state.never_writable());
    }

    #[test]
    fn equals_matches_eq() {
        let a = HandleSignalsState::new(1, 2);
        let b = HandleSignalsState::new(1, 2);
        let c = HandleSignalsState::new(1, 3);
        assert!(a.equals(&b));
        assert!(!a.equals(&c));
    }
}
