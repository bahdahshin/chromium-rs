// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/mahi/public/cpp/mahi_web_contents_manager.h`
//! and `.cc`.
//!
//! The C++ keeps the manager in process-wide pointers. Here they are per
//! thread, and hold `Weak` references. Only tests may have a second manager,
//! and only with `is_test` set, as `CHECK_IS_TEST()` requires.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;
use ui_gfx_s2::geometry::rect::Rect;

use crate::mahi_types::MahiGetContentCallback;
use crate::mahi_util::ButtonType;

/// `chromeos::MahiWebContentsManager`: the pure virtual methods.
///
/// The C++ passes `content::WebContents*`. A `dyn WebContents` cannot be made
/// without naming its associated types, so the pointer is passed as `&dyn
/// Any`, and the implementation downcasts it to its own type.
pub trait MahiWebContentsManager {
    /// Called when the focused tab finishes loading.
    fn on_focused_page_load_complete(&self, web_contents: &dyn Any);
    /// Clears the focused web content state, and notifies the Mahi manager.
    fn clear_focused_web_content_state(&self);
    /// Clears the focused web content and its state if it is destroyed.
    fn web_contents_destroyed(&self, web_contents: &dyn Any);
    /// Called when the user clicks the browser context menu. `question` is
    /// used only for `ButtonType::QA`.
    fn on_context_menu_clicked(
        &self,
        display_id: i64,
        button_type: ButtonType,
        question: &[u16],
        mahi_menu_bounds: &Rect,
    );
    /// Whether the focused page is distillable. `false` until it is checked.
    fn is_focused_page_distillable(&self) -> bool;
    /// The OS side asks for the content of `page_id`.
    fn request_content(&self, page_id: UnguessableToken, callback: MahiGetContentCallback);
    /// Sets the current user selected text.
    fn set_selected_text(&self, selected_text: &[u16]);
    /// The current user selected text.
    fn get_selected_text(&self) -> Vec<u16>;
}

thread_local! {
    /// `g_instance` of the C++ file.
    static INSTANCE: RefCell<Option<Weak<dyn MahiWebContentsManager>>> =
        const { RefCell::new(None) };
    /// `g_instance_for_testing` of the C++ file.
    static INSTANCE_FOR_TESTING: RefCell<Option<Weak<dyn MahiWebContentsManager>>> =
        const { RefCell::new(None) };
    /// Set while a [`ScopedMahiWebContentsManagerOverride`] exists.
    static OVERRIDE_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// `MahiWebContentsManager::Get()`: the testing manager if one is set, else
/// the registered one.
pub fn get() -> Option<Rc<dyn MahiWebContentsManager>> {
    let testing =
        INSTANCE_FOR_TESTING.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade));
    testing.or_else(|| INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade)))
}

/// The registration that the C++ constructor and destructor of
/// `MahiWebContentsManager` make. A second manager is not registered, and
/// the C++ `CHECK_IS_TEST()` holds, unless `is_test` is set.
pub struct MahiWebContentsManagerRegistration {
    manager: Weak<dyn MahiWebContentsManager>,
    is_test: bool,
}

impl MahiWebContentsManagerRegistration {
    pub fn new(manager: &Rc<dyn MahiWebContentsManager>, is_test: bool) -> Self {
        INSTANCE.with(|instance| {
            if instance.borrow().is_some() {
                assert!(
                    is_test,
                    "multiple MahiWebContentsManager instances outside tests"
                );
            } else {
                *instance.borrow_mut() = Some(Rc::downgrade(manager));
            }
        });
        Self {
            manager: Rc::downgrade(manager),
            is_test,
        }
    }
}

impl Drop for MahiWebContentsManagerRegistration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let is_this = instance
                .borrow()
                .as_ref()
                .is_some_and(|current| Weak::ptr_eq(current, &self.manager));
            if !is_this {
                assert!(
                    self.is_test,
                    "multiple MahiWebContentsManager instances outside tests"
                );
            } else {
                *instance.borrow_mut() = None;
            }
        });
    }
}

/// `ScopedMahiWebContentsManagerOverride`: makes `manager` the result of
/// [`get`] until it is dropped. Only one exists at a time; a second one
/// panics, as the C++ `NOTREACHED()` does.
pub struct ScopedMahiWebContentsManagerOverride;

impl ScopedMahiWebContentsManagerOverride {
    pub fn new(manager: Option<&Rc<dyn MahiWebContentsManager>>) -> Self {
        assert!(
            !OVERRIDE_ACTIVE.with(Cell::get),
            "only one scoped manager override at a time"
        );
        OVERRIDE_ACTIVE.with(|active| active.set(true));
        INSTANCE_FOR_TESTING.with(|instance| *instance.borrow_mut() = manager.map(Rc::downgrade));
        Self
    }
}

impl Drop for ScopedMahiWebContentsManagerOverride {
    fn drop(&mut self) {
        OVERRIDE_ACTIVE.with(|active| active.set(false));
        INSTANCE_FOR_TESTING.with(|instance| *instance.borrow_mut() = None);
    }
}
