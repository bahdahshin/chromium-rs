// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/animation/animation_id_provider.h` and `.cc`.

use std::sync::atomic::{AtomicI32, Ordering};

static NEXT_KEYFRAME_MODEL_ID: AtomicI32 = AtomicI32::new(0);
static NEXT_GROUP_ID: AtomicI32 = AtomicI32::new(0);
static NEXT_TIMELINE_ID: AtomicI32 = AtomicI32::new(0);
static NEXT_ANIMATION_ID: AtomicI32 = AtomicI32::new(0);
static NEXT_ANIMATION_TRIGGER_ID: AtomicI32 = AtomicI32::new(0);

/// `cc::AnimationIdProvider`. It has no instances: the functions return
/// process-wide ids. The ids start from 1.
pub enum AnimationIdProvider {}

/// `GetNextId`: `AtomicSequenceNumber::GetNext()` plus one. The value before
/// the increment must be in range.
fn get_next_id(sequence: &AtomicI32) -> i32 {
    let prev = sequence.fetch_add(1, Ordering::Relaxed);
    assert!(prev >= 0, "CHECK failed: animation id sequence is negative");
    assert!(
        prev < i32::MAX,
        "CHECK failed: animation id sequence is exhausted"
    );
    prev + 1
}

impl AnimationIdProvider {
    /// `NextKeyframeModelId()`.
    pub fn next_keyframe_model_id() -> i32 {
        get_next_id(&NEXT_KEYFRAME_MODEL_ID)
    }

    /// `NextGroupId()`.
    pub fn next_group_id() -> i32 {
        get_next_id(&NEXT_GROUP_ID)
    }

    /// `NextTimelineId()`.
    pub fn next_timeline_id() -> i32 {
        get_next_id(&NEXT_TIMELINE_ID)
    }

    /// `NextAnimationId()`.
    pub fn next_animation_id() -> i32 {
        get_next_id(&NEXT_ANIMATION_ID)
    }

    /// `NextAnimationTriggerId()`.
    pub fn next_animation_trigger_id() -> i32 {
        get_next_id(&NEXT_ANIMATION_TRIGGER_ID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_increase_from_one() {
        let first = AnimationIdProvider::next_group_id();
        assert!(first >= 1);
        assert_eq!(AnimationIdProvider::next_group_id(), first + 1);
        assert!(AnimationIdProvider::next_keyframe_model_id() >= 1);
        assert!(AnimationIdProvider::next_timeline_id() >= 1);
        assert!(AnimationIdProvider::next_animation_id() >= 1);
        assert!(AnimationIdProvider::next_animation_trigger_id() >= 1);
    }
}
