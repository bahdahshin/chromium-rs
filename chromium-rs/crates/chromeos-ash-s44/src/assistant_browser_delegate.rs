// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/assistant/public/cpp/assistant_browser_delegate.{h,cc}`.
//!
//! The C++ class is the process-wide delegate that the browser implements. It is
//! the trait [`AssistantBrowserDelegate`]. The singleton of the C++ class is a
//! thread-local weak reference, set by [`register`] and cleared by
//! [`unregister`], which take the place of the constructor and the destructor.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use url_s2::gurl::GURL;

use crate::one_shot_event::OneShotEvent;

/// `AssistantBrowserDelegate::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantBrowserDelegateError {
    ProfileNotReady,
    WebAppProviderNotReadyToRead,
    NewEntryPointNotEnabled,
    NewEntryPointNotFound,
    NonGoogleChromeBuild,
}

/// `ash::assistant::AssistantBrowserDelegate`: the main interface implemented in
/// the browser to provide dependencies to `ash::assistant::Service`.
pub trait AssistantBrowserDelegate {
    /// Opens the specified `url` in a new browser tab. Special handling is applied
    /// to OS Settings url which may cause deviation from this behavior.
    fn open_url(&self, url: GURL);

    /// Returns true if a primary profile is eligible for the Assistant new entry
    /// point. An error might be returned if this is read before
    /// [`Self::on_is_new_entry_point_eligible_ready`] is signaled.
    fn is_new_entry_point_eligible_for_primary_profile(
        &self,
    ) -> Result<bool, AssistantBrowserDelegateError>;

    /// The event that is signaled when the eligibility of the new entry point is
    /// ready to read. Its initialization is asynchronous, so an early read of
    /// [`Self::is_new_entry_point_eligible_for_primary_profile`] can return an error.
    fn on_is_new_entry_point_eligible_ready(&self) -> &OneShotEvent;

    /// Opens the new entry point.
    fn open_new_entry_point(&self);

    /// Returns the name of the new entry point. `None` is returned for any error
    /// case, for example when the new entry point is not installed.
    fn get_new_entry_point_name(&self) -> Option<String>;
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn AssistantBrowserDelegate>>> =
        const { RefCell::new(None) };
}

/// `AssistantBrowserDelegate::Get()`: the delegate of this thread, if one is
/// registered and alive.
///
/// # Panics
///
/// Debug builds panic when none is registered, as the C++ `DCHECK` does.
pub fn get() -> Option<Rc<dyn AssistantBrowserDelegate>> {
    let instance = INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade));
    debug_assert!(instance.is_some());
    instance
}

/// The constructor of `AssistantBrowserDelegate`: makes `delegate` the instance
/// of this thread.
///
/// # Panics
///
/// Debug builds panic when another delegate is registered, as the C++ `DCHECK`
/// does.
pub fn register(delegate: &Rc<dyn AssistantBrowserDelegate>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        debug_assert!(instance.as_ref().and_then(Weak::upgrade).is_none());
        *instance = Some(Rc::downgrade(delegate));
    });
}

/// The destructor of `AssistantBrowserDelegate`: clears the instance of this
/// thread, which must be `delegate`.
///
/// # Panics
///
/// Debug builds panic when `delegate` is not the registered instance, as the C++
/// `DCHECK` does.
pub fn unregister(delegate: &Rc<dyn AssistantBrowserDelegate>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        let is_same = instance
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|current| Rc::ptr_eq(&current, delegate));
        debug_assert!(is_same);
        *instance = None;
    });
}
