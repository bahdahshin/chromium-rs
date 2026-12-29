// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/keep_alive_scheduler.h` and `.cc`.
//!
//! [`KeepAliveScheduler`] sends a keep-alive tickle when a device connects to
//! the tether hotspot of a remote device, and again every
//! [`KEEP_ALIVE_INTERVAL_MINUTES`] minutes until the device disconnects. Each
//! response updates the host scan cache.
//!
//! The C++ class observes the `ActiveHost` and the `KeepAliveOperation`. Here the
//! scheduler is held in an `Rc`, and the observers are small adapters that hold a
//! `Weak` to it, so that the observer lists do not keep the scheduler alive.
//!
//! The C++ class has three collaborators that are not in one crate: the repeating
//! timer (`base::RepeatingTimer`), the operation (`KeepAliveOperation` with its
//! static factory) and the active host. They are the traits
//! [`RepeatingTimer`], [`TickleOperationFactory`] with [`TickleOperation`], and
//! [`ActiveHostSource`]. The C++ constructor takes the host connection factory,
//! which only the operation needs, so it is given to the production
//! [`KeepAliveOperationFactoryImpl`] instead.
//!
//! The C++ `PA_LOG` lines are not ported, since the crate writes no log.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s11::tether::device_status_util::normalize_device_status;
use chromeos_ash_s31::keep_alive_operation::{KeepAliveObserver, KeepAliveOperation};
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::tether::device_id_tether_network_guid_map::DeviceIdTetherNetworkGuidMap;
use chromeos_ash_s9::tether::active_host::{
    ActiveHost, ActiveHostChangeInfo, ActiveHostStatus, Observer as ActiveHostObserver,
};
use chromeos_ash_s9::tether::host_connection::Factory as HostConnectionFactory;
use chromeos_ash_s9::tether::host_scan_cache::HostScanCache;
use chromeos_ash_s9::tether::host_scan_cache_entry::Builder as HostScanCacheEntryBuilder;
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus;

/// `KeepAliveScheduler::kKeepAliveIntervalMinutes`.
pub const KEEP_ALIVE_INTERVAL_MINUTES: i64 = 3;

/// The histogram of the result of a keep-alive tickle, as a boolean.
pub const KEEP_ALIVE_TICKLE_RESULT_HISTOGRAM: &str = "InstantTethering.KeepAliveTickle.Result";

/// `base::RepeatingTimer`: runs a task every `delay` until it is stopped. The
/// methods take `&self`, since the scheduler holds the timer and the timer runs
/// the task that calls the scheduler.
pub trait RepeatingTimer {
    /// `Start(from_here, delay, task)`. A timer that is running is restarted.
    fn start(&self, delay: TimeDelta, task: Rc<dyn Fn()>);

    /// `Stop()`. The task does not run again until the timer is started.
    fn stop(&self);

    /// `IsRunning()`.
    fn is_running(&self) -> bool;

    /// `GetCurrentDelay()`: the delay of the last start.
    fn current_delay(&self) -> TimeDelta;
}

/// The part of `KeepAliveOperation` that the scheduler calls.
pub trait TickleOperation {
    /// `AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn KeepAliveObserver>);

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn KeepAliveObserver>);

    /// `Initialize()`: starts the operation.
    fn initialize(&self);
}

/// `KeepAliveOperation::Factory::Create()`: creates the operation that sends a
/// tickle to a remote device.
pub trait TickleOperationFactory {
    /// Creates the operation for `device`.
    fn create(&self, device: RemoteDeviceRef) -> Rc<dyn TickleOperation>;
}

/// The part of `ActiveHost` that the scheduler calls: it observes the active
/// host. The observers of an active host are shared, so the active host is held
/// in an `Rc`.
pub trait ActiveHostSource {
    /// `ActiveHost::AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn ActiveHostObserver>);

    /// `ActiveHost::RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn ActiveHostObserver>);
}

impl ActiveHostSource for ActiveHost<'_> {
    fn add_observer(&self, observer: &Rc<dyn ActiveHostObserver>) {
        ActiveHost::add_observer(self, observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn ActiveHostObserver>) {
        ActiveHost::remove_observer(self, observer);
    }
}

/// `base::RepeatingTimer` on a [`TaskQueue`]. Each run reschedules the task, as
/// a repeating timer does, unless the task has stopped the timer.
pub struct QueueRepeatingTimer {
    queue: TaskQueue,
    state: Rc<RefCell<TimerState>>,
}

#[derive(Default)]
struct TimerState {
    delay: TimeDelta,
    task: Option<Rc<dyn Fn()>>,
    pending: Option<TaskId>,
}

impl QueueRepeatingTimer {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            state: Rc::new(RefCell::new(TimerState::default())),
        }
    }
}

