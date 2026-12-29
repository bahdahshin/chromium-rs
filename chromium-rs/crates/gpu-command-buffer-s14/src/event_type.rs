// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of ui/events/types/event_type.h.

use std::collections::BTreeSet;

/// `ui::EventType`. The values are the enum's order, starting at 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventType {
    Unknown = 0,
    MousePressed,
    MouseDragged,
    MouseReleased,
    MouseMoved,
    MouseEntered,
    MouseExited,
    KeyPressed,
    KeyReleased,
    Mousewheel,
    /// Event has no location.
    MouseCaptureChanged,
    TouchReleased,
    TouchPressed,
    /// This is a drag, and is always preceded by a `TouchPressed`.
    TouchMoved,
    TouchCancelled,
    DropTargetEvent,
    // GestureEvent types.
    GestureScrollBegin,
    GestureScrollEnd,
    GestureScrollUpdate,
    GestureTap,
    GestureTapDown,
    GestureTapCancel,
    /// The user tapped, but the tap delay has not expired.
    GestureTapUnconfirmed,
    GestureDoubleTap,
    /// The first event sent when each finger is pressed.
    GestureBegin,
    /// Sent for each released finger.
    GestureEnd,
    GestureTwoFingerTap,
    GesturePinchBegin,
    GesturePinchEnd,
    GesturePinchUpdate,
    GestureShortPress,
    GestureLongPress,
    GestureLongTap,
    /// A swipe can happen at the end of a touch sequence, if the finger velocity
    /// was high enough when the first finger was released.
    GestureSwipe,
    GestureShowPress,
    // Scroll support.
    Scroll,
    ScrollFlingStart,
    ScrollFlingCancel,
    /// Sent by the system to indicate that modal operations, such as drag and
    /// drop or menus, should stop.
    CancelMode,
    /// Sent by the CrOS gesture library for patterns that are tracked with UMA.
    UmaData,
    /// Must always be last. The user namespace starts above this value.
    Last,
}

impl EventType {
    /// `kMinValue`.
    pub const MIN_VALUE: EventType = EventType::Unknown;
    /// `kGestureTypeStart`.
    pub const GESTURE_TYPE_START: EventType = EventType::GestureScrollBegin;
    /// `kGestureTypeEnd`.
    pub const GESTURE_TYPE_END: EventType = EventType::ScrollFlingCancel;
    /// `kMaxValue`.
    pub const MAX_VALUE: EventType = EventType::Last;
}

/// `EventTypeSet`: `base::EnumSet<EventType>`, which is a `BTreeSet` here. It
/// iterates in the order of the enum, as `EnumSet` does.
pub type EventTypeSet = BTreeSet<EventType>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_declaration_order() {
        assert_eq!(EventType::Unknown as u32, 0);
        assert_eq!(EventType::MousePressed as u32, 1);
        assert_eq!(EventType::DropTargetEvent as u32, 15);
        assert_eq!(EventType::GestureScrollBegin as u32, 16);
        assert_eq!(EventType::ScrollFlingCancel as u32, 37);
        assert_eq!(EventType::Last as u32, 40);
    }

    #[test]
    fn named_constants() {
        assert_eq!(EventType::MIN_VALUE, EventType::Unknown);
        assert_eq!(EventType::GESTURE_TYPE_START, EventType::GestureScrollBegin);
        assert_eq!(EventType::GESTURE_TYPE_END, EventType::ScrollFlingCancel);
        assert_eq!(EventType::MAX_VALUE, EventType::Last);
    }

    #[test]
    fn set_iterates_in_enum_order() {
        let set: EventTypeSet = [
            EventType::UmaData,
            EventType::MousePressed,
            EventType::Unknown,
        ]
        .into_iter()
        .collect();
        let items: Vec<EventType> = set.into_iter().collect();
        assert_eq!(
            items,
            vec![
                EventType::Unknown,
                EventType::MousePressed,
                EventType::UmaData
            ]
        );
    }
}
