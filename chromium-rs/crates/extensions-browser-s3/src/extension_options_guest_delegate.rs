// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/guest_view/extension_options/extension_options_guest_delegate.{h,cc}`.
//!
//! The C++ base class stores the guest and has two pure virtual methods. Here
//! the trait has those two methods, and the implementor stores the guest and
//! returns it from [`ExtensionOptionsGuestDelegate::extension_options_guest`].
//! The browser types are associated types.

/// A callback that gets the navigation handle of a new tab.
pub type NavigationHandleCallback<N> = Box<dyn FnOnce(&mut N)>;

/// Communication between the extension options guest and the browser.
pub trait ExtensionOptionsGuestDelegate {
    /// `ExtensionOptionsGuest`. The guest is not owned by the delegate.
    type Guest: ?Sized;
    /// `content::RenderFrameHost`.
    type RenderFrameHost: ?Sized;
    /// `content::ContextMenuParams`.
    type ContextMenuParams: ?Sized;
    /// `content::OpenURLParams`.
    type OpenUrlParams: ?Sized;
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `content::NavigationHandle`.
    type NavigationHandle: ?Sized;

    /// Shows the context menu of the guest. `render_frame_host` is the frame
    /// that asks for the menu; it is not always the focused frame. Returns
    /// true if the menu was handled.
    fn handle_context_menu(
        &mut self,
        render_frame_host: &mut Self::RenderFrameHost,
        params: &Self::ContextMenuParams,
    ) -> bool;

    /// Opens the URL of `params` in a new tab. `navigation_handle_callback`
    /// gets the navigation handle. Returns the new web contents, if any.
    fn open_url_in_new_tab(
        &mut self,
        params: &Self::OpenUrlParams,
        navigation_handle_callback: NavigationHandleCallback<Self::NavigationHandle>,
    ) -> Option<&mut Self::WebContents>;

    /// The guest that this delegate serves.
    fn extension_options_guest(&self) -> &Self::Guest;
}
