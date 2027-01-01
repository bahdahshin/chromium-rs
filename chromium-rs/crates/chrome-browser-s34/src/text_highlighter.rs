// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/companion/text_finder/text_highlighter.h` and
//! `text_highlighter.cc`. Not complete: `TextHighlighter::DidFinishAttachment`
//! is not ported (see the crate documentation).

use chrome_browser_s33::text_finder::{
    AnnotationAgent, AnnotationAgentContainer, AnnotationType, AttachmentCallback, Selector,
};

/// `companion::internal::TextHighlighter`: highlights and scrolls to a text
/// directive on the current page, through the annotation agent of the renderer.
pub struct TextHighlighter {
    /// Text directive to search for, in the format of "prefix-,start,end,suffix-".
    /// Ref: https://wicg.github.io/scroll-to-text-fragment/#syntax. Bytes, as the
    /// C++ `std::string` is.
    text_directive: Vec<u8>,
    /// The agent that the renderer created. The C++ keeps the receiver, which is
    /// the `on_attachment` callback here, and the remote to the agent.
    agent: Option<Box<dyn AnnotationAgent>>,
}

impl TextHighlighter {
    /// `TextHighlighter(text_directive, agent_container)`. `on_attachment` is the
    /// `AnnotationAgentHost` side, which the caller supplies.
    ///
    /// Panics if `text_directive` is empty, as the C++ `CHECK` does.
    pub fn new(
        text_directive: Vec<u8>,
        agent_container: &dyn AnnotationAgentContainer,
        on_attachment: AttachmentCallback,
    ) -> Self {
        assert!(!text_directive.is_empty(), "the text directive is empty");
        let mut highlighter = Self {
            text_directive,
            agent: None,
        };
        highlighter.initialize_and_bind_to_annotation_agent(agent_container, on_attachment);
        highlighter
    }

    /// `GetTextDirective`.
    pub fn get_text_directive(&self) -> &[u8] {
        &self.text_directive
    }

    /// `InitializeAndBindToAnnotationAgent`: creates an annotation agent for
    /// text search and highlighting. The agent performs the search and calls
    /// back through `on_attachment`. Only called once, by the constructor.
    fn initialize_and_bind_to_annotation_agent(
        &mut self,
        agent_container: &dyn AnnotationAgentContainer,
        on_attachment: AttachmentCallback,
    ) {
        let agent = agent_container.create_agent(
            on_attachment,
            AnnotationType::SharedHighlight,
            Selector::SerializedSelector(self.text_directive.clone()),
            None,
        );
        self.agent = Some(agent);
    }

    /// Whether the annotation agent is bound.
    pub fn is_bound(&self) -> bool {
        self.agent.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s33::text_finder::AttachmentResult;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeAgent;

    impl AnnotationAgent for FakeAgent {
        fn set_disconnect_handler(&mut self, _handler: Box<dyn FnOnce()>) {}
        fn reset(&mut self) {}
    }

    /// Records each `create_agent` call.
    #[derive(Default)]
    struct FakeContainer {
        created: RefCell<Vec<(AnnotationType, Selector, Option<i32>)>>,
    }

    impl AnnotationAgentContainer for FakeContainer {
        fn create_agent(
            &self,
            _on_attachment: AttachmentCallback,
            annotation_type: AnnotationType,
            selector: Selector,
            search_range_start_node_id: Option<i32>,
        ) -> Box<dyn AnnotationAgent> {
            self.created
                .borrow_mut()
                .push((annotation_type, selector, search_range_start_node_id));
            Box::new(FakeAgent)
        }
    }

    fn callback() -> AttachmentCallback {
        Rc::new(|_: AttachmentResult| {})
    }

    #[test]
    fn creates_shared_highlight_agent_with_serialized_selector() {
        let container = FakeContainer::default();
        let highlighter = TextHighlighter::new(
            b"prefix-,start,end,suffix-".to_vec(),
            &container,
            callback(),
        );
        assert!(highlighter.is_bound());
        assert_eq!(
            highlighter.get_text_directive(),
            b"prefix-,start,end,suffix-"
        );
        assert_eq!(
            *container.created.borrow(),
            vec![(
                AnnotationType::SharedHighlight,
                Selector::SerializedSelector(b"prefix-,start,end,suffix-".to_vec()),
                None,
            )]
        );
    }

    #[test]
    fn keeps_bytes_that_are_not_utf8() {
        let container = FakeContainer::default();
        let directive = vec![0xff, b',', 0xfe];
        let highlighter = TextHighlighter::new(directive.clone(), &container, callback());
        assert_eq!(highlighter.get_text_directive(), directive.as_slice());
    }

    #[test]
    #[should_panic(expected = "the text directive is empty")]
    fn empty_text_directive_panics() {
        let container = FakeContainer::default();
        let _ = TextHighlighter::new(Vec::new(), &container, callback());
    }
}
