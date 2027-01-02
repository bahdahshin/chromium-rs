// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/event_targeter.h` and `.cc`: chooses the target of an event.
//!
//! `ui::Event`, `ui::EventTarget` and `ui::EventSink` are in no crate. The
//! targeter is generic over them: `Target` is the event target, `Event` the
//! event, and the sink is the trait [`EventSink`].

use std::rc::{Rc, Weak};

/// `ui::EventSink`: the object that an event is redirected to.
pub trait EventSink {}

/// `ui::EventTargeter`. The C++ class returns raw pointers to the targets that
/// it owns. The port returns references into the root it was given.
pub trait EventTargeter<Target: ?Sized, Event: ?Sized> {
    /// Returns the target that `event` should be dispatched to, or `None`.
    /// The targeter may change `event`, for example to give it a location in
    /// the coordinate space of the target.
    fn find_target_for_event<'a>(&self, root: &'a Target, event: &mut Event) -> Option<&'a Target>;

    /// Returns the next best target for `event` after `previous_target`. The
    /// targeter may change `event` as well.
    fn find_next_best_target<'a>(
        &self,
        previous_target: &'a Target,
        event: &mut Event,
    ) -> Option<&'a Target>;

    /// Returns the sink that `in_out_event` should go to instead, and changes
    /// the event to suit it. Returns `None` if the event is not redirected.
    fn get_new_event_sink_for_event(
        &self,
        _current_root: &Target,
        _target: &Target,
        _in_out_event: &mut Event,
    ) -> Option<&dyn EventSink> {
        None
    }
}

/// `EventTargeter::GetWeakPtr()`. The C++ weak pointer comes from the
/// targeter's own factory. In Rust the owner keeps the targeter in an `Rc`, and
/// this returns a weak handle to it.
pub fn get_weak_ptr<T: ?Sized>(targeter: &Rc<T>) -> Weak<T> {
    Rc::downgrade(targeter)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Node(i32);
    struct Event(i32);

    struct FirstOrNone;

    impl EventTargeter<Node, Event> for FirstOrNone {
        fn find_target_for_event<'a>(&self, root: &'a Node, event: &mut Event) -> Option<&'a Node> {
            event.0 += 1;
            (root.0 > 0).then_some(root)
        }

        fn find_next_best_target<'a>(
            &self,
            _previous_target: &'a Node,
            _event: &mut Event,
        ) -> Option<&'a Node> {
            None
        }
    }

    #[test]
    fn default_sink_is_none() {
        let targeter = FirstOrNone;
        let root = Node(1);
        let mut event = Event(0);
        assert!(targeter
            .get_new_event_sink_for_event(&root, &root, &mut event)
            .is_none());
    }

    #[test]
    fn find_target_mutates_event() {
        let targeter = FirstOrNone;
        let root = Node(1);
        let mut event = Event(0);
        let target = targeter.find_target_for_event(&root, &mut event);
        assert_eq!(target.map(|n| n.0), Some(1));
        assert_eq!(event.0, 1);
    }

    #[test]
    fn weak_pointer_follows_the_owner() {
        let targeter: Rc<FirstOrNone> = Rc::new(FirstOrNone);
        let weak = get_weak_ptr(&targeter);
        assert!(weak.upgrade().is_some());
        drop(targeter);
        assert!(weak.upgrade().is_none());
    }
}
