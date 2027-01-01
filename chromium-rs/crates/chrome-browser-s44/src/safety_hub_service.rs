// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/safety_hub/safety_hub_service.{h,cc}`.
//!
//! The C++ class is a base class whose derived classes override the virtual
//! functions. Here those overrides are the trait [`SafetyHubServiceImpl`], which
//! the caller supplies to [`SafetyHubService::new`].
//!
//! The background task runs on a new thread, as `ThreadPool::PostTaskAndReply`
//! does in the C++. Its reply runs on the thread of the task queue, through a
//! [`RemotePoster`]. The reply finds the service through a thread-local table
//! of weak handles, since the results and observers are not `Send`. A reply for
//! a service that has been dropped is discarded.
//!
//! The C++ `CHECK_CURRENTLY_ON(BrowserThread::UI)` calls are not ported: the
//! service is used from the thread of its task queue.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chrome_browser_s39::safety_hub_result::SafetyHubResult;
use chromium_base::observers::ObserverList;
use chromium_base::task::{RemotePoster, TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `SafetyHubService::Observer`.
pub trait Observer {
    /// Called when the result from the update of the service is available.
    fn on_result_available(&self, result: &dyn SafetyHubResult);
}

/// The background task: `base::OnceCallback<std::unique_ptr<SafetyHubResult>()>`.
/// Its result crosses to the UI thread, so it is `Send`.
pub type BackgroundTask = Box<dyn FnOnce() -> Box<dyn SafetyHubResult + Send> + Send>;

/// The functions that a derived class of `SafetyHubService` overrides.
pub trait SafetyHubServiceImpl {
    /// The value returned by this function determines the interval of how often
    /// the update is run.
    fn get_repeated_update_interval(&self) -> TimeDelta;

    /// The computation-heavy part of the update. It runs on a background thread
    /// and must not use the service. Its result goes to
    /// [`SafetyHubServiceImpl::update_on_ui_thread`].
    fn get_background_task(&self) -> BackgroundTask;

    /// The part of the update that runs on the UI thread. Its result is the
    /// final result that is sent to the observers.
    fn update_on_ui_thread(
        &self,
        result: Box<dyn SafetyHubResult + Send>,
    ) -> Box<dyn SafetyHubResult>;

    /// The result that is available in memory from the start of the service.
    fn initialize_latest_result_impl(&self) -> Box<dyn SafetyHubResult>;
}

thread_local! {
    /// The services of this thread, by id. A reply finds its service here.
    static SERVICES: RefCell<HashMap<u64, Weak<Ui>>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

/// The state of one service. It lives on the thread of its task queue.
struct Ui {
    id: u64,
    queue: TaskQueue,
    poster: RemotePoster,
    implementation: Rc<dyn SafetyHubServiceImpl>,
    /// The pending task of the repeating timer, if it runs.
    update_timer: RefCell<Option<TaskId>>,
    observers: ObserverList<dyn Observer>,
    /// How many requested updates are still pending.
    pending_updates: Cell<i32>,
    /// The latest available result. It is shared so that observers can be
    /// called without a borrow of `latest_result` held.
    latest_result: RefCell<Option<Rc<dyn SafetyHubResult>>>,
}

impl Drop for Ui {
    fn drop(&mut self) {
        // The update timer is stopped with the service, as in the C++ destructor.
        if let Some(task) = self.update_timer.get_mut().take() {
            self.queue.cancel(task);
        }
        let id = self.id;
        SERVICES.with(|services| services.borrow_mut().remove(&id));
    }
}

/// `SafetyHubService`: runs the Safety Hub update in the background and
/// notifies the observers of its result.
pub struct SafetyHubService(Rc<Ui>);

impl SafetyHubService {
    /// The constructor. The service starts without a latest result: call
    /// [`SafetyHubService::initialize_latest_result`] from the constructor of
    /// the derived class, as the C++ does.
    pub fn new(implementation: Rc<dyn SafetyHubServiceImpl>, queue: TaskQueue) -> Self {
        let id = NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        let poster = queue.remote_poster();
        let ui = Rc::new_cyclic(|weak: &Weak<Ui>| {
            SERVICES.with(|services| services.borrow_mut().insert(id, weak.clone()));
            Ui {
                id,
                queue,
                poster,
                implementation,
                update_timer: RefCell::new(None),
                observers: ObserverList::default(),
                pending_updates: Cell::new(0),
                latest_result: RefCell::new(None),
            }
        });
        Self(ui)
    }

    /// Makes an asynchronous call to the background task, which will be followed
    /// by the UI task. A call while an update is pending does not start another
    /// one: the pending count is raised, and the update runs again after the
    /// pending one.
    pub fn update_async(&self) {
        update_async(&self.0);
    }

    /// Adds an observer to be notified when a new result is available. The
    /// service holds the observer weakly.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.0.observers.add(observer);
    }

    /// Removes an observer from the observer list.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.0.observers.remove(observer);
    }

    /// Indicates whether the update process is currently running.
    pub fn is_update_running(&self) -> bool {
        self.0.pending_updates.get() > 0
    }

    /// Returns a copy of the latest result that is available in memory.
    pub fn get_cached_result(&self) -> Option<Box<dyn SafetyHubResult>> {
        self.0
            .latest_result
            .borrow()
            .as_ref()
            .map(|result| result.clone_result())
    }

    /// Triggers the repeated update task that updates the state of the Safety
    /// Hub service. The first update starts now.
    pub fn start_repeated_updates(&self) {
        self.update_async();
        let interval = self.0.implementation.get_repeated_update_interval();
        self.stop_timer();
        let task = arm_timer(&self.0.queue, Rc::downgrade(&self.0), interval);
        *self.0.update_timer.borrow_mut() = Some(task);
    }

    /// Stops the repeating timer to stop recurring tasks.
    pub fn stop_timer(&self) {
        let task = self.0.update_timer.borrow_mut().take();
        if let Some(task) = task {
            self.0.queue.cancel(task);
        }
    }

    /// Checks if the repeating timer is running.
    pub fn is_timer_running_for_testing(&self) -> bool {
        self.0.update_timer.borrow().is_some()
    }

    /// Initializes the latest result such that it is available in memory. It
    /// needs to be called on creation of the service.
    pub fn initialize_latest_result(&self) {
        let result = self.0.implementation.initialize_latest_result_impl();
        *self.0.latest_result.borrow_mut() = Some(Rc::from(result));
    }

    /// Updates the latest result to the provided value.
    pub fn set_latest_result(&self, result: Box<dyn SafetyHubResult>) {
        *self.0.latest_result.borrow_mut() = Some(Rc::from(result));
    }

    /// `GetAsWeakRef()`: a weak handle to the service.
    pub fn get_as_weak_ref(&self) -> SafetyHubServiceWeak {
        SafetyHubServiceWeak(Rc::downgrade(&self.0))
    }
}

