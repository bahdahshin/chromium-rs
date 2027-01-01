// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/annotator/untrusted_annotator_page_handler_impl.{h,cc}`.
//!
//! The Mojo interfaces `annotator::mojom::UntrustedAnnotatorPage` and
//! `annotator::mojom::UntrustedAnnotatorPageHandler` are in
//! `ash/webui/annotator/mojom/untrusted_annotator.mojom`, which is not generated
//! in `chromium-mojom`. They are ported as the traits [`UntrustedAnnotatorPage`]
//! and [`UntrustedAnnotatorPageHandler`], with the methods of the mojom file.
//!
//! The C++ class is the receiver of the handler interface, and it is registered
//! with `AnnotatorClient` and `AnnotatorControllerBase`. Here the receiver
//! target holds a `Weak` to the handler, so the receiver does not keep the
//! handler alive.

use std::rc::{Rc, Weak};

use ash_public_s6::annotator_controller_base::{self, AnnotatorControllerBase};
use ash_webui_s2::annotator_client::{
    AnnotatorClient, AnnotatorTool as MojomAnnotatorTool,
    UntrustedAnnotatorPageHandlerImpl as ClientPageHandler,
};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use content_public_s7::web_ui::WebUI;

use crate::annotator_tool::AnnotatorTool;

/// `annotator::mojom::UntrustedAnnotatorPage`: the interface of the annotator
/// page that the browser calls.
pub trait UntrustedAnnotatorPage {
    /// Clears the annotations on the annotator canvas.
    fn clear(&self);

    /// Undoes the last stroke on the annotator canvas.
    fn undo(&self);

    /// Redoes the last stroke on the annotator canvas.
    fn redo(&self);

    /// Sets the tool the user uses to annotate.
    fn set_tool(&self, tool: MojomAnnotatorTool);
}

/// `annotator::mojom::UntrustedAnnotatorPageHandler`: the interface that the
/// page calls in the browser process.
pub trait UntrustedAnnotatorPageHandler {
    /// Notifies the browser that the undo and redo availability changed.
    fn on_undo_redo_availability_changed(&self, undo_available: bool, redo_available: bool);

    /// Notifies the browser process that the annotation canvas has been
    /// initialized.
    fn on_canvas_initialized(&self, success: bool);
}

/// The mojo target of the receiver. It holds a `Weak`, so that the receiver does
/// not keep the handler alive.
struct ReceiverTarget(Weak<UntrustedAnnotatorPageHandlerImpl>);

impl UntrustedAnnotatorPageHandler for ReceiverTarget {
    fn on_undo_redo_availability_changed(&self, undo_available: bool, redo_available: bool) {
        if let Some(handler) = self.0.upgrade() {
            UntrustedAnnotatorPageHandler::on_undo_redo_availability_changed(
                &*handler,
                undo_available,
                redo_available,
            );
        }
    }

    fn on_canvas_initialized(&self, success: bool) {
        if let Some(handler) = self.0.upgrade() {
            UntrustedAnnotatorPageHandler::on_canvas_initialized(&*handler, success);
        }
    }
}

/// `ash::UntrustedAnnotatorPageHandlerImpl`.
pub struct UntrustedAnnotatorPageHandlerImpl {
    annotator_remote: Remote<dyn UntrustedAnnotatorPage>,
    /// The receiver of the handler interface. It is dropped with this object,
    /// which closes the pipe.
    _annotator_handler_receiver: Receiver<dyn UntrustedAnnotatorPageHandler>,
    /// The WebUI that owns the annotator UI that owns this instance. It is not
    /// owned here. `None` where the C++ pointer is null.
    web_ui: Option<Weak<dyn WebUI>>,
}

/// `AnnotatorControllerBase::Get()`, which the C++ calls without a check.
///
/// # Panics
///
/// Panics when no controller exists.
fn annotator_controller() -> Rc<dyn AnnotatorControllerBase> {
    match annotator_controller_base::get() {
        Some(controller) => controller,
        None => panic!("AnnotatorControllerBase::Get() has no instance"),
    }
}

