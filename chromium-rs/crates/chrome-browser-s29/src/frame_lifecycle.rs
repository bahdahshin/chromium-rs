// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/vr/frame_lifecycle.{h,cc}`.
//!
//! The phase is one process-wide value, as the C++ `static UpdatePhase g_phase`
//! is.

use std::sync::{Mutex, PoisonError};

/// `UpdatePhase`: how far a frame has been updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum UpdatePhase {
    Dirty = 0,
    UpdatedBindings = 1,
    UpdatedAnimations = 2,
    UpdatedComputedOpacity = 3,
    UpdatedSize = 4,
    UpdatedLayout = 5,
    UpdatedWorldSpaceTransform = 6,
    UpdatedTextures = 7,
}

impl UpdatePhase {
    /// `kClean`, which is the same value as `kUpdatedTextures`.
    pub const CLEAN: UpdatePhase = UpdatePhase::UpdatedTextures;
}

/// `static UpdatePhase g_phase = kClean;`
static PHASE: Mutex<UpdatePhase> = Mutex::new(UpdatePhase::CLEAN);

/// `FrameLifecycle`: the update phase of the current frame.
pub struct FrameLifecycle;

impl FrameLifecycle {
    /// `FrameLifecycle::phase()`.
    pub fn phase() -> UpdatePhase {
        *PHASE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `FrameLifecycle::set_phase()`.
    pub fn set_phase(phase: UpdatePhase) {
        *PHASE.lock().unwrap_or_else(PoisonError::into_inner) = phase;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_clean_and_sets_phase() {
        assert_eq!(FrameLifecycle::phase(), UpdatePhase::CLEAN);
        assert_eq!(UpdatePhase::CLEAN, UpdatePhase::UpdatedTextures);
        FrameLifecycle::set_phase(UpdatePhase::Dirty);
        assert_eq!(FrameLifecycle::phase(), UpdatePhase::Dirty);
        FrameLifecycle::set_phase(UpdatePhase::CLEAN);
        assert_eq!(FrameLifecycle::phase(), UpdatePhase::CLEAN);
    }
}
