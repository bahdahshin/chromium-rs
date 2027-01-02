// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/commerce/commerce_page_action_controller.h` and
//! `.cc`.
//!
//! The virtual methods are the trait [`CommercePageActionController`]. The data
//! and `NotifyHost()` are [`CommercePageActionControllerBase`], which the
//! implementations hold.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use url_s2::gurl::GURL;

/// `commerce::PageActionIconInteractionState`. The values are recorded in
/// histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageActionIconInteractionState {
    /// The icon was shown and the user clicked it.
    Clicked = 0,
    /// The icon was shown and expanded before the user clicked on it.
    ClickedExpanded = 1,
    /// The icon was shown but the user did not interact with it.
    NotClicked = 2,
    /// The icon was shown and expanded but the user did not interact with it.
    NotClickedExpanded = 3,
}

impl PageActionIconInteractionState {
    /// `kMaxValue`: the largest value of the enum, used only for histograms.
    pub const MAX_VALUE: PageActionIconInteractionState =
        PageActionIconInteractionState::NotClickedExpanded;
}

/// The virtual methods of `commerce::CommercePageActionController`.
pub trait CommercePageActionController {
    /// Returns whether the UI should show for the current navigation. `None`
    /// means that the UI does not have enough information to decide.
    fn should_show_for_navigation(&self) -> Option<bool>;

    /// Whether the page action wants to expand, based on its own rules.
    fn wants_expanded_ui(&self) -> bool;

    /// Called automatically when a relevant event on the active web contents
    /// happens.
    fn reset_for_new_navigation(&self, url: &GURL);
}

/// The data of `CommercePageActionController`: the host update callback and
/// `NotifyHost()`.
pub struct CommercePageActionControllerBase {
    this: Weak<Self>,
    /// The queue that `base::SequencedTaskRunner::GetCurrentDefault()` is.
    queue: TaskQueue,
    host_update_callback: Rc<dyn Fn()>,
}

impl CommercePageActionControllerBase {
    /// `CommercePageActionController(host_update_callback)`.
    pub fn new(queue: TaskQueue, host_update_callback: Rc<dyn Fn()>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            queue,
            host_update_callback,
        })
    }

    /// `NotifyHost()`: asks the host to update its icons, on a later task.
    pub fn notify_host(&self) {
        let weak = self.this.clone();
        self.queue.post(move || {
            if let Some(base) = weak.upgrade() {
                base.run_host_update_callback();
            }
        });
    }

    /// `RunHostUpdateCallback()`.
    fn run_host_update_callback(&self) {
        let callback = Rc::clone(&self.host_update_callback);
        callback();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn interaction_state_values() {
        assert_eq!(PageActionIconInteractionState::Clicked as i32, 0);
        assert_eq!(PageActionIconInteractionState::ClickedExpanded as i32, 1);
        assert_eq!(PageActionIconInteractionState::NotClicked as i32, 2);
        assert_eq!(PageActionIconInteractionState::NotClickedExpanded as i32, 3);
        assert_eq!(
            PageActionIconInteractionState::MAX_VALUE,
            PageActionIconInteractionState::NotClickedExpanded
        );
    }

    #[test]
    fn notify_host_runs_the_callback_on_a_later_task() {
        let queue = TaskQueue::default();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let base = CommercePageActionControllerBase::new(
            queue.clone(),
            Rc::new(move || counter.set(counter.get() + 1)),
        );
        base.notify_host();
        assert_eq!(count.get(), 0);
        queue.run_until_idle();
        assert_eq!(count.get(), 1);
    }
}
