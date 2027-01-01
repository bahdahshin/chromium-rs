// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_annotation_agent.{h,cc}`.
//!
//! The C++ class is a mojo agent: it binds a `blink::mojom::AnnotationAgent`
//! receiver and a `blink::mojom::AnnotationAgentHost` remote. The mojo
//! bindings are not in `chromium-mojom`, so the port takes the host as the
//! trait [`AnnotationAgentHost`], and the calls that come in through the
//! receiver as methods: [`PdfAnnotationAgent::scroll_into_view`] and
//! [`PdfAnnotationAgent::on_disconnect`]. The caller that owns the receiver
//! calls `on_disconnect` when the pipe is closed, where the C++ class had a
//! disconnect handler. The types of `annotation.mojom` are written here.

use std::fmt;

use ui_gfx_s2::geometry::rect::Rect;

/// `blink::mojom::AnnotationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationType {
    /// `kSharedHighlight`.
    SharedHighlight = 0,
    /// `kTextFinder`.
    TextFinder = 1,
    /// `kGlic`.
    Glic = 2,
    /// `kScrollOnly`.
    ScrollOnly = 3,
}

/// `blink::mojom::AttachmentResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentResult {
    /// `kSuccess`: the annotation was attached.
    Success = 0,
    /// `kSelectorNotMatched`: the selector is not found in the range.
    SelectorNotMatched = 1,
    /// `kRangeInvalid`: the start node of the search range is not in the
    /// document.
    RangeInvalid = 2,
}

/// `blink::DOMNodeIdType`, which is a `base::IdType32`. Its value is an
/// `int32_t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomNodeIdType {
    value: i32,
}

impl DomNodeIdType {
    /// `IdType::FromUnsafeValue`.
    #[must_use]
    pub const fn from_unsafe_value(value: i32) -> Self {
        DomNodeIdType { value }
    }

    /// `IdType::GetUnsafeValue`.
    #[must_use]
    pub const fn get_unsafe_value(self) -> i32 {
        self.value
    }
}

/// `blink::mojom::Selector`, a union of a serialized text fragment selector
/// and a DOM node id. The serialized selector is a `string` of the mojom, and
/// the C++ code keeps it as `std::string`, so the port keeps its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// `serialized_selector`: a text fragment selector.
    SerializedSelector(Vec<u8>),
    /// `node_id`: the node, whose subtree is the range.
    NodeId(DomNodeIdType),
}

/// `blink::mojom::AnnotationAgentHost`, the browser side that receives the
/// result of the attachment.
pub trait AnnotationAgentHost {
    /// `DidFinishAttachment`: called once, when the agent has tried to attach.
    fn did_finish_attachment(
        &mut self,
        document_relative_rect: Rect,
        attachment_result: AttachmentResult,
    );
}

/// `PdfAnnotationAgent::Container`: the PDF document, which finds, scrolls to
/// and removes the text fragments of an annotation.
pub trait Container {
    /// Attempts to find and highlight all the `text_fragments` in the PDF.
    /// Returns `true` if any of the fragments is found.
    fn find_and_highlight_text_fragments(&mut self, text_fragments: &[&[u8]]) -> bool;

    /// Scrolls the found text fragment into the viewport.
    fn scroll_text_fragment_into_view(&mut self);

    /// Removes the found text fragment, and its highlight.
    fn remove_text_fragments(&mut self);
}

/// The states of `PdfAnnotationAgent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The initial state.
    Initial = 0,
    /// The text fragment was found, and DidFinishAttachment() was sent.
    Active = 1,
    /// The text fragment was not found, and DidFinishAttachment() was sent.
    /// This is a terminal state.
    Failure = 2,
    /// The search results were invalidated by another search client, or the
    /// pipe was disconnected. This is a terminal state.
    HighlightDropped = 3,
}

impl fmt::Display for State {
    /// The C++ `operator<<` prints the underlying number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", *self as u8)
    }
}

/// `PdfAnnotationAgent`: a single text fragment annotation in a PDF. The C++
/// class is owned by the plugin, and the container is owned by the plugin
/// too, so the port holds the container as a mutable borrow.
pub struct PdfAnnotationAgent<'a> {
    /// `container_`: the PDF that the annotation is in.
    container: &'a mut dyn Container,
    state: State,
    /// `agent_host_`: the host that receives the attachment result.
    agent_host: Box<dyn AnnotationAgentHost>,
}

