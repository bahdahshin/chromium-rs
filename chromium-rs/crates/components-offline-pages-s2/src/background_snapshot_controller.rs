// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/background_snapshot_controller.h` and `.cc`.
//!
//! As in [`crate::snapshot_controller`], the controller lives in an `Rc`, and
//! the posted tasks hold a `Weak` to it. `reset` cancels the tasks of the
//! session.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use components_offline_pages_s1::offline_page_feature::should_use_testing_snapshot_delay;

const DELAY_AFTER_DOCUMENT_ON_LOAD_COMPLETED_MS_BACKGROUND: i64 = 2000;

const DELAY_AFTER_RENOVATIONS_COMPLETED_MS: i64 = 2000;

const DELAY_FOR_TESTS: i64 = 0;

/// `BackgroundSnapshotController::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Listening to input, will start snapshot when needed.
    Ready,
    /// Snapshot is in progress, don't start another.
    SnapshotPending,
    /// Terminal state, no snapshots until reset.
    Stopped,
}

/// `BackgroundSnapshotController::PageQuality`. The order is the order of the
/// C++ values.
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

/// `BackgroundSnapshotController::Client`. The client owns the controller.
pub trait Client {
    /// Invoked at a good moment to start a snapshot.
    fn start_snapshot(&self);
}

/// Decides when the client should take a snapshot of a page that loads in the
/// background.
pub struct BackgroundSnapshotController {
    task_runner: TaskQueue,
    /// The client owns the controller, so this does not keep it alive.
    client: Weak<dyn Client>,
    state: Cell<State>,
    delay_after_document_on_load_completed_ms: i64,
    delay_after_renovations_completed_ms: i64,
    /// The delayed tasks of the current session. `reset` cancels them.
    pending_tasks: RefCell<Vec<TaskId>>,
    this: Weak<BackgroundSnapshotController>,
}

impl BackgroundSnapshotController {
    /// `BackgroundSnapshotController(task_runner, client, renovations_enabled)`.
    /// The C++ constructor reads the process command line; here it is passed in
    /// as `command_line`.
    pub fn new(
        task_runner: TaskQueue,
        client: Weak<dyn Client>,
        renovations_enabled: bool,
        command_line: &CommandLine,
    ) -> Rc<Self> {
        debug_assert!(!renovations_enabled);
        let (on_load, renovations) = if should_use_testing_snapshot_delay(command_line) {
            (DELAY_FOR_TESTS, DELAY_FOR_TESTS)
        } else {
            (
                DELAY_AFTER_DOCUMENT_ON_LOAD_COMPLETED_MS_BACKGROUND,
                DELAY_AFTER_RENOVATIONS_COMPLETED_MS,
            )
        };
        Rc::new_cyclic(|this| Self {
            task_runner,
            client,
            state: Cell::new(State::Ready),
            delay_after_document_on_load_completed_ms: on_load,
            delay_after_renovations_completed_ms: renovations,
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
    }

    /// Stops current session, no more `Client::start_snapshot` calls will be
    /// invoked until the current session is reset.
    pub fn stop(&self) {
        self.state.set(State::Stopped);
    }

    /// The client calls this when renovations have completed. The C++ method is
    /// empty, and so is this one.
    pub fn renovations_completed(&self) {}

    /// Invoked from `WebContentObserver::DocumentOnLoadCompletedInPrimaryMainFrame`.
    pub fn document_on_load_completed_in_primary_main_frame(&self) {
        // Post a delayed task to snapshot and then stop this controller.
        let weak = self.this.clone();
        let id = self.task_runner.post_delayed(
            TimeDelta::from_millis(self.delay_after_document_on_load_completed_ms),
            move || {
                if let Some(controller) = weak.upgrade() {
                    controller.maybe_start_snapshot_then_stop();
                }
            },
        );
        self.pending_tasks.borrow_mut().push(id);
    }

    fn maybe_start_snapshot(&self) {
        if self.state.get() != State::Ready {
            return;
        }
        self.state.set(State::SnapshotPending);
        // The client may call back into the controller, so nothing is borrowed here.
        if let Some(client) = self.client.upgrade() {
            client.start_snapshot();
        }
    }

    fn maybe_start_snapshot_then_stop(&self) {
        self.maybe_start_snapshot();
        self.stop();
    }

    /// `GetDelayAfterDocumentOnLoadCompletedForTest()`.
    pub fn get_delay_after_document_on_load_completed_for_test(&self) -> i64 {
        self.delay_after_document_on_load_completed_ms
    }

    /// `GetDelayAfterRenovationsCompletedForTest()`.
    pub fn get_delay_after_renovations_completed_for_test(&self) -> i64 {
        self.delay_after_renovations_completed_ms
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
        controller: Rc<BackgroundSnapshotController>,
    }

    impl Fixture {
        fn new() -> Self {
            let task_runner = TaskQueue::default();
            let client = Rc::new(TestClient {
                snapshot_count: Cell::new(0),
            });
            let client_handle: Rc<dyn Client> = Rc::clone(&client) as Rc<dyn Client>;
            let controller = BackgroundSnapshotController::new(
                task_runner.clone(),
                Rc::downgrade(&client_handle),
                false,
                &CommandLine::from_argv(["chrome"]),
            );
            Self {
                task_runner,
                client,
                _client_handle: client_handle,
                controller,
            }
        }

        fn controller(&self) -> &BackgroundSnapshotController {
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
    fn stop() {
        let f = Fixture::new();
        // OnDOM should make snapshot after a delay.
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.pump_loop();
        assert_eq!(0, f.snapshot_count());
        f.controller().stop();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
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
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(1, f.snapshot_count());
        // This normally happens when navigation starts.
        f.controller().reset();
        // Next snapshot should be initiated when new document is loaded.
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        // The new session starts its own snapshot.
        assert_eq!(2, f.snapshot_count());
    }

    #[test]
    fn reset_cancels_the_delayed_task() {
        let f = Fixture::new();
        f.controller()
            .document_on_load_completed_in_primary_main_frame();
        f.controller().reset();
        f.fast_forward_by(ms(f
            .controller()
            .get_delay_after_document_on_load_completed_for_test()));
        assert_eq!(0, f.snapshot_count());
    }

    #[test]
    fn delays_are_the_defaults_without_the_testing_switch() {
        let f = Fixture::new();
        assert_eq!(
            2000,
            f.controller()
                .get_delay_after_document_on_load_completed_for_test()
        );
        assert_eq!(
            2000,
            f.controller()
                .get_delay_after_renovations_completed_for_test()
        );
    }
}
