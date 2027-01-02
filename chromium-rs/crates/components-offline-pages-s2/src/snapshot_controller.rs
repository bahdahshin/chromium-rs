// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/snapshot_controller.h` and `.cc`.
//!
//! The C++ class is owned by its client and posts delayed tasks that hold a
//! `WeakPtr` to it. Here the controller lives in an `Rc` that
//! [`SnapshotController::new`] returns, and the posted tasks hold a `Weak`.
//! [`SnapshotController::reset`] cancels the tasks of the session, which is what
//! `InvalidateWeakPtrs()` does in C++.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use components_offline_pages_s1::offline_page_feature::should_use_testing_snapshot_delay;

const DEFAULT_DELAY_AFTER_DOCUMENT_AVAILABLE_MS: i64 = 7000;

const DELAY_AFTER_DOCUMENT_ON_LOAD_COMPLETED_MS_FOREGROUND: i64 = 1000;

const DELAY_FOR_TESTS: i64 = 0;

/// `SnapshotController::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Listening to input, will start snapshot when needed.
    Ready,
    /// Snapshot is in progress, don't start another.
    SnapshotPending,
    /// Terminal state, no snapshots until reset.
    Stopped,
}

/// `SnapshotController::PageQuality`. The order is the order of the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PageQuality {
    /// Not loaded enough to reach a minimum level of quality. Snapshots taken at
    /// this point are expected to be useless.
    Poor = 0,
    /// A minimal level of quality has been attained but the page is still
    /// loading so its quality is continuously increasing.
    FairAndImproving,
    /// The page is loaded enough and has attained its peak expected quality.
    High,
}

/// `SnapshotController::Client`. The client owns the controller.
pub trait Client {
    /// Invoked at a good moment to start a snapshot. May be invoked multiple
    /// times, but not in overlapping manner: waits until
    /// `pending_snapshot_completed` before the next `start_snapshot`.
    fn start_snapshot(&self);
}

/// Decides when the client should take a snapshot of a page that is loading.
pub struct SnapshotController {
    task_runner: TaskQueue,
    /// The client owns the controller, so this does not keep it alive.
    client: Weak<dyn Client>,
    state: Cell<State>,
    delay_after_document_available_ms: i64,
    delay_after_document_on_load_completed_ms: i64,
    /// The expected quality of a snapshot taken at the moment this value is
    /// queried.
    current_page_quality: Cell<PageQuality>,
    /// The delayed tasks of the current session. `reset` cancels them.
    pending_tasks: RefCell<Vec<TaskId>>,
    this: Weak<SnapshotController>,
}

impl SnapshotController {
    /// `SnapshotController(task_runner, client)`. The C++ constructor reads the
    /// process command line; here it is passed in as `command_line`.
    pub fn new(
        task_runner: TaskQueue,
        client: Weak<dyn Client>,
        command_line: &CommandLine,
    ) -> Rc<Self> {
        let (available, on_load) = if should_use_testing_snapshot_delay(command_line) {
            (DELAY_FOR_TESTS, DELAY_FOR_TESTS)
        } else {
            (
                DEFAULT_DELAY_AFTER_DOCUMENT_AVAILABLE_MS,
                DELAY_AFTER_DOCUMENT_ON_LOAD_COMPLETED_MS_FOREGROUND,
            )
        };
        Rc::new_cyclic(|this| Self {
            task_runner,
            client,
            state: Cell::new(State::Ready),
            delay_after_document_available_ms: available,
            delay_after_document_on_load_completed_ms: on_load,
            current_page_quality: Cell::new(PageQuality::Poor),
            pending_tasks: RefCell::new(Vec::new()),
            this: this.clone(),
        })
    }

    /// Resets the 'session', returning controller to initial state.
    pub fn reset(&self) {
        // Cancel potentially delayed tasks that relate to the previous 'session'.
        let tasks = std::mem::take(&mut *self.pending_tasks.borrow_mut());
        for id in tasks {
            self.task_runner.cancel(id);
        }
        self.state.set(State::Ready);
        self.current_page_quality.set(PageQuality::Poor);
    }

