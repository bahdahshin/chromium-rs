// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_modal/web_contents_modal_dialog_manager_delegate.{h,cc}`.
//!
//! The C++ class has default implementations of its virtual methods. Here they
//! are default methods of a trait. The web contents and the dialog host are
//! associated types, because the host is not in any crate.

/// `WebContentsModalDialogManagerDelegate`.
pub trait WebContentsModalDialogManagerDelegate {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `web_modal::WebContentsModalDialogHost`.
    type DialogHost: ?Sized;

    /// `SetWebContentsBlocked()`: a web contents is blocked while a dialog is
    /// shown. The default does nothing.
    fn set_web_contents_blocked(&mut self, _web_contents: &Self::WebContents, _blocked: bool) {}

    /// `GetWebContentsModalDialogHost()`: the host that positions the dialogs.
    /// The default is none.
    fn get_web_contents_modal_dialog_host(
        &self,
        _web_contents: &Self::WebContents,
    ) -> Option<&Self::DialogHost> {
        None
    }

    /// `IsWebContentsVisible()`. The default is visible.
    fn is_web_contents_visible(&self, _web_contents: &Self::WebContents) -> bool {
        true
    }
}
