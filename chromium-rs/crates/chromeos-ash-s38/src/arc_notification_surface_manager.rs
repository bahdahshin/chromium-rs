// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/message_center/arc_notification_surface_manager.h`
//! and `.cc`.
//!
//! The C++ class is a base class whose instance is the process-wide `Get()`. The
//! surface type is owned by Ash, so this module takes it as the type parameter `S`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ArcNotificationSurfaceManager::Observer`. Its notifications that are not
/// required have a default that does nothing.
pub trait NotificationSurfaceObserver<S: ?Sized> {
    /// Invoked when a notification surface is added to the registry.
    fn on_notification_surface_added(&self, surface: &S);
    /// Invoked when a notification surface is removed from the registry.
    fn on_notification_surface_removed(&self, surface: &S);
    /// Invoked when `ax_tree_id_` of notification surface changes.
    fn on_notification_surface_ax_tree_id_changed(&self, _surface: &S) {}
}

/// `ArcNotificationSurfaceManager`: keeps track of notification surfaces.
pub trait ArcNotificationSurfaceManager<S: ?Sized> {
    /// The surface of the notification with `notification_id`, if any.
    fn get_arc_surface(&self, notification_id: &str) -> Option<Rc<S>>;

    fn add_observer(&self, observer: Weak<dyn NotificationSurfaceObserver<S>>);

    fn remove_observer(&self, observer: &Weak<dyn NotificationSurfaceObserver<S>>);

    fn on_notification_surface_ax_tree_id_changed(&self, _surface: &S) {}
}

/// `ArcNotificationSurfaceManager::Get`: the instance that is alive, if any.
pub fn get_instance<S: ?Sized + 'static>() -> Option<Rc<dyn ArcNotificationSurfaceManager<S>>> {
    singleton::get_instance()
}

/// The constructor of the C++ class sets the instance, and DCHECKs that there is none.
pub fn register_instance<S: ?Sized + 'static>(manager: &Rc<dyn ArcNotificationSurfaceManager<S>>) {
    let registered = singleton::set_instance(manager);
    debug_assert!(
        registered,
        "ArcNotificationSurfaceManager is created at most once"
    );
}

/// The observers of a manager. An observer is held weakly, and observers that
/// have been dropped are skipped.
pub struct NotificationSurfaceObservers<S: ?Sized> {
    observers: RefCell<Vec<Weak<dyn NotificationSurfaceObserver<S>>>>,
}

impl<S: ?Sized> Default for NotificationSurfaceObservers<S> {
    fn default() -> Self {
        Self {
            observers: RefCell::new(Vec::new()),
        }
    }
}

impl<S: ?Sized> NotificationSurfaceObservers<S> {
    /// `AddObserver`. Adding the same observer twice is a programming error,
    /// which the C++ ObserverList checks with a DCHECK.
    pub fn add_observer(&self, observer: Weak<dyn NotificationSurfaceObserver<S>>) {
        debug_assert!(!self
            .observers
            .borrow()
            .iter()
            .any(|existing| Weak::ptr_eq(existing, &observer)));
        self.observers.borrow_mut().push(observer);
    }

    /// `RemoveObserver`. Does nothing if the observer is not registered.
    pub fn remove_observer(&self, observer: &Weak<dyn NotificationSurfaceObserver<S>>) {
        self.observers
            .borrow_mut()
            .retain(|existing| !Weak::ptr_eq(existing, observer));
    }

    /// Calls `on_notification_surface_added` on every observer.
    pub fn notify_added(&self, surface: &S) {
        for observer in self.live_observers() {
            observer.on_notification_surface_added(surface);
        }
    }

    /// Calls `on_notification_surface_removed` on every observer.
    pub fn notify_removed(&self, surface: &S) {
        for observer in self.live_observers() {
            observer.on_notification_surface_removed(surface);
        }
    }

    /// Calls `on_notification_surface_ax_tree_id_changed` on every observer.
    pub fn notify_ax_tree_id_changed(&self, surface: &S) {
        for observer in self.live_observers() {
            observer.on_notification_surface_ax_tree_id_changed(surface);
        }
    }

    /// The observers that still exist. The list is copied first, so that an
    /// observer may add or remove observers while it is notified.
    fn live_observers(&self) -> Vec<Rc<dyn NotificationSurfaceObserver<S>>> {
        let observers = self.observers.borrow();
        observers.iter().filter_map(Weak::upgrade).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder {
        added: RefCell<Vec<String>>,
        removed: RefCell<Vec<String>>,
    }

    impl NotificationSurfaceObserver<str> for Recorder {
        fn on_notification_surface_added(&self, surface: &str) {
            self.added.borrow_mut().push(surface.to_owned());
        }
        fn on_notification_surface_removed(&self, surface: &str) {
            self.removed.borrow_mut().push(surface.to_owned());
        }
    }

    #[test]
    fn observers_receive_added_and_removed() {
        let observers = NotificationSurfaceObservers::<str>::default();
        let recorder = Rc::new(Recorder {
            added: RefCell::new(Vec::new()),
            removed: RefCell::new(Vec::new()),
        });
        let as_observer: Rc<dyn NotificationSurfaceObserver<str>> = recorder.clone();
        observers.add_observer(Rc::downgrade(&as_observer));

        observers.notify_added("surface-1");
        observers.notify_removed("surface-1");

        assert_eq!(*recorder.added.borrow(), vec!["surface-1".to_owned()]);
        assert_eq!(*recorder.removed.borrow(), vec!["surface-1".to_owned()]);
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let observers = NotificationSurfaceObservers::<str>::default();
        let recorder = Rc::new(Recorder {
            added: RefCell::new(Vec::new()),
            removed: RefCell::new(Vec::new()),
        });
        let as_observer: Rc<dyn NotificationSurfaceObserver<str>> = recorder.clone();
        let weak = Rc::downgrade(&as_observer);
        observers.add_observer(weak.clone());
        observers.remove_observer(&weak);

        observers.notify_added("surface-2");

        assert!(recorder.added.borrow().is_empty());
    }

    #[test]
    fn dropped_observer_is_skipped() {
        let observers = NotificationSurfaceObservers::<str>::default();
        let recorder = Rc::new(Recorder {
            added: RefCell::new(Vec::new()),
            removed: RefCell::new(Vec::new()),
        });
        let as_observer: Rc<dyn NotificationSurfaceObserver<str>> = recorder.clone();
        observers.add_observer(Rc::downgrade(&as_observer));
        drop(as_observer);
        drop(recorder);

        observers.notify_added("surface-3");
    }
}
