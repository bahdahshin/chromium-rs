// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/input/web_input_event_attribution.h`.

use cc_base_s1::element_id::ElementId;
use chromium_base::hash::hash_ints64;

/// `blink::WebInputEventAttribution`: where an input event will be dispatched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WebInputEventAttribution {
    type_: Type,
    /// Valid if the type is [`Type::TargetedFrame`].
    target_frame_id: ElementId,
}

/// `WebInputEventAttribution::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Type {
    /// The event will be dispatched to a descendent element of the target frame.
    TargetedFrame,
    /// The event will be dispatched to the element/frame that has focus.
    FocusedFrame,
    /// The dispatch characteristics are unknown until running the main-thread
    /// dispatch algorithm.
    #[default]
    Unknown,
}

impl WebInputEventAttribution {
    /// `WebInputEventAttribution(Type type, cc::ElementId target_frame_id)`.
    /// A debug build checks that only a targeted frame has a frame id.
    pub fn new(type_: Type, target_frame_id: ElementId) -> Self {
        debug_assert!(type_ == Type::TargetedFrame || !target_frame_id.is_valid());
        Self {
            type_,
            target_frame_id,
        }
    }

    /// `type()`.
    pub fn type_(&self) -> Type {
        self.type_
    }

    /// `target_frame_id()`.
    pub fn target_frame_id(&self) -> ElementId {
        self.target_frame_id
    }

    /// `GetHash()`: `base::HashInts(type_, target_frame_id_.GetInternalValue())`.
    pub fn get_hash(&self) -> usize {
        hash_ints64(self.type_ as u64, self.target_frame_id.get_internal_value()) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_unknown_without_frame() {
        let attribution = WebInputEventAttribution::default();
        assert_eq!(attribution.type_(), Type::Unknown);
        assert!(!attribution.target_frame_id().is_valid());
    }

    #[test]
    fn equal_values_have_equal_hashes() {
        let a = WebInputEventAttribution::new(Type::TargetedFrame, ElementId::new(7));
        let b = WebInputEventAttribution::new(Type::TargetedFrame, ElementId::new(7));
        assert_eq!(a, b);
        assert_eq!(a.get_hash(), b.get_hash());
    }

    #[test]
    fn type_changes_the_hash() {
        let focused = WebInputEventAttribution::new(Type::FocusedFrame, ElementId::default());
        let unknown = WebInputEventAttribution::default();
        assert_ne!(focused, unknown);
        assert_ne!(focused.get_hash(), unknown.get_hash());
    }
}
