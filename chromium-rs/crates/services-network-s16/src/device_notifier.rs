// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/device_notifier.{h,cc}`.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, ReceiverSet, RemoteSet};
use chromium_mojom::services::audio::public::mojom::device_notifications as mojom;

use crate::system_monitor::{DeviceType, DevicesChangedObserver, SystemMonitor};

/// Publishes notifications about changes in the audio devices to registered
/// listeners.
///
/// The object is shared with `Rc`. Its receivers and its system monitor
/// observer hold only `Weak` references to it, so there is no cycle.
pub struct DeviceNotifier {
    monitor: Rc<SystemMonitor>,
    observer: Rc<dyn DevicesChangedObserver>,
    listeners: RemoteSet<dyn mojom::DeviceListener>,
    receivers: ReceiverSet<dyn mojom::DeviceNotifier>,
    task_queue: TaskQueue,
    self_weak: Weak<DeviceNotifier>,
}

/// The system monitor's observer. It forwards to the notifier while the
/// notifier is alive.
struct MonitorObserver(Weak<DeviceNotifier>);

impl DevicesChangedObserver for MonitorObserver {
    fn on_devices_changed(&self, device_type: DeviceType) {
        if let Some(notifier) = self.0.upgrade() {
            notifier.on_devices_changed(device_type);
        }
    }
}

/// The mojo implementation of `DeviceNotifier`, held by the receiver set. It
/// forwards to the notifier while the notifier is alive.
struct MojoNotifier(Weak<DeviceNotifier>);

impl mojom::DeviceNotifier for MojoNotifier {
    fn register_listener(&self, listener: bindings::PendingRemote<dyn mojom::DeviceListener>) {
        if let Some(notifier) = self.0.upgrade() {
            notifier.register_listener(listener);
        }
    }
}

impl DeviceNotifier {
    /// Creates the notifier and registers it with `monitor`. The C++
    /// constructor uses the current sequence's task runner, which is passed
    /// here as `task_queue`.
    pub fn new(monitor: Rc<SystemMonitor>, task_queue: TaskQueue) -> Rc<Self> {
        let notifier = Rc::new_cyclic(|weak| DeviceNotifier {
            monitor: monitor.clone(),
            observer: Rc::new(MonitorObserver(weak.clone())),
            listeners: RemoteSet::default(),
            receivers: ReceiverSet::default(),
            task_queue,
            self_weak: weak.clone(),
        });
        notifier
            .monitor
            .add_devices_changed_observer(&notifier.observer);
        notifier
    }

    /// `Bind`: serves `receiver` with this notifier.
    pub fn bind(&self, receiver: bindings::PendingReceiver<dyn mojom::DeviceNotifier>) {
        let target: Rc<dyn mojom::DeviceNotifier> = Rc::new(MojoNotifier(self.self_weak.clone()));
        // The C++ ignores the id of the receiver set entry.
        let _id = self.receivers.add(target, receiver);
    }

    /// `RegisterListener`: adds a listener that is told when the audio devices
    /// change. The trace event is not ported.
    fn register_listener(&self, listener: bindings::PendingRemote<dyn mojom::DeviceListener>) {
        // The C++ ignores the id, except for a trace event.
        let _id = self.listeners.add(listener);
    }

    /// `OnDevicesChanged`: audio device changes are passed on in a task, as in
    /// C++. Other device types are ignored.
    fn on_devices_changed(&self, device_type: DeviceType) {
        if device_type != DeviceType::Audio {
            return;
        }
        let weak = self.self_weak.clone();
        // The task is not run if the notifier was destroyed first.
        let _id = self.task_queue.post(move || {
            if let Some(notifier) = weak.upgrade() {
                notifier.update_listeners();
            }
        });
    }

    /// `UpdateListeners`: tells every listener that the devices changed.
    fn update_listeners(&self) {
        self.listeners
            .call_all(|listener| listener.devices_changed());
    }
}

impl Drop for DeviceNotifier {
    fn drop(&mut self) {
        self.monitor.remove_devices_changed_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct MockDeviceListener {
        changes: Rc<Cell<usize>>,
    }

    impl mojom::DeviceListener for MockDeviceListener {
        fn devices_changed(&self) {
            self.changes.set(self.changes.get() + 1);
        }
    }

    #[test]
    fn device_notifier_notifies() {
        let queue = TaskQueue::default();
        let monitor = Rc::new(SystemMonitor::new());
        let notifier = DeviceNotifier::new(monitor.clone(), queue.clone());

        let (remote_pending, receiver_pending) =
            bindings::pipe::<dyn mojom::DeviceNotifier>(&queue);
        notifier.bind(receiver_pending);
        let remote_device_notifier = remote_pending.bind();

        let changes = Rc::new(Cell::new(0));
        let (remote_listener, receiver_listener) =
            bindings::pipe::<dyn mojom::DeviceListener>(&queue);
        let _listener_receiver = receiver_listener.bind(Rc::new(MockDeviceListener {
            changes: changes.clone(),
        }));

        // An audio device event before the listener is registered: no call.
        monitor.process_devices_changed(DeviceType::Audio);
        queue.run_until_idle();
        assert_eq!(changes.get(), 0);

        // Register the listener, then an audio device event: one call.
        remote_device_notifier.call(move |n| n.register_listener(remote_listener));
        queue.run_until_idle();
        monitor.process_devices_changed(DeviceType::Audio);
        queue.run_until_idle();
        assert_eq!(changes.get(), 1);

        // A video capture device event is ignored.
        monitor.process_devices_changed(DeviceType::VideoCapture);
        queue.run_until_idle();
        assert_eq!(changes.get(), 1);

        drop(remote_device_notifier);
        queue.run_until_idle();
    }
}
