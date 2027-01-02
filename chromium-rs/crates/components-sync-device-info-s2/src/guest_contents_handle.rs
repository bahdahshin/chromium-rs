// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/guest_contents/browser/guest_contents_handle.h` and `.cc`: a
//! handle for a guest WebContents, found again by its ID.
//!
//! The C++ class is a `WebContentsUserData` and a `WebContentsObserver`. Here
//! the handle is user data of the guest, and the embedder calls
//! [`GuestContentsHandle::web_contents_destroyed`] in place of the observer.
//! The content operations that the C++ calls on the WebContents are the trait
//! [`GuestWebContents`].

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::token::{SystemRandom, UnguessableToken};
use content_public_s3::web_contents_user_data::{
    from_web_contents, user_data_key, WebContentsUserDataHost,
};

#[cfg(test)]
mod tests;

/// `guest_contents::GuestId`.
pub type GuestId = UnguessableToken;

/// The WebContents operations that the handle needs. The outer WebContents
/// keeps its inner WebContents without owning them, so it holds them by
/// `Weak` reference, as the C++ keeps raw pointers.
pub trait GuestWebContents: WebContentsUserDataHost + Sized + 'static {
    /// `content::RenderFrameHost`.
    type RenderFrameHost;

    /// `WebContents::FromRenderFrameHost()`.
    fn from_render_frame_host(rfh: &Self::RenderFrameHost) -> Option<Rc<Self>>;

    /// `GetOuterWebContents()`.
    fn outer_web_contents(&self) -> Option<Rc<Self>>;

    /// `outer->AttachUnownedInnerWebContents(..., inner, rfh)`.
    fn attach_unowned_inner_web_contents(
        outer: &Rc<Self>,
        inner: &Rc<Self>,
        rfh: &Self::RenderFrameHost,
    );

    /// `outer->DetachUnownedInnerWebContents(..., inner)`.
    fn detach_unowned_inner_web_contents(outer: &Rc<Self>, inner: &Rc<Self>);

    /// `GetInnerWebContents()`. Only the contents that are still alive.
    fn inner_web_contents(&self) -> Vec<Rc<Self>>;
}

/// Why [`GuestContentsHandle::attach_to_outer_web_contents`] did not attach.
/// The C++ code has `CHECK`s for these, which crash the process; here they are
/// returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachError {
    /// The guest is already attached to an outer WebContents.
    AlreadyAttached,
    /// The frame does not belong to any WebContents.
    NoOuterWebContents,
    /// The guest is no longer alive.
    GuestGone,
}

thread_local! {
    /// `GetGuestContentsMap()`. The handles are owned by their WebContents, so
    /// the map holds them weakly, and a dead handle is not found.
    static GUEST_CONTENTS_MAP: RefCell<BTreeMap<GuestId, Weak<dyn Any>>> =
        RefCell::default();
}

/// `guest_contents::GuestContentsHandle`.
pub struct GuestContentsHandle<W: GuestWebContents> {
    /// `id_`.
    id: GuestId,
    /// The guest WebContents, which owns this handle.
    web_contents: Weak<W>,
}

impl<W: GuestWebContents> GuestContentsHandle<W> {
    /// `GuestContentsHandle::CreateForWebContents()`: attaches a handle to
    /// `web_contents`, unless it has one already. Returns the handle.
    pub fn create_for_web_contents(web_contents: &Rc<W>) -> Option<Rc<Self>> {
        if let Some(existing) = Self::from_web_contents(web_contents) {
            return Some(existing);
        }
        let handle = Rc::new(Self {
            id: UnguessableToken::create(&SystemRandom),
            web_contents: Rc::downgrade(web_contents),
        });
        GUEST_CONTENTS_MAP.with(|map| {
            let mut map = map.borrow_mut();
            // CHECK(!GetGuestContentsMap().contains(id_)).
            let previous = map.insert(handle.id, Rc::downgrade(&handle) as Weak<dyn Any>);
            debug_assert!(previous.is_none(), "guest id is already in use");
        });
        web_contents.set_user_data(user_data_key::<Self>(), Rc::clone(&handle) as Rc<dyn Any>);
        Some(handle)
    }

    /// `GuestContentsHandle::FromWebContents()`.
    pub fn from_web_contents(web_contents: &W) -> Option<Rc<Self>> {
        from_web_contents::<Self, W>(web_contents)
    }

    /// `GuestContentsHandle::FromID()`: the handle of the guest with `id`, if
    /// that guest is alive.
    pub fn from_id(id: GuestId) -> Option<Rc<Self>> {
        GUEST_CONTENTS_MAP.with(|map| {
            let weak = map.borrow().get(&id)?.clone();
            weak.upgrade()?.downcast::<Self>().ok()
        })
    }

    /// `id()`.
    pub fn id(&self) -> GuestId {
        self.id
    }

    /// `AttachToOuterWebContents(outer_delegate_frame)`: makes the guest an
    /// inner WebContents of the outer WebContents of `outer_delegate_frame`.
    pub fn attach_to_outer_web_contents(
        &self,
        outer_delegate_frame: &W::RenderFrameHost,
    ) -> Result<(), AttachError> {
        let guest = self.web_contents.upgrade().ok_or(AttachError::GuestGone)?;
        if guest.outer_web_contents().is_some() {
            return Err(AttachError::AlreadyAttached);
        }
        let outer = W::from_render_frame_host(outer_delegate_frame)
            .ok_or(AttachError::NoOuterWebContents)?;
        W::attach_unowned_inner_web_contents(&outer, &guest, outer_delegate_frame);
        debug_assert!(
            guest
                .outer_web_contents()
                .is_some_and(|attached| Rc::ptr_eq(&attached, &outer)),
            "CHECK_EQ(GetOuterWebContents(), outer_web_contents)"
        );
        Ok(())
    }

    /// `DetachFromOuterWebContents()`: does nothing when the guest is not
    /// attached.
    pub fn detach_from_outer_web_contents(&self) {
        let Some(guest) = self.web_contents.upgrade() else {
            return;
        };
        if let Some(outer) = guest.outer_web_contents() {
            W::detach_unowned_inner_web_contents(&outer, &guest);
        }
    }

    /// `WebContentsDestroyed()`: the guest is going away, so it is detached.
    pub fn web_contents_destroyed(&self) {
        self.detach_from_outer_web_contents();
    }
}

impl<W: GuestWebContents> Drop for GuestContentsHandle<W> {
    /// `~GuestContentsHandle()`: removes the handle from the map.
    fn drop(&mut self) {
        GUEST_CONTENTS_MAP.with(|map| {
            map.borrow_mut().remove(&self.id);
        });
    }
}
