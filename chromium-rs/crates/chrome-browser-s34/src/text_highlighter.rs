// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/companion/text_finder/text_highlighter.h` and
//! `text_highlighter.cc`.

use chrome_browser_s33::text_finder::{
    AnnotationAgent, AnnotationAgentContainer, AnnotationType, AttachmentCallback,
    AttachmentResult, Selector,
};
use chromium_base::metrics::Histograms;
use ui_gfx_s2::geometry::Rect;

/// The part of `blink::mojom::AnnotationAgent` that `DidFinishAttachment` calls.
/// The renderer side implements it; `chrome-browser-s33` does not have the call.
pub trait ScrollIntoView {
    /// `ScrollIntoView(applies_focus)`.
    fn scroll_into_view(&mut self, applies_focus: bool);
}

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

    /// `DidFinishAttachment(rect, attachment_result)`. Records whether the
    /// highlight has a non-empty rect in `Companion.CQ.TextHighlight.Success`.
    /// On success it scrolls the highlighted text into view through `agent`,
    /// with focus. The agent is passed in, because the annotation agent trait of
    /// `chrome-browser-s33` has no scroll call.
    pub fn did_finish_attachment(
        &self,
        histograms: &Histograms,
        agent: &mut dyn ScrollIntoView,
        rect: &Rect,
        attachment_result: AttachmentResult,
    ) {
        histograms.record(
            "Companion.CQ.TextHighlight.Success",
            i64::from(!rect.is_empty()),
        );

        if attachment_result != AttachmentResult::Success {
            return;
        }

        // Call the mojo method to scroll to the highlighted text.
        agent.scroll_into_view(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    /// Records each `scroll_into_view` call.
    #[derive(Default)]
    struct FakeScroll {
        calls: Vec<bool>,
    }

    impl ScrollIntoView for FakeScroll {
        fn scroll_into_view(&mut self, applies_focus: bool) {
            self.calls.push(applies_focus);
        }
    }

    fn non_empty_rect() -> Rect {
        Rect::new(10, 20)
    }

    #[test]
    fn did_finish_attachment_success_scrolls_with_focus() {
        let container = FakeContainer::default();
        let highlighter = TextHighlighter::new(b"a,b".to_vec(), &container, callback());
        let histograms = Histograms::default();
        let mut agent = FakeScroll::default();
        highlighter.did_finish_attachment(
            &histograms,
            &mut agent,
            &non_empty_rect(),
            AttachmentResult::Success,
        );
        assert_eq!(agent.calls, vec![true]);
        assert_eq!(
            histograms.samples("Companion.CQ.TextHighlight.Success"),
            vec![1]
        );
    }

    #[test]
    fn did_finish_attachment_failure_does_not_scroll() {
        let container = FakeContainer::default();
        let highlighter = TextHighlighter::new(b"a,b".to_vec(), &container, callback());
        let histograms = Histograms::default();
        let mut agent = FakeScroll::default();
        highlighter.did_finish_attachment(
            &histograms,
            &mut agent,
            &non_empty_rect(),
            AttachmentResult::SelectorNotMatched,
        );
        assert!(agent.calls.is_empty());
        assert_eq!(
            histograms.samples("Companion.CQ.TextHighlight.Success"),
            vec![1]
        );
    }

    #[test]
    fn did_finish_attachment_records_false_for_empty_rect() {
        let container = FakeContainer::default();
        let highlighter = TextHighlighter::new(b"a,b".to_vec(), &container, callback());
        let histograms = Histograms::default();
        let mut agent = FakeScroll::default();
        highlighter.did_finish_attachment(
            &histograms,
            &mut agent,
            &Rect::default(),
            AttachmentResult::RangeInvalid,
        );
        assert!(agent.calls.is_empty());
        assert_eq!(
            histograms.samples("Companion.CQ.TextHighlight.Success"),
            vec![0]
        );
    }
}
