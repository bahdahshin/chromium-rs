// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/remote_cocoa/browser/scoped_cg_window_id.{h,cc}`.
//!
//! The C++ registry is a global map, used on the UI thread only. Here the map
//! is thread local, and the objects are `Rc`s, which are not `Send`, so that
//! they stay on the thread that made them. The `ThreadChecker` of the C++ is
//! therefore not needed.
//!
//! The C++ `base::WeakPtr` is a `std::rc::Weak`. The observers are held as weak
//! pointers too, and the list is copied before the observers are called, so
//! that an observer may add or remove observers while it is called.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_viz_s2::frame_sink_id::FrameSinkId;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size::Size;

/// Observer of the `ScopedCGWindowID`s. The methods do nothing by default.
pub trait ScopedCGWindowIDObserver {
    /// Invoked in the destructor of the `ScopedCGWindowID`, after its weak
    /// pointers are gone.
    fn on_scoped_cg_window_id_destroyed(&self, _cg_window_id: u32) {}

    /// Invoked when the mouse moves over the window.
    fn on_scoped_cg_window_id_mouse_moved(
        &self,
        _cg_window_id: u32,
        _location_in_window_dips: PointF,
        _window_size_dips: Size,
    ) {
    }
}

thread_local! {
    /// `GetMap()`: the windows by their CGWindowID. Window `0` is not in it.
    static MAP: RefCell<BTreeMap<u32, Weak<ScopedCGWindowID>>> = const { RefCell::new(BTreeMap::new()) };
}

/// A registry of the CGWindowIDs of the remote Cocoa windows. It can be used to
/// look up the frame sink id of a window for video capture.
pub struct ScopedCGWindowID {
    cg_window_id: u32,
    frame_sink_id: FrameSinkId,
    observer_list: RefCell<Vec<Weak<dyn ScopedCGWindowIDObserver>>>,
}

impl ScopedCGWindowID {
    /// `ScopedCGWindowID(cg_window_id, frame_sink_id)`. Returns the shared
    /// object. Window `0` (`kCGNullWindowID`) is not registered.
    pub fn new(cg_window_id: u32, frame_sink_id: FrameSinkId) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            // `0` indicates the NSWindow has no WindowServer window device.
            if cg_window_id != 0 {
                MAP.with(|map| {
                    map.borrow_mut().insert(cg_window_id, weak.clone());
                });
            }
            Self {
                cg_window_id,
                frame_sink_id,
                observer_list: RefCell::new(Vec::new()),
            }
        })
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn ScopedCGWindowIDObserver>) {
        self.observer_list
            .borrow_mut()
            .push(Rc::downgrade(observer));
    }

    /// `RemoveObserver`. Removes every registration of `observer`.
    pub fn remove_observer(&self, observer: &Rc<dyn ScopedCGWindowIDObserver>) {
        let target = Rc::downgrade(observer);
        self.observer_list
            .borrow_mut()
            .retain(|registered| !Weak::ptr_eq(registered, &target));
    }

    /// The live observers. The list is copied, so that no borrow is held while
    /// an observer is called.
    fn live_observers(&self) -> Vec<Rc<dyn ScopedCGWindowIDObserver>> {
        self.observer_list
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `OnMouseMoved`: tells the observers where the mouse is, so that they can
    /// draw a cursor.
    pub fn on_mouse_moved(&self, location_in_window: PointF, window_size: Size) {
        for observer in self.live_observers() {
            observer.on_scoped_cg_window_id_mouse_moved(
                self.cg_window_id,
                location_in_window,
                window_size,
            );
        }
    }

    /// `GetFrameSinkId()`.
    pub fn get_frame_sink_id(&self) -> &FrameSinkId {
        &self.frame_sink_id
    }

    /// `Get(cg_window_id)`: the window with that id, if one is registered.
    pub fn get(cg_window_id: u32) -> Option<Weak<Self>> {
        MAP.with(|map| map.borrow().get(&cg_window_id).cloned())
    }
}

impl Drop for ScopedCGWindowID {
    /// The destructor. The window leaves the registry only if it is still the
    /// one registered for its id. That id may have been reused by a new window.
    fn drop(&mut self) {
        if self.cg_window_id != 0 {
            let this: *const Self = self;
            MAP.with(|map| {
                let mut map = map.borrow_mut();
                let is_this = map
                    .get(&self.cg_window_id)
                    .is_some_and(|registered| std::ptr::eq(registered.as_ptr(), this));
                if is_this {
                    map.remove(&self.cg_window_id);
                }
            });
        }
        let observers = std::mem::take(self.observer_list.get_mut());
        for observer in observers.iter().filter_map(Weak::upgrade) {
            observer.on_scoped_cg_window_id_destroyed(self.cg_window_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct RecordingObserver {
        destroyed: Cell<Option<u32>>,
        moves: Cell<u32>,
    }

    impl ScopedCGWindowIDObserver for RecordingObserver {
        fn on_scoped_cg_window_id_destroyed(&self, cg_window_id: u32) {
            self.destroyed.set(Some(cg_window_id));
        }

        fn on_scoped_cg_window_id_mouse_moved(&self, _: u32, _: PointF, _: Size) {
            self.moves.set(self.moves.get() + 1);
        }
    }

    #[test]
    fn get_finds_registered_window_until_it_is_dropped() {
        let window = ScopedCGWindowID::new(4_001, FrameSinkId::new(1, 2));
        let found = ScopedCGWindowID::get(4_001).and_then(|weak| weak.upgrade());
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &window)));
        assert!(ScopedCGWindowID::get(0).is_none());
        drop(window);
        assert!(ScopedCGWindowID::get(4_001).is_none_or(|weak| weak.upgrade().is_none()));
    }

    #[test]
    fn window_zero_is_not_registered() {
        let window = ScopedCGWindowID::new(0, FrameSinkId::new(1, 2));
        assert!(ScopedCGWindowID::get(0).is_none());
        assert_eq!(window.get_frame_sink_id(), &FrameSinkId::new(1, 2));
    }

    #[test]
    fn observers_are_notified_and_removed() {
        let window = ScopedCGWindowID::new(4_002, FrameSinkId::new(3, 4));
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn ScopedCGWindowIDObserver> = observer.clone();
        window.add_observer(&observer_dyn);

        window.on_mouse_moved(PointF::new(1.0, 2.0), Size::new(10, 20));
        assert_eq!(observer.moves.get(), 1);

        window.remove_observer(&observer_dyn);
        window.on_mouse_moved(PointF::new(1.0, 2.0), Size::new(10, 20));
        assert_eq!(observer.moves.get(), 1);

        window.add_observer(&observer_dyn);
        drop(window);
        assert_eq!(observer.destroyed.get(), Some(4_002));
    }
}
