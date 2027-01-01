// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_ui_message_handler.h`.
//!
//! The C++ class keeps its WebUI as a raw pointer owned by the WebUI. Here the
//! handler keeps a `Weak` pointer to it. The state of the class is in
//! `WebUIMessageHandlerState`, and the trait has the methods of the class,
//! including the ones that the C++ defines in
//! `content/browser/webui/web_ui_message_handler.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::value::Value;

use crate::web_ui::WebUI;

/// The data of a `WebUIMessageHandler` object.
#[derive(Default)]
pub struct WebUIMessageHandlerState {
    /// `javascript_allowed_`: true while the page may receive JavaScript.
    javascript_allowed: bool,
    /// `web_ui_`: the WebUI of the handler, if it is set and still alive.
    web_ui: Option<Weak<RefCell<dyn WebUI>>>,
}

/// `content::WebUIMessageHandler`. Messages sent from the DOM are forwarded
/// via the WebUI to handler classes. These objects are owned by the WebUI.
pub trait WebUIMessageHandler {
    /// The state of the handler.
    fn state(&self) -> &WebUIMessageHandlerState;

    /// The mutable state of the handler.
    fn state_mut(&mut self) -> &mut WebUIMessageHandlerState;

    /// `WebUIMessageHandler::RegisterMessages`: a handler specifies the
    /// messages it handles here.
    fn register_messages(&mut self);

    /// `WebUIMessageHandler::OnJavascriptAllowed`: called when JavaScript from
    /// this handler becomes allowed.
    fn on_javascript_allowed(&mut self) {}

    /// `WebUIMessageHandler::OnJavascriptDisallowed`: called when JavaScript
    /// from this handler becomes disallowed.
    fn on_javascript_disallowed(&mut self) {}