    /// Stops current session, no more `Client::start_snapshot` calls will be
    /// invoked from the controller until current session is reset.
    pub fn stop(&self) {
        self.state.set(State::Stopped);
    }

    /// The client reports that the previously started snapshot is now completed,
    /// so the next one can be started.
    pub fn pending_snapshot_completed(&self) {
        // Unless the controller is "stopped", enable the subsequent snapshots.
        // Stopped state prevents any further snapshots from being started.
        if self.state.get() == State::Stopped {
            return;
        }
        self.state.set(State::Ready);
    }

    /// Invoked from `WebContentObserver::PrimaryMainDocumentElementAvailable`.
    pub fn primary_main_document_element_available(&self) {
        if self.state.get() == State::Stopped {
            // No delayed task is needed: the controller restarts only when reset()
            // is called, which also cancels the queued delayed tasks.
            return;
        }
        debug_assert_eq!(PageQuality::Poor, self.current_page_quality.get());
        // Post a delayed task to snapshot.
        self.post_delayed(self.delay_after_document_available_ms, |controller| {
            controller.maybe_start_snapshot(PageQuality::FairAndImproving)
        });
    }

    /// Invoked from `WebContentObserver::DocumentOnLoadCompletedInPrimaryMainFrame`.
    pub fn document_on_load_completed_in_primary_main_frame(&self) {
        if self.state.get() == State::Stopped {
            // No delayed task is needed: see
            // `primary_main_document_element_available`.
            return;
        }
        // Post a delayed task to snapshot and then stop this controller.
        self.post_delayed(
            self.delay_after_document_on_load_completed_ms,
            |controller| controller.maybe_start_snapshot_then_stop(),
        );
    }

    /// The expected quality of a snapshot taken now.
    pub fn current_page_quality(&self) -> PageQuality {
        self.current_page_quality.get()
    }

    fn post_delayed(&self, delay_ms: i64, task: fn(&SnapshotController)) {
        let weak = self.this.clone();
        let id = self
            .task_runner
            .post_delayed(TimeDelta::from_millis(delay_ms), move || {
                if let Some(controller) = weak.upgrade() {
                    task(&controller);
                }
            });
        self.pending_tasks.borrow_mut().push(id);
    }

    fn maybe_start_snapshot(&self, updated_page_quality: PageQuality) {
        if self.state.get() != State::Ready {
            return;
        }
        debug_assert!(self.current_page_quality.get() < updated_page_quality);
        self.current_page_quality.set(updated_page_quality);
        self.state.set(State::SnapshotPending);
        // The client may call back into the controller, so nothing is borrowed here.
        if let Some(client) = self.client.upgrade() {
            client.start_snapshot();
        }
    }

    fn maybe_start_snapshot_then_stop(&self) {
        self.maybe_start_snapshot(PageQuality::High);
        self.stop();
    }

    /// `GetDelayAfterDocumentAvailableForTest()`.
    pub fn get_delay_after_document_available_for_test(&self) -> i64 {
        self.delay_after_document_available_ms
    }

