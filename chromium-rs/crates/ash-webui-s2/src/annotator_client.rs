// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/annotator/public/cpp/annotator_client.{h,cc}`.
//!
//! The C++ class registers itself in its constructor. Here the caller makes
//! the client an `Rc<dyn AnnotatorClient>` and passes it to
//! [`AnnotatorClientRegistration::new`], which does the registration. Dropping
//! the registration clears it again.

use std::cell::RefCell;
use std::rc::Rc;

/// `ash::UntrustedAnnotatorPageHandlerImpl`, the page handler that the WebUI
/// owns. Its class is in another slice, so only its identity is used here.
pub trait UntrustedAnnotatorPageHandlerImpl {}

/// `ash::AnnotationsOverlayView`, the view that the annotator overlay widget
/// hosts. Its class is in another slice, so it is a marker trait here.
pub trait AnnotationsOverlayView {}

/// `ash::AnnotatorTool` from `ash/webui/annotator/public/mojom/annotator_structs.mojom`.
///
/// The mojom type is not in `chromium-mojom`, so the struct is ported here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnotatorTool {
    /// The name of the tool.
    pub tool: String,
    /// The colour of the tool.
    pub color: String,
    /// The size of the tool.
    pub size: i32,
}

/// `ash::AnnotatorClient`: the interface the annotator WebUI and its
/// controller use.
pub trait AnnotatorClient {
    /// Registers the page handler that is owned by the WebUI that contains the
    /// annotator.
    fn set_annotator_page_handler(&self, handler: &dyn UntrustedAnnotatorPageHandlerImpl);

    /// Resets the stored page handler if it is the one that is passed in.
    fn reset_annotator_page_handler(&self, handler: &dyn UntrustedAnnotatorPageHandlerImpl);

    /// Sets the tool inside the annotator WebUI.
    fn set_tool(&self, tool: &AnnotatorTool);

    /// Clears the contents of the annotator canvas.
    fn clear(&self);

    /// Creates the view that is the contents view of the overlay widget.
    fn create_annotations_overlay_view(&self) -> Box<dyn AnnotationsOverlayView>;
}

thread_local! {
    /// `g_instance`: the client that is registered on this thread.
    static INSTANCE: RefCell<Option<Rc<dyn AnnotatorClient>>> = const { RefCell::new(None) };
}

impl dyn AnnotatorClient {
    /// `AnnotatorClient::Get()`.
    ///
    /// # Panics
    ///
    /// Panics if no client is registered on this thread (`CHECK(g_instance)`).
    pub fn get() -> Rc<dyn AnnotatorClient> {
        let client = INSTANCE.with(|instance| instance.borrow().clone());
        match client {
            Some(client) => client,
            None => panic!("AnnotatorClient::Get() without a registered client"),
        }
    }

    /// `AnnotatorClient::HasInstance()`.
    pub fn has_instance() -> bool {
        INSTANCE.with(|instance| instance.borrow().is_some())
    }
}

/// Keeps an [`AnnotatorClient`] registered, as the C++ constructor and
/// destructor do.
pub struct AnnotatorClientRegistration {
    client: Rc<dyn AnnotatorClient>,
}

impl AnnotatorClientRegistration {
    /// Registers `client` as the instance that `AnnotatorClient::get()` returns.
    ///
    /// # Panics
    ///
    /// Panics if a client is already registered on this thread
    /// (`CHECK_EQ(g_instance, nullptr)`).
    pub fn new(client: Rc<dyn AnnotatorClient>) -> Self {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            assert!(slot.is_none(), "an AnnotatorClient is already registered");
            *slot = Some(Rc::clone(&client));
        });
        Self { client }
    }
}

impl Drop for AnnotatorClientRegistration {
    fn drop(&mut self) {
        // `CHECK_EQ(g_instance, this)`.
        let previous = INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let registered = slot
                .as_ref()
                .is_some_and(|c| std::ptr::addr_eq(Rc::as_ptr(c), Rc::as_ptr(&self.client)));
            assert!(registered, "the registered AnnotatorClient is another one");
            slot.take()
        });
        // Drop the previous value after the borrow has ended, since dropping
        // the client may run code that calls `AnnotatorClient::get()`.
        drop(previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeHandler;
    impl UntrustedAnnotatorPageHandlerImpl for FakeHandler {}

    struct FakeOverlay;
    impl AnnotationsOverlayView for FakeOverlay {}

    #[derive(Default)]
    struct FakeClient {
        clears: RefCell<u32>,
        last_tool: RefCell<Option<AnnotatorTool>>,
    }

    impl AnnotatorClient for FakeClient {
        fn set_annotator_page_handler(&self, _handler: &dyn UntrustedAnnotatorPageHandlerImpl) {}
        fn reset_annotator_page_handler(&self, _handler: &dyn UntrustedAnnotatorPageHandlerImpl) {}
        fn set_tool(&self, tool: &AnnotatorTool) {
            *self.last_tool.borrow_mut() = Some(tool.clone());
        }
        fn clear(&self) {
            *self.clears.borrow_mut() += 1;
        }
        fn create_annotations_overlay_view(&self) -> Box<dyn AnnotationsOverlayView> {
            Box::new(FakeOverlay)
        }
    }

    #[test]
    fn no_instance_before_registration() {
        assert!(!<dyn AnnotatorClient>::has_instance());
    }

    #[test]
    fn registration_makes_client_available_until_dropped() {
        let client = Rc::new(FakeClient::default());
        let registration = AnnotatorClientRegistration::new(client.clone());
        assert!(<dyn AnnotatorClient>::has_instance());

        let found = <dyn AnnotatorClient>::get();
        found.clear();
        found.set_tool(&AnnotatorTool {
            tool: "pen".to_string(),
            color: "red".to_string(),
            size: 3,
        });
        assert_eq!(*client.clears.borrow(), 1);
        assert_eq!(client.last_tool.borrow().as_ref().map(|t| t.size), Some(3));
        drop(found);

        drop(registration);
        assert!(!<dyn AnnotatorClient>::has_instance());
    }

    #[test]
    fn handler_calls_are_accepted() {
        let client = FakeClient::default();
        client.set_annotator_page_handler(&FakeHandler);
        client.reset_annotator_page_handler(&FakeHandler);
    }

    #[test]
    #[should_panic(expected = "without a registered client")]
    fn get_without_registration_panics() {
        let _ = <dyn AnnotatorClient>::get();
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn second_registration_panics() {
        let first = AnnotatorClientRegistration::new(Rc::new(FakeClient::default()));
        let _second = AnnotatorClientRegistration::new(Rc::new(FakeClient::default()));
        drop(first);
    }
}
