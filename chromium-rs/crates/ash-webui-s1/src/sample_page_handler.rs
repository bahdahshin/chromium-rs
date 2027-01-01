// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/sample_system_web_app_ui/sample_page_handler.{h,cc}`.
//!
//! The Mojo interfaces of `sample_system_web_app_ui.mojom` have no crate, so
//! [`PageHandlerInterface`] (`PageHandler`) and [`PageInterface`] (`Page`) are
//! written here with their methods. The two child interfaces have no methods,
//! and are marker traits.
//!
//! `base::OneShotEvent` has no crate either; it is [`OneShotEvent`] below.
//!
//! The C++ `PageHandler` owns its `mojo::Receiver`, so the receiver is bound to
//! a [`ReceiverTarget`] that holds a `Weak` to the handler, which avoids a cycle.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};

/// `mojom::sample_swa::ChildUntrustedPage`.
pub trait ChildUntrustedPage {}

/// `mojom::sample_swa::ParentTrustedPage`.
pub trait ParentTrustedPage {}

/// `mojom::sample_swa::Preferences`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub background: String,
    pub foreground: String,
}

/// `mojom::sample_swa::PageHandler`: the calls that the page makes.
pub trait PageHandlerInterface {
    /// `GetPreferences`: calls `callback` with the preferences.
    fn get_preferences(&self, callback: Box<dyn FnOnce(Preferences)>);

    /// `Send`: the page sends `message` to the browser process.
    fn send(&self, message: &str);

    /// `DoSomething`: the page asks the handler to do some work.
    fn do_something(&self);
}

/// `mojom::sample_swa::Page`: the calls that the handler makes to the page.
pub trait PageInterface {
    /// `OnEventOccurred`.
    fn on_event_occurred(&self, message: &str);

    /// `CreateParentPage`: the page binds the child page's pipes in JavaScript.
    fn create_parent_page(
        &self,
        child_untrusted_page: PendingRemote<dyn ChildUntrustedPage>,
        parent_trusted_page: PendingReceiver<dyn ParentTrustedPage>,
    );
}

/// `base::OneShotEvent`: runs the callbacks that are posted to it once it is
/// signaled. A callback posted after the signal is run at once, on the queue.
struct OneShotEvent {
    queue: TaskQueue,
    signaled: Cell<bool>,
    pending: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl OneShotEvent {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            signaled: Cell::new(false),
            pending: RefCell::new(Vec::new()),
        }
    }

    /// `Signal`: later calls have no effect.
    fn signal(&self) {
        if self.signaled.replace(true) {
            return;
        }
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        for callback in pending {
            self.queue.post(callback);
        }
    }

    /// `Post`: runs `callback` after the signal.
    fn post(&self, callback: impl FnOnce() + 'static) {
        if self.signaled.get() {
            self.queue.post(callback);
        } else {
            self.pending.borrow_mut().push(Box::new(callback));
        }
    }
}

/// `ash::PageHandler`.
pub struct PageHandler {
    queue: TaskQueue,
    weak_self: Weak<PageHandler>,
    receiver: RefCell<Option<Receiver<dyn PageHandlerInterface>>>,
    page: RefCell<Option<Remote<dyn PageInterface>>>,
    message: RefCell<String>,
    on_page_handler_bound: OneShotEvent,
}

/// The target of the `mojo::Receiver`. It holds a `Weak` to the handler, so that
/// the receiver does not keep the handler alive.
struct ReceiverTarget(Weak<PageHandler>);

impl PageHandlerInterface for ReceiverTarget {
    fn get_preferences(&self, callback: Box<dyn FnOnce(Preferences)>) {
        if let Some(handler) = self.0.upgrade() {
            handler.get_preferences(callback);
        }
    }

    fn send(&self, message: &str) {
        if let Some(handler) = self.0.upgrade() {
            handler.send(message);
        }
    }

    fn do_something(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.do_something();
        }
    }
}

impl PageHandler {
    /// `PageHandler()`. `queue` is the sequence that the handler runs on.
    pub fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            queue: queue.clone(),
            weak_self: weak_self.clone(),
            receiver: RefCell::new(None),
            page: RefCell::new(None),
            message: RefCell::new(String::new()),
            on_page_handler_bound: OneShotEvent::new(queue),
        })
    }

    /// `BindInterface`: binds the handler to `pending_receiver`, and the page to
    /// `pending_page`, then signals that the handler is bound.
    pub fn bind_interface(
        &self,
        pending_receiver: PendingReceiver<dyn PageHandlerInterface>,
        pending_page: PendingRemote<dyn PageInterface>,
    ) {
        let target: Rc<dyn PageHandlerInterface> = Rc::new(ReceiverTarget(self.weak_self.clone()));
        *self.receiver.borrow_mut() = Some(pending_receiver.bind(target));
        *self.page.borrow_mut() = Some(pending_page.bind());
        self.on_page_handler_bound.signal();
    }

    /// `PageHandler::message_`: the last message that the page sent.
    pub fn message(&self) -> String {
        self.message.borrow().clone()
    }

    /// `OnSomethingDone`: tells the page that the work is done.
    fn on_something_done(&self) {
        if let Some(page) = self.page.borrow().as_ref() {
            page.call(|page| page.on_event_occurred("DoSomething is done"));
        }
    }

    /// `BindChildPageInJavaScript`: asks the page to bind the child's pipes.
    fn bind_child_page_in_java_script(
        &self,
        child_trusted_page: PendingRemote<dyn ChildUntrustedPage>,
        parent_trusted_page: PendingReceiver<dyn ParentTrustedPage>,
    ) {
        if let Some(page) = self.page.borrow().as_ref() {
            page.call(move |page| {
                page.create_parent_page(child_trusted_page, parent_trusted_page);
            });
        }
    }

    /// `CreateParentPage`: binds the child page's pipes in the page, once the
    /// handler is bound.
    pub fn create_parent_page(
        &self,
        child_trusted_page: PendingRemote<dyn ChildUntrustedPage>,
        parent_trusted_page: PendingReceiver<dyn ParentTrustedPage>,
    ) {
        let weak = self.weak_self.clone();
        self.on_page_handler_bound.post(move || {
            if let Some(handler) = weak.upgrade() {
                handler.bind_child_page_in_java_script(child_trusted_page, parent_trusted_page);
            }
        });
    }
}

