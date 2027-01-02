// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ElementHighlighter`: highlights tracked elements, for example to
//! anchor a bubble to them, in a way that does not depend on the framework.
//!
//! Each framework registers a [`Backend`]. The highlighter asks the backends in
//! order, and the first one that accepts the element does the highlight.

use std::cell::RefCell;
use std::rc::Rc;

use ui_base_s3::element_tracker::TrackedElement;
use ui_base_s3::safe_castable::SafeCastable;
use ui_base_s6::implementation_list::{Implementation, ImplementationList};

/// `ElementHighlighter::Highlight`: an active highlight. It stays active while
/// the value is alive, and dropping the value releases it.
pub trait Highlight {}

/// `ElementHighlighter::Backend`: highlighting support for the tracked elements
/// of one framework.
///
/// The C++ methods take a `TrackedElement&`. Here they take the shared pointer
/// that the tracker holds, because a highlight keeps a reference to the element.
pub trait Backend: SafeCastable {
    /// `CanBeHighlighted(element)`.
    fn can_be_highlighted(&self, element: &Rc<dyn TrackedElement>) -> bool;

    /// `AddHighlight(element)`. Returns `None` if the backend does not support
    /// the element, including because it belongs to another framework.
    fn add_highlight(&mut self, element: &Rc<dyn TrackedElement>) -> Option<Box<dyn Highlight>>;
}

/// `ui::ElementHighlighter`.
pub struct ElementHighlighter {
    /// The backends, in the order in which they were registered.
    backends: ImplementationList<dyn Backend>,
}

thread_local! {
    /// `GetElementHighlighter()`: the highlighter of this thread.
    static ELEMENT_HIGHLIGHTER: Rc<RefCell<ElementHighlighter>> =
        Rc::new(RefCell::new(ElementHighlighter::new()));
}

impl ElementHighlighter {
    /// `ElementHighlighter()`: a highlighter with no backends.
    fn new() -> Self {
        Self {
            backends: ImplementationList::new(),
        }
    }

    /// `GetElementHighlighter()`: the highlighter of this thread.
    pub fn get_element_highlighter() -> Rc<RefCell<ElementHighlighter>> {
        ELEMENT_HIGHLIGHTER.with(Rc::clone)
    }

    /// `MakeInstanceForTesting()`: a highlighter that is not the shared one.
    pub fn make_instance_for_testing() -> Box<ElementHighlighter> {
        Box::new(Self::new())
    }

    /// `CanBeHighlighted(element)`: true if some backend can highlight the
    /// element, so that `add_highlight` returns a highlight. False for a null
    /// element.
    pub fn can_be_highlighted(&self, element: Option<&Rc<dyn TrackedElement>>) -> bool {
        let Some(element) = element else {
            return false;
        };
        self.backends
            .iter()
            .any(|backend| backend.can_be_highlighted(element))
    }

    /// `AddHighlight(element)`: requests that the element be highlighted. The
    /// highlight stays active while the returned value is alive. Returns `None`
    /// if no backend can highlight the element, or if the element is null.
    pub fn add_highlight(
        &mut self,
        element: Option<&Rc<dyn TrackedElement>>,
    ) -> Option<Box<dyn Highlight>> {
        let element = element?;
        self.backends
            .iter_mut()
            .find_map(|backend| backend.add_highlight(element))
    }

