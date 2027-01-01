// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webui/user_actions/user_actions_ui_handler.h` and `.cc`:
//! the handler of `chrome://user-actions/`, which passes each user action to
//! the page.
//!
//! The C++ class registers a callback with the process-wide user action list
//! (`base::AddActionCallback`). That list is not in any crate, so it is the
//! trait [`ActionCallbackRegistry`]. The handler is made as an `Rc<RefCell<_>>`,
//! because the callbacks that the registry keeps point back at it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeTicks;
use chromium_base::value::{List, Value};
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

/// The callback of the user action list: the action name and its time.
pub type ActionCallback = Rc<dyn Fn(&str, TimeTicks)>;

/// The process-wide list of user action callbacks.
pub trait ActionCallbackRegistry {
    /// `base::AddActionCallback`.
    fn add_action_callback(&self, callback: ActionCallback);

    /// `base::RemoveActionCallback`. The callback is the same `Rc` that was
    /// added.
    fn remove_action_callback(&self, callback: &ActionCallback);
}

/// `user_actions_ui::UserActionsUIHandler`.
pub struct UserActionsUIHandler {
    state: WebUIMessageHandlerState,
    registry: Rc<dyn ActionCallbackRegistry>,
    action_callback: ActionCallback,
    self_weak: Weak<RefCell<UserActionsUIHandler>>,
}

impl UserActionsUIHandler {
    /// Makes a handler, which is registered with `registry` only while
    /// JavaScript is allowed.
    pub fn new(registry: Rc<dyn ActionCallbackRegistry>) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak: &Weak<RefCell<UserActionsUIHandler>>| {
            let callback_target = weak.clone();
            let action_callback: ActionCallback = Rc::new(move |action, action_time| {
                if let Some(handler) = callback_target.upgrade() {
                    if let Ok(handler) = handler.try_borrow() {
                        handler.on_user_action(action, action_time);
                    }
                }
            });
            RefCell::new(Self {
                state: WebUIMessageHandlerState::default(),
                registry,
                action_callback,
                self_weak: weak.clone(),
            })
        })
    }

    /// `HandlePageLoaded`: the page is ready, so JavaScript is allowed.
    fn handle_page_loaded(&mut self, _args: &List) {
        self.allow_javascript();
    }

    /// `OnUserAction`: sends the action to the page, if JavaScript is allowed.
    fn on_user_action(&self, action: &str, _action_time: TimeTicks) {
        if !self.is_javascript_allowed() {
            return;
        }
        let user_action_name = Value::String(action.to_owned());
        self.fire_web_ui_listener("user-action", &[user_action_name]);
    }
}

impl WebUIMessageHandler for UserActionsUIHandler {
    fn state(&self) -> &WebUIMessageHandlerState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
        &mut self.state
    }

    fn register_messages(&mut self) {
        let Some(web_ui) = self.web_ui() else {
            return;
        };
        let handler = self.self_weak.clone();
        web_ui.borrow_mut().register_message_callback(
            "pageLoaded",
            Rc::new(move |args: &List| {
                if let Some(handler) = handler.upgrade() {
                    // The handler is borrowed only here, and the WebUI is not.
                    handler.borrow_mut().handle_page_loaded(args);
                }
            }),
        );
    }

    fn on_javascript_allowed(&mut self) {
        self.registry
            .add_action_callback(Rc::clone(&self.action_callback));
    }

    fn on_javascript_disallowed(&mut self) {
        self.registry.remove_action_callback(&self.action_callback);
    }
}

impl Drop for UserActionsUIHandler {
    fn drop(&mut self) {
        // The C++ destructor removes the callback, even when it was not added.
        self.registry.remove_action_callback(&self.action_callback);
    }
}
