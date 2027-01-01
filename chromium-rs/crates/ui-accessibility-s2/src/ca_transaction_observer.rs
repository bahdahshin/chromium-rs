// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the interfaces of `ui/accelerated_widget_mac/ca_transaction_observer.h`.
//!
//! The header is a macOS file. The coordinator is implemented in another file,
//! so its class is ported as a trait, with the observer interfaces and the
//! testing flag. `base::TaskObserver` is not in `chromium-base`, so it is a
//! small trait of this module, with the `PendingTask` as an associated type.

use std::cell::RefCell;
use std::rc::Weak;
use std::sync::Arc;

use chromium_base::time::TimeDelta;

/// `base::TaskObserver`. The two methods take the pending task as an
/// associated type, since `base::PendingTask` is not in any crate.
pub trait TaskObserver {
    /// `base::PendingTask`.
    type PendingTask: ?Sized;

    /// `WillProcessTask(pending_task, was_blocked_or_low_priority)`.
    fn will_process_task(
        &mut self,
        pending_task: &Self::PendingTask,
        was_blocked_or_low_priority: bool,
    );

    /// `DidProcessTask(pending_task)`.
    fn did_process_task(&mut self, pending_task: &Self::PendingTask);
}

/// `CATransactionCoordinator::PreCommitObserver`.
pub trait PreCommitObserver {
    /// `ShouldWaitInPreCommit()`.
    fn should_wait_in_pre_commit(&mut self) -> bool;

    /// `PreCommitTimeout()`.
    fn pre_commit_timeout(&mut self) -> TimeDelta;

    /// `IsWindowInLiveResize()`.
    fn is_window_in_live_resize(&mut self) -> bool;
}

/// `CATransactionCoordinator::PostCommitObserver`. The C++ class is reference
/// counted and is used from the IO thread, so it is shared with `Arc`, and its
/// methods take `&self`.
pub trait PostCommitObserver: Send + Sync {
    /// `OnActivateForTransaction()`.
    fn on_activate_for_transaction(&self);

    /// `OnEnterPostCommit()`.
    fn on_enter_post_commit(&self);

    /// `ShouldWaitInPostCommit()`.
    fn should_wait_in_post_commit(&self) -> bool;
}

/// `CATransactionCoordinator`: the interface that its implementation provides.
/// It is a `base::TaskObserver` as well.
pub trait CATransactionCoordinator: TaskObserver {
    /// `Synchronize()`.
    fn synchronize(&mut self);

    /// `AddPreCommitObserver(observer)`. The coordinator keeps a weak pointer.
    fn add_pre_commit_observer(&mut self, observer: Weak<RefCell<dyn PreCommitObserver>>);

    /// `RemovePreCommitObserver(observer)`.
    fn remove_pre_commit_observer(&mut self, observer: &Weak<RefCell<dyn PreCommitObserver>>);

    /// `AddPostCommitObserver(observer)`. The coordinator keeps the observer
    /// alive while it is registered.
    fn add_post_commit_observer(&mut self, observer: Arc<dyn PostCommitObserver>);

    /// `RemovePostCommitObserver(observer)`.
    fn remove_post_commit_observer(&mut self, observer: &Arc<dyn PostCommitObserver>);
}

/// The testing state of `CATransactionCoordinator`: `disabled_for_testing_`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CATransactionCoordinatorState {
    disabled_for_testing: bool,
}

impl CATransactionCoordinatorState {
    /// `CATransactionCoordinator::DisableForTesting()`.
    pub fn disable_for_testing(&mut self) {
        self.disabled_for_testing = true;
    }

    /// Whether `disable_for_testing` has been called.
    pub fn is_disabled_for_testing(&self) -> bool {
        self.disabled_for_testing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_for_testing_is_kept() {
        let mut state = CATransactionCoordinatorState::default();
        assert!(!state.is_disabled_for_testing());
        state.disable_for_testing();
        assert!(state.is_disabled_for_testing());
    }
}
