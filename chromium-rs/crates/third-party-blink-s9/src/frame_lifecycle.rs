// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/core/frame/frame_lifecycle.h` and `.cc`.

/// `FrameLifecycle::State`. The order of the variants is the order of the
/// lifecycle: a frame only moves forward.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    #[default]
    Attached = 0,
    Detaching = 1,
    Detached = 2,
}

/// `blink::FrameLifecycle`: the lifecycle state of a frame. The C++ class
/// deletes its copy constructor and copy assignment, so it is not `Clone`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FrameLifecycle {
    state: State,
}

impl FrameLifecycle {
    /// The constructor of the C++ class: the frame starts attached.
    pub fn new() -> Self {
        Self {
            state: State::Attached,
        }
    }

    /// `GetState`.
    pub fn get_state(&self) -> State {
        self.state
    }

    /// `AdvanceTo`. Moving to `Attached` or `Detached` must move forward.
    /// Moving to `Detaching` may stay in `Detaching`, because detach can be
    /// entered again. The checks are debug checks, as the C++ `DCHECK`s are.
    pub fn advance_to(&mut self, state: State) {
        match state {
            State::Attached | State::Detached => debug_assert!(state > self.state),
            State::Detaching => debug_assert!(state >= self.state),
        }
        self.state = state;
    }
}
