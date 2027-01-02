// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The delegate that opens windows, tabs and files for Ash,
//! `ash/public/cpp/new_window_delegate.h`.
//!
//! The C++ class is a process-wide singleton. Here the implementation is
//! registered per thread with `register_new_window_delegate`, and
//! `NewWindowDelegate::get_instance` returns it while it is alive.
//!
//! `aura::Window` and `ui::OSExchangeData` are not ported yet, so they are passed
//! as `&dyn Any`.

use std::any::Any;
use std::cell::RefCell;
use std::path::Path;
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;
use url_s2::gurl::GURL;

/// Invoked with the new window, or `None`.
pub type NewWindowForDetachingTabClosure = Box<dyn FnOnce(Option<&dyn Any>)>;

/// Sources of feedback requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum FeedbackSource {
    #[default]
    Ash,
    Assistant,
    QuickAnswers,
    ChannelIndicator,
}

/// Where a request to open a URL comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenUrlFrom {
    Unspecified,
    /// The page loads with a user activation, so it may autoplay media.
    UserInteraction,
    /// The new window is annotated, so that opening an ARC app from the page
    /// skips the confirmation dialog.
    Arc,
}

/// The subset of `ui::mojom::WindowOpenDisposition` that crosapi supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Disposition {
    NewForegroundTab,
    NewWindow,
    OffTheRecord,
    SwitchToTab,
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn NewWindowDelegate>>> = const { RefCell::new(None) };
}

/// Delegate that opens new windows, tabs, files and apps.
pub trait NewWindowDelegate {
    /// Invoked when the user uses Ctrl+T to open a new tab.
    fn new_tab(&self);

    /// Invoked when the user uses Ctrl-N or Ctrl-Shift-N to open a new window. If
    /// `should_trigger_session_restore` is true, a new window opening should be
    /// treated like the start of a session (with potential session restore,
    /// startup URLs, etc.). Otherwise, don't restore the session.
    fn new_window(&self, incognito: bool, should_trigger_session_restore: bool);

    /// Opens a new Browser window in response to a drag'n drop operation performed
    /// by the user while in "tablet mode". `closure` receives the new window, or
    /// `None`.
    fn new_window_for_detaching_tab(
        &self,
        source_window: &dyn Any,
        drop_data: &dyn Any,
        closure: NewWindowForDetachingTabClosure,
    );

    /// Opens the specified URL in a new tab.
    fn open_url(&self, url: &GURL, from: OpenUrlFrom, disposition: Disposition);

    /// Invoked when an accelerator (calculator key) is used to open calculator.
    fn open_calculator(&self);

    /// Invoked when an accelerator is used to open the file manager.
    fn open_file_manager(&self);

    /// Opens File Manager in `account_id`'s MyFiles/Downloads folder.
    fn open_downloads_folder(&self, account_id: &AccountId);

    /// Invoked when the user opens Crosh.
    fn open_crosh(&self);

    /// Invoked when an accelerator is used to open diagnostics.
    fn open_diagnostics(&self);

    /// Invoked when an accelerator is used to open help center.
    fn open_get_help(&self);

    /// Invoked when the user uses Shift+Ctrl+T to restore the last closed tab for
    /// `account_id`'s profile.
    fn restore_tab(&self, account_id: &AccountId);

    /// Show the shortcut customization app.
    fn show_shortcut_customization_app(&self);

    /// Shows the task manager window.
    fn show_task_manager(&self, from_context_menu: bool);

    /// Opens the feedback page for "Report Issue". `source` indicates the source
    /// of the feedback request, which is Ash by default. `description_template` is
    /// the preset description when the feedback dialog is opened (empty by
    /// default).
    fn open_feedback_page(&self, source: FeedbackSource, description_template: &str);

    /// Show the Personalization hub.
    fn open_personalization_hub(&self);

    /// Shows the a captive portal signin window.
    fn open_captive_portal_signin(&self, url: &GURL);

    /// Opens a file on the local file system (which may be DriveFS).
    fn open_file(&self, file_path: &Path);

    /// Toggles Gemini.
    fn toggle_gemini_app(&self);
}

impl dyn NewWindowDelegate {
    /// Returns the registered delegate of this thread, if it is alive.
    pub fn get_instance() -> Option<Rc<dyn NewWindowDelegate>> {
        INSTANCE.with(|i| i.borrow().as_ref().and_then(Weak::upgrade))
    }
}

/// Registers `delegate` as the delegate of this thread. The registration ends when
/// the returned guard is dropped.
///
/// Panics if another delegate of this thread is alive.
pub fn register_new_window_delegate(
    delegate: &Rc<dyn NewWindowDelegate>,
) -> NewWindowDelegateRegistration {
    let weak = Rc::downgrade(delegate);
    INSTANCE.with(|i| {
        let mut slot = i.borrow_mut();
        assert!(
            slot.as_ref().and_then(Weak::upgrade).is_none(),
            "NewWindowDelegate already registered"
        );
        *slot = Some(weak.clone());
    });
    NewWindowDelegateRegistration { weak }
}

/// The registration of a `NewWindowDelegate`. Dropping it ends the registration.
#[must_use]
pub struct NewWindowDelegateRegistration {
    weak: Weak<dyn NewWindowDelegate>,
}

impl Drop for NewWindowDelegateRegistration {
    fn drop(&mut self) {
        let this = self.weak.as_ptr() as *const ();
        INSTANCE.with(|i| {
            let mut slot = i.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr() as *const (), this));
            assert!(is_this, "NewWindowDelegate is not the registered delegate");
            if is_this {
                *slot = None;
            }
        });
    }
}
