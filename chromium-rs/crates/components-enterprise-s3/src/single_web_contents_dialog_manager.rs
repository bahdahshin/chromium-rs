// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_modal/single_web_contents_dialog_manager.h`.
//!
//! The platform window and the dialog host are associated types: the window
//! is a `gfx::NativeWindow` on each system, and the host is not in any crate.

/// `SingleWebContentsDialogManagerDelegate`: the callbacks from a single
/// dialog manager to the web contents modal manager.
pub trait SingleWebContentsDialogManagerDelegate {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `gfx::NativeWindow`.
    type Window;

    /// `GetWebContents()`.
    fn get_web_contents(&self) -> &Self::WebContents;

    /// `WillClose()`: the dialog is closing. The native manager is deleted
    /// before the end of this call.
    fn will_close(&mut self, dialog: Self::Window);
}

/// `SingleWebContentsDialogManager`: the platform UI of one web contents modal
/// dialog. Each object manages a single dialog window.
pub trait SingleWebContentsDialogManager {
    /// `gfx::NativeWindow`.
    type Window;
    /// `web_modal::WebContentsModalDialogHost`.
    type DialogHost: ?Sized;

    /// `Show()`: makes the dialog visible. Only one dialog is shown at a time
    /// per tab.
    fn show(&mut self);

    /// `Hide()`: hides the dialog without closing it.
    fn hide(&mut self);

    /// `Close()`: closes the dialog. If this causes `will_close` on the
    /// delegate, the manager is deleted at the end of that call.
    fn close(&mut self);

    /// `Focus()`: sets focus on the dialog.
    fn focus(&mut self);

    /// `Pulse()`: runs a pulse animation for the dialog.
    fn pulse(&mut self);

    /// `HostChanged()`: the host view of the dialog changed.
    fn host_changed(&mut self, new_host: &Self::DialogHost);

    /// `dialog()`: the dialog under management.
    fn dialog(&self) -> Self::Window;

    /// `IsActive()`: true when the dialog is the active window.
    fn is_active(&self) -> bool;
}
