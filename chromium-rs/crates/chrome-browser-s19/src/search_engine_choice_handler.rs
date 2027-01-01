// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/search_engine_choice/search_engine_choice_handler.h`
//! and `.cc`, without the mojo binding.
//!
//! The C++ class implements the generated `search_engine_choice::mojom::PageHandler`
//! and binds it to a `mojo::Receiver`. The generated bindings are not in
//! `chromium-mojom`, so the receiver and the interface are not ported. The four
//! methods that the interface calls are here as inherent methods.

/// `SearchEngineChoiceHandler`, with the callbacks that the page calls.
pub struct SearchEngineChoiceHandler {
    display_dialog_callback: Option<Box<dyn FnOnce()>>,
    handle_choice_selected_callback: Option<Box<dyn FnOnce(i32, bool)>>,
    handle_learn_more_clicked_callback: Box<dyn Fn()>,
    handle_more_button_clicked_callback: Option<Box<dyn FnOnce()>>,
}

impl SearchEngineChoiceHandler {
    /// Creates the handler with its callbacks. The callbacks are never null, as
    /// the C++ constructor checks.
    pub fn new(
        display_dialog_callback: Box<dyn FnOnce()>,
        handle_choice_selected_callback: Box<dyn FnOnce(i32, bool)>,
        handle_learn_more_clicked_callback: Box<dyn Fn()>,
        handle_more_button_clicked_callback: Box<dyn FnOnce()>,
    ) -> Self {
        Self {
            display_dialog_callback: Some(display_dialog_callback),
            handle_choice_selected_callback: Some(handle_choice_selected_callback),
            handle_learn_more_clicked_callback,
            handle_more_button_clicked_callback: Some(handle_more_button_clicked_callback),
        }
    }

    /// `PageHandler::DisplayDialog`. The callback runs at most once.
    pub fn display_dialog(&mut self) {
        if let Some(callback) = self.display_dialog_callback.take() {
            callback();
        }
    }

    /// `PageHandler::HandleSearchEngineChoiceSelected`. The callback runs at most once.
    pub fn handle_search_engine_choice_selected(
        &mut self,
        prepopulate_id: i32,
        save_guest_mode_selection: bool,
    ) {
        if let Some(callback) = self.handle_choice_selected_callback.take() {
            callback(prepopulate_id, save_guest_mode_selection);
        }
    }

    /// `PageHandler::HandleLearnMoreLinkClicked`. The callback may run any number of times.
    pub fn handle_learn_more_link_clicked(&self) {
        (self.handle_learn_more_clicked_callback)();
    }

    /// `PageHandler::HandleMoreButtonClicked`. The callback runs at most once.
    pub fn handle_more_button_clicked(&mut self) {
        if let Some(callback) = self.handle_more_button_clicked_callback.take() {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn once_callbacks_run_at_most_once() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let (a, b, c, d) = (calls.clone(), calls.clone(), calls.clone(), calls.clone());
        let mut handler = SearchEngineChoiceHandler::new(
            Box::new(move || a.borrow_mut().push("display")),
            Box::new(move |_id, guest| {
                b.borrow_mut().push(if guest { "guest" } else { "id" });
            }),
            Box::new(move || c.borrow_mut().push("learn")),
            Box::new(move || d.borrow_mut().push("more")),
        );
        handler.display_dialog();
        handler.display_dialog();
        handler.handle_search_engine_choice_selected(1, false);
        handler.handle_learn_more_link_clicked();
        handler.handle_learn_more_link_clicked();
        handler.handle_more_button_clicked();
        handler.handle_more_button_clicked();
        assert_eq!(
            *calls.borrow(),
            vec!["display", "id", "learn", "learn", "more"]
        );
    }
}
