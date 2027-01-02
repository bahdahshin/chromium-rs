// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::AccessibilityFocusRingController`: the interface that draws focus
//! rings and highlights for accessibility.
//!
//! The C++ class registers itself as a global instance in its constructor and
//! unregisters in its destructor. Here the implementation registers itself with
//! [`set_instance`], and callers use [`get`]. The registry is per thread, as the
//! UI objects are.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use third_party_api::skia::Color;
use ui_gfx_s2::geometry::rect::Rect;

use crate::accessibility_focus_ring_info::AccessibilityFocusRingInfo;

/// `ash::AccessibilityFocusRingController`. The methods take `&self`, so that
/// an implementation keeps its state behind `RefCell` or similar.
pub trait AccessibilityFocusRingController {
    /// `SetFocusRing(focus_ring_id, focus_ring)`: shows or updates the ring
    /// with this id.
    fn set_focus_ring(&self, focus_ring_id: &str, focus_ring: Box<AccessibilityFocusRingInfo>);

    /// `HideFocusRing(focus_ring_id)`: hides the ring with this id.
    fn hide_focus_ring(&self, focus_ring_id: &str);

    /// `SetHighlights(rects_in_screen, skcolor)`: highlights these rectangles
    /// in screen coordinates.
    fn set_highlights(&self, rects_in_screen: &[Rect], skcolor: Color);

    /// `HideHighlights()`: removes the highlights.
    fn hide_highlights(&self);

    /// `SetFocusRingObserverForTesting(observer)`: runs `observer` whenever
    /// the focus rings change. For tests only.
    fn set_focus_ring_observer_for_testing(&self, observer: Box<dyn Fn()>);
}

thread_local! {
    /// `g_instance`: the registered controller, if its owner is still alive.
    static INSTANCE: RefCell<Option<Weak<dyn AccessibilityFocusRingController>>> =
        const { RefCell::new(None) };
}

/// `AccessibilityFocusRingController::Get()`: the registered controller, or
/// `None` when there is none.
pub fn get() -> Option<Rc<dyn AccessibilityFocusRingController>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// The registration that the C++ constructor makes: `controller` becomes the
/// instance that [`get`] returns.
///
/// # Panics
///
/// Debug builds panic when another instance is still registered. This is the
/// C++ `DCHECK_EQ(nullptr, g_instance)`.
pub fn set_instance(controller: &Rc<dyn AccessibilityFocusRingController>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        debug_assert!(
            instance.as_ref().and_then(Weak::upgrade).is_none(),
            "an accessibility focus ring controller is already registered"
        );
        *instance = Some(Rc::downgrade(controller));
    });
}

/// The unregistration that the C++ destructor makes. Only `controller` is
/// removed: the C++ `DCHECK_EQ(this, g_instance)` is checked in debug builds.
pub fn clear_instance(controller: &Rc<dyn AccessibilityFocusRingController>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        let registered = instance.as_ref().and_then(Weak::upgrade);
        debug_assert!(
            registered
                .as_ref()
                .is_some_and(|registered| Rc::ptr_eq(registered, controller)),
            "only the registered controller can clear the instance"
        );
        *instance = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder {
        hides: RefCell<Vec<String>>,
    }

    impl AccessibilityFocusRingController for Recorder {
        fn set_focus_ring(
            &self,
            _focus_ring_id: &str,
            _focus_ring: Box<AccessibilityFocusRingInfo>,
        ) {
        }

        fn hide_focus_ring(&self, focus_ring_id: &str) {
            self.hides.borrow_mut().push(focus_ring_id.to_owned());
        }

        fn set_highlights(&self, _rects_in_screen: &[Rect], _skcolor: Color) {}

        fn hide_highlights(&self) {}

        fn set_focus_ring_observer_for_testing(&self, _observer: Box<dyn Fn()>) {}
    }

    #[test]
    fn the_registered_controller_is_returned_until_it_is_cleared() {
        assert!(get().is_none());
        let controller: Rc<dyn AccessibilityFocusRingController> = Rc::new(Recorder {
            hides: RefCell::new(Vec::new()),
        });
        set_instance(&controller);
        let registered = get();
        assert!(registered.is_some());
        if let Some(registered) = registered {
            registered.hide_focus_ring("ring");
        }
        clear_instance(&controller);
        assert!(get().is_none());
    }

    #[test]
    fn a_dropped_controller_is_not_returned() {
        let controller: Rc<dyn AccessibilityFocusRingController> = Rc::new(Recorder {
            hides: RefCell::new(Vec::new()),
        });
        set_instance(&controller);
        drop(controller);
        assert!(get().is_none());
    }
}
