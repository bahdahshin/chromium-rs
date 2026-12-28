// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/video_capture/devices_changed_notifier.h` and `.cc`: tells
//! the observers of the video capture service that the devices changed.
//!
//! `base::SystemMonitor` is in no crate. The notifier is registered with it, so
//! the monitor is the trait [`SystemMonitor`], and the monitor reports a change
//! to the observers that are registered with it. The notifier takes the device
//! type as [`DeviceType`]. Only the video capture type is compared here, so
//! that type is named, and the other values of the C++ enum are not given.
//!
//! The C++ notifier posts `UpdateObservers` to its sequence. Here that is a
//! task of the [`TaskQueue`] it is given. The observers are called through
//! `RemoteSet::call_all`, in the order they were added.
//!
//! Not ported: the `DCHECK`s that the current sequence is the sequence of the
//! notifier. A task queue has no such check in `chromium-base`.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingRemote, RemoteSet};
use chromium_mojom::services::video_capture::public::mojom::devices_changed_observer::DevicesChangedObserver;

/// `base::SystemMonitor::DeviceType`, as far as this port needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    /// `DeviceType::VideoCapture`.
    VideoCapture,
    /// Any other `DEVTYPE_` value. The notifier does not compare them.
    Other,
}

/// The part of `base::SystemMonitor` that the notifier uses: the observers of
/// devices changes, which the monitor calls with the device type.
pub trait SystemMonitor {
    /// `AddDevicesChangedObserver`.
    fn add_devices_changed_observer(&self, observer: Weak<dyn DevicesChangedSink>);
    /// `RemoveDevicesChangedObserver`.
    fn remove_devices_changed_observer(&self, observer: &Weak<dyn DevicesChangedSink>);
}

/// The interface of `base::SystemMonitor::DevicesChangedObserver`. The monitor
/// calls it with the device type.
pub trait DevicesChangedSink {
    /// `OnDevicesChanged(device_type)`.
    fn on_devices_changed(&self, device_type: DeviceType);
}

/// `video_capture::DevicesChangedNotifier`.
pub struct DevicesChangedNotifier {
    observers: RemoteSet<dyn DevicesChangedObserver>,
    task_queue: TaskQueue,
    monitor: Rc<dyn SystemMonitor>,
    /// The notifier's own registration with the monitor, which the destructor
    /// removes.
    registration: Weak<dyn DevicesChangedSink>,
    weak_self: Weak<Self>,
}

impl DevicesChangedNotifier {
    /// The constructor: the notifier is registered with `monitor`, and posts its
    /// work to `task_queue`, the sequence that it was created on.
    pub fn new(monitor: Rc<dyn SystemMonitor>, task_queue: TaskQueue) -> Rc<Self> {
        let notifier = Rc::new_cyclic(|weak_self: &Weak<Self>| Self {
            observers: RemoteSet::default(),
            task_queue,
            monitor: monitor.clone(),
            registration: weak_self.clone(),
            weak_self: weak_self.clone(),
        });
        monitor.add_devices_changed_observer(notifier.registration.clone());
        notifier
    }

    /// `RegisterObserver`: a remote of an observer is added to the set.
    pub fn register_observer(&self, observer: PendingRemote<dyn DevicesChangedObserver>) {
        let _ = self.observers.add(observer);
    }

    /// `UpdateObservers`: tells every observer that the devices changed.
    fn update_observers(&self) {
        self.observers
            .call_all(|observer| observer.on_devices_changed());
    }
}

impl DevicesChangedSink for DevicesChangedNotifier {
    /// `OnDevicesChanged`: only a change of video capture devices is posted.
    fn on_devices_changed(&self, device_type: DeviceType) {
        if device_type != DeviceType::VideoCapture {
            return;
        }
        let weak = self.weak_self.clone();
        self.task_queue.post(move || {
            if let Some(notifier) = weak.upgrade() {
                notifier.update_observers();
            }
        });
    }
}

impl Drop for DevicesChangedNotifier {
    /// The destructor removes the notifier from the monitor.
    fn drop(&mut self) {
        self.monitor
            .remove_devices_changed_observer(&self.registration);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_mojom::bindings::pipe;

    use super::*;

    /// A stand-in for `base::SystemMonitor`: it calls the observers that are
    /// still alive, as `ProcessDevicesChanged` does.
    #[derive(Default)]
    struct FakeSystemMonitor {
        observers: RefCell<Vec<Weak<dyn DevicesChangedSink>>>,
    }

    impl FakeSystemMonitor {
        /// `ProcessDevicesChanged`.
        fn process_devices_changed(&self, device_type: DeviceType) {
            let live: Vec<Rc<dyn DevicesChangedSink>> = self
                .observers
                .borrow()
                .iter()
                .filter_map(Weak::upgrade)
                .collect();
            for observer in live {
                observer.on_devices_changed(device_type);
            }
        }
    }

    impl SystemMonitor for FakeSystemMonitor {
        fn add_devices_changed_observer(&self, observer: Weak<dyn DevicesChangedSink>) {
            self.observers.borrow_mut().push(observer);
        }

        fn remove_devices_changed_observer(&self, observer: &Weak<dyn DevicesChangedSink>) {
            self.observers
                .borrow_mut()
                .retain(|registered| !Weak::ptr_eq(registered, observer));
        }
    }

    /// `FakeDevicesChangedObserver`: counts the calls.
    struct FakeObserver {
        count: Rc<Cell<usize>>,
    }

    impl DevicesChangedObserver for FakeObserver {
        fn on_devices_changed(&self) {
            self.count.set(self.count.get() + 1);
        }
    }

    /// `DevicesChangedNotifierTest.RegisterObserver`.
    #[test]
    fn register_observer() {
        let queue = TaskQueue::default();
        let monitor = Rc::new(FakeSystemMonitor::default());
        let notifier = DevicesChangedNotifier::new(monitor.clone(), queue.clone());

        let (remote, receiver) = pipe::<dyn DevicesChangedObserver>(&queue);
        let count = Rc::new(Cell::new(0));
        // The receiver is kept, as the C++ fake keeps its `receiver_`.
        let _receiver = receiver.bind(Rc::new(FakeObserver {
            count: count.clone(),
        }));
        notifier.register_observer(remote);
        queue.run_until_idle();

        monitor.process_devices_changed(DeviceType::VideoCapture);
        queue.run_until_idle();
        assert_eq!(1, count.get());

        monitor.process_devices_changed(DeviceType::Other);
        queue.run_until_idle();
        assert_eq!(1, count.get());

        monitor.process_devices_changed(DeviceType::VideoCapture);
        queue.run_until_idle();
        assert_eq!(2, count.get());
    }
}
