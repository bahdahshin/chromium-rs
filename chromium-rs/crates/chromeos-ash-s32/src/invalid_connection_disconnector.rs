// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/invalid_connection_disconnector.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::pa_log;
use chromeos_ash_s16::connection_manager::{ConnectionManager, ConnectionManagerObserver, Status};
use chromeos_ash_s8::phonehub::mutable_phone_model::MutablePhoneModel;
use chromeos_ash_s8::phonehub::phone_model::PhoneModel;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kEmptyPhoneStatusModelGracePeriodTimeDelta`.
const EMPTY_PHONE_STATUS_MODEL_GRACE_PERIOD: TimeDelta = TimeDelta::from_secs(45);

/// The timer that the disconnector uses: `base::OneShotTimer`.
pub trait OneShotTimer {
    /// `Start(from_here, delay, task)`. A running timer is restarted.
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// `Stop()`. Does nothing when the timer is not running.
    fn stop(&mut self);

    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

/// `base::OneShotTimer` on a task queue: `start` posts a delayed task and keeps
/// its id, `stop` cancels it, and a task that has run no longer counts as
/// running.
pub struct TaskQueueOneShotTimer {
    queue: TaskQueue,
    pending: Option<TaskId>,
}

impl TaskQueueOneShotTimer {
    /// A timer that posts its tasks to `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            pending: None,
        }
    }
}

impl OneShotTimer for TaskQueueOneShotTimer {
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.stop();
        self.pending = Some(self.queue.post_delayed(delay, task));
    }

    fn stop(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
    }

    fn is_running(&self) -> bool {
        self.pending.is_some_and(|id| self.queue.is_pending(id))
    }
}

/// The part of the phone model that the disconnector reads.
pub trait PhoneModelSource {
    /// Whether the phone status model exists: `phone_status_model().has_value()`.
    fn has_phone_status_model(&self) -> bool;
}

impl PhoneModelSource for PhoneModel {
    fn has_phone_status_model(&self) -> bool {
        self.phone_status_model().is_some()
    }
}

impl PhoneModelSource for MutablePhoneModel {
    fn has_phone_status_model(&self) -> bool {
        self.phone_status_model().is_some()
    }
}

/// The state that the observer and the timer task use.
struct Inner {
    connection_manager: Rc<dyn ConnectionManager>,
    phone_model: Rc<dyn PhoneModelSource>,
    timer: RefCell<Box<dyn OneShotTimer>>,
}

impl Inner {
    /// `OnConnectionStatusChanged`: restarts the grace period when the phone is
    /// connected and has no phone status model.
    fn on_connection_status_changed(self: &Rc<Self>) {
        self.timer.borrow_mut().stop();
        if self.is_phone_connected() && !self.does_phone_status_model_exist() {
            let weak = Rc::downgrade(self);
            self.timer.borrow_mut().start(
                EMPTY_PHONE_STATUS_MODEL_GRACE_PERIOD,
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_timer_fired();
                    }
                }),
            );
        }
    }

    /// `OnTimerFired`: disconnects when the phone is still connected and still
    /// has no phone status model.
    fn on_timer_fired(&self) {
        if !self.is_phone_connected() || self.does_phone_status_model_exist() {
            return;
        }
        pa_log!(
            Info,
            "Grace period ended for an empty PhoneStatusModel while in the connected state; disconnecting from phone"
        );
        self.connection_manager.disconnect();
    }

    /// `IsPhoneConnected`.
    fn is_phone_connected(&self) -> bool {
        self.connection_manager.get_status() == Status::Connected
    }

    /// `DoesPhoneStatusModelExist`.
    fn does_phone_status_model_exist(&self) -> bool {
        self.phone_model.has_phone_status_model()
    }
}

/// The observer that the connection manager holds. It is held weakly by the
/// manager, and it refers to the disconnector only by a `Weak`.
struct StatusObserver {
    inner: Weak<Inner>,
}

impl ConnectionManagerObserver for StatusObserver {
    fn on_connection_status_changed(&self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.on_connection_status_changed();
        }
    }
}

/// `ash::phonehub::InvalidConnectionDisconnector`: disconnects from a phone
/// that is connected but has an empty phone status model for longer than the
/// grace period.
pub struct InvalidConnectionDisconnector {
    inner: Rc<Inner>,
    /// The observer registered with the connection manager.
    observer: Rc<dyn ConnectionManagerObserver>,
}

impl InvalidConnectionDisconnector {
    /// The constructor of C++. The grace period runs on `queue`, which stands
    /// for the current sequence of the C++ `base::OneShotTimer`.
    pub fn new(
        connection_manager: Rc<dyn ConnectionManager>,
        phone_model: Rc<dyn PhoneModelSource>,
        queue: TaskQueue,
    ) -> Self {
        Self::with_timer(
            connection_manager,
            phone_model,
            Box::new(TaskQueueOneShotTimer::new(queue)),
        )
    }

