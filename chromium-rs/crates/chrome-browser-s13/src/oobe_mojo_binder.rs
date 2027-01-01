// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/screens/oobe_mojo_binder.h`.
//!
//! `OobeMojoBinder` holds the receiver of a page handler, and for a page, a
//! remote to the page and the receiver of the page that is passed on to the
//! renderer. The C++ class has two specialisations. The one with one parameter
//! is `OobeMojoBinder<PageHandler>` (`OobeMojoBinder::new`). The one with two
//! parameters is `OobeMojoBinderWithPage<PageHandler, Page>`.
//!
//! The C++ raw pointer to the page handler is an `Rc`. `PassPagePendingReceiver
//! WithCallback` passes `None` on the second call, where C++ passes a receiver
//! that is already moved out.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, Receiver, Remote};

/// `OobeMojoBinder<PageHandler>`: binds the receiver of the page handler once.
pub struct OobeMojoBinder<PageHandler: ?Sized + 'static> {
    page_handler: Rc<PageHandler>,
    page_handler_receiver: Option<Receiver<PageHandler>>,
}

impl<PageHandler: ?Sized + 'static> OobeMojoBinder<PageHandler> {
    /// Creates a binder that delivers the calls to `page_handler`.
    pub fn new(page_handler: Rc<PageHandler>) -> Self {
        Self {
            page_handler,
            page_handler_receiver: None,
        }
    }

    /// Binds the receiver of the page handler.
    ///
    /// # Panics
    ///
    /// Panics if the receiver is already bound (`CHECK(!is_bound())`).
    pub fn bind_page_handler_receiver(&mut self, pending_receiver: PendingReceiver<PageHandler>) {
        assert!(self.page_handler_receiver.is_none());
        self.page_handler_receiver = Some(pending_receiver.bind(Rc::clone(&self.page_handler)));
    }
}

/// `OobeMojoBinder<PageHandler, Page>`: the page handler, and the page.
pub struct OobeMojoBinderWithPage<PageHandler: ?Sized + 'static, Page: ?Sized + 'static> {
    page_handler: Rc<PageHandler>,
    page_pending_receiver: Option<PendingReceiver<Page>>,
    page_remote: Remote<Page>,
    page_handler_receiver: Option<Receiver<PageHandler>>,
}

impl<PageHandler: ?Sized + 'static, Page: ?Sized + 'static>
    OobeMojoBinderWithPage<PageHandler, Page>
{
    /// Creates a binder. The pipe to the page is created on `queue`, and the
    /// remote is bound to one end of it.
    pub fn new(page_handler: Rc<PageHandler>, queue: &TaskQueue) -> Self {
        let (pending_remote, pending_receiver) = pipe::<Page>(queue);
        Self {
            page_handler,
            page_pending_receiver: Some(pending_receiver),
            page_remote: pending_remote.bind(),
            page_handler_receiver: None,
        }
    }

    /// Binds the receiver of the page handler.
    ///
    /// # Panics
    ///
    /// Panics if the receiver is already bound (`CHECK(!is_bound())`).
    pub fn bind_page_handler_receiver(&mut self, pending_receiver: PendingReceiver<PageHandler>) {
        assert!(self.page_handler_receiver.is_none());
        self.page_handler_receiver = Some(pending_receiver.bind(Rc::clone(&self.page_handler)));
    }

    /// The remote to the page.
    pub fn get_remote(&self) -> &Remote<Page> {
        &self.page_remote
    }

    /// Passes the receiver of the page to `callback`. The receiver is moved
    /// out, so a second call passes `None`.
    pub fn pass_page_pending_receiver_with_callback(
        &mut self,
        callback: impl FnOnce(Option<PendingReceiver<Page>>),
    ) {
        callback(self.page_pending_receiver.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Handler {}

    trait Page {}

    struct Impl;

    impl Handler for Impl {}

    #[test]
    fn page_receiver_is_passed_once() {
        let queue = TaskQueue::default();
        let mut binder =
            OobeMojoBinderWithPage::<dyn Handler, dyn Page>::new(Rc::new(Impl), &queue);
        let mut passed = 0;
        binder.pass_page_pending_receiver_with_callback(|receiver| {
            assert!(receiver.is_some());
            passed += 1;
        });
        binder.pass_page_pending_receiver_with_callback(|receiver| {
            assert!(receiver.is_none());
            passed += 1;
        });
        assert_eq!(passed, 2);
    }

    #[test]
    fn page_handler_receiver_binds_once() {
        let queue = TaskQueue::default();
        let mut binder = OobeMojoBinder::<dyn Handler>::new(Rc::new(Impl));
        let (_remote, receiver) = pipe::<dyn Handler>(&queue);
        binder.bind_page_handler_receiver(receiver);
        assert!(binder.page_handler_receiver.is_some());
    }

    #[test]
    #[should_panic]
    fn second_bind_panics() {
        let queue = TaskQueue::default();
        let mut binder = OobeMojoBinder::<dyn Handler>::new(Rc::new(Impl));
        let (_remote_a, receiver_a) = pipe::<dyn Handler>(&queue);
        let (_remote_b, receiver_b) = pipe::<dyn Handler>(&queue);
        binder.bind_page_handler_receiver(receiver_a);
        binder.bind_page_handler_receiver(receiver_b);
    }
}
