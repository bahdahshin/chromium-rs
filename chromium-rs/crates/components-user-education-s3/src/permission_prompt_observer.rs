// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/permissions/permission_prompt_observer.h` and
//! `permission_prompt_observer.cc`.
//!
//! A [`PermissionPromptObserver`] tells its observers when a permission prompt
//! is shown, hidden or resized. A prompt is shown either directly, with
//! [`PermissionPromptObserver::notify_permission_prompt_changed`], or while a
//! prompt showing scope from [`PermissionPromptObserver::create_prompt_showing_scope`]
//! is alive.
//!
//! ## Differences from the C++
//!
//! - The C++ class is a `WebContentsUserData` that belongs to a `WebContents`.
//!   The `WebContents` and the user data key are not ported. The observer is
//!   created with [`PermissionPromptObserver::new`].
//! - The `ScopedClosureRunner` is [`PromptShowingScope`]. It ends the scope when it
//!   is dropped, or when [`PromptShowingScope::run_and_reset`] is called. It does
//!   nothing if the observer has been dropped, as the C++ `WeakPtr` does.
//! - Observers are shared `Rc<RefCell<dyn Observer>>` handles. They are compared
//!   by identity in [`PermissionPromptObserver::remove_observer`].
//! - Observers are called after the state of the observer is updated and no
//!   borrow of it is held.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_gfx_s1::geometry::Size;

/// `PermissionPromptObserver::Observer`: called when a permission prompt is
/// shown, hidden, or resized. `prompt_size` is only valid and non-empty while
/// `is_showing` is true.
pub trait Observer {
    /// `OnPermissionPromptChanged(is_showing, prompt_size)`.
    fn on_permission_prompt_changed(&mut self, is_showing: bool, prompt_size: Size);
}

/// The state of a [`PermissionPromptObserver`].
#[derive(Default)]
struct State {
    observers: Vec<Rc<RefCell<dyn Observer>>>,
    direct_prompt_showing: bool,
    direct_prompt_size: Size,
    prompt_showing_scope_count: usize,
}

impl State {
    fn is_showing(&self) -> bool {
        self.direct_prompt_showing || self.prompt_showing_scope_count > 0
    }

    fn prompt_size(&self) -> Size {
        if self.direct_prompt_showing {
            self.direct_prompt_size
        } else {
            Size::default()
        }
    }
}

/// Tells observers about permission prompts.
#[derive(Default)]
pub struct PermissionPromptObserver {
    state: Rc<RefCell<State>>,
}

impl PermissionPromptObserver {
    /// `PermissionPromptObserver(contents)`: an observer with no prompt showing.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver(observer)`.
    pub fn add_observer(&self, observer: Rc<RefCell<dyn Observer>>) {
        self.state.borrow_mut().observers.push(observer);
    }

    /// `RemoveObserver(observer)`: removes the observer, if it was added.
    pub fn remove_observer(&self, observer: &Rc<RefCell<dyn Observer>>) {
        self.state
            .borrow_mut()
            .observers
            .retain(|added| !Rc::ptr_eq(added, observer));
    }

    /// `NotifyPermissionPromptChanged(is_showing, prompt_size)`: sets the state
    /// of the directly shown prompt, and notifies the observers of any change.
    pub fn notify_permission_prompt_changed(&self, is_showing: bool, prompt_size: Size) {
        let (was_showing, prev_size) = {
            let state = self.state.borrow();
            (state.is_showing(), state.prompt_size())
        };
        {
            let mut state = self.state.borrow_mut();
            state.direct_prompt_showing = is_showing;
            state.direct_prompt_size = if is_showing {
                prompt_size
            } else {
                Size::default()
            };
        }
        maybe_dispatch_changed(&self.state, was_showing, prev_size);
    }

    /// `CreatePromptShowingScope()`: marks a permission prompt flow as active
    /// until the returned scope ends. Observers are told `is_showing = false`
    /// only when all the active scopes have ended.
    #[must_use]
    pub fn create_prompt_showing_scope(&self) -> PromptShowingScope {
        let (was_showing, prev_size) = {
            let state = self.state.borrow();
            (state.is_showing(), state.prompt_size())
        };
        self.state.borrow_mut().prompt_showing_scope_count += 1;
        maybe_dispatch_changed(&self.state, was_showing, prev_size);
        PromptShowingScope {
            state: Rc::downgrade(&self.state),
            active: true,
        }
    }

    /// `is_showing()`: whether a prompt is shown, directly or by a scope.
    pub fn is_showing(&self) -> bool {
        self.state.borrow().is_showing()
    }

    /// `prompt_size()`: the size of the directly shown prompt, or an empty size.
    pub fn prompt_size(&self) -> Size {
        self.state.borrow().prompt_size()
    }
}

/// `base::ScopedClosureRunner` for a prompt showing scope. Ends the scope when it
/// is dropped, unless it has already ended.
pub struct PromptShowingScope {
    state: Weak<RefCell<State>>,
    active: bool,
}

impl PromptShowingScope {
    /// `RunAndReset()`: ends the scope now, if it has not ended yet.
    pub fn run_and_reset(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        // `OnPromptShowingScopeEnded`. Nothing happens if the observer is gone.
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let (was_showing, prev_size) = {
            let state = state.borrow();
            (state.is_showing(), state.prompt_size())
        };
        {
            let mut state = state.borrow_mut();
            assert!(
                state.prompt_showing_scope_count > 0,
                "prompt showing scope count is zero"
            );
            state.prompt_showing_scope_count -= 1;
        }
        maybe_dispatch_changed(&state, was_showing, prev_size);
    }
}

impl Drop for PromptShowingScope {
    fn drop(&mut self) {
        self.run_and_reset();
    }
}

/// `MaybeDispatchChanged(was_showing, prev_size)`: notifies the observers if the
/// state differs from the previous one. The observers are called without a
/// borrow of the state held.
///
/// As with the `ObserverList` of the C++, an observer that is added while the
/// notification runs is notified, and an observer that is removed before its
/// turn is not.
fn maybe_dispatch_changed(state: &Rc<RefCell<State>>, was_showing: bool, prev_size: Size) {
    let (now_showing, now_size) = {
        let state = state.borrow();
        (state.is_showing(), state.prompt_size())
    };
    if now_showing == was_showing && now_size == prev_size {
        return;
    }
    let mut notified: Vec<Rc<RefCell<dyn Observer>>> = Vec::new();
    loop {
        let next = {
            let state = state.borrow();
            state
                .observers
                .iter()
                .find(|observer| !notified.iter().any(|done| Rc::ptr_eq(done, observer)))
                .cloned()
        };
        let Some(observer) = next else {
            break;
        };
        notified.push(Rc::clone(&observer));
        observer
            .borrow_mut()
            .on_permission_prompt_changed(now_showing, now_size);
    }
}

#[cfg(test)]
#[path = "permission_prompt_observer_unittest.rs"]
mod unittest;