/// Posts the next run of the timer. The task of the run is taken out of the
/// state before it is called, so that the task may stop or restart the timer.
fn schedule_run(queue: &TaskQueue, state: &Rc<RefCell<TimerState>>) {
    let delay = state.borrow().delay;
    let weak_state: Weak<RefCell<TimerState>> = Rc::downgrade(state);
    let queue_for_run = queue.clone();
    let id = queue.post_delayed(delay, move || {
        let Some(state) = weak_state.upgrade() else {
            return;
        };
        let task = {
            let mut state = state.borrow_mut();
            state.pending = None;
            state.task.clone()
        };
        let Some(task) = task else {
            return;
        };
        task();
        let repeat = {
            let state = state.borrow();
            state.task.is_some() && state.pending.is_none()
        };
        if repeat {
            schedule_run(&queue_for_run, &state);
        }
    });
    state.borrow_mut().pending = Some(id);
}

impl RepeatingTimer for QueueRepeatingTimer {
    fn start(&self, delay: TimeDelta, task: Rc<dyn Fn()>) {
        self.stop();
        {
            let mut state = self.state.borrow_mut();
            state.delay = delay;
            state.task = Some(task);
        }
        schedule_run(&self.queue, &self.state);
    }

    fn stop(&self) {
        let pending = {
            let mut state = self.state.borrow_mut();
            state.task = None;
            state.pending.take()
        };
        if let Some(id) = pending {
            self.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.state.borrow().task.is_some()
    }

    fn current_delay(&self) -> TimeDelta {
        self.state.borrow().delay
    }
}

impl Drop for QueueRepeatingTimer {
    /// Destroying a running timer stops it, as `base::RepeatingTimer` does.
    fn drop(&mut self) {
        self.stop();
    }
}

/// `KeepAliveOperation::Factory` for the real operation: each operation is made
/// by [`KeepAliveOperation::create`], which uses the factory that a test may set.
pub struct KeepAliveOperationFactoryImpl<P: PresenceDevice + 'static> {
    host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
    histograms: Histograms,
    task_queue: TaskQueue,
}

impl<P: PresenceDevice + 'static> KeepAliveOperationFactoryImpl<P> {
    pub fn new(
        host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            host_connection_factory,
            histograms,
            task_queue,
        }
    }
}

impl<P: PresenceDevice + 'static> TickleOperationFactory for KeepAliveOperationFactoryImpl<P> {
    fn create(&self, device: RemoteDeviceRef) -> Rc<dyn TickleOperation> {
        let operation = KeepAliveOperation::<P>::create(
            TetherHost::from_remote_device_ref(device),
            self.host_connection_factory.clone(),
            self.histograms.clone(),
            self.task_queue.clone(),
        );
        Rc::new(KeepAliveOperationAdapter(operation))
    }
}

/// Makes a [`KeepAliveOperation`] usable as a [`TickleOperation`].
struct KeepAliveOperationAdapter<P: PresenceDevice + 'static>(Rc<KeepAliveOperation<P>>);

impl<P: PresenceDevice + 'static> TickleOperation for KeepAliveOperationAdapter<P> {
    fn add_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.0.add_observer(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.0.remove_observer(observer);
    }

    fn initialize(&self) {
        self.0.initialize();
    }
}

/// `KeepAliveScheduler`: sends a keep-alive tickle when the active host connects,
/// and then every [`KEEP_ALIVE_INTERVAL_MINUTES`] minutes. It stops when the
/// active host disconnects.
pub struct KeepAliveScheduler {
    weak_self: Weak<KeepAliveScheduler>,
    operation_factory: Rc<dyn TickleOperationFactory>,
    active_host: Rc<dyn ActiveHostSource>,
    host_scan_cache: Rc<dyn HostScanCache>,
    device_id_tether_network_guid_map: Rc<DeviceIdTetherNetworkGuidMap>,
    histograms: Histograms,
    timer: Box<dyn RepeatingTimer>,
    // `active_host_device_`.
    active_host_device: RefCell<Option<RemoteDeviceRef>>,
    // `keep_alive_operation_`.
    keep_alive_operation: RefCell<Option<Rc<dyn TickleOperation>>>,
    // The observer of the active host. It is kept so that it can be removed.
    active_host_observer: Rc<dyn ActiveHostObserver>,
    // The observer of each operation.
    operation_observer: Rc<dyn KeepAliveObserver>,
}

impl KeepAliveScheduler {
    /// The constructor that uses a [`QueueRepeatingTimer`] on `task_queue`.
    pub fn new(
        operation_factory: Rc<dyn TickleOperationFactory>,
        active_host: Rc<dyn ActiveHostSource>,
        host_scan_cache: Rc<dyn HostScanCache>,
        device_id_tether_network_guid_map: Rc<DeviceIdTetherNetworkGuidMap>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        Self::new_with_timer(
            operation_factory,
            active_host,
            host_scan_cache,
            device_id_tether_network_guid_map,
            histograms,
            Box::new(QueueRepeatingTimer::new(task_queue)),
        )
    }

