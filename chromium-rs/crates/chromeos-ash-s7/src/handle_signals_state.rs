// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/handle_signals_state.h`.
//!
//! The C++ header duplicates the class of `core/handle_signals_state.h` so that
//! the public SDK does not depend on the core. The two classes are the same, so
//! the Rust port uses the one of `ash-mojo-proxy-mojo-core-core-4`. The public
//! header adds conversions from `MojoHandleSignalsState`, which are the trait
//! [`HandleSignalsStateFromMojo`] here: an orphan rule keeps them out of the
//! other crate.
//!
//! The C++ `static_assert` that the class adds no size over
//! `MojoHandleSignalsState` is a compile-time check, and the Rust struct has
//! two fields of the same type, so it holds by construction.

use chromeos_ash_s1::mojo_types::{MojoHandleSignals, MojoHandleSignalsState};

pub use ash_mojo_proxy_mojo_core_core_4::handle_signals_state::HandleSignalsState;

/// The predicates of the public C++ class. Each one calls the method of the same
/// name of the core class, which has the C++ body, so that the names are part of
/// this crate's interface.
pub trait HandleSignalsStateQueries {
    /// `equals(const HandleSignalsState&)`.
    fn equals(&self, other: &HandleSignalsState) -> bool;
    /// `satisfies_any(MojoHandleSignals)`.
    fn satisfies_any(&self, signals: MojoHandleSignals) -> bool;
    /// `satisfies_all(MojoHandleSignals)`.
    fn satisfies_all(&self, signals: MojoHandleSignals) -> bool;
    /// `can_satisfy_any(MojoHandleSignals)`.
    fn can_satisfy_any(&self, signals: MojoHandleSignals) -> bool;
    /// `readable()`.
    fn readable(&self) -> bool;
    /// `writable()`.
    fn writable(&self) -> bool;
    /// `peer_closed()`.
    fn peer_closed(&self) -> bool;
    /// `peer_remote()`.
    fn peer_remote(&self) -> bool;
    /// `quota_exceeded()`.
    fn quota_exceeded(&self) -> bool;
    /// `never_readable()`.
    fn never_readable(&self) -> bool;
    /// `never_writable()`.
    fn never_writable(&self) -> bool;
    /// `never_peer_closed()`.
    fn never_peer_closed(&self) -> bool;
    /// `never_peer_remote()`.
    fn never_peer_remote(&self) -> bool;
}

impl HandleSignalsStateQueries for HandleSignalsState {
    fn equals(&self, other: &HandleSignalsState) -> bool {
        HandleSignalsState::equals(self, other)
    }
    fn satisfies_any(&self, signals: MojoHandleSignals) -> bool {
        HandleSignalsState::satisfies_any(self, signals)
    }
    fn satisfies_all(&self, signals: MojoHandleSignals) -> bool {
        HandleSignalsState::satisfies_all(self, signals)
    }
    fn can_satisfy_any(&self, signals: MojoHandleSignals) -> bool {
        HandleSignalsState::can_satisfy_any(self, signals)
    }
    fn readable(&self) -> bool {
        HandleSignalsState::readable(self)
    }
    fn writable(&self) -> bool {
        HandleSignalsState::writable(self)
    }
    fn peer_closed(&self) -> bool {
        HandleSignalsState::peer_closed(self)
    }
    fn peer_remote(&self) -> bool {
        HandleSignalsState::peer_remote(self)
    }
    fn quota_exceeded(&self) -> bool {
        HandleSignalsState::quota_exceeded(self)
    }
    fn never_readable(&self) -> bool {
        HandleSignalsState::never_readable(self)
    }
    fn never_writable(&self) -> bool {
        HandleSignalsState::never_writable(self)
    }
    fn never_peer_closed(&self) -> bool {
        HandleSignalsState::never_peer_closed(self)
    }
    fn never_peer_remote(&self) -> bool {
        HandleSignalsState::never_peer_remote(self)
    }
}

/// The conversions from `MojoHandleSignalsState` of the public C++ class.
pub trait HandleSignalsStateFromMojo {
    /// `explicit HandleSignalsState(const MojoHandleSignalsState&)`.
    fn from_mojo_state(mojo_state: &MojoHandleSignalsState) -> Self;

    /// `HandleSignalsState& operator=(const MojoHandleSignalsState&)`.
    fn assign_mojo_state(&mut self, mojo_state: &MojoHandleSignalsState);
}

impl HandleSignalsStateFromMojo for HandleSignalsState {
    fn from_mojo_state(mojo_state: &MojoHandleSignalsState) -> Self {
        Self::new(mojo_state.satisfied_signals, mojo_state.satisfiable_signals)
    }

    fn assign_mojo_state(&mut self, mojo_state: &MojoHandleSignalsState) {
        self.satisfied_signals = mojo_state.satisfied_signals;
        self.satisfiable_signals = mojo_state.satisfiable_signals;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::mojo_types::{
        MOJO_LEGACY_HANDLE_SIGNAL_NONE, MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED,
        MOJO_LEGACY_HANDLE_SIGNAL_PEER_REMOTE, MOJO_LEGACY_HANDLE_SIGNAL_READABLE,
        MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE,
    };

    // Port of `handle_signals_state_unittest.cc`, `SanityCheck`.
    #[test]
    fn sanity_check() {
        let empty_signals = HandleSignalsState::new(
            MOJO_LEGACY_HANDLE_SIGNAL_NONE,
            MOJO_LEGACY_HANDLE_SIGNAL_NONE,
        );
        assert!(!empty_signals.readable());
        assert!(!empty_signals.writable());
        assert!(!empty_signals.peer_closed());
        assert!(!empty_signals.peer_remote());
        assert!(empty_signals.never_readable());
        assert!(empty_signals.never_writable());
        assert!(empty_signals.never_peer_closed());
        assert!(empty_signals.never_peer_remote());

        let all = MOJO_LEGACY_HANDLE_SIGNAL_READABLE
            | MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE
            | MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED
            | MOJO_LEGACY_HANDLE_SIGNAL_PEER_REMOTE;
        let all_signals = HandleSignalsState::new(all, all);
        assert!(all_signals.readable());
        assert!(all_signals.writable());
        assert!(all_signals.peer_closed());
        assert!(all_signals.peer_remote());
        assert!(!all_signals.never_readable());
        assert!(!all_signals.never_writable());
        assert!(!all_signals.never_peer_closed());
        assert!(!all_signals.never_peer_remote());
    }

    #[test]
    fn conversions_from_mojo_state_copy_both_sets() {
        let mojo = MojoHandleSignalsState {
            satisfied_signals: MOJO_LEGACY_HANDLE_SIGNAL_READABLE,
            satisfiable_signals: MOJO_LEGACY_HANDLE_SIGNAL_READABLE
                | MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED,
        };
        let mut state = HandleSignalsState::from_mojo_state(&mojo);
        assert!(state.readable());
        assert!(!state.peer_closed());
        assert!(!state.never_peer_closed());
        assert_eq!(state.satisfiable_signals, mojo.satisfiable_signals);

        let other = MojoHandleSignalsState {
            satisfied_signals: MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED,
            satisfiable_signals: MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED,
        };
        state.assign_mojo_state(&other);
        assert_eq!(state.satisfied_signals, other.satisfied_signals);
        assert_eq!(state.satisfiable_signals, other.satisfiable_signals);
        assert!(state.peer_closed());
        assert!(!state.readable());
    }
}
