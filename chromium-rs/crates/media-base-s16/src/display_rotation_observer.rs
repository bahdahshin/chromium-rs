// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/display_rotation_observer.h` and
//! `.cc`.
//!
//! `ScreenObserverDelegate` listens to the display rotation of the system
//! through the ChromeOS system event monitor, and passes the rotation in
//! degrees to its callback.
//!
//! The C++ class is bound to the service manager and to the `cros.mojom`
//! interfaces, which are not in this tree. The service manager is the
//! [`ServiceManager`] trait, the monitor is [`SystemEventMonitor`], and the
//! rotation enum is [`ClockwiseRotation`], with the values of
//! `cros::mojom::ClockwiseRotation`.

use std::rc::Rc;

/// `cros::mojom::ClockwiseRotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockwiseRotation {
    Rotate0,
    Rotate90,
    Rotate180,
    Rotate270,
}

/// The rotation in degrees, as `ScreenObserverDelegate::OnDisplayRotationChanged`
/// passes it to its callback.
pub fn display_rotation_degrees(rotation: ClockwiseRotation) -> i32 {
    match rotation {
        ClockwiseRotation::Rotate0 => 0,
        ClockwiseRotation::Rotate90 => 90,
        ClockwiseRotation::Rotate180 => 180,
        ClockwiseRotation::Rotate270 => 270,
    }
}

/// The `cros::mojom::CrosSystemEventMonitor` that the delegate requests from
/// the service manager.
pub trait SystemEventMonitor {
    /// `AddDisplayObserver`: `observer` is called with every rotation change
    /// that the monitor reports.
    fn add_display_observer(&mut self, observer: Box<dyn Fn(ClockwiseRotation)>);
}

/// `ash::mojo_service_manager`: whether the service manager is bound, and the
/// request for the system event monitor.
pub trait ServiceManager {
    /// `IsServiceManagerBound()`.
    fn is_service_manager_bound(&self) -> bool;

    /// `GetServiceManagerProxy()->Request(kCrosSystemEventMonitor, ...)`.
    /// Returns the monitor that the service manager connects to.
    fn request_system_event_monitor(&self) -> Box<dyn SystemEventMonitor>;
}

/// Listens to the display rotation and reports it in degrees.
pub struct ScreenObserverDelegate {
    on_screen_rotation_changed_callback: Rc<dyn Fn(i32)>,
    // The monitor that the observer is added to. It is kept, as the C++
    // `monitor_` remote is, so that the observer stays connected. `None` when
    // the service manager is not bound.
    monitor: Option<Box<dyn SystemEventMonitor>>,
}

impl ScreenObserverDelegate {
    /// Creates the delegate. When the service manager is bound, it requests the
    /// system event monitor and adds this delegate as a display observer.
    pub fn new(
        service_manager: &dyn ServiceManager,
        on_screen_rotation_changed_callback: Rc<dyn Fn(i32)>,
    ) -> Self {
        let mut delegate = Self {
            on_screen_rotation_changed_callback,
            monitor: None,
        };
        if !service_manager.is_service_manager_bound() {
            return delegate;
        }
        let mut monitor = service_manager.request_system_event_monitor();
        // The observer passes the rotation on to the callback. It holds only
        // the callback, not this delegate, so it creates no reference cycle.
        let callback = Rc::clone(&delegate.on_screen_rotation_changed_callback);
        monitor.add_display_observer(Box::new(move |rotation| {
            callback(display_rotation_degrees(rotation));
        }));
        delegate.monitor = Some(monitor);
        delegate
    }

    /// `OnDisplayRotationChanged`: runs the callback with the rotation in
    /// degrees.
    pub fn on_display_rotation_changed(&self, rotation: ClockwiseRotation) {
        (self.on_screen_rotation_changed_callback)(display_rotation_degrees(rotation));
    }

    /// Whether the delegate is connected to the system event monitor.
    pub fn is_connected(&self) -> bool {
        self.monitor.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn rotations_are_in_degrees() {
        assert_eq!(display_rotation_degrees(ClockwiseRotation::Rotate0), 0);
        assert_eq!(display_rotation_degrees(ClockwiseRotation::Rotate90), 90);
        assert_eq!(display_rotation_degrees(ClockwiseRotation::Rotate180), 180);
        assert_eq!(display_rotation_degrees(ClockwiseRotation::Rotate270), 270);
    }

    /// The observers that the fake monitor received.
    type Observers = Rc<RefCell<Vec<Box<dyn Fn(ClockwiseRotation)>>>>;

    struct FakeMonitor {
        observers: Observers,
    }

    impl SystemEventMonitor for FakeMonitor {
        fn add_display_observer(&mut self, observer: Box<dyn Fn(ClockwiseRotation)>) {
            self.observers.borrow_mut().push(observer);
        }
    }

    struct FakeServiceManager {
        bound: bool,
        requests: Cell<u32>,
        observers: Observers,
    }

    impl FakeServiceManager {
        fn new(bound: bool) -> Self {
            Self {
                bound,
                requests: Cell::new(0),
                observers: Rc::new(RefCell::new(Vec::new())),
            }
        }
    }

    impl ServiceManager for FakeServiceManager {
        fn is_service_manager_bound(&self) -> bool {
            self.bound
        }

        fn request_system_event_monitor(&self) -> Box<dyn SystemEventMonitor> {
            self.requests.set(self.requests.get() + 1);
            Box::new(FakeMonitor {
                observers: Rc::clone(&self.observers),
            })
        }
    }

    /// The callback, and the degrees that it received.
    type Received = Rc<RefCell<Vec<i32>>>;

    fn recording_callback() -> (Rc<dyn Fn(i32)>, Received) {
        let received = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&received);
        (
            Rc::new(move |degrees| sink.borrow_mut().push(degrees)),
            received,
        )
    }

    #[test]
    fn unbound_service_manager_does_not_connect() {
        let manager = FakeServiceManager::new(false);
        let (callback, received) = recording_callback();
        let delegate = ScreenObserverDelegate::new(&manager, callback);
        assert!(!delegate.is_connected());
        assert_eq!(manager.requests.get(), 0);
        assert!(manager.observers.borrow().is_empty());
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn bound_service_manager_adds_an_observer() {
        let manager = FakeServiceManager::new(true);
        let (callback, received) = recording_callback();
        let delegate = ScreenObserverDelegate::new(&manager, callback);
        assert!(delegate.is_connected());
        assert_eq!(manager.requests.get(), 1);
        assert_eq!(manager.observers.borrow().len(), 1);

        // A rotation from the monitor reaches the callback in degrees.
        let observers = manager.observers.borrow();
        observers[0](ClockwiseRotation::Rotate90);
        observers[0](ClockwiseRotation::Rotate270);
        assert_eq!(*received.borrow(), vec![90, 270]);
    }

    #[test]
    fn on_display_rotation_changed_runs_the_callback() {
        let manager = FakeServiceManager::new(false);
        let (callback, received) = recording_callback();
        let delegate = ScreenObserverDelegate::new(&manager, callback);
        delegate.on_display_rotation_changed(ClockwiseRotation::Rotate180);
        delegate.on_display_rotation_changed(ClockwiseRotation::Rotate0);
        assert_eq!(*received.borrow(), vec![180, 0]);
    }
}