    /// The constructor that takes the grace-period timer, as the C++ test
    /// constructor does.
    pub fn with_timer(
        connection_manager: Rc<dyn ConnectionManager>,
        phone_model: Rc<dyn PhoneModelSource>,
        timer: Box<dyn OneShotTimer>,
    ) -> Self {
        let inner = Rc::new(Inner {
            connection_manager: connection_manager.clone(),
            phone_model,
            timer: RefCell::new(timer),
        });
        let observer: Rc<dyn ConnectionManagerObserver> = Rc::new(StatusObserver {
            inner: Rc::downgrade(&inner),
        });
        // `connection_manager_observation_.Observe(connection_manager)`.
        connection_manager.add_observer(&observer);
        Self { inner, observer }
    }

    /// Whether the grace-period timer is running. Used by the tests.
    #[cfg(test)]
    fn is_timer_running(&self) -> bool {
        self.inner.timer.borrow().is_running()
    }
}

impl Drop for InvalidConnectionDisconnector {
    /// The C++ `ScopedObservation` stops observing the manager on destruction.
    fn drop(&mut self) {
        self.inner
            .connection_manager
            .remove_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use chromeos_ash_s8::phonehub::mutable_phone_model::MutablePhoneModel;
    use chromeos_ash_s8::phonehub::phone_status_model::{
        BatterySaverState, ChargingState, MobileStatus, PhoneStatusModel,
    };
    use chromeos_ash_s16::connection_manager::{
        ConnectionManager, ConnectionManagerBase, ConnectionManagerObserver, Status,
    };
    use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
        FileTransferUpdate, PayloadFiles,
    };
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;

    use super::{InvalidConnectionDisconnector, OneShotTimer, TaskQueueOneShotTimer};