    /// `MaybeRegisterBackend<T>(args...)`: registers the backend `T` unless a
    /// backend of that type is already registered.
    pub fn maybe_register_backend<T>(&mut self, backend: T)
    where
        T: Implementation<dyn Backend>,
    {
        self.backends.maybe_register(backend);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s3::element_identifier::{ElementContext, ElementIdentifier};
    use ui_base_s3::element_tracker::{
        CustomElementEventType, ElementTracker, SafeElementReference, Subscription,
    };
    use ui_base_s3::safe_castable::{SafeCastTarget, SafeCastableExt};

    ui_base_s3::unique_identifier_value!(ElementIdentifier, K_BUTTON1, "kButton1");
    ui_base_s3::unique_identifier_value!(ElementIdentifier, K_BUTTON2, "kButton2");
    ui_base_s3::unique_identifier_value!(ElementIdentifier, K_OTHER1, "kOther1");
    ui_base_s3::unique_identifier_value!(CustomElementEventType, K_ADD_HIGHLIGHT, "kAddHighlight");
    ui_base_s3::unique_identifier_value!(
        CustomElementEventType,
        K_REMOVE_HIGHLIGHT,
        "kRemoveHighlight"
    );

    const K_ELEMENT_CONTEXT: ElementContext = ElementContext::create_fake_context_for_testing(1);

    /// `test::TestElement`: an element of the framework that the tests use.
    struct TestElement {
        identifier: ElementIdentifier,
        context: ElementContext,
    }

    ui_base_s3::safe_castable_class!(TestElement);

    impl TrackedElement for TestElement {
        fn identifier(&self) -> ElementIdentifier {
            self.identifier
        }

        fn context(&self) -> ElementContext {
            self.context
        }
    }

    /// `test::TestElementOtherFramework`: an element of another framework.
    struct TestElementOtherFramework {
        identifier: ElementIdentifier,
        context: ElementContext,
    }

    ui_base_s3::safe_castable_class!(TestElementOtherFramework);

    impl TrackedElement for TestElementOtherFramework {
        fn identifier(&self) -> ElementIdentifier {
            self.identifier
        }

        fn context(&self) -> ElementContext {
            self.context
        }
    }

    /// `ElementTracker::Show()` of the test elements: tells the tracker that
    /// the element is shown.
    fn show(element: &Rc<dyn TrackedElement>) {
        ElementTracker::get_framework_delegate().notify_element_shown(element);
    }

    fn new_test_element(identifier: ElementIdentifier) -> Rc<dyn TrackedElement> {
        let element: Rc<TestElement> = Rc::new(TestElement {
            identifier,
            context: K_ELEMENT_CONTEXT,
        });
        element
    }

    fn new_other_framework_element(identifier: ElementIdentifier) -> Rc<dyn TrackedElement> {
        let element: Rc<TestElementOtherFramework> = Rc::new(TestElementOtherFramework {
            identifier,
            context: K_ELEMENT_CONTEXT,
        });
        element
    }

    /// Sends a custom event of the element, as `SendCustomEvent` does.
    fn send_custom_event(element: &Rc<dyn TrackedElement>, event: CustomElementEventType) {
        ElementTracker::get_framework_delegate().notify_custom_event(element, event);
    }

    /// `CanBeHighlighted` of the test backends: a button of the framework, of
    /// which the test uses the identifiers `kButton1` and `kButton2`.
    fn is_highlightable_button<E: SafeCastTarget>(element: &Rc<dyn TrackedElement>) -> bool {
        (**element).is_a::<E>()
            && (element.identifier() == K_BUTTON1 || element.identifier() == K_BUTTON2)
    }

    /// `TestElementHighlight`: sends the add event when it is made, and the
    /// remove event when it is dropped, if the element still exists.
    struct TestElementHighlight {
        element: SafeElementReference,
    }

    impl TestElementHighlight {
        fn new(element: &Rc<dyn TrackedElement>) -> Self {
            send_custom_event(element, K_ADD_HIGHLIGHT);
            Self {
                element: SafeElementReference::from_element(element),
            }
        }
    }

    impl Highlight for TestElementHighlight {}

    impl Drop for TestElementHighlight {
        fn drop(&mut self) {
            if let Some(element) = self.element.get() {
                send_custom_event(&element, K_REMOVE_HIGHLIGHT);
            }
        }
    }

    /// `TestElementHighlighter`: highlights the buttons of `TestElement`.
    struct TestElementHighlighter;

    ui_base_s3::safe_castable_class!(TestElementHighlighter);

    impl Backend for TestElementHighlighter {
        fn can_be_highlighted(&self, element: &Rc<dyn TrackedElement>) -> bool {
            is_highlightable_button::<TestElement>(element)
        }

        fn add_highlight(
            &mut self,
            element: &Rc<dyn TrackedElement>,
        ) -> Option<Box<dyn Highlight>> {
            if !(**element).is_a::<TestElement>() {
                return None;
            }
            if element.identifier() == K_BUTTON1 || element.identifier() == K_BUTTON2 {
                return Some(Box::new(TestElementHighlight::new(element)));
            }
            None
        }
    }

    impl Implementation<dyn Backend> for TestElementHighlighter {
        fn into_base(self: Box<Self>) -> Box<dyn Backend> {
            self
        }
    }

    /// `TestOtherElementHighlighter`: highlights the buttons of
    /// `TestElementOtherFramework`.
    struct TestOtherElementHighlighter;

    ui_base_s3::safe_castable_class!(TestOtherElementHighlighter);

    impl Backend for TestOtherElementHighlighter {
        fn can_be_highlighted(&self, element: &Rc<dyn TrackedElement>) -> bool {
            is_highlightable_button::<TestElementOtherFramework>(element)
        }

        fn add_highlight(
            &mut self,
            element: &Rc<dyn TrackedElement>,
        ) -> Option<Box<dyn Highlight>> {
            if !(**element).is_a::<TestElementOtherFramework>() {
                return None;
            }
            if element.identifier() == K_BUTTON1 || element.identifier() == K_BUTTON2 {
                return Some(Box::new(TestElementHighlight::new(element)));
            }
            None
        }
    }

    impl Implementation<dyn Backend> for TestOtherElementHighlighter {
        fn into_base(self: Box<Self>) -> Box<dyn Backend> {
            self
        }
    }

    /// The events that the mock callbacks of the test have seen, in order:
    /// the event and the address of the element.
    #[derive(Default)]
    struct EventLog {
        events: RefCell<Vec<(CustomElementEventType, usize)>>,
    }

    /// The address of an element, which tells the elements of a test apart even
    /// when they share an identifier.
    fn address(element: &Rc<dyn TrackedElement>) -> usize {
        Rc::as_ptr(element).cast::<()>() as usize
    }

    /// Subscribes to the add and remove events of the highlight.
    fn subscribe(log: &Rc<EventLog>) -> (Subscription, Subscription) {
        let tracker = ElementTracker::get_element_tracker();
        let add_log = Rc::clone(log);
        let subscribe_add = tracker.add_custom_event_callback(
            K_ADD_HIGHLIGHT,
            K_ELEMENT_CONTEXT,
            Rc::new(move |element| {
                if let Some(element) = element {
                    add_log
                        .events
                        .borrow_mut()
                        .push((K_ADD_HIGHLIGHT, address(&element)));
                }
            }),
        );
        let remove_log = Rc::clone(log);
        let subscribe_remove = tracker.add_custom_event_callback(
            K_REMOVE_HIGHLIGHT,
            K_ELEMENT_CONTEXT,
            Rc::new(move |element| {
                if let Some(element) = element {
                    remove_log
                        .events
                        .borrow_mut()
                        .push((K_REMOVE_HIGHLIGHT, address(&element)));
                }
            }),
        );
        (subscribe_add, subscribe_remove)
    }

    /// Returns the events seen since the last call, and clears them.
    fn take_events(log: &EventLog) -> Vec<(CustomElementEventType, usize)> {
        std::mem::take(&mut *log.events.borrow_mut())
    }

    #[test]
    fn can_be_highlighted() {
        let mut highlighter = ElementHighlighter::make_instance_for_testing();
        highlighter.maybe_register_backend(TestElementHighlighter);

        let button = new_test_element(K_BUTTON1);
        let other = new_test_element(K_OTHER1);
        let foreign_button = new_other_framework_element(K_BUTTON1);

        assert!(highlighter.can_be_highlighted(Some(&button)));
        assert!(!highlighter.can_be_highlighted(Some(&other)));
        assert!(!highlighter.can_be_highlighted(Some(&foreign_button)));
    }

    /// Test with multiple frameworks supported.
    #[test]
    fn can_be_highlighted_multi_framework() {
        let mut highlighter = ElementHighlighter::make_instance_for_testing();
        highlighter.maybe_register_backend(TestElementHighlighter);
        highlighter.maybe_register_backend(TestOtherElementHighlighter);

        let button = new_test_element(K_BUTTON1);
        let other = new_test_element(K_OTHER1);
        let foreign_button = new_other_framework_element(K_BUTTON1);

        assert!(highlighter.can_be_highlighted(Some(&button)));
        assert!(!highlighter.can_be_highlighted(Some(&other)));
        assert!(highlighter.can_be_highlighted(Some(&foreign_button)));
    }

    #[test]
    fn add_highlight() {
        // There shouldn't be add or remove highlight events for the elements
        // that the fixture does not handle, which the test tries first.
        let log = Rc::new(EventLog::default());
        let _subscriptions = subscribe(&log);

        let mut highlighter = ElementHighlighter::make_instance_for_testing();
        highlighter.maybe_register_backend(TestElementHighlighter);

        let button1 = new_test_element(K_BUTTON1);
        show(&button1);
        let button2 = new_test_element(K_BUTTON1);
        show(&button2);
        let other = new_test_element(K_OTHER1);
        show(&other);
        let foreign_button = new_other_framework_element(K_BUTTON1);
        show(&foreign_button);

        let other_hl = highlighter.add_highlight(Some(&other));
        let foreign_button_hl = highlighter.add_highlight(Some(&foreign_button));
        assert!(other_hl.is_none());
        assert!(foreign_button_hl.is_none());
        assert!(take_events(&log).is_empty());

        let button1_hl = highlighter.add_highlight(Some(&button1));
        assert_eq!(
            take_events(&log),
            vec![(K_ADD_HIGHLIGHT, address(&button1))]
        );
        let button2_hl = highlighter.add_highlight(Some(&button2));
        assert_eq!(
            take_events(&log),
            vec![(K_ADD_HIGHLIGHT, address(&button2))]
        );
        assert!(button1_hl.is_some());
        assert!(button2_hl.is_some());

        let mut button1_hl = button1_hl;
        let mut button2_hl = button2_hl;
        button1_hl.take();
        assert_eq!(
            take_events(&log),
            vec![(K_REMOVE_HIGHLIGHT, address(&button1))]
        );
        button2_hl.take();
        assert_eq!(
            take_events(&log),
            vec![(K_REMOVE_HIGHLIGHT, address(&button2))]
        );
    }

    /// Test with multiple frameworks supported.
    #[test]
    fn add_highlight_multi_framework() {
        // There shouldn't be add or remove highlight events for the elements
        // that the fixture does not handle, which the test tries first.
        let log = Rc::new(EventLog::default());
        let _subscriptions = subscribe(&log);

        let mut highlighter = ElementHighlighter::make_instance_for_testing();
        highlighter.maybe_register_backend(TestElementHighlighter);
        highlighter.maybe_register_backend(TestOtherElementHighlighter);

        let button1 = new_test_element(K_BUTTON1);
        show(&button1);
        let button2 = new_test_element(K_BUTTON1);
        show(&button2);
        let other = new_test_element(K_OTHER1);
        show(&other);
        let foreign_button = new_other_framework_element(K_BUTTON1);
        show(&foreign_button);

        let other_hl = highlighter.add_highlight(Some(&other));
        assert!(other_hl.is_none());
        assert!(take_events(&log).is_empty());

        let button1_hl = highlighter.add_highlight(Some(&button1));
        assert_eq!(
            take_events(&log),
            vec![(K_ADD_HIGHLIGHT, address(&button1))]
        );
        let button2_hl = highlighter.add_highlight(Some(&button2));
        assert_eq!(
            take_events(&log),
            vec![(K_ADD_HIGHLIGHT, address(&button2))]
        );
        let foreign_button_hl = highlighter.add_highlight(Some(&foreign_button));
        assert_eq!(
            take_events(&log),
            vec![(K_ADD_HIGHLIGHT, address(&foreign_button))]
        );
        assert!(button1_hl.is_some());
        assert!(button2_hl.is_some());
        assert!(foreign_button_hl.is_some());

        let mut foreign_button_hl = foreign_button_hl;
        let mut button1_hl = button1_hl;
        let mut button2_hl = button2_hl;
        foreign_button_hl.take();
        assert_eq!(
            take_events(&log),
            vec![(K_REMOVE_HIGHLIGHT, address(&foreign_button))]
        );
        button1_hl.take();
        assert_eq!(
            take_events(&log),
            vec![(K_REMOVE_HIGHLIGHT, address(&button1))]
        );
        button2_hl.take();
        assert_eq!(
            take_events(&log),
            vec![(K_REMOVE_HIGHLIGHT, address(&button2))]
        );
    }
}