    /// The constructor with a timer, as the C++ constructor for tests. It
    /// observes `active_host` until the scheduler is dropped.
    pub fn new_with_timer(
        operation_factory: Rc<dyn TickleOperationFactory>,
        active_host: Rc<dyn ActiveHostSource>,
        host_scan_cache: Rc<dyn HostScanCache>,
        device_id_tether_network_guid_map: Rc<DeviceIdTetherNetworkGuidMap>,
        histograms: Histograms,
        timer: Box<dyn RepeatingTimer>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| {
            let active_host_observer: Rc<dyn ActiveHostObserver> =
                Rc::new(ActiveHostAdapter(weak_self.clone()));
            let operation_observer: Rc<dyn KeepAliveObserver> =
                Rc::new(OperationAdapter(weak_self.clone()));
            active_host.add_observer(&active_host_observer);
            KeepAliveScheduler {
                weak_self: weak_self.clone(),
                operation_factory,
                active_host,
                host_scan_cache,
                device_id_tether_network_guid_map,
                histograms,
                timer,
                active_host_device: RefCell::new(None),
                keep_alive_operation: RefCell::new(None),
                active_host_observer,
                operation_observer,
            }
        })
    }

    /// `OnActiveHostChanged()`.
    pub fn on_active_host_changed(&self, change_info: &ActiveHostChangeInfo) {
        match change_info.new_status {
            ActiveHostStatus::Disconnected => {
                debug_assert!(change_info.new_active_host.is_none());
                debug_assert!(change_info.new_wifi_network_guid.is_empty());

                // The operation is dropped without being told that it finished.
                let operation = self.keep_alive_operation.replace(None);
                drop(operation);
                *self.active_host_device.borrow_mut() = None;
                self.timer.stop();
            }
            ActiveHostStatus::Connected => {
                debug_assert!(change_info.new_active_host.is_some());
                *self.active_host_device.borrow_mut() = change_info.new_active_host.clone();
                let weak_self = self.weak_self.clone();
                self.timer.start(
                    TimeDelta::from_minutes(KEEP_ALIVE_INTERVAL_MINUTES),
                    Rc::new(move || {
                        if let Some(scheduler) = weak_self.upgrade() {
                            scheduler.send_keep_alive_tickle();
                        }
                    }),
                );
                self.send_keep_alive_tickle();
            }
            ActiveHostStatus::Connecting => {}
        }
    }

    /// `OnOperationFinished()`. `device_status` is `None` if the operation did not
    /// complete successfully.
    pub fn on_operation_finished(&self, device_status: Option<DeviceStatus>) {
        // The operation is released before the cache is updated, as in C++.
        let operation = self.keep_alive_operation.replace(None);
        if let Some(operation) = &operation {
            operation.remove_observer(&self.operation_observer);
        }
        drop(operation);

        self.histograms.record(
            KEEP_ALIVE_TICKLE_RESULT_HISTOGRAM,
            i64::from(device_status.is_some()),
        );

        // If the operation did not complete successfully, there is no new
        // information with which to update the cache.
        let Some(device_status) = device_status else {
            return;
        };

        let normalized = normalize_device_status(&device_status);
        let device = self.active_host_device.borrow().clone();
        let Some(device) = device else {
            return;
        };

        // setup is no longer required for an active connection attempt.
        let entry = HostScanCacheEntryBuilder::new()
            .set_tether_network_guid(
                &self
                    .device_id_tether_network_guid_map
                    .get_tether_network_guid_for_device_id(&device.get_device_id()),
            )
            .set_device_name(device.name())
            .set_carrier(&normalized.carrier)
            .set_battery_percentage(normalized.battery_percentage)
            .set_signal_strength(normalized.signal_strength)
            .set_setup_required(false)
            .build();
        self.host_scan_cache.set_host_scan_result(&entry);
    }

    /// `SendKeepAliveTickle()`: starts an operation for the active host.
    fn send_keep_alive_tickle(&self) {
        let device = self.active_host_device.borrow().clone();
        debug_assert!(device.is_some());
        let Some(device) = device else {
            return;
        };

        let operation = self.operation_factory.create(device);
        operation.add_observer(&self.operation_observer);
        // The old operation, if one is still running, is dropped after the
        // borrow ends, since dropping an operation can run code.
        let previous = self.keep_alive_operation.replace(Some(operation.clone()));
        drop(previous);
        operation.initialize();
    }
}

impl Drop for KeepAliveScheduler {
    /// Stops observing the active host, as the C++ `ScopedObservation` does.
    fn drop(&mut self) {
        self.active_host.remove_observer(&self.active_host_observer);
    }
}

/// Passes the changes of the active host to the scheduler, if it still exists.
struct ActiveHostAdapter(Weak<KeepAliveScheduler>);

impl ActiveHostObserver for ActiveHostAdapter {
    fn on_active_host_changed(&self, active_host_change_info: &ActiveHostChangeInfo) {
        if let Some(scheduler) = self.0.upgrade() {
            scheduler.on_active_host_changed(active_host_change_info);
        }
    }
}

/// Passes the result of an operation to the scheduler, if it still exists.
struct OperationAdapter(Weak<KeepAliveScheduler>);

impl KeepAliveObserver for OperationAdapter {
    fn on_operation_finished(&self, device_status: Option<DeviceStatus>) {
        if let Some(scheduler) = self.0.upgrade() {
            scheduler.on_operation_finished(device_status);
        }
    }
}

#[cfg(test)]
mod tests;
