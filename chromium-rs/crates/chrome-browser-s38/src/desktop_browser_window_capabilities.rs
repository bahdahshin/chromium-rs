// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/desktop_browser_window_capabilities.h`.
//!
//! The header declares the class. Its methods are defined in a `.cc` that is not
//! in this slice, so the methods are a trait here, which the implementation
//! provides. The `From` functions depend on the browser window and its user
//! data, which are not ported, so they have no port here.

use ui_gfx_s1::geometry::Size;

/// `DesktopBrowserWindowCapabilities`: a collection of capabilities related to
/// desktop browser windows. Most functionality should go on this class, rather
/// than being exposed on `BrowserWindowInterface`.
pub trait DesktopBrowserWindowCapabilities {
    /// Returns true if the browser window is visible on the screen.
    fn is_visible_on_screen(&self) -> bool;

    /// See `Browser::IsAttemptingToCloseBrowser()` for more details.
    fn is_attempting_to_close_browser(&self) -> bool;

    /// Returns the size of `WebContents` in the browser. This may be called
    /// before the `TabStripModel` has an active tab. Returns the size of the
    /// active `WebContents` if in a split view.
    fn get_contents_size(&self) -> Size;

    /// Changes the blocked state of `web_contents`. WebContentses are considered
    /// blocked while displaying a web contents modal dialog. During that time
    /// renderer host will ignore any UI interaction within WebContents outside of
    /// the currently displaying dialog.
    ///
    /// Note that this is a duplicate of the same method in
    /// `WebContentsModalDialogManagerDelegate`. This is because there are two ways
    /// to open tab-modal dialogs, either via TabDialogManager or via
    /// //components/web_modal. See crbug.com/377820808.
    fn set_web_contents_blocked<W: ?Sized>(&mut self, web_contents: &W, blocked: bool);

    /// Returns true if keyboard lock should be allowed for the given inner
    /// WebContents hosted in this window. Currently only returns true for tab
    /// WebContents in WebUI browser windows.
    fn allow_keyboard_lock_for_inner_contents<W: ?Sized>(&self, web_contents: &W) -> bool;
}
