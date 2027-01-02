// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::NullEventTargeter`: a targeter that never finds a target.

use ui_events_s3::event_targeter::EventTargeter;

/// `ui::NullEventTargeter`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullEventTargeter;

impl NullEventTargeter {
    /// Creates a targeter.
    pub fn new() -> Self {
        Self
    }
}

impl<Target: ?Sized, Event: ?Sized> EventTargeter<Target, Event> for NullEventTargeter {
    /// Returns no target.
    fn find_target_for_event<'a>(
        &self,
        _root: &'a Target,
        _event: &mut Event,
    ) -> Option<&'a Target> {
        None
    }

    /// `NOTREACHED()` in the C++: it panics.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED()` does.
    fn find_next_best_target<'a>(
        &self,
        _previous_target: &'a Target,
        _event: &mut Event,
    ) -> Option<&'a Target> {
        unreachable!("NullEventTargeter::FindNextBestTarget is NOTREACHED")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_target_for_event_returns_none() {
        let targeter = NullEventTargeter::new();
        let root = 1_u32;
        let mut event = 2_u32;
        assert_eq!(targeter.find_target_for_event(&root, &mut event), None);
    }
}
