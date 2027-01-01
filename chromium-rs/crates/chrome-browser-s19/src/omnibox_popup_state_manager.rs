// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/omnibox/omnibox_popup_state_manager.h` and `.cc`.

use chromium_base::observers::{CallbackList, Subscription};
use std::cell::Cell;

/// `OmniboxPopupState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OmniboxPopupState {
    /// No popup is visible.
    #[default]
    None,
    /// Classic popup (suggestions dropdown only) is visible.
    Classic,
    /// AI Mode popup is visible.
    Aim,
    /// Full popup (input row and suggestions dropdown) is visible.
    Full,
}

/// `OmniboxPopupStateManager`. The state is kept in a `Cell`, so that a
/// subscriber can read or set it while it is notified.
#[derive(Default)]
pub struct OmniboxPopupStateManager {
    popup_state: Cell<OmniboxPopupState>,
    popup_state_changed_callbacks: CallbackList<(OmniboxPopupState, OmniboxPopupState)>,
}

impl OmniboxPopupStateManager {
    /// Creates a manager with no popup.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current popup state.
    pub fn popup_state(&self) -> OmniboxPopupState {
        self.popup_state.get()
    }

    /// Sets the current popup state. Subscribers are notified only if the
    /// state changes, with the old and the new state.
    pub fn set_popup_state(&self, new_state: OmniboxPopupState) {
        if self.popup_state.get() == new_state {
            return;
        }
        let old_state = self.popup_state.replace(new_state);
        // Notify all subscribers of the state change.
        self.popup_state_changed_callbacks
            .notify(&(old_state, new_state));
    }

    /// Adds a callback that is called with (old state, new state) when the
    /// popup state changes. The callback is removed when the subscription is
    /// dropped.
    pub fn add_popup_state_changed_callback(
        &self,
        callback: impl Fn(OmniboxPopupState, OmniboxPopupState) + 'static,
    ) -> Subscription {
        self.popup_state_changed_callbacks
            .add(move |&(old_state, new_state)| callback(old_state, new_state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn notifies_only_on_change() {
        let manager = OmniboxPopupStateManager::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let _subscription = manager.add_popup_state_changed_callback(move |old, new| {
            sink.borrow_mut().push((old, new));
        });
        manager.set_popup_state(OmniboxPopupState::None);
        manager.set_popup_state(OmniboxPopupState::Classic);
        manager.set_popup_state(OmniboxPopupState::Classic);
        manager.set_popup_state(OmniboxPopupState::Full);
        assert_eq!(manager.popup_state(), OmniboxPopupState::Full);
        assert_eq!(
            *seen.borrow(),
            vec![
                (OmniboxPopupState::None, OmniboxPopupState::Classic),
                (OmniboxPopupState::Classic, OmniboxPopupState::Full),
            ]
        );
    }

    #[test]
    fn dropping_the_subscription_removes_the_callback() {
        let manager = OmniboxPopupStateManager::new();
        let count = Rc::new(RefCell::new(0));
        let sink = count.clone();
        let subscription = manager.add_popup_state_changed_callback(move |_, _| {
            *sink.borrow_mut() += 1;
        });
        manager.set_popup_state(OmniboxPopupState::Aim);
        drop(subscription);
        manager.set_popup_state(OmniboxPopupState::None);
        assert_eq!(*count.borrow(), 1);
    }
}