    /// `GetDelayAfterDocumentOnLoadCompletedForTest()`.
    pub fn get_delay_after_document_on_load_completed_for_test(&self) -> i64 {
        self.delay_after_document_on_load_completed_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestClient {
        snapshot_count: Cell<i32>,
    }

    impl Client for TestClient {
        fn start_snapshot(&self) {
            self.snapshot_count.set(self.snapshot_count.get() + 1);
        }
    }

    struct Fixture {
        task_runner: TaskQueue,
        client: Rc<TestClient>,
        /// The controller holds only a `Weak`, so the fixture keeps the client
        /// alive through this handle.
        _client_handle: Rc<dyn Client>,
        controller: Rc<SnapshotController>,
    }

    impl Fixture {
        fn new() -> Self {
            let task_runner = TaskQueue::default();
            let client = Rc::new(TestClient {
                snapshot_count: Cell::new(0),
            });
            let client_handle: Rc<dyn Client> = Rc::clone(&client) as Rc<dyn Client>;
            let controller = SnapshotController::new(
                task_runner.clone(),
                Rc::downgrade(&client_handle),
                &CommandLine::from_argv(["chrome"]),
            );
            Self {
                task_runner,
                client,
                _client_handle: client_handle,
                controller,
            }
        }

        fn controller(&self) -> &SnapshotController {
            &self.controller
        }

        fn snapshot_count(&self) -> i32 {
            self.client.snapshot_count.get()
        }

        /// PumpLoop(): runs the tasks that are not delayed.
        fn pump_loop(&self) {
            self.task_runner.run_until_idle();
        }

        /// FastForwardBy(delta).
        fn fast_forward_by(&self, delta: TimeDelta) {
            self.task_runner.fast_forward_by(delta);
        }
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn on_load() {
        let f = Fixture::new();
        // Onload should make snapshot after its delay.
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(1, f.snapshot_count());
    }

    #[test]
    fn on_document_available() {
        let f = Fixture::new();
        assert!(f.controller().get_delay_after_document_available_for_test() > 0);
        // OnDOM should make snapshot after a delay.
        f.controller().primary_main_document_element_available();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        assert_eq!(1, f.snapshot_count());
    }

    #[test]
    fn on_load_snapshot_is_the_last_one() {
        let f = Fixture::new();
        // This test assumes DocumentAvailable delay is longer than OnLoadCompleted.
        assert!(
            f.controller().get_delay_after_document_available_for_test()
                > f.controller()
                    .get_delay_after_document_on_load_completed_for_test()
        );
        // OnDOM should make snapshot after a delay.
        f.controller().primary_main_document_element_available();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        // Advance time to OnLoadCompleted delay to trigger snapshot.
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(1, f.snapshot_count());
        // Report that snapshot is completed.
        f.controller().pending_snapshot_completed();
        // Even though previous snapshot is completed, new one should not start
        // when this DocumentAvailable delay expires.
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        assert_eq!(1, f.snapshot_count());
    }

    #[test]
    fn on_load_snapshot_after_long_delay() {
        let f = Fixture::new();
        // OnDOM should make snapshot after a delay.
        f.controller().primary_main_document_element_available();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        assert_eq!(1, f.snapshot_count());
        // Report that snapshot is completed.
        f.controller().pending_snapshot_completed();
        // OnLoad should make 2nd snapshot after its delay.
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(2, f.snapshot_count());
    }

    #[test]
    fn stop() {
        let f = Fixture::new();
        // OnDOM should make snapshot after a delay.
        f.controller().primary_main_document_element_available();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.controller().stop();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        // Should not start snapshots.
        assert_eq!(0, f.snapshot_count());
        // Also should not start snapshot.
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        assert_eq!(0, f.snapshot_count());
    }

    #[test]
    fn client_reset() {
        let f = Fixture::new();
        f.controller().primary_main_document_element_available();

        f.controller().reset();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        // No snapshot since session was reset.
        assert_eq!(0, f.snapshot_count());
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(1, f.snapshot_count());

        f.controller().reset();
        f.controller().primary_main_document_element_available();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        // The new session starts its own snapshot.
        assert_eq!(2, f.snapshot_count());
    }

    #[test]
    fn client_reset_while_snapshotting() {
        let f = Fixture::new();
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(1, f.snapshot_count());
        // This normally happens when navigation starts.
        f.controller().reset();
        f.controller().pending_snapshot_completed();
        // Next snapshot should be initiated when new document is loaded.
        f.controller().primary_main_document_element_available();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_available_for_test()));
        assert_eq!(2, f.snapshot_count());
    }

    #[test]
    fn reset_cancels_tasks_of_the_session() {
        let f = Fixture::new();
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.controller().reset();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(0, f.snapshot_count());
        assert_eq!(PageQuality::Poor, f.controller().current_page_quality());
    }
}
