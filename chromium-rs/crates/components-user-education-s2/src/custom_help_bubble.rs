// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/help_bubble/custom_help_bubble.h`
//! and `.cc`.
//!
//! The C++ hands out `base::WeakPtr`s to the UI object. Here the UI object is
//! held in an `Rc`, and the weak pointer is a `Weak` of that `Rc`.

use crate::help_bubble::HelpBubble;
use crate::once_callback_list::{CallbackListSubscription, OnceCallbackList};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `CustomHelpBubbleUi::UserAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserAction {
    Dismiss,
    Snooze,
    Action,
    Cancel,
}

/// `CustomHelpBubbleUi::UserActionCallback`.
pub type UserActionCallback = Box<dyn FnOnce(UserAction)>;

/// `CustomHelpBubbleUi`: the UI of a custom bubble, which reports the user's
/// action once.
pub struct CustomHelpBubbleUi {
    /// `None` once an action has been sent.
    user_action_callbacks: RefCell<Option<OnceCallbackList<UserAction>>>,
}

impl Default for CustomHelpBubbleUi {
    fn default() -> Self {
        Self::new()
    }
}

impl CustomHelpBubbleUi {
    /// `CustomHelpBubbleUi::CustomHelpBubbleUi()`. The UI is held in an `Rc`,
    /// so that weak pointers to it can be made.
    pub fn new() -> Self {
        Self {
            user_action_callbacks: RefCell::new(Some(OnceCallbackList::new())),
        }
    }

    /// `CustomHelpBubbleUi::AddUserActionCallback()`.
    ///
    /// # Panics
    ///
    /// Panics if an action has already been sent, as the C++ `CHECK` does.
    pub fn add_user_action_callback(
        &self,
        callback: UserActionCallback,
    ) -> CallbackListSubscription {
        let callbacks = self.user_action_callbacks.borrow();
        let Some(list) = callbacks.as_ref() else {
            panic!("Cannot observe after action sent.");
        };
        list.add(callback)
    }

    /// `CustomHelpBubbleUi::NotifyUserAction()`. Only the first action is
    /// sent; later ones do nothing.
    pub fn notify_user_action(&self, user_action: UserAction) {
        // Taken out first, since a callback may drop this object.
        let taken = self.user_action_callbacks.borrow_mut().take();
        if let Some(list) = taken {
            list.notify(user_action);
        }
    }

    /// `CustomHelpBubbleUi::GetCustomUiAsWeakPtr()`.
    pub fn get_custom_ui_as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

/// `CustomHelpBubble`: the part of a bubble that is backed by a
/// [`CustomHelpBubbleUi`]. It keeps a weak pointer to the UI.
pub struct CustomHelpBubble {
    bubble: Weak<CustomHelpBubbleUi>,
}

impl CustomHelpBubble {
    /// `CustomHelpBubble::CustomHelpBubble(CustomHelpBubbleUi&)`.
    pub fn new(bubble: &Rc<CustomHelpBubbleUi>) -> Self {
        Self {
            bubble: bubble.get_custom_ui_as_weak_ptr(),
        }
    }

    /// `CustomHelpBubble::custom_bubble_ui()`: the UI, or `None` once it has
    /// been destroyed.
    pub fn custom_bubble_ui(&self) -> Option<Rc<CustomHelpBubbleUi>> {
        self.bubble.upgrade()
    }
}

/// `IsCustomHelpBubble`: a bubble that is both a [`HelpBubble`] and a
/// [`CustomHelpBubble`].
pub trait IsCustomHelpBubble: HelpBubble {
    /// The custom part of the bubble.
    fn custom_help_bubble(&self) -> &CustomHelpBubble;
}