impl<'a> PdfAnnotationAgent<'a> {
    /// The constructor. The search for the text fragments runs here, and the
    /// result is sent to `agent_host` before the constructor returns.
    ///
    /// Only a [`AnnotationType::Glic`] annotation with a serialized selector
    /// that is not empty is searched for. Every other annotation fails with
    /// [`AttachmentResult::SelectorNotMatched`].
    #[must_use]
    pub fn new(
        container: &'a mut dyn Container,
        annotation_type: AnnotationType,
        selector: Selector,
        agent_host: Box<dyn AnnotationAgentHost>,
    ) -> Self {
        let mut agent = PdfAnnotationAgent {
            container,
            state: State::Initial,
            agent_host,
        };
        let mut attachment_result = AttachmentResult::SelectorNotMatched;
        if annotation_type == AnnotationType::Glic {
            if let Selector::SerializedSelector(serialized) = &selector {
                if !serialized.is_empty()
                    && agent
                        .container
                        .find_and_highlight_text_fragments(&[serialized.as_slice()])
                {
                    attachment_result = AttachmentResult::Success;
                }
            }
        }
        // `gfx::Rect()`, the empty rectangle.
        agent
            .agent_host
            .did_finish_attachment(Rect::default(), attachment_result);
        agent.set_state(if attachment_result == AttachmentResult::Success {
            State::Active
        } else {
            State::Failure
        });
        agent
    }

    /// `PdfAnnotationAgent::ScrollIntoView`, from the `AnnotationAgent`
    /// interface. The C++ code ignores `applies_focus`.
    ///
    /// # Panics
    ///
    /// Panics (`CHECK_EQ(state_, State::kActive)`) when the text fragment was
    /// not found, unless the highlight was already dropped. In that case this
    /// returns without scrolling.
    pub fn scroll_into_view(&mut self, _applies_focus: bool) {
        // The text fragment results can be invalidated between
        // DidFinishAttachment() and ScrollIntoView(). Do not attempt to scroll
        // if the results are invalidated.
        if self.state == State::HighlightDropped {
            return;
        }
        // ScrollIntoView() is only valid after the construction, shouldn't be
        // called if the text fragment isn't found.
        assert!(
            self.state == State::Active,
            "CHECK_EQ(state_, State::kActive) failed: state {}",
            self.state
        );
        self.container.scroll_text_fragment_into_view();
    }

    /// `PdfAnnotationAgent::RemoveTextFragments`: removes the text fragments
    /// from the PDF document, and sets the state to `kHighlightDropped`.
    /// Returns at once when the state is `kFailure` or `kHighlightDropped`.
    ///
    /// # Panics
    ///
    /// Panics (`CHECK_EQ(state_, State::kActive)`) when the state is
    /// `kInitial`. That state does not last past the constructor.
    pub fn remove_text_fragments(&mut self) {
        if matches!(self.state, State::Failure | State::HighlightDropped) {
            return;
        }
        // Reset() shouldn't be called while in the kInitial state as the
        // search completes synchronously in the constructor.
        assert!(
            self.state == State::Active,
            "CHECK_EQ(state_, State::kActive) failed: state {}",
            self.state
        );
        self.container.remove_text_fragments();
        self.set_state(State::HighlightDropped);
    }

    /// The disconnect handler of the receiver of the C++ class: removes the
    /// text fragments, as [`Self::remove_text_fragments`] does.
    pub fn on_disconnect(&mut self) {
        self.remove_text_fragments();
    }

    /// `PdfAnnotationAgent::SetState`. Checks the transition with
    /// `CHECK_STATE_TRANSITION`, which is a panic when it is not allowed:
    /// `kInitial` may go to `kActive` or `kFailure`, and `kActive` to
    /// `kHighlightDropped`. The other states do not change.
    fn set_state(&mut self, new_state: State) {
        let allowed = match self.state {
            State::Initial => matches!(new_state, State::Active | State::Failure),
            State::Active => new_state == State::HighlightDropped,
            State::HighlightDropped | State::Failure => false,
        };
        assert!(
            allowed,
            "Invalid transition: {} -> {}",
            self.state, new_state
        );
        self.state = new_state;
    }
}

