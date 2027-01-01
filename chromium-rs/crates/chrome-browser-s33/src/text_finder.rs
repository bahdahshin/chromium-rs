// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/companion/text_finder/text_finder.{h,cc}`.
//!
//! The Mojo annotation agent of the renderer is taken as
//! [`AnnotationAgentContainer`] and [`AnnotationAgent`]. The container calls the
//! [`AttachmentCallback`] it is given, where the C++ calls
//! `AnnotationAgentHost::DidFinishAttachment`. The `rect` argument of that
//! call is not used by the C++ either, so it is not passed here.
//!
//! The finder is held in an `Rc<RefCell<...>>`. The callback holds only a
//! `Weak` to it, so the agent does not keep the finder alive.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `blink::mojom::AttachmentResult`, in the order of the mojom file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentResult {
    Success,
    SelectorNotMatched,
    RangeInvalid,
}

/// `blink::mojom::AnnotationType`, in the order of the mojom file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationType {
    SharedHighlight,
    TextFinder,
    Glic,
    ScrollOnly,
}

/// `blink::mojom::Selector`, in the order of the union. The node id is the
/// `DOMNodeId` of a node, whose `value` is an `int32`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// A text fragment selector, in the syntax of the scroll-to-text fragment.
    SerializedSelector(Vec<u8>),
    /// A node, which is converted to a range around its subtree.
    NodeId(i32),
}

/// The agent in the renderer, as this file uses it.
pub trait AnnotationAgent {
    /// `set_disconnect_handler`.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>);
    /// `reset()`: closes the pipe. The disconnect handler is not run.
    fn reset(&mut self);
}

/// `blink::mojom::AnnotationAgentContainer::CreateAgent`, as this file uses it.
pub trait AnnotationAgentContainer {
    /// Creates the agent. `on_attachment` is the `DidFinishAttachment` of the
    /// host. `search_range_start_node_id` is `None` here.
    fn create_agent(
        &self,
        on_attachment: AttachmentCallback,
        annotation_type: AnnotationType,
        selector: Selector,
        search_range_start_node_id: Option<i32>,
    ) -> Box<dyn AnnotationAgent>;
}

/// The `DidFinishAttachment` of the host, as a callable.
pub type AttachmentCallback = Rc<dyn Fn(AttachmentResult)>;

/// The callback that receives the text directive and whether it was found.
pub type FinishedCallback = Box<dyn FnOnce((Vec<u8>, bool))>;

/// The handler that runs when the agent disconnects.
pub type AgentDisconnectHandler = Box<dyn FnOnce()>;

/// Searches the page for one text directive.
pub struct TextFinder {
    /// The text to search for, in the format of "prefix-,start,end,suffix-".
    text_directive: Vec<u8>,
    is_found: bool,
    /// Called after the renderer agent has searched the page.
    did_finish_callback: Option<FinishedCallback>,
    /// The agent in the renderer process. `None` before it is created and after
    /// it is reset.
    agent: Option<Box<dyn AnnotationAgent>>,
}

impl TextFinder {
    /// Creates the annotation agent for the text and sets its disconnect handler.
    ///
    /// # Panics
    ///
    /// Panics if the text directive is empty, as the C++ CHECK does.
    pub fn new(
        text_directive: Vec<u8>,
        agent_container: &dyn AnnotationAgentContainer,
        callback: FinishedCallback,
        agent_disconnect_handler: AgentDisconnectHandler,
    ) -> Rc<RefCell<Self>> {
        assert!(!text_directive.is_empty(), "the text directive is empty");
        let this = Rc::new(RefCell::new(Self {
            text_directive,
            is_found: false,
            did_finish_callback: None,
            agent: None,
        }));
        Self::initialize_and_bind_to_annotation_agent(&this, agent_container, callback);
        Self::set_agent_disconnect_handler(&this, agent_disconnect_handler);
        this
    }