impl UntrustedAnnotatorPageHandlerImpl {
    /// The constructor. Binds `annotator_handler` to this object, takes the
    /// remote of the page, and registers this object with the `AnnotatorClient`.
    ///
    /// # Panics
    ///
    /// Panics when no `AnnotatorClient` is registered, as `AnnotatorClient::Get()`.
    pub fn new(
        annotator_handler: PendingReceiver<dyn UntrustedAnnotatorPageHandler>,
        annotator: PendingRemote<dyn UntrustedAnnotatorPage>,
        web_ui: Option<Weak<dyn WebUI>>,
    ) -> Rc<Self> {
        let handler = Rc::new_cyclic(|self_weak| {
            let target: Rc<dyn UntrustedAnnotatorPageHandler> =
                Rc::new(ReceiverTarget(self_weak.clone()));
            Self {
                annotator_remote: annotator.bind(),
                _annotator_handler_receiver: annotator_handler.bind(target),
                web_ui,
            }
        });
        <dyn AnnotatorClient>::get().set_annotator_page_handler(&*handler);
        handler
    }

    /// `SetTool`: sends the colour, the tool name and the size of `tool`.
    pub fn set_tool(&self, tool: &AnnotatorTool) {
        let mojo_tool = MojomAnnotatorTool {
            color: tool.get_color_hex_string(),
            tool: tool.get_tool_string(),
            size: tool.size,
        };
        self.annotator_remote
            .call(move |page| page.set_tool(mojo_tool));
    }

    /// `Undo`.
    pub fn undo(&self) {
        self.annotator_remote.call(|page| page.undo());
    }

    /// `Redo`.
    pub fn redo(&self) {
        self.annotator_remote.call(|page| page.redo());
    }

    /// `Clear`.
    pub fn clear(&self) {
        self.annotator_remote.call(|page| page.clear());
    }

    /// `get_web_ui_for_test`.
    pub fn get_web_ui_for_test(&self) -> Option<Weak<dyn WebUI>> {
        self.web_ui.clone()
    }
}

impl ClientPageHandler for UntrustedAnnotatorPageHandlerImpl {}

impl UntrustedAnnotatorPageHandler for UntrustedAnnotatorPageHandlerImpl {
    /// `OnUndoRedoAvailabilityChanged`: forwards the change to the controller.
    fn on_undo_redo_availability_changed(&self, undo_available: bool, redo_available: bool) {
        annotator_controller().on_undo_redo_availability_changed(undo_available, redo_available);
    }

    /// `OnCanvasInitialized`: forwards the result to the controller.
    fn on_canvas_initialized(&self, success: bool) {
        annotator_controller().on_canvas_initialized(success);
    }
}

