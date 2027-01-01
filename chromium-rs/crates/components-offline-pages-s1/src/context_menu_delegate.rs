// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/renderer_context_menu/context_menu_delegate.h` and `.cc`.
//!
//! The C++ constructor stores the delegate in the user data of the web
//! contents, and the user data keeps a non-owning pointer back to it. Here the
//! delegate is an `Rc`, and the user data keeps a `Weak` to it.
//!
//! Each delegate is attached with [`ContextMenuDelegateBase::attach`], which
//! does what the C++ constructor does.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use content_public_s3::web_contents_user_data::WebContentsUserDataHost;

/// The web contents that a delegate belongs to. It is cleared when the web
/// contents are destroyed, or when the delegate is destroyed.
type WebContentsLink = Rc<RefCell<Option<Weak<dyn WebContentsUserDataHost>>>>;

/// `ContextMenuDelegate`: builds and shows the context menu of a web contents.
pub trait ContextMenuDelegate: Any {
    /// `RenderViewContextMenuBase`.
    type Menu;
    /// `content::RenderFrameHost`.
    type FrameHost;
    /// `content::ContextMenuParams`.
    type Params;

    /// The state that the base class keeps.
    fn base(&self) -> &ContextMenuDelegateBase;

    /// Builds and returns a context menu for a context specified by `params`.
    /// `render_frame_host` is the frame where the context menu was opened.
    fn build_menu(
        &self,
        render_frame_host: &Self::FrameHost,
        params: &Self::Params,
    ) -> Box<Self::Menu>;

    /// Asynchronous version of `build_menu`. Use it when the clipboard state
    /// needs to be updated before building the menu.
    fn build_menu_async(
        &self,
        render_frame_host: &Self::FrameHost,
        params: &Self::Params,
        callback: Box<dyn FnOnce(Box<Self::Menu>)>,
    );

    /// Displays the context menu.
    fn show_menu(&self, menu: Box<Self::Menu>);
}

/// `ContextMenuDelegate`'s own state: the web contents it belongs to.
#[derive(Default)]
pub struct ContextMenuDelegateBase {
    web_contents: WebContentsLink,
}

/// The user data that the web contents hold for the delegate.
struct ContextMenuDelegateUserData {
    /// The delegate, which is not owned here. `None` once it is destroyed.
    menu_delegate: RefCell<Option<Weak<dyn Any>>>,
    /// The web contents link of the delegate, to clear it when this data goes.
    delegate_web_contents: Weak<RefCell<Option<Weak<dyn WebContentsUserDataHost>>>>,
}

impl ContextMenuDelegateUserData {
    /// `ContextMenuDelegateUserData(menu_delegate)`.
    fn new(menu_delegate: Weak<dyn Any>, delegate_web_contents: &WebContentsLink) -> Self {
        Self {
            menu_delegate: RefCell::new(Some(menu_delegate)),
            delegate_web_contents: Rc::downgrade(delegate_web_contents),
        }
    }

    /// `menu_delegate()`: the delegate, if it still exists.
    fn menu_delegate(&self) -> Option<Rc<dyn Any>> {
        self.menu_delegate.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `ClearDelegate()`.
    fn clear_delegate(&self) {
        *self.menu_delegate.borrow_mut() = None;
    }
}

impl Drop for ContextMenuDelegateUserData {
    /// `~ContextMenuDelegateUserData()`: clears the web contents of the
    /// delegate, if the delegate is still there.
    fn drop(&mut self) {
        if self.menu_delegate().is_some() {
            if let Some(link) = self.delegate_web_contents.upgrade() {
                *link.borrow_mut() = None;
            }
        }
    }
}

/// The key of the user data, `kMenuDelegateUserDataKey`.
fn user_data_key() -> TypeId {
    TypeId::of::<ContextMenuDelegateUserData>()
}

impl ContextMenuDelegateBase {
    /// `ContextMenuDelegate(web_contents)`: makes `delegate` the menu delegate
    /// of `web_contents`.
    pub fn attach<D, W>(delegate: &Rc<D>, web_contents: &Rc<W>)
    where
        D: ContextMenuDelegate + 'static,
        W: WebContentsUserDataHost + 'static,
    {
        let link = Rc::clone(&delegate.base().web_contents);
        let shared_contents: Rc<dyn WebContentsUserDataHost> = web_contents.clone();
        *link.borrow_mut() = Some(Rc::downgrade(&shared_contents));
        let shared_delegate: Rc<dyn Any> = delegate.clone();
        let menu_delegate = Rc::downgrade(&shared_delegate);
        let user_data = ContextMenuDelegateUserData::new(menu_delegate, &link);
        web_contents.set_user_data(user_data_key(), Rc::new(user_data));
    }

    /// `ClearWebContents()`.
    pub fn clear_web_contents(&self) {
        *self.web_contents.borrow_mut() = None;
    }
}

impl Drop for ContextMenuDelegateBase {
    /// `~ContextMenuDelegate()`: tells the web contents that the delegate is
    /// gone.
    fn drop(&mut self) {
        let contents = self.web_contents.borrow().as_ref().and_then(Weak::upgrade);
        let Some(contents) = contents else {
            return;
        };
        let data = contents
            .get_user_data(user_data_key())
            .and_then(|data| data.downcast::<ContextMenuDelegateUserData>().ok());
        if let Some(data) = data {
            data.clear_delegate();
        }
    }
}

/// `ContextMenuDelegate::FromWebContents`: the delegate of type `D` that the
/// web contents hold, if there is one.
pub fn from_web_contents<D: ContextMenuDelegate + 'static>(
    web_contents: &dyn WebContentsUserDataHost,
) -> Option<Rc<D>> {
    let data = web_contents
        .get_user_data(user_data_key())?
        .downcast::<ContextMenuDelegateUserData>()
        .ok()?;
    data.menu_delegate()?.downcast::<D>().ok()
}
