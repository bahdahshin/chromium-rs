// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/weak_document_ptr.{h,cc}`.

use std::rc::{Rc, Weak};

/// `content::WeakDocumentPtr`: a pointer to a document that becomes null when
/// the frame is deleted or a cross-document navigation commits in the same
/// frame host.
///
/// Callers must handle `as_render_frame_host_if_valid` returning `None`.
pub struct WeakDocumentPtr<H: ?Sized> {
    weak_document: Option<Weak<H>>,
}

impl<H: ?Sized> WeakDocumentPtr<H> {
    /// The explicit constructor from a weak pointer. The C++ declares it
    /// private and befriends `RenderFrameHostImpl`; here the owner creates it.
    pub fn new(weak_rfh: Weak<H>) -> Self {
        Self {
            weak_document: Some(weak_rfh),
        }
    }

    /// `AsRenderFrameHostIfValid()`: the document, or `None` if it is gone.
    pub fn as_render_frame_host_if_valid(&self) -> Option<Rc<H>> {
        self.weak_document.as_ref().and_then(Weak::upgrade)
    }
}

impl<H: ?Sized> Default for WeakDocumentPtr<H> {
    /// The default constructor holds no document.
    fn default() -> Self {
        Self {
            weak_document: None,
        }
    }
}

impl<H: ?Sized> Clone for WeakDocumentPtr<H> {
    fn clone(&self) -> Self {
        Self {
            weak_document: self.weak_document.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_null() {
        let ptr = WeakDocumentPtr::<u32>::default();
        assert!(ptr.as_render_frame_host_if_valid().is_none());
    }

    #[test]
    fn returns_the_document_while_it_lives() {
        let document = Rc::new(7_u32);
        let ptr = WeakDocumentPtr::new(Rc::downgrade(&document));
        let got = ptr.as_render_frame_host_if_valid();
        assert!(got.is_some_and(|rfh| Rc::ptr_eq(&rfh, &document)));
    }

    #[test]
    fn becomes_null_when_the_document_is_deleted() {
        let document = Rc::new(7_u32);
        let ptr = WeakDocumentPtr::new(Rc::downgrade(&document));
        drop(document);
        assert!(ptr.as_render_frame_host_if_valid().is_none());
    }

    #[test]
    fn copies_refer_to_the_same_document() {
        let document = Rc::new(7_u32);
        let ptr = WeakDocumentPtr::new(Rc::downgrade(&document));
        let copy = ptr.clone();
        assert!(copy.as_render_frame_host_if_valid().is_some());
        drop(document);
        assert!(ptr.as_render_frame_host_if_valid().is_none());
        assert!(copy.as_render_frame_host_if_valid().is_none());
    }
}
