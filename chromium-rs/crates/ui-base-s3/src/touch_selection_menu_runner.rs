// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/touch_selection/touch_selection_menu_runner.h` and `.cc`.
//!
//! A [`TouchSelectionMenuRunner`] opens and closes the menu that a touch
//! selection shows. One runner is registered per thread, as the C++ keeps one
//! per process. The runner is registered with [`register_runner`], and the
//! registration removes it when dropped.
//!
//! The client is an `Rc`, and the runner gets a `Weak` to it, which is what
//! `base::WeakPtr` is in C++. `aura::Window`, which is the context of the menu,
//! is not in any crate. It is passed as an opaque handle.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::native_ui_types::NativeHandle;
use ui_gfx_s2::geometry::Rect;

/// `ui::TouchSelectionMenuClient`: the object that the menu calls back.
pub trait TouchSelectionMenuClient {
    /// `IsCommandIdEnabled(command_id, can_paste)`.
    fn is_command_id_enabled(&self, command_id: i32, can_paste: bool) -> bool;
    /// `ExecuteCommand(command_id, event_flags)`.
    fn execute_command(&self, command_id: i32, event_flags: i32);
    /// `RunContextMenu()`.
    fn run_context_menu(&self);
    /// `ShouldShowQuickMenu(can_paste)`.
    fn should_show_quick_menu(&self, can_paste: bool) -> bool;
    /// `GetSelectedText()`: UTF-16 code units, as `std::u16string`.
    fn get_selected_text(&self) -> Vec<u16>;
}

/// `TouchSelectionMenuClient::GetWeakPtr()`.
pub fn get_weak_ptr<C: ?Sized>(client: &Rc<C>) -> Weak<C> {
    Rc::downgrade(client)
}

/// `ui::TouchSelectionMenuRunner`: opens and closes the touch selection menu.
pub trait TouchSelectionMenuRunner {
    /// `IsMenuAvailable(client, can_paste)`.
    fn is_menu_available(
        &self,
        client: Option<&dyn TouchSelectionMenuClient>,
        can_paste: bool,
    ) -> bool;

    /// `OpenMenu(client, anchor_rect, handle_image_size, context, can_paste)`.
    /// `context` is the `aura::Window` that the menu is shown in.
    fn open_menu(
        &self,
        client: Weak<dyn TouchSelectionMenuClient>,
        anchor_rect: Rect,
        handle_image_size: Size,
        context: NativeHandle<()>,
        can_paste: bool,
    );

    /// `CloseMenu()`.
    fn close_menu(&self);

    /// `IsRunning()`.
    fn is_running(&self) -> bool;
}

thread_local! {
    /// `g_touch_selection_menu_runner`.
    static RUNNER: RefCell<Option<Weak<dyn TouchSelectionMenuRunner>>> = const { RefCell::new(None) };
}

/// `TouchSelectionMenuRunner::GetInstance()`: the registered runner, if any.
pub fn get_instance() -> Option<Rc<dyn TouchSelectionMenuRunner>> {
    RUNNER.with(|runner| runner.borrow().as_ref().and_then(Weak::upgrade))
}

/// Registers a runner, as its constructor does.
///
/// # Panics
///
/// Panics if another runner is registered (`CHECK(!g_touch_selection_menu_runner)`).
pub fn register_runner(runner: &Rc<dyn TouchSelectionMenuRunner>) -> RunnerRegistration {
    let weak = Rc::downgrade(runner);
    RUNNER.with(|slot| {
        let mut slot = slot.borrow_mut();
        assert!(
            slot.is_none(),
            "CHECK(!g_touch_selection_menu_runner) failed"
        );
        *slot = Some(weak.clone());
    });
    RunnerRegistration { runner: weak }
}

/// Clears the registered runner when dropped. Its destructor does this in C++.
#[must_use]
pub struct RunnerRegistration {
    runner: Weak<dyn TouchSelectionMenuRunner>,
}

impl Drop for RunnerRegistration {
    /// # Panics
    ///
    /// Panics if the registered runner is not this one (`CHECK_EQ`).
    fn drop(&mut self) {
        RUNNER.with(|slot| {
            let mut slot = slot.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|registered| Weak::ptr_eq(registered, &self.runner));
            assert!(
                is_this,
                "CHECK_EQ(this, g_touch_selection_menu_runner) failed"
            );
            *slot = None;
        });
    }
}

#[cfg(test)]
mod tests;