/// `base::WeakPtr<SafetyHubService>`: the service, if it still exists.
#[derive(Clone)]
pub struct SafetyHubServiceWeak(Weak<Ui>);

impl SafetyHubServiceWeak {
    /// The service, or `None` if it was dropped.
    pub fn upgrade(&self) -> Option<SafetyHubService> {
        self.0.upgrade().map(SafetyHubService)
    }
}

impl KeyedService for SafetyHubService {
    fn shutdown(&mut self) {
        self.stop_timer();
    }
}

fn update_async(ui: &Rc<Ui>) {
    let previous = ui.pending_updates.get();
    ui.pending_updates.set(previous + 1);
    if previous != 0 {
        return;
    }
    update_async_internal(ui);
}

/// `UpdateAsyncInternal`: posts the background task on a background thread.
fn update_async_internal(ui: &Ui) {
    let background = ui.implementation.get_background_task();
    let poster = ui.poster.clone();
    let id = ui.id;
    std::thread::spawn(move || {
        let result = background();
        poster.post(move || deliver_update(id, result));
    });
}

/// Runs on the thread of the task queue, with the result of the background task.
fn deliver_update(id: u64, result: Box<dyn SafetyHubResult + Send>) {
    let ui = SERVICES.with(|services| services.borrow().get(&id).and_then(Weak::upgrade));
    if let Some(ui) = ui {
        on_update_finished(&ui, result);
    }
}

/// `OnUpdateFinished`: runs the UI task, notifies the observers, and starts the
/// next update if more were requested meanwhile.
fn on_update_finished(ui: &Rc<Ui>, result: Box<dyn SafetyHubResult + Send>) {
    let latest: Rc<dyn SafetyHubResult> = Rc::from(ui.implementation.update_on_ui_thread(result));
    *ui.latest_result.borrow_mut() = Some(Rc::clone(&latest));
    notify_observers(ui, &*latest);
    let remaining = ui.pending_updates.get() - 1;
    ui.pending_updates.set(remaining);
    if remaining != 0 {
        update_async_internal(ui);
    }
}

