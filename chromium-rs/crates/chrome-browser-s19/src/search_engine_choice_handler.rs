// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/search_engine_choice/search_engine_choice_handler.h`
//! and `.cc`.
//!
//! The C++ class implements the generated `search_engine_choice::mojom::PageHandler`
//! and binds it to a `mojo::Receiver`. The generated bindings are not in
//! `chromium-mojom`, so the interface is declared here as the trait [`PageHandler`],
//! with the methods of `search_engine_choice.mojom`.
//!
//! The receiver does not own the handler: its target is [`ReceiverTarget`], which
//! holds a `Weak` reference, as the C++ receiver holds a raw pointer to `this`.

use crate::uma;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `search_engine_choice::mojom::PageHandler_ScrollState`, with the values of
/// the `.mojom` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ScrollState {
    AtTheBottom = 0,
    AtTheBottomWithErrorMargin = 1,
    NotAtTheBottom = 2,
}

/// `search_engine_choice::mojom::PageHandler`: the calls of the page to the
/// browser. The calls take `&self`, as the receiver calls them through a shared
/// reference.
pub trait PageHandler {
    /// `DisplayDialog()`.
    fn display_dialog(&self);
    /// `HandleSearchEngineChoiceSelected(prepopulate_id, save_guest_mode_selection)`.
    fn handle_search_engine_choice_selected(
        &self,
        prepopulate_id: i32,
        save_guest_mode_selection: bool,
    );
    /// `HandleLearnMoreLinkClicked()`.
    fn handle_learn_more_link_clicked(&self);
    /// `HandleMoreButtonClicked()`.
    fn handle_more_button_clicked(&self);
    /// `RecordScrollState(scroll_state)`.
    fn record_scroll_state(&self, scroll_state: ScrollState);
}

/// `base::OnceCallback<void(int, bool)>`: the choice of the page, and whether
/// the guest mode selection is saved.
type ChoiceSelectedCallback = Box<dyn FnOnce(i32, bool)>;

/// `SearchEngineChoiceHandler`: implements the page handler and runs the
/// callbacks that the browser gave it.
pub struct SearchEngineChoiceHandler {
    /// `receiver_`: delivers the calls of the page to this handler. It is kept
    /// only so that the pipe stays open while the handler lives.
    _receiver: Receiver<dyn PageHandler>,
    display_dialog_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    handle_choice_selected_callback: RefCell<Option<ChoiceSelectedCallback>>,
    handle_learn_more_clicked_callback: Box<dyn Fn()>,
    handle_more_button_clicked_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl SearchEngineChoiceHandler {
    /// Creates the handler, bound to `receiver`, with its callbacks. The handler
    /// is shared: the receiver calls it through a `Weak` reference, so the
    /// receiver does not keep the handler alive.
    pub fn new(
        receiver: PendingReceiver<dyn PageHandler>,
        display_dialog_callback: Box<dyn FnOnce()>,
        handle_choice_selected_callback: ChoiceSelectedCallback,
        handle_learn_more_clicked_callback: Box<dyn Fn()>,
        handle_more_button_clicked_callback: Box<dyn FnOnce()>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let target: Rc<dyn PageHandler> = Rc::new(ReceiverTarget(weak.clone()));
            Self {
                _receiver: receiver.bind(target),
                display_dialog_callback: RefCell::new(Some(display_dialog_callback)),
                handle_choice_selected_callback: RefCell::new(Some(
                    handle_choice_selected_callback,
                )),
                handle_learn_more_clicked_callback,
                handle_more_button_clicked_callback: RefCell::new(Some(
                    handle_more_button_clicked_callback,
                )),
            }
        })
    }
}

impl PageHandler for SearchEngineChoiceHandler {
    fn display_dialog(&self) {
        // The callback runs at most once. It runs after the borrow has ended.
        let callback = self.display_dialog_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn handle_search_engine_choice_selected(
        &self,
        prepopulate_id: i32,
        save_guest_mode_selection: bool,
    ) {
        let callback = self.handle_choice_selected_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(prepopulate_id, save_guest_mode_selection);
        }
    }

    fn handle_learn_more_link_clicked(&self) {
        // The callback may run any number of times.
        (self.handle_learn_more_clicked_callback)();
    }