    /// `WebUIMessageHandler::web_ui`: the WebUI of the handler, if it is set
    /// and still alive.
    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.state().web_ui.as_ref().and_then(Weak::upgrade)
    }

    /// `WebUIMessageHandler::set_web_ui`: sets the WebUI, for tests.
    fn set_web_ui(&mut self, web_ui: Option<Weak<RefCell<dyn WebUI>>>) {
        self.state_mut().web_ui = web_ui;
    }

    /// `WebUIMessageHandler::AllowJavascriptForTesting`.
    fn allow_javascript_for_testing(&mut self) {
        self.allow_javascript();
    }

    /// `WebUIMessageHandler::AllowJavascript`. Does nothing if JavaScript is
    /// already allowed. Calls `on_javascript_allowed` when it becomes allowed.
    ///
    /// # Panics
    ///
    /// Panics if JavaScript cannot be called after the change, as the C++
    /// `CHECK(IsJavascriptAllowed())` does.
    fn allow_javascript(&mut self) {
        if self.state().javascript_allowed {
            return;
        }
        self.state_mut().javascript_allowed = true;
        assert!(
            self.is_javascript_allowed(),
            "AllowJavascript: the WebUI cannot call JavaScript"
        );
        self.on_javascript_allowed();
    }

    /// `WebUIMessageHandler::DisallowJavascript`. Does nothing if JavaScript is
    /// not allowed. Calls `on_javascript_disallowed` when it becomes disallowed.
    fn disallow_javascript(&mut self) {
        if !self.state().javascript_allowed {
            return;
        }
        self.state_mut().javascript_allowed = false;
        self.on_javascript_disallowed();
    }

    /// `WebUIMessageHandler::IsJavascriptAllowed`: JavaScript from this handler
    /// is allowed, the WebUI is alive, and the WebUI can call JavaScript.
    fn is_javascript_allowed(&self) -> bool {
        self.state().javascript_allowed
            && self
                .web_ui()
                .is_some_and(|web_ui| web_ui.borrow().can_call_javascript())
    }

    /// `WebUIMessageHandler::ResolveJavascriptCallback`: resolves a request
    /// made with `cr.sendWithPromise()`.
    fn resolve_javascript_callback(&self, callback_id: &Value, response: &Value) {
        // cr.webUIResponse is a global JS function exposed from cr.js.
        self.call_javascript_function(
            "cr.webUIResponse",
            &[callback_id.clone(), Value::from(true), response.clone()],
        );
    }

    /// `WebUIMessageHandler::RejectJavascriptCallback`: rejects a request made
    /// with `cr.sendWithPromise()`.
    fn reject_javascript_callback(&self, callback_id: &Value, response: &Value) {
        // cr.webUIResponse is a global JS function exposed from cr.js.
        self.call_javascript_function(
            "cr.webUIResponse",
            &[callback_id.clone(), Value::from(false), response.clone()],
        );
    }

    /// `WebUIMessageHandler::CallJavascriptFunction`.
    ///
    /// # Panics
    ///
    /// Panics if JavaScript is not allowed, as the C++ CHECK does, or if the
    /// handler has no live WebUI.
    fn call_javascript_function(&self, function_name: &str, values: &[Value]) {
        assert!(
            self.is_javascript_allowed(),
            "Cannot CallJavascriptFunction before explicitly allowing JavaScript."
        );
        let web_ui = self
            .web_ui()
            .unwrap_or_else(|| panic!("WebUIMessageHandler has no WebUI"));
        web_ui
            .borrow_mut()
            .call_javascript_function_unsafe(function_name, values);
    }

    /// `WebUIMessageHandler::FireWebUIListener`: notifies the JavaScript
    /// listeners added with `cr.addWebUIListener()`.
    fn fire_web_ui_listener(&self, event_name: &str, values: &[Value]) {
        // cr.webUIListenerCallback is a global JS function exposed from cr.js.
        let mut arguments = Vec::with_capacity(values.len() + 1);
        arguments.push(Value::from(event_name));
        arguments.extend_from_slice(values);
        self.call_javascript_function("cr.webUIListenerCallback", &arguments);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
    use crate::web_ui::MessageCallback;
    use chromium_base::value::List;
    use content_public_s2::bindings_policy::BindingsPolicySet;
    use url_s2::gurl::GURL;

    #[derive(Default)]
    struct FakeWebUi {
        calls: Vec<(String, Vec<Value>)>,
        title: Vec<u16>,
        schemes: Vec<String>,
        handlers: Vec<Box<dyn WebUIMessageHandler>>,
    }

    impl WebUI for FakeWebUi {
        fn get_web_contents(&self) -> Option<&dyn WebContentsRef> {
            None
        }

        fn get_controller(&self) -> Option<&dyn WebUIController> {
            None
        }

        fn set_controller(&mut self, _controller: Box<dyn WebUIController>) {}

        fn get_render_frame_host(&self) -> Option<&dyn RenderFrameHost> {
            None
        }

        fn get_device_scale_factor(&self) -> f32 {
            1.0
        }

        fn get_overridden_title(&self) -> &[u16] {
            &self.title
        }

        fn override_title(&mut self, title: &[u16]) {
            self.title = title.to_vec();
        }

        fn get_bindings(&self) -> BindingsPolicySet {
            BindingsPolicySet::default()
        }

        fn set_bindings(&mut self, _bindings: BindingsPolicySet) {}

        fn get_requestable_schemes(&self) -> &[String] {
            &self.schemes
        }

        fn add_requestable_scheme(&mut self, scheme: &str) {
            self.schemes.push(scheme.to_string());
        }

        fn add_message_handler(&mut self, handler: Box<dyn WebUIMessageHandler>) {
            self.handlers.push(handler);
        }

        fn register_message_callback(&mut self, _message: &str, _callback: MessageCallback) {}

        fn process_web_ui_message(&mut self, _source_url: &GURL, _message: &str, _args: List) {}

        fn can_call_javascript(&self) -> bool {
            true
        }

        fn call_javascript_function_unsafe(&mut self, function_name: &str, args: &[Value]) {
            self.calls.push((function_name.to_string(), args.to_vec()));
        }

        fn get_handlers_for_testing(&mut self) -> &mut Vec<Box<dyn WebUIMessageHandler>> {
            &mut self.handlers
        }
    }

    #[derive(Default)]
    struct Handler {
        state: WebUIMessageHandlerState,
    }

    impl WebUIMessageHandler for Handler {
        fn state(&self) -> &WebUIMessageHandlerState {
            &self.state
        }

        fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
            &mut self.state
        }

        fn register_messages(&mut self) {}
    }

    fn attach(handler: &mut Handler) -> Rc<RefCell<dyn WebUI>> {
        let web_ui: Rc<RefCell<dyn WebUI>> = Rc::new(RefCell::new(FakeWebUi::default()));
        handler.set_web_ui(Some(Rc::downgrade(&web_ui)));
        web_ui
    }

    #[test]
    fn call_reaches_the_web_ui_when_javascript_is_allowed() {
        let mut handler = Handler::default();
        handler.state_mut().javascript_allowed = true;
        let web_ui: Rc<RefCell<FakeWebUi>> = Rc::new(RefCell::new(FakeWebUi::default()));
        let as_dyn: Rc<RefCell<dyn WebUI>> = Rc::clone(&web_ui) as Rc<RefCell<dyn WebUI>>;
        handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
        handler.call_javascript_function("f", &[Value::from(1)]);
        assert_eq!(
            web_ui.borrow().calls,
            vec![("f".to_string(), vec![Value::from(1)])]
        );
    }

    #[test]
    fn fire_listener_sends_the_event_name_first() {
        let mut handler = Handler::default();
        handler.state_mut().javascript_allowed = true;
        let web_ui: Rc<RefCell<FakeWebUi>> = Rc::new(RefCell::new(FakeWebUi::default()));
        let as_dyn: Rc<RefCell<dyn WebUI>> = Rc::clone(&web_ui) as Rc<RefCell<dyn WebUI>>;
        handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
        handler.fire_web_ui_listener("evt", &[Value::from(true)]);
        assert_eq!(
            web_ui.borrow().calls,
            vec![(
                "cr.webUIListenerCallback".to_string(),
                vec![Value::from("evt"), Value::from(true)]
            )]
        );
    }

    #[test]
    #[should_panic(expected = "Cannot CallJavascriptFunction")]
    fn call_is_refused_before_javascript_is_allowed() {
        let mut handler = Handler::default();
        let _web_ui = attach(&mut handler);
        handler.call_javascript_function("f", &[]);
    }

    #[derive(Default)]
    struct CountingHandler {
        state: WebUIMessageHandlerState,
        allowed_calls: u32,
        disallowed_calls: u32,
    }

    impl WebUIMessageHandler for CountingHandler {
        fn state(&self) -> &WebUIMessageHandlerState {
            &self.state
        }

        fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
            &mut self.state
        }

        fn register_messages(&mut self) {}

        fn on_javascript_allowed(&mut self) {
            self.allowed_calls += 1;
        }

        fn on_javascript_disallowed(&mut self) {
            self.disallowed_calls += 1;
        }
    }

    #[test]
    fn allow_and_disallow_notify_the_handler_once_per_change() {
        // The handler must be attached to a live WebUI to allow JavaScript.
        let web_ui: Rc<RefCell<dyn WebUI>> = Rc::new(RefCell::new(FakeWebUi::default()));
        let mut handler = CountingHandler::default();
        handler.set_web_ui(Some(Rc::downgrade(&web_ui)));
        handler.allow_javascript();
        handler.allow_javascript();
        assert!(handler.is_javascript_allowed());
        assert_eq!(handler.allowed_calls, 1);
        handler.disallow_javascript();
        handler.disallow_javascript();
        assert!(!handler.is_javascript_allowed());
        assert_eq!(handler.disallowed_calls, 1);
    }

    #[test]
    #[should_panic(expected = "AllowJavascript")]
    fn allow_panics_without_a_live_web_ui() {
        let mut handler = CountingHandler::default();
        handler.allow_javascript();
    }

    #[test]
    fn javascript_is_not_allowed_without_a_live_web_ui() {
        let mut handler = CountingHandler::default();
        handler.state_mut().javascript_allowed = true;
        assert!(!handler.is_javascript_allowed());
    }

    #[test]
    fn resolve_and_reject_send_the_success_flag_and_the_response() {
        let mut handler = Handler::default();
        let web_ui: Rc<RefCell<FakeWebUi>> = Rc::new(RefCell::new(FakeWebUi::default()));
        let as_dyn: Rc<RefCell<dyn WebUI>> = Rc::clone(&web_ui) as Rc<RefCell<dyn WebUI>>;
        handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
        handler.state_mut().javascript_allowed = true;
        handler.resolve_javascript_callback(&Value::from("id1"), &Value::from(5));
        handler.reject_javascript_callback(&Value::from("id2"), &Value::from("no"));
        assert_eq!(
            web_ui.borrow().calls,
            vec![
                (
                    "cr.webUIResponse".to_string(),
                    vec![Value::from("id1"), Value::from(true), Value::from(5)]
                ),
                (
                    "cr.webUIResponse".to_string(),
                    vec![Value::from("id2"), Value::from(false), Value::from("no")]
                ),
            ]
        );
    }

    #[test]
    fn web_ui_is_none_until_it_is_set() {
        let mut handler = Handler::default();
        assert!(handler.web_ui().is_none());
        let web_ui = attach(&mut handler);
        assert!(handler.web_ui().is_some());
        drop(web_ui);
        assert!(handler.web_ui().is_none());
    }
}