impl PageHandlerInterface for PageHandler {
    /// Returns hardcoded preferences. A real application would read them with
    /// the preference APIs.
    fn get_preferences(&self, callback: Box<dyn FnOnce(Preferences)>) {
        callback(Preferences {
            background: "#ffffff".to_owned(),
            foreground: "#000000".to_owned(),
        });
    }

    fn send(&self, message: &str) {
        *self.message.borrow_mut() = message.to_owned();
        // A real application would do something with the received value.
    }

    /// Pretends to do some work: the work is posted, and its reply tells the
    /// page that it is done. The reply holds a `Weak` to the handler.
    fn do_something(&self) {
        let weak = self.weak_self.clone();
        let reply_queue = self.queue.clone();
        self.queue.post(move || {
            // Do some work here.
            reply_queue.post(move || {
                if let Some(handler) = weak.upgrade() {
                    handler.on_something_done();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::pipe;

    /// The page of the test: it records what the handler sends it.
    #[derive(Default)]
    struct FakePage {
        events: RefCell<Vec<String>>,
        parent_pages: Cell<usize>,
    }

    impl PageInterface for FakePage {
        fn on_event_occurred(&self, message: &str) {
            self.events.borrow_mut().push(message.to_owned());
        }

        fn create_parent_page(
            &self,
            _child_untrusted_page: PendingRemote<dyn ChildUntrustedPage>,
            _parent_trusted_page: PendingReceiver<dyn ParentTrustedPage>,
        ) {
            self.parent_pages.set(self.parent_pages.get() + 1);
        }
    }

    /// Connects a handler to a page, and keeps the page's receiver alive.
    struct Setup {
        queue: TaskQueue,
        handler: Rc<PageHandler>,
        handler_remote: Remote<dyn PageHandlerInterface>,
        page: Rc<FakePage>,
        _page_receiver: Receiver<dyn PageInterface>,
    }

    impl Setup {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let handler = PageHandler::new(queue.clone());
            let (handler_pending_remote, handler_pending_receiver) =
                pipe::<dyn PageHandlerInterface>(&queue);
            let (page_pending_remote, page_pending_receiver) = pipe::<dyn PageInterface>(&queue);
            let page = Rc::new(FakePage::default());
            let page_receiver =
                page_pending_receiver.bind(Rc::clone(&page) as Rc<dyn PageInterface>);
            let handler_remote = handler_pending_remote.bind();
            handler.bind_interface(handler_pending_receiver, page_pending_remote);
            Self {
                queue,
                handler,
                handler_remote,
                page,
                _page_receiver: page_receiver,
            }
        }

        fn wait(&self) {
            self.queue.run_until_idle();
        }
    }

    #[test]
    fn get_preferences_returns_the_hardcoded_colours() {
        let setup = Setup::new();
        let got = Rc::new(RefCell::new(None));
        let got_in_callback = Rc::clone(&got);
        setup.handler_remote.call(move |handler| {
            handler.get_preferences(Box::new(move |preferences| {
                *got_in_callback.borrow_mut() = Some(preferences);
            }));
        });
        setup.wait();
        assert_eq!(
            Some(Preferences {
                background: "#ffffff".to_owned(),
                foreground: "#000000".to_owned(),
            }),
            *got.borrow()
        );
    }

    #[test]
    fn send_keeps_the_message() {
        let setup = Setup::new();
        setup.handler_remote.call(|handler| handler.send("hello"));
        setup.wait();
        assert_eq!("hello", setup.handler.message());
    }

    #[test]
    fn do_something_tells_the_page_when_it_is_done() {
        let setup = Setup::new();
        setup.handler_remote.call(|handler| handler.do_something());
        setup.wait();
        assert_eq!(
            vec!["DoSomething is done".to_owned()],
            *setup.page.events.borrow()
        );
    }

    #[test]
    fn create_parent_page_waits_for_the_handler_to_be_bound() {
        let queue = TaskQueue::default();
        let handler = PageHandler::new(queue.clone());
        let page = Rc::new(FakePage::default());
        let (page_pending_remote, page_pending_receiver) = pipe::<dyn PageInterface>(&queue);
        let _page_receiver = page_pending_receiver.bind(Rc::clone(&page) as Rc<dyn PageInterface>);

        let (child_remote, _child_receiver) = pipe::<dyn ChildUntrustedPage>(&queue);
        let (_parent_remote, parent_receiver) = pipe::<dyn ParentTrustedPage>(&queue);
        handler.create_parent_page(child_remote, parent_receiver);
        queue.run_until_idle();
        assert_eq!(0, page.parent_pages.get());

        let (handler_pending_remote, handler_pending_receiver) =
            pipe::<dyn PageHandlerInterface>(&queue);
        let _handler_remote = handler_pending_remote.bind();
        handler.bind_interface(handler_pending_receiver, page_pending_remote);
        queue.run_until_idle();
        assert_eq!(1, page.parent_pages.get());
    }
}