impl Drop for PdfAnnotationAgent<'_> {
    /// The destructor of the C++ class: removes the text fragments.
    fn drop(&mut self) {
        self.remove_text_fragments();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What the mock container has been asked to do.
    #[derive(Default)]
    struct ContainerLog {
        /// The fragments of every call to `find_and_highlight_text_fragments`.
        find_calls: Vec<Vec<Vec<u8>>>,
        scroll_calls: usize,
        remove_calls: usize,
    }

    /// The mock of `PdfAnnotationAgent::Container`. Its answer to
    /// `find_and_highlight_text_fragments` is fixed, and it records the calls
    /// in a log that the test keeps.
    struct MockContainer {
        find_result: bool,
        log: Rc<RefCell<ContainerLog>>,
    }

    impl Container for MockContainer {
        fn find_and_highlight_text_fragments(&mut self, text_fragments: &[&[u8]]) -> bool {
            let fragments = text_fragments.iter().map(|f| f.to_vec()).collect();
            self.log.borrow_mut().find_calls.push(fragments);
            self.find_result
        }

        fn scroll_text_fragment_into_view(&mut self) {
            self.log.borrow_mut().scroll_calls += 1;
        }

        fn remove_text_fragments(&mut self) {
            self.log.borrow_mut().remove_calls += 1;
        }
    }

    /// The fake of `FakeAnnotationAgentHost`. It records every result of
    /// `DidFinishAttachment`, which the test reads.
    struct FakeHost {
        results: Rc<RefCell<Vec<(Rect, AttachmentResult)>>>,
    }

    impl AnnotationAgentHost for FakeHost {
        fn did_finish_attachment(
            &mut self,
            document_relative_rect: Rect,
            attachment_result: AttachmentResult,
        ) {
            self.results
                .borrow_mut()
                .push((document_relative_rect, attachment_result));
        }
    }

    /// The results that the host has received.
    type HostResults = Rc<RefCell<Vec<(Rect, AttachmentResult)>>>;

    /// Creates a glic agent with `selector` in `container`, with a fake host.
    /// The host results are returned with the agent.
    fn create_agent<'a>(
        container: &'a mut MockContainer,
        selector: Selector,
    ) -> (PdfAnnotationAgent<'a>, HostResults) {
        let results: HostResults = Rc::new(RefCell::new(Vec::new()));
        let host = FakeHost {
            results: Rc::clone(&results),
        };
        let agent =
            PdfAnnotationAgent::new(container, AnnotationType::Glic, selector, Box::new(host));
        (agent, results)
    }

    /// The only host result, which the test waits for.
    fn attachment_result(results: &HostResults) -> AttachmentResult {
        let results = results.borrow();
        assert_eq!(results.len(), 1, "DidFinishAttachment is called once");
        results[0].1
    }

    fn new_log() -> Rc<RefCell<ContainerLog>> {
        Rc::new(RefCell::new(ContainerLog::default()))
    }

    #[test]
    fn text_fragment_found() {
        let log = new_log();
        let mut container = MockContainer {
            find_result: true,
            log: Rc::clone(&log),
        };
        let (agent, results) = create_agent(
            &mut container,
            Selector::SerializedSelector(b"does_not_matter".to_vec()),
        );
        assert_eq!(
            log.borrow().find_calls,
            vec![vec![b"does_not_matter".to_vec()]]
        );
        assert_eq!(log.borrow().scroll_calls, 0);
        assert_eq!(attachment_result(&results), AttachmentResult::Success);
        drop(agent);
        assert_eq!(log.borrow().remove_calls, 1);
    }

    #[test]
    fn text_fragment_not_found() {
        let log = new_log();
        let mut container = MockContainer {
            find_result: false,
            log: Rc::clone(&log),
        };
        let (agent, results) = create_agent(
            &mut container,
            Selector::SerializedSelector(b"does_not_matter".to_vec()),
        );
        assert_eq!(
            log.borrow().find_calls,
            vec![vec![b"does_not_matter".to_vec()]]
        );
        assert_eq!(log.borrow().scroll_calls, 0);
        assert_eq!(
            attachment_result(&results),
            AttachmentResult::SelectorNotMatched
        );
        drop(agent);
        // A failed agent has nothing to remove.
        assert_eq!(log.borrow().remove_calls, 0);
    }

    #[test]
    fn empty_selector() {
        let log = new_log();
        let mut container = MockContainer {
            find_result: true,
            log: Rc::clone(&log),
        };
        let (agent, results) =
            create_agent(&mut container, Selector::SerializedSelector(Vec::new()));
        assert!(log.borrow().find_calls.is_empty());
        assert_eq!(log.borrow().scroll_calls, 0);
        assert_eq!(
            attachment_result(&results),
            AttachmentResult::SelectorNotMatched
        );
        drop(agent);
    }

    #[test]
    fn node_selector() {
        let log = new_log();
        let mut container = MockContainer {
            find_result: true,
            log: Rc::clone(&log),
        };
        let (agent, results) = create_agent(
            &mut container,
            Selector::NodeId(DomNodeIdType::from_unsafe_value(1)),
        );
        assert!(log.borrow().find_calls.is_empty());
        assert_eq!(log.borrow().scroll_calls, 0);
        assert_eq!(
            attachment_result(&results),
            AttachmentResult::SelectorNotMatched
        );
        drop(agent);
    }

    #[test]
    fn scroll_into_view() {
        let log = new_log();
        let mut container = MockContainer {
            find_result: true,
            log: Rc::clone(&log),
        };
        let (mut agent, _results) = create_agent(
            &mut container,
            Selector::SerializedSelector(b"does_not_matter".to_vec()),
        );
        agent.scroll_into_view(true);
        assert_eq!(log.borrow().scroll_calls, 1);
    }
}