    #[test]
    fn task_queue_timer_runs_its_task_once_after_the_delay() {
        let queue = TaskQueue::default();
        let fired = Rc::new(Cell::new(0u32));
        let mut timer = TaskQueueOneShotTimer::new(queue.clone());
        let counter = fired.clone();
        timer.start(
            TimeDelta::from_secs(45),
            Box::new(move || counter.set(counter.get() + 1)),
        );
        assert!(timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs(44));
        assert_eq!(fired.get(), 0);
        assert!(timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(fired.get(), 1);
        assert!(!timer.is_running());
    }

    #[test]
    fn task_queue_timer_stop_cancels_the_task_and_restart_replaces_it() {
        let queue = TaskQueue::default();
        let fired = Rc::new(Cell::new(0u32));
        let mut timer = TaskQueueOneShotTimer::new(queue.clone());
        let first = fired.clone();
        timer.start(
            TimeDelta::from_secs(10),
            Box::new(move || first.set(first.get() + 10)),
        );
        let second = fired.clone();
        timer.start(
            TimeDelta::from_secs(20),
            Box::new(move || second.set(second.get() + 1)),
        );
        queue.fast_forward_by(TimeDelta::from_secs(30));
        assert_eq!(fired.get(), 1);

        let third = fired.clone();
        timer.start(
            TimeDelta::from_secs(5),
            Box::new(move || third.set(third.get() + 100)),
        );
        timer.stop();
        assert!(!timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(fired.get(), 1);
    }

    /// A connection manager that records disconnects and notifies its
    /// observers when the test changes the status.
    #[derive(Default)]
    struct FakeConnectionManager {
        base: ConnectionManagerBase,
        status: Cell<Option<Status>>,
        disconnect_count: Cell<u32>,
        observers: RefCell<Vec<Weak<dyn ConnectionManagerObserver>>>,
    }

    impl FakeConnectionManager {
        fn set_status(&self, status: Status) {
            self.status.set(Some(status));
            let observers: Vec<_> = self.observers.borrow().clone();
            for observer in observers.iter().filter_map(Weak::upgrade) {
                observer.on_connection_status_changed();
            }
        }

        fn observer_count(&self) -> usize {
            self.observers
                .borrow()
                .iter()
                .filter(|o| o.strong_count() > 0)
                .count()
        }
    }

    impl ConnectionManager for FakeConnectionManager {
        fn base(&self) -> &ConnectionManagerBase {
            &self.base
        }

        fn get_status(&self) -> Status {
            self.status.get().unwrap_or(Status::Disconnected)
        }

        fn attempt_nearby_connection(&self) -> bool {
            true
        }

        fn disconnect(&self) {
            self.disconnect_count.set(self.disconnect_count.get() + 1);
        }

        fn send_message(&self, _payload: &[u8]) {}

        fn register_payload_file(
            &self,
            _payload_id: i64,
            _payload_files: PayloadFiles,
            _file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
            registration_result_callback: Box<dyn FnOnce(bool)>,
        ) {
            registration_result_callback(false);
        }

        fn get_host_last_seen_timestamp(
            &self,
            callback: Box<dyn FnOnce(Option<chromium_base::time::Time>)>,
        ) {
            callback(None);
        }

        fn add_observer(&self, observer: &Rc<dyn ConnectionManagerObserver>) {
            self.observers.borrow_mut().push(Rc::downgrade(observer));
        }

        fn remove_observer(&self, observer: &Rc<dyn ConnectionManagerObserver>) {
            self.observers
                .borrow_mut()
                .retain(|o| o.upgrade().is_some_and(|o| !Rc::ptr_eq(&o, observer)));
        }
    }

    /// The timer state, shared between the test and the disconnector.
    #[derive(Default)]
    struct TimerState {
        running: bool,
        delay: Option<TimeDelta>,
        task: Option<Box<dyn FnOnce()>>,
    }

    struct FakeTimer(Rc<RefCell<TimerState>>);

    impl OneShotTimer for FakeTimer {
        fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
            let mut state = self.0.borrow_mut();
            state.running = true;
            state.delay = Some(delay);
            state.task = Some(task);
        }

        fn stop(&mut self) {
            let mut state = self.0.borrow_mut();
            state.running = false;
            state.task = None;
        }

        fn is_running(&self) -> bool {
            self.0.borrow().running
        }
    }

    /// Runs the timer task when the timer is running, as the timer would.
    fn fire_timer(timer: &Rc<RefCell<TimerState>>) {
        let task = {
            let mut state = timer.borrow_mut();
            if !state.running {
                return;
            }
            state.running = false;
            state.task.take()
        };
        if let Some(task) = task {
            task();
        }
    }

    fn model_with_status() -> PhoneStatusModel {
        PhoneStatusModel::new(
            MobileStatus::SimWithReception,
            None,
            ChargingState::NotCharging,
            BatterySaverState::Off,
            50,
        )
    }

    struct Fixture {
        connection_manager: Rc<FakeConnectionManager>,
        phone_model: Rc<MutablePhoneModel>,
        timer: Rc<RefCell<TimerState>>,
        disconnector: InvalidConnectionDisconnector,
    }

    fn fixture() -> Fixture {
        let connection_manager = Rc::new(FakeConnectionManager::default());
        let phone_model = Rc::new(MutablePhoneModel::new());
        let timer = Rc::new(RefCell::new(TimerState::default()));
        let disconnector = InvalidConnectionDisconnector::with_timer(
            connection_manager.clone(),
            phone_model.clone(),
            Box::new(FakeTimer(timer.clone())),
        );
        Fixture {
            connection_manager,
            phone_model,
            timer,
            disconnector,
        }
    }

    #[test]
    fn does_not_start_timer_when_not_connected() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connecting);
        assert!(!f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Disconnected);
        assert!(!f.disconnector.is_timer_running());
    }

    #[test]
    fn does_not_start_timer_when_phone_status_model_exists() {
        let f = fixture();
        f.phone_model
            .set_phone_status_model(Some(model_with_status()));
        f.connection_manager.set_status(Status::Connected);
        assert!(!f.disconnector.is_timer_running());
    }

    #[test]
    fn starts_grace_period_timer_when_connected_without_model() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        assert!(f.disconnector.is_timer_running());
        assert_eq!(f.timer.borrow().delay, Some(TimeDelta::from_secs(45)));
    }

    #[test]
    fn disconnects_when_grace_period_passes_without_model() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        fire_timer(&f.timer);
        assert_eq!(f.connection_manager.disconnect_count.get(), 1);
    }

    #[test]
    fn does_not_disconnect_when_model_arrives_during_grace_period() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        f.phone_model
            .set_phone_status_model(Some(model_with_status()));
        fire_timer(&f.timer);
        assert_eq!(f.connection_manager.disconnect_count.get(), 0);
    }

    #[test]
    fn stops_timer_when_connection_drops() {
        let f = fixture();
        f.connection_manager.set_status(Status::Connected);
        assert!(f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Disconnected);
        assert!(!f.disconnector.is_timer_running());
        fire_timer(&f.timer);
        assert_eq!(f.connection_manager.disconnect_count.get(), 0);
    }

    #[test]
    fn removes_observer_on_destruction() {
        let f = fixture();
        assert_eq!(f.connection_manager.observer_count(), 1);
        let Fixture {
            connection_manager,
            disconnector,
            ..
        } = f;
        drop(disconnector);
        assert_eq!(connection_manager.observer_count(), 0);
    }

    /// `DisconnectFlows`, with the same steps and expectations.
    #[test]
    fn disconnect_flows() {
        let f = fixture();

        // A disconnection should occur when the phone becomes connected and the
        // phone status model is empty after the grace period.
        f.phone_model.set_phone_status_model(None);
        assert!(!f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Connected);
        assert!(f.disconnector.is_timer_running());
        fire_timer(&f.timer);
        assert_eq!(f.connection_manager.disconnect_count.get(), 1);

        // No disconnection should occur when the phone becomes connected and the
        // phone status model is non-empty before the grace period.
        assert!(!f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Connected);
        assert!(f.disconnector.is_timer_running());
        f.phone_model
            .set_phone_status_model(Some(model_with_status()));
        fire_timer(&f.timer);
        assert_eq!(f.connection_manager.disconnect_count.get(), 1);

        // A change in connection status while the timer is running stops it.
        f.phone_model.set_phone_status_model(None);
        f.connection_manager.set_status(Status::Disconnected);
        assert!(!f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Connected);
        assert!(f.disconnector.is_timer_running());
        f.connection_manager.set_status(Status::Disconnected);
        assert!(!f.disconnector.is_timer_running());
    }
}