    fn handle_more_button_clicked(&self) {
        let callback = self.handle_more_button_clicked_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn record_scroll_state(&self, scroll_state: ScrollState) {
        uma::record(
            "Search.ChoiceDebug.ScrollStateWithMoreButtonClick",
            i64::from(scroll_state as i32),
        );
    }
}

/// The target of the receiver. It holds a `Weak` reference to the handler and
/// passes the calls on, so the receiver does not own the handler.
struct ReceiverTarget(Weak<SearchEngineChoiceHandler>);

impl PageHandler for ReceiverTarget {
    fn display_dialog(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.display_dialog();
        }
    }

    fn handle_search_engine_choice_selected(
        &self,
        prepopulate_id: i32,
        save_guest_mode_selection: bool,
    ) {
        if let Some(handler) = self.0.upgrade() {
            handler.handle_search_engine_choice_selected(prepopulate_id, save_guest_mode_selection);
        }
    }

    fn handle_learn_more_link_clicked(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.handle_learn_more_link_clicked();
        }
    }

    fn handle_more_button_clicked(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.handle_more_button_clicked();
        }
    }

    fn record_scroll_state(&self, scroll_state: ScrollState) {
        if let Some(handler) = self.0.upgrade() {
            handler.record_scroll_state(scroll_state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    #[test]
    fn calls_of_the_page_run_the_callbacks_in_order() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn PageHandler>(&queue);
        let remote = remote.bind();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let (a, b, c, d) = (calls.clone(), calls.clone(), calls.clone(), calls.clone());
        let handler = SearchEngineChoiceHandler::new(
            receiver,
            Box::new(move || a.borrow_mut().push("display")),
            Box::new(move |_id, guest| {
                b.borrow_mut().push(if guest { "guest" } else { "id" });
            }),
            Box::new(move || c.borrow_mut().push("learn")),
            Box::new(move || d.borrow_mut().push("more")),
        );
        remote.call(|page| page.display_dialog());
        remote.call(|page| page.display_dialog());
        remote.call(|page| page.handle_search_engine_choice_selected(1, false));
        remote.call(|page| page.handle_learn_more_link_clicked());
        remote.call(|page| page.handle_learn_more_link_clicked());
        remote.call(|page| page.handle_more_button_clicked());
        remote.call(|page| page.handle_more_button_clicked());
        queue.run_until_idle();
        assert_eq!(
            *calls.borrow(),
            vec!["display", "id", "learn", "learn", "more"]
        );
        assert!(remote.is_connected());
        drop(handler);
    }

    #[test]
    fn the_guest_mode_flag_is_passed_on() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn PageHandler>(&queue);
        let remote = remote.bind();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let sink = calls.clone();
        let _handler = SearchEngineChoiceHandler::new(
            receiver,
            Box::new(|| {}),
            Box::new(move |id, guest| sink.borrow_mut().push((id, guest))),
            Box::new(|| {}),
            Box::new(|| {}),
        );
        remote.call(|page| page.handle_search_engine_choice_selected(7, true));
        queue.run_until_idle();
        assert_eq!(*calls.borrow(), vec![(7, true)]);
    }

    #[test]
    fn scroll_state_is_recorded_as_its_value() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn PageHandler>(&queue);
        let remote = remote.bind();
        let _handler = SearchEngineChoiceHandler::new(
            receiver,
            Box::new(|| {}),
            Box::new(|_, _| {}),
            Box::new(|| {}),
            Box::new(|| {}),
        );
        remote.call(|page| page.record_scroll_state(ScrollState::NotAtTheBottom));
        remote.call(|page| page.record_scroll_state(ScrollState::AtTheBottom));
        queue.run_until_idle();
        assert_eq!(
            crate::uma::histograms().samples("Search.ChoiceDebug.ScrollStateWithMoreButtonClick"),
            vec![2, 0]
        );
    }

    #[test]
    fn dropping_the_handler_closes_the_pipe() {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn PageHandler>(&queue);
        let remote = remote.bind();
        let handler = SearchEngineChoiceHandler::new(
            receiver,
            Box::new(|| {}),
            Box::new(|_, _| {}),
            Box::new(|| {}),
            Box::new(|| {}),
        );
        assert!(remote.is_connected());
        drop(handler);
        queue.run_until_idle();
        assert!(!remote.is_connected());
    }
}