impl Drop for UntrustedAnnotatorPageHandlerImpl {
    /// The destructor. Resets the page handler of the client, if there is one.
    fn drop(&mut self) {
        if <dyn AnnotatorClient>::has_instance() {
            <dyn AnnotatorClient>::get().reset_annotator_page_handler(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotator_tool::{AnnotatorTool, AnnotatorToolType};
    use ash_public_s6::annotator_controller_base::set_instance;
    use ash_webui_s2::annotator_client::{AnnotationsOverlayView, AnnotatorClientRegistration};
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use std::cell::{Cell, RefCell};
    use third_party_api::skia::COLOR_BLACK;

    /// The annotator client. It counts the registrations of page handlers, and
    /// records the tools and the clears that it receives.
    #[derive(Default)]
    struct FakeClient {
        registered_handlers: Cell<i32>,
    }

    impl AnnotatorClient for FakeClient {
        fn set_annotator_page_handler(&self, _handler: &dyn ClientPageHandler) {
            self.registered_handlers
                .set(self.registered_handlers.get() + 1);
        }

        fn reset_annotator_page_handler(&self, _handler: &dyn ClientPageHandler) {
            self.registered_handlers
                .set(self.registered_handlers.get() - 1);
        }

        fn set_tool(&self, _tool: &MojomAnnotatorTool) {}

        fn clear(&self) {}

        fn create_annotations_overlay_view(&self) -> Box<dyn AnnotationsOverlayView> {
            Box::new(FakeOverlay)
        }
    }

    struct FakeOverlay;

    impl AnnotationsOverlayView for FakeOverlay {}

    /// The controller, which records the callbacks that it receives.
    #[derive(Default)]
    struct FakeController {
        events: RefCell<Vec<String>>,
    }

    impl AnnotatorControllerBase for FakeController {
        fn set_tool_client(
            &self,
            _client: Option<Rc<dyn ash_public_s6::annotator_controller_base::AnnotatorClient>>,
        ) {
        }

        fn get_annotator_availability(&self) -> bool {
            true
        }

        fn on_canvas_initialized(&self, success: bool) {
            self.events.borrow_mut().push(format!("canvas {success}"));
        }

        fn toggle_annotation_tray(&self) {}

        fn on_undo_redo_availability_changed(&self, undo_available: bool, redo_available: bool) {
            self.events
                .borrow_mut()
                .push(format!("undo {undo_available} redo {redo_available}"));
        }
    }

    /// The annotator page, which records the calls of the browser.
    #[derive(Default)]
    struct FakePage {
        calls: RefCell<Vec<String>>,
    }

    impl UntrustedAnnotatorPage for FakePage {
        fn clear(&self) {
            self.calls.borrow_mut().push("clear".to_string());
        }

        fn undo(&self) {
            self.calls.borrow_mut().push("undo".to_string());
        }

        fn redo(&self) {
            self.calls.borrow_mut().push("redo".to_string());
        }

        fn set_tool(&self, tool: MojomAnnotatorTool) {
            self.calls.borrow_mut().push(format!(
                "set_tool {} {} {}",
                tool.color, tool.tool, tool.size
            ));
        }
    }

    /// Connects a handler to a page and to a controller, which the test keeps.
    struct Fixture {
        queue: TaskQueue,
        client: Rc<FakeClient>,
        _registration: AnnotatorClientRegistration,
        controller: Rc<FakeController>,
        page: Rc<FakePage>,
        _page_receiver: chromium_mojom::bindings::Receiver<dyn UntrustedAnnotatorPage>,
        handler_remote: chromium_mojom::bindings::PendingRemote<dyn UntrustedAnnotatorPageHandler>,
        handler: Rc<UntrustedAnnotatorPageHandlerImpl>,
    }

    impl Fixture {
        fn set_up() -> Self {
            let queue = TaskQueue::default();
            let client = Rc::new(FakeClient::default());
            let registration = AnnotatorClientRegistration::new(client.clone());
            let controller = Rc::new(FakeController::default());
            let as_base: Rc<dyn AnnotatorControllerBase> = controller.clone();
            set_instance(&as_base);
            let page = Rc::new(FakePage::default());
            let (pending_remote, pending_page) = pipe::<dyn UntrustedAnnotatorPage>(&queue);
            let page_receiver = pending_page.bind(page.clone());
            let (handler_remote, handler_receiver) =
                pipe::<dyn UntrustedAnnotatorPageHandler>(&queue);
            let handler =
                UntrustedAnnotatorPageHandlerImpl::new(handler_receiver, pending_remote, None);
            Self {
                queue,
                client,
                _registration: registration,
                controller,
                page,
                _page_receiver: page_receiver,
                handler_remote,
                handler,
            }
        }
    }

    #[test]
    fn construction_registers_the_handler_and_drop_resets_it() {
        let fixture = Fixture::set_up();
        assert_eq!(fixture.client.registered_handlers.get(), 1);
        let Fixture {
            handler, client, ..
        } = fixture;
        drop(handler);
        assert_eq!(client.registered_handlers.get(), 0);
    }

    #[test]
    fn set_tool_sends_the_colour_name_and_size() {
        let fixture = Fixture::set_up();
        let tool = AnnotatorTool {
            color: COLOR_BLACK,
            size: 4,
            type_: AnnotatorToolType::Marker,
        };
        fixture.handler.set_tool(&tool);
        fixture.queue.run_until_idle();
        assert_eq!(
            *fixture.page.calls.borrow(),
            vec![format!(
                "set_tool {} {} 4",
                tool.get_color_hex_string(),
                tool.get_tool_string()
            )]
        );
    }

    #[test]
    fn undo_redo_and_clear_are_forwarded_in_order() {
        let fixture = Fixture::set_up();
        fixture.handler.undo();
        fixture.handler.redo();
        fixture.handler.clear();
        fixture.queue.run_until_idle();
        assert_eq!(
            *fixture.page.calls.borrow(),
            vec!["undo".to_string(), "redo".to_string(), "clear".to_string()]
        );
    }

    #[test]
    fn page_callbacks_reach_the_controller() {
        let fixture = Fixture::set_up();
        let remote = fixture.handler_remote.bind();
        remote.call(|handler| handler.on_undo_redo_availability_changed(true, false));
        remote.call(|handler| handler.on_canvas_initialized(true));
        fixture.queue.run_until_idle();
        assert_eq!(
            *fixture.controller.events.borrow(),
            vec![
                "undo true redo false".to_string(),
                "canvas true".to_string()
            ]
        );
    }
}
