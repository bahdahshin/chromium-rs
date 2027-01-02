// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/webui_toolbar/webui_toolbar_drag_state.{h,cc}`.
//!
//! [`WebUIToolbarDragState`] is the user data of a `WebContents`, which records
//! whether a drag came from a renderer, and the URL of the drag. It uses the
//! [`WebContentsUserDataHost`] of `content-public-s3`, so the contents of a
//! drag are any type that implements that trait.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use content_public_s3::web_contents_user_data::{
    create_for_web_contents, from_web_contents, WebContentsUserDataHost,
};
use url_s2::gurl::GURL;

/// `webui_toolbar::WebUIToolbarDragState`.
pub struct WebUIToolbarDragState {
    drag_originated_from_renderer: Cell<bool>,
    drag_url: RefCell<Option<GURL>>,
}

impl WebUIToolbarDragState {
    fn new() -> Self {
        Self {
            drag_originated_from_renderer: Cell::new(false),
            drag_url: RefCell::new(None),
        }
    }

    /// `GetOrCreateForWebContents(contents)`.
    pub fn get_or_create_for_web_contents<W: WebContentsUserDataHost>(
        contents: &Rc<W>,
    ) -> Option<Rc<Self>> {
        create_for_web_contents::<Self, W>(contents, |_| Self::new());
        from_web_contents::<Self, W>(contents.as_ref())
    }

    /// `TakeDragOriginatedFromRenderer(contents)`: returns the flag, and clears
    /// it, so that it is read once per drop. Returns false for no contents, or
    /// no drag state.
    pub fn take_drag_originated_from_renderer<W: WebContentsUserDataHost>(
        contents: Option<&W>,
    ) -> bool {
        let Some(drag_state) = contents.and_then(from_web_contents::<Self, W>) else {
            return false;
        };
        drag_state.drag_originated_from_renderer.replace(false)
    }

    /// `TakeDragUrl(contents)`: returns the first URL of the drag, and clears it.
    /// Returns `None` for no contents, no drag state, or no URL.
    pub fn take_drag_url<W: WebContentsUserDataHost>(contents: Option<&W>) -> Option<GURL> {
        let drag_state = contents.and_then(from_web_contents::<Self, W>)?;
        let url = drag_state.drag_url.borrow_mut().take();
        url
    }

    /// `drag_originated_from_renderer()`.
    pub fn drag_originated_from_renderer(&self) -> bool {
        self.drag_originated_from_renderer.get()
    }

    /// `set_drag_originated_from_renderer(val)`.
    pub fn set_drag_originated_from_renderer(&self, val: bool) {
        self.drag_originated_from_renderer.set(val);
    }

    /// `drag_url()`.
    pub fn drag_url(&self) -> Option<GURL> {
        self.drag_url.borrow().clone()
    }

    /// `set_drag_url(url)`.
    pub fn set_drag_url(&self, url: Option<GURL>) {
        *self.drag_url.borrow_mut() = url;
    }
}