fn notify_observers(ui: &Ui, result: &dyn SafetyHubResult) {
    ui.observers
        .notify(|observer| observer.on_result_available(result));
}

/// Posts one firing of the repeating timer. A firing posts the next one before
/// it runs the update, as `base::RepeatingTimer` does.
fn arm_timer(queue: &TaskQueue, weak: Weak<Ui>, delay: TimeDelta) -> TaskId {
    queue.post_delayed(delay, move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let next = arm_timer(&ui.queue, weak.clone(), delay);
        *ui.update_timer.borrow_mut() = Some(next);
        update_async(&ui);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s39::safety_hub_result::SafetyHubResultBase;
    use chromium_base::time::Time;
    use chromium_base::value::Dict;
    use std::time::Duration;

    const UPDATE_INTERVAL_FOR_TEST_DAYS: i64 = 7;

    /// `MockSafetyHubResult`. The trait has no downcast, so `val` is read back
    /// through `get_notification_command_id`, which this mock sets to `val`.
    #[derive(Clone, Debug)]
    struct MockSafetyHubResult {
        base: SafetyHubResultBase,
        val: i32,
    }

    impl MockSafetyHubResult {
        fn new(val: i32) -> Self {
            Self {
                base: SafetyHubResultBase::new(
                    Time::UNIX_EPOCH + TimeDelta::from_secs(1_700_000_000),
                ),
                val,
            }
        }

        fn increase_val(&mut self) {
            self.val += 1;
        }
    }

    impl SafetyHubResult for MockSafetyHubResult {
        fn base(&self) -> &SafetyHubResultBase {
            &self.base
        }

        fn to_dict_value(&self) -> Dict {
            self.base.base_to_dict_value()
        }

        fn is_trigger_for_menu_notification(&self) -> bool {
            true
        }

        fn warrants_new_menu_notification(&self, _previous_result_dict: &Dict) -> bool {
            true
        }

        fn get_notification_string(&self) -> Vec<u16> {
            Vec::new()
        }

        fn get_notification_command_id(&self) -> i32 {
            self.val
        }

        fn clone_result(&self) -> Box<dyn SafetyHubResult> {
            Box::new(self.clone())
        }
    }

    /// `MockSafetyHubService`'s overrides. Counts are `Cell`s because the
    /// overrides take `&self`.
    #[derive(Default)]
    struct MockImpl {
        num_updates_background: Cell<i32>,
        num_updates_ui: Cell<i32>,
    }

    impl SafetyHubServiceImpl for MockImpl {
        fn get_repeated_update_interval(&self) -> TimeDelta {
            TimeDelta::from_days(UPDATE_INTERVAL_FOR_TEST_DAYS)
        }

        fn get_background_task(&self) -> BackgroundTask {
            Box::new(|| -> Box<dyn SafetyHubResult + Send> {
                let mut background_result = MockSafetyHubResult::new(0);
                background_result.increase_val();
                Box::new(background_result)
            })
        }

        fn update_on_ui_thread(
            &self,
            result: Box<dyn SafetyHubResult + Send>,
        ) -> Box<dyn SafetyHubResult> {
            // `static_cast<MockSafetyHubResult*>(result.get())->GetVal()`, read
            // back through the command id (see `MockSafetyHubResult`).
            let value = result.get_notification_command_id();
            self.num_updates_background
                .set(self.num_updates_background.get() + value);
            self.num_updates_ui.set(self.num_updates_ui.get() + 1);
            Box::new(MockSafetyHubResult::new(0))
        }

        fn initialize_latest_result_impl(&self) -> Box<dyn SafetyHubResult> {
            Box::new(MockSafetyHubResult::new(42))
        }
    }

    /// `MockObserver`. The C++ quits a `RunLoop` from a callback; here the
    /// test waits until the number of calls has grown.
    #[derive(Default)]
    struct MockObserver {
        num_calls: Cell<usize>,
    }

    impl Observer for MockObserver {
        fn on_result_available(&self, _result: &dyn SafetyHubResult) {
            self.num_calls.set(self.num_calls.get() + 1);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        implementation: Rc<MockImpl>,
        service: SafetyHubService,
    }

    impl Fixture {
        /// `MockSafetyHubService()` with `InitializeLatestResult()`, and
        /// `SetUp()`.
        fn new() -> Self {
            let queue = TaskQueue::default();
            let implementation = Rc::new(MockImpl::default());
            let service = SafetyHubService::new(implementation.clone(), queue.clone());
            service.initialize_latest_result();
            Self {
                queue,
                implementation,
                service,
            }
        }

        /// `FastForwardBy` of the task environment.
        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        /// Runs the task queue until `observer` was called `calls` times. The
        /// reply of a background update arrives on the queue from another thread.
        fn wait_for_calls(&self, observer: &MockObserver, calls: usize) {
            for _ in 0..600 {
                if observer.num_calls.get() >= calls {
                    return;
                }
                self.queue.run_until_remote_task(Duration::from_millis(100));
            }
            panic!(
                "the observer was called {} times, not {calls}",
                observer.num_calls.get()
            );
        }
    }

    #[test]
    fn manage_observers() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        let mock = Rc::new(MockObserver::default());
        let observer: Rc<dyn Observer> = mock.clone();
        // The list of observers should initially be empty.
        assert!(!service.0.observers.has(&observer));
        service.add_observer(&observer);
        // After adding the observer, the observer should be registered in the list
        // of observers, but should not be called yet.
        assert!(service.0.observers.has(&observer));
        assert_eq!(mock.num_calls.get(), 0);
        let result = MockSafetyHubResult::new(0);
        // Notify all observers.
        notify_observers(&service.0, &result);
        // Ensure that the observer was called just once.
        assert_eq!(mock.num_calls.get(), 1);
        notify_observers(&service.0, &result);
        // Ensure that the observer was called again.
        assert_eq!(mock.num_calls.get(), 2);
        service.remove_observer(&observer);
        // The observer should be removed from the list of observers, and not get
        // called again when observers are notified.
        assert!(!service.0.observers.has(&observer));
        notify_observers(&service.0, &result);
        assert_eq!(mock.num_calls.get(), 2);
    }

    #[test]
    fn update_on_background_thread() {
        let fixture = Fixture::new();
        let service = &fixture.service;
        assert_eq!(fixture.implementation.num_updates_ui.get(), 0);
        assert_eq!(fixture.implementation.num_updates_background.get(), 0);
        // As long as StartRepeatedUpdates() has not been called, no updates should
        // be made.
        fixture.fast_forward_by(TimeDelta::from_days(UPDATE_INTERVAL_FOR_TEST_DAYS));
        assert_eq!(fixture.implementation.num_updates_ui.get(), 0);
        assert_eq!(fixture.implementation.num_updates_background.get(), 0);
        // The update will be run asynchronously as soon as StartRepeatedUpdates() is
        // called.
        let observer = Rc::new(MockObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();
        service.add_observer(&observer_dyn);
        service.start_repeated_updates();
        fixture.wait_for_calls(&observer, 1);
        assert_eq!(fixture.implementation.num_updates_ui.get(), 1);
        assert_eq!(fixture.implementation.num_updates_background.get(), 1);
        // Move forward a full update interval, which will trigger another update.
        fixture.fast_forward_by(TimeDelta::from_days(UPDATE_INTERVAL_FOR_TEST_DAYS));
        fixture.wait_for_calls(&observer, 2);
        assert_eq!(fixture.implementation.num_updates_ui.get(), 2);
        assert_eq!(fixture.implementation.num_updates_background.get(), 2);
    }

    #[test]
    fn get_cached_result() {
        let fixture = Fixture::new();
        // The mock service initializes the latest result on construction, so its
        // value should be those that we'd expect.
        let result = fixture.service.get_cached_result();
        assert!(result.is_some());
        let result = result.expect("a cached result");
        assert_eq!(result.get_notification_command_id(), 42);
    }

    #[test]
    fn repeated_updates_start_and_stop_the_timer() {
        let fixture = Fixture::new();
        assert!(!fixture.service.is_timer_running_for_testing());
        fixture.service.start_repeated_updates();
        assert!(fixture.service.is_timer_running_for_testing());
        fixture.service.stop_timer();
        assert!(!fixture.service.is_timer_running_for_testing());
    }

    #[test]
    fn set_latest_result_replaces_the_cached_value() {
        let fixture = Fixture::new();
        // `SetLatestResult` replaces the value that `InitializeLatestResult` set.
        fixture
            .service
            .set_latest_result(Box::new(MockSafetyHubResult::new(7)));
        let result = fixture
            .service
            .get_cached_result()
            .expect("a cached result");
        assert_eq!(result.get_notification_command_id(), 7);
    }
}
