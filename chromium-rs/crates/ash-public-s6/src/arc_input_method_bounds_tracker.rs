// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/keyboard/arc/arc_input_method_bounds_tracker.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use ui_gfx_s2::geometry::Rect;

use crate::singleton;

/// `ash::ArcInputMethodBoundsTracker::Observer`.
pub trait ArcInputMethodBoundsTrackerObserver {
    /// Called when the bounds of the ARC input method change.
    fn on_arc_input_method_bounds_changed(&self, bounds: Rect);
}

/// `ash::ArcInputMethodBoundsTracker`: tells its observers where the ARC input
/// method is.
pub struct ArcInputMethodBoundsTracker {
    observers: ObserverList<dyn ArcInputMethodBoundsTrackerObserver>,
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<ArcInputMethodBoundsTracker>>> = const { RefCell::new(None) };
}

impl ArcInputMethodBoundsTracker {
    /// `ArcInputMethodBoundsTracker::Get()`: the global tracker, or `None`.
    pub fn get() -> Option<Rc<Self>> {
        singleton::get(&INSTANCE)
    }

    /// `ArcInputMethodBoundsTracker::ArcInputMethodBoundsTracker()`: creates a
    /// tracker and makes it the global one. The slot holds a `Weak`, so the
    /// destructor's reset is the drop of the returned `Rc`.
    pub fn new() -> Rc<Self> {
        let tracker = Rc::new(Self {
            observers: ObserverList::default(),
        });
        let registered = singleton::register(&INSTANCE, &tracker);
        debug_assert!(
            registered,
            "ArcInputMethodBoundsTracker: an instance exists"
        );
        tracker
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn ArcInputMethodBoundsTrackerObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ArcInputMethodBoundsTrackerObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyArcInputMethodBoundsChanged`: calls every observer, in order.
    pub fn notify_arc_input_method_bounds_changed(&self, bounds: Rect) {
        self.observers
            .notify(|observer| observer.on_arc_input_method_bounds_changed(bounds));
    }
}
