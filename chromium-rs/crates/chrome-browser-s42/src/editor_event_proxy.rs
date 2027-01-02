// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/input_method/editor_event_proxy.{h,cc}.
//!
//! The mojom interface `orca::mojom::EditorEventSink` is in no crate. It is
//! taken as the trait [`EditorEventSink`], over the context type `C` (the
//! `orca::mojom::Context` of the C++).

use chromium_mojom::bindings::{PendingRemote, Remote};

/// `orca::mojom::EditorEventSink`.
pub trait EditorEventSink<C> {
    /// `OnContextUpdated`.
    fn on_context_updated(&self, context: C);
}

/// Forwards the editor events to the sink at the other end of a pipe.
pub struct EditorEventProxy<C: 'static> {
    editor_event_sink_remote: Remote<dyn EditorEventSink<C>>,
}

impl<C: 'static> EditorEventProxy<C> {
    /// Binds the remote end that the C++ constructor takes.
    pub fn new(remote: PendingRemote<dyn EditorEventSink<C>>) -> Self {
        Self {
            editor_event_sink_remote: remote.bind(),
        }
    }

    /// Sends the new surrounding text context to the sink.
    pub fn on_surrounding_text_changed(&self, context: C) {
        self.editor_event_sink_remote
            .call(move |sink| sink.on_context_updated(context));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct RecordingSink {
        contexts: RefCell<Vec<String>>,
    }

    impl EditorEventSink<String> for RecordingSink {
        fn on_context_updated(&self, context: String) {
            self.contexts.borrow_mut().push(context);
        }
    }

    #[test]
    fn forwards_context_to_the_sink() {
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) = pipe::<dyn EditorEventSink<String>>(&queue);
        let sink = Rc::new(RecordingSink::default());
        let _receiver: Receiver<dyn EditorEventSink<String>> =
            pending_receiver.bind(Rc::clone(&sink) as Rc<dyn EditorEventSink<String>>);
        let proxy = EditorEventProxy::new(pending_remote);

        proxy.on_surrounding_text_changed("hello".to_owned());
        assert!(sink.contexts.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(*sink.contexts.borrow(), vec!["hello".to_owned()]);
    }
}