    /// The test-only constructor: no agent is created.
    pub fn new_for_test(text_directive: Vec<u8>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            text_directive,
            is_found: false,
            did_finish_callback: None,
            agent: None,
        }))
    }

    /// `InitializeAndBindToAnnotationAgent`.
    fn initialize_and_bind_to_annotation_agent(
        this: &Rc<RefCell<Self>>,
        agent_container: &dyn AnnotationAgentContainer,
        callback: FinishedCallback,
    ) {
        assert!(
            this.borrow().agent.is_none(),
            "the annotation agent is already bound"
        );
        Self::set_did_finish_handler(this, callback);
        // The callback holds a Weak, so the finder is not kept alive by the agent.
        let weak: Weak<RefCell<Self>> = Rc::downgrade(this);
        let on_attachment: AttachmentCallback = Rc::new(move |result| {
            if let Some(finder) = weak.upgrade() {
                Self::did_finish_attachment(&finder, result);
            }
        });
        let selector = Selector::SerializedSelector(this.borrow().text_directive.clone());
        // The borrow is not held here, because the container may answer at once.
        let agent =
            agent_container.create_agent(on_attachment, AnnotationType::TextFinder, selector, None);
        this.borrow_mut().agent = Some(agent);
    }

    /// `SetAgentDisconnectHandler`. Does nothing if there is no agent.
    fn set_agent_disconnect_handler(this: &Rc<RefCell<Self>>, handler: AgentDisconnectHandler) {
        // The agent is taken out while the trait method runs, so no borrow of the
        // finder is held during the call.
        let agent = this.borrow_mut().agent.take();
        if let Some(mut agent) = agent {
            agent.set_disconnect_handler(handler);
            this.borrow_mut().agent = Some(agent);
        }
    }

    /// `DidFinishAttachment`. Runs the callback, then removes the annotation agent
    /// in the renderer, which removes the highlight. The callback runs without a
    /// borrow of the finder, so it may use the finder.
    pub fn did_finish_attachment(this: &Rc<RefCell<Self>>, attachment_result: AttachmentResult) {
        let pending = {
            let mut finder = this.borrow_mut();
            finder.is_found = attachment_result == AttachmentResult::Success;
            let is_found = finder.is_found;
            let text = finder.text_directive.clone();
            finder
                .did_finish_callback
                .take()
                .map(|callback| (callback, text, is_found))
        };
        if let Some((callback, text, is_found)) = pending {
            callback((text, is_found));
        }
        let agent = this.borrow_mut().agent.take();
        if let Some(mut agent) = agent {
            agent.reset();
        }
    }

    /// `SetDidFinishHandler`.
    pub fn set_did_finish_handler(this: &Rc<RefCell<Self>>, callback: FinishedCallback) {
        this.borrow_mut().did_finish_callback = Some(callback);
    }

    /// `GetTextDirective()`.
    pub fn get_text_directive(&self) -> &[u8] {
        &self.text_directive
    }

    /// Whether the last attachment found the text.
    pub fn is_found(&self) -> bool {
        self.is_found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A container that keeps the callback, so that the test can call it.
    #[derive(Default)]
    struct FakeContainer {
        created: RefCell<Vec<(AnnotationType, Selector, Option<i32>)>>,
        on_attachment: RefCell<Option<AttachmentCallback>>,
        agent_resets: Rc<Cell<usize>>,
        disconnect: Rc<RefCell<Option<AgentDisconnectHandler>>>,
    }

    struct FakeAgent {
        resets: Rc<Cell<usize>>,
        disconnect: Rc<RefCell<Option<AgentDisconnectHandler>>>,
    }

    impl AnnotationAgent for FakeAgent {
        fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>) {
            *self.disconnect.borrow_mut() = Some(handler);
        }
        fn reset(&mut self) {
            self.resets.set(self.resets.get() + 1);
        }
    }

    impl AnnotationAgentContainer for FakeContainer {
        fn create_agent(
            &self,
            on_attachment: AttachmentCallback,
            annotation_type: AnnotationType,
            selector: Selector,
            search_range_start_node_id: Option<i32>,
        ) -> Box<dyn AnnotationAgent> {
            self.created
                .borrow_mut()
                .push((annotation_type, selector, search_range_start_node_id));
            *self.on_attachment.borrow_mut() = Some(on_attachment);
            Box::new(FakeAgent {
                resets: Rc::clone(&self.agent_resets),
                disconnect: Rc::clone(&self.disconnect),
            })
        }
    }

    #[test]
    #[should_panic]
    fn empty_directive_panics() {
        let container = FakeContainer::default();
        TextFinder::new(Vec::new(), &container, Box::new(|_| {}), Box::new(|| {}));
    }

    #[test]
    fn creates_text_finder_agent_with_selector() {
        let container = FakeContainer::default();
        let _finder = TextFinder::new(
            b"a-,b,c".to_vec(),
            &container,
            Box::new(|_| {}),
            Box::new(|| {}),
        );
        let created = container.created.borrow();
        assert_eq!(1, created.len());
        assert_eq!(AnnotationType::TextFinder, created[0].0);
        assert_eq!(
            Selector::SerializedSelector(b"a-,b,c".to_vec()),
            created[0].1
        );
        assert_eq!(None, created[0].2);
    }

    #[test]
    fn found_text_runs_callback_and_resets_agent() {
        let container = FakeContainer::default();
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let finder = TextFinder::new(
            b"text".to_vec(),
            &container,
            Box::new(move |found| *sink.borrow_mut() = Some(found)),
            Box::new(|| {}),
        );
        let on_attachment = container
            .on_attachment
            .borrow()
            .clone()
            .unwrap_or_else(|| Rc::new(|_| {}));
        on_attachment(AttachmentResult::Success);
        assert_eq!(Some((b"text".to_vec(), true)), result.borrow().clone());
        assert!(finder.borrow().is_found());
        assert_eq!(1, container.agent_resets.get());
    }

    #[test]
    fn missing_text_is_not_found() {
        let container = FakeContainer::default();
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let _finder = TextFinder::new(
            b"text".to_vec(),
            &container,
            Box::new(move |found| *sink.borrow_mut() = Some(found)),
            Box::new(|| {}),
        );
        let on_attachment = container
            .on_attachment
            .borrow()
            .clone()
            .unwrap_or_else(|| Rc::new(|_| {}));
        on_attachment(AttachmentResult::SelectorNotMatched);
        assert_eq!(Some((b"text".to_vec(), false)), result.borrow().clone());
    }

    #[test]
    fn callback_runs_only_once() {
        let container = FakeContainer::default();
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let _finder = TextFinder::new(
            b"text".to_vec(),
            &container,
            Box::new(move |_| counter.set(counter.get() + 1)),
            Box::new(|| {}),
        );
        let on_attachment = container
            .on_attachment
            .borrow()
            .clone()
            .unwrap_or_else(|| Rc::new(|_| {}));
        on_attachment(AttachmentResult::Success);
        on_attachment(AttachmentResult::Success);
        assert_eq!(1, calls.get());
    }

    #[test]
    fn test_only_constructor_has_no_agent() {
        let finder = TextFinder::new_for_test(b"x".to_vec());
        assert_eq!(b"x", finder.borrow().get_text_directive());
        assert!(!finder.borrow().is_found());
    }
}

#[cfg(test)]
mod finder_tests {
    use super::*;

    /// `TextFinderTest.FoundTextTest`: a successful attachment reports found.
    #[test]
    fn found_text() {
        let finder = TextFinder::new_for_test(b"abc,def".to_vec());
        let is_found = Rc::new(RefCell::new(false));
        let sink = Rc::clone(&is_found);
        TextFinder::set_did_finish_handler(
            &finder,
            Box::new(move |(_, found)| {
                *sink.borrow_mut() = found;
            }),
        );
        TextFinder::did_finish_attachment(&finder, AttachmentResult::Success);
        assert!(*is_found.borrow());
    }

    /// `TextFinderTest.NotFoundTextTest`: a selector that does not match is not
    /// found.
    #[test]
    fn not_found_text() {
        let finder = TextFinder::new_for_test(b"abc,def".to_vec());
        let is_found = Rc::new(RefCell::new(true));
        let sink = Rc::clone(&is_found);
        TextFinder::set_did_finish_handler(
            &finder,
            Box::new(move |(_, found)| {
                *sink.borrow_mut() = found;
            }),
        );
        TextFinder::did_finish_attachment(&finder, AttachmentResult::SelectorNotMatched);
        assert!(!*is_found.borrow());
    }
}
