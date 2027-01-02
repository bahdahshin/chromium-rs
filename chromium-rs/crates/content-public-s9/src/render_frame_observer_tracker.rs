// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/renderer/render_frame_observer_tracker.h`.
//!
//! The C++ template keeps a map from a render frame to the one observer of
//! type `T` that the frame has. Here the observer is an `Rc<T>` that the
//! tracker holds through a `Weak`, so the map never keeps an observer alive.
//! `Get` returns `None` for an observer that is gone, as the C++ map would have
//! no entry once the observer is destroyed.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

thread_local! {
    /// One map for all observer types: the key is the type and the frame id.
    static FRAME_MAP: RefCell<HashMap<(TypeId, u64), Box<dyn Any>>> =
        RefCell::new(HashMap::new());
}

/// `content::RenderFrameObserverTracker<T>`.
///
/// The frame is identified by `render_frame_id`, which stands for the
/// `RenderFrame*` of the C++ code.
pub struct RenderFrameObserverTracker<T: 'static> {
    render_frame_id: u64,
    _observer: std::marker::PhantomData<Weak<T>>,
}

impl<T: 'static> RenderFrameObserverTracker<T> {
    /// Registers `observer` as the observer of `render_frame_id`. A later
    /// registration for the same frame and type replaces the earlier one.
    pub fn new(render_frame_id: u64, observer: &Rc<T>) -> Self {
        FRAME_MAP.with(|map| {
            map.borrow_mut().insert(
                (TypeId::of::<T>(), render_frame_id),
                Box::new(Rc::downgrade(observer)),
            );
        });
        Self {
            render_frame_id,
            _observer: std::marker::PhantomData,
        }
    }

    /// `Get`: the observer of the frame, if there is one and it is alive.
    pub fn get(render_frame_id: u64) -> Option<Rc<T>> {
        FRAME_MAP.with(|map| {
            let map = map.borrow();
            let entry = map.get(&(TypeId::of::<T>(), render_frame_id))?;
            entry.downcast_ref::<Weak<T>>()?.upgrade()
        })
    }
}

impl<T: 'static> Drop for RenderFrameObserverTracker<T> {
    /// Removes the entry of the frame, as the C++ destructor erases it.
    fn drop(&mut self) {
        FRAME_MAP.with(|map| {
            map.borrow_mut()
                .remove(&(TypeId::of::<T>(), self.render_frame_id));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Observer {
        name: &'static str,
    }

    #[test]
    fn get_returns_the_registered_observer() {
        let observer = Rc::new(Observer { name: "first" });
        let _tracker = RenderFrameObserverTracker::new(7, &observer);
        let found = RenderFrameObserverTracker::<Observer>::get(7);
        assert_eq!(found.map(|o| o.name), Some("first"));
    }

    #[test]
    fn drop_of_the_tracker_removes_the_entry() {
        let observer = Rc::new(Observer { name: "second" });
        let tracker = RenderFrameObserverTracker::new(8, &observer);
        drop(tracker);
        assert!(RenderFrameObserverTracker::<Observer>::get(8).is_none());
    }

    #[test]
    fn a_dead_observer_is_not_returned() {
        let observer = Rc::new(Observer { name: "gone" });
        let _tracker = RenderFrameObserverTracker::new(9, &observer);
        drop(observer);
        assert!(RenderFrameObserverTracker::<Observer>::get(9).is_none());
    }

    #[test]
    fn frames_and_types_are_kept_apart() {
        let observer = Rc::new(Observer { name: "frame-10" });
        let _tracker = RenderFrameObserverTracker::new(10, &observer);
        assert!(RenderFrameObserverTracker::<Observer>::get(11).is_none());
        assert!(RenderFrameObserverTracker::<String>::get(10).is_none());
    }
}
