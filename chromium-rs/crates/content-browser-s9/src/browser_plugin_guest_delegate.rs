// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_plugin_guest_delegate.h` and `.cc`.
//!
//! The class has virtual methods with default bodies, which become default
//! methods of the trait [`BrowserPluginGuestDelegate`]. The WebContents and
//! RenderFrameHost types are type parameters, since their traits have
//! associated types that must be named in a trait object.

use std::rc::Weak;

/// `content::BrowserPluginGuestDelegate`.
pub trait BrowserPluginGuestDelegate<W: ?Sized, F: ?Sized> {
    /// `CreateNewGuestWindow(create_params)`. The default is `NOTREACHED()`,
    /// so a guest that can open windows must override it.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` ends the process.
    fn create_new_guest_window(&self, _create_params: &dyn std::any::Any) -> Option<Box<W>> {
        unreachable!("NOTREACHED: CreateNewGuestWindow is not implemented by this guest delegate")
    }

    /// `GetOwnerWebContents()`: the WebContents that currently owns this guest.
    /// The default is `nullptr`.
    fn get_owner_web_contents(&self) -> Option<&W> {
        None
    }

    /// `GetProspectiveOuterDocument()`: the RenderFrameHost that owns this guest
    /// but has not yet attached it. The default is `nullptr`.
    fn get_prospective_outer_document(&self) -> Option<&F> {
        None
    }

    /// `GetGuestDelegateWeakPtr()`. The default is `NOTREACHED()`.
    ///
    /// # Panics
    ///
    /// The default panics, as the C++ `NOTREACHED()` ends the process.
    fn get_guest_delegate_weak_ptr(&self) -> Weak<dyn BrowserPluginGuestDelegate<W, F>> {
        unreachable!(
            "NOTREACHED: GetGuestDelegateWeakPtr is not implemented by this guest delegate"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A guest delegate that overrides nothing.
    struct PlainGuest;

    impl BrowserPluginGuestDelegate<u8, u16> for PlainGuest {}

    #[test]
    fn owner_and_prospective_outer_document_default_to_none() {
        let guest = PlainGuest;
        assert!(guest.get_owner_web_contents().is_none());
        assert!(guest.get_prospective_outer_document().is_none());
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn create_new_guest_window_default_is_not_reached() {
        let _ = PlainGuest.create_new_guest_window(&());
    }
}
