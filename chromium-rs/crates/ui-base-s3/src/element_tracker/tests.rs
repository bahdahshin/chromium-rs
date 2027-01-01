// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `element_tracker_unittest.cc`.
//!
//! The C++ tests use `test::TestElement` from `element_test_util`, which is not
//! in this crate. The fixtures below do the same: a shown element is in the
//! tracker, and dropping a visible one hides it. In C++, the destructor calls
//! `Hide()`, which passes the element to the callbacks. A dropped element has no
//! `Rc`, so here its hidden callbacks get no element.

use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

crate::unique_identifier_value!(
    ElementIdentifier,
    ELEMENT_IDENTIFIER1,
    "kElementIdentifier1"
);
crate::unique_identifier_value!(
    ElementIdentifier,
    ELEMENT_IDENTIFIER2,
    "element_tracker_unittest::kElementIdentifier2"
);
crate::unique_identifier_value!(
    CustomElementEventType,
    CUSTOM_EVENT_TYPE1,
    "element_tracker_unittest::kCustomEventType1"
);

const ELEMENT_IDENTIFIER1_NAME: &str = "kElementIdentifier1";
const ELEMENT_CONTEXT1: ElementContext = ElementContext::create_fake_context_for_testing(1);
const ELEMENT_CONTEXT2: ElementContext = ElementContext::create_fake_context_for_testing(2);

/// `EventTestStruct::kCustomEventType2`: an event declared in a class.
struct EventTestStruct;

impl EventTestStruct {
    crate::unique_identifier_value!(
        CustomElementEventType,
        CUSTOM_EVENT_TYPE2,
        "EventTestStruct::kCustomEventType2"
    );
}

/// The state that all test elements share.
struct TestElementBase {
    identifier: ElementIdentifier,
    context: ElementContext,
    secondary_id: String,
    visible: Cell<bool>,
}

/// The operations of `test::TestElementBase`.
trait TestElementOps: TrackedElement + Sized + 'static {
    fn base(&self) -> &TestElementBase;
}

macro_rules! test_element {
    ($name:ident) => {
        struct $name {
            base: TestElementBase,
        }

        crate::safe_castable_class!($name);

        impl $name {
            fn new(id: ElementIdentifier, context: ElementContext) -> Rc<Self> {
                Self::with_secondary_id(id, context, "")
            }

            fn with_secondary_id(
                id: ElementIdentifier,
                context: ElementContext,
                secondary_id: &str,
            ) -> Rc<Self> {
                Rc::new(Self {
                    base: TestElementBase {
                        identifier: id,
                        context,
                        secondary_id: secondary_id.to_string(),
                        visible: Cell::new(false),
                    },
                })
            }
        }

        impl TrackedElement for $name {
            fn identifier(&self) -> ElementIdentifier {
                self.base.identifier
            }

            fn context(&self) -> ElementContext {
                self.base.context
            }

            fn get_secondary_identifier(&self) -> String {
                if self.base.secondary_id.is_empty() {
                    format!("address:{:#x}", address_of(self))
                } else {
                    self.base.secondary_id.clone()
                }
            }
        }

        impl TestElementOps for $name {
            fn base(&self) -> &TestElementBase {
                &self.base
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                if self.base.visible.get() {
                    self.base.visible.set(false);
                    ElementTracker::get_element_tracker().notify_hidden_parts(
                        self.base.identifier.identifier(),
                        self.base.context,
                        address_of(self),
                        None,
                    );
                }
            }
        }
    };
}

test_element!(TestElement);
test_element!(TestElementOtherFramework);

/// `TestElementBase::Show()`.
fn show<T: TestElementOps>(element: &Rc<T>) {
    if element.base().visible.get() {
        return;
    }
    element.base().visible.set(true);
    let shown: Rc<dyn TrackedElement> = element.clone();
    ElementTracker::get_framework_delegate().notify_element_shown(&shown);
}

/// `TestElementBase::Activate()`.
fn activate<T: TestElementOps>(element: &Rc<T>) {
    assert!(element.base().visible.get());
    let shown: Rc<dyn TrackedElement> = element.clone();
    ElementTracker::get_framework_delegate().notify_element_activated(&shown);
}

/// `TestElementBase::Hide()`.
fn hide<T: TestElementOps>(element: &Rc<T>) {
    if !element.base().visible.get() {
        return;
    }
    element.base().visible.set(false);
    let hidden: Rc<dyn TrackedElement> = element.clone();
    ElementTracker::get_framework_delegate().notify_element_hidden(&hidden);
}

/// `NotifyCustomEvent` of the framework delegate, for an element that is not shown.
fn notify_custom_event<T: TestElementOps>(element: &Rc<T>, event_type: CustomElementEventType) {
    let sent: Rc<dyn TrackedElement> = element.clone();
    ElementTracker::get_framework_delegate().notify_custom_event(&sent, event_type);
}

fn tracker() -> Rc<ElementTracker> {
    ElementTracker::get_element_tracker()
}

/// The address of an element, for comparisons. Zero for none.
fn addr<T: ?Sized>(element: &T) -> usize {
    address_of(element)
}

fn addr_opt(element: Option<Rc<dyn TrackedElement>>) -> usize {
    element.map_or(0, |e| addr(e.as_ref()))
}

fn addrs(list: &ElementList) -> Vec<usize> {
    list.iter().map(|e| addr(e.as_ref())).collect()
}

fn sorted(mut values: Vec<usize>) -> Vec<usize> {
    values.sort_unstable();
    values
}

fn dynamic<T: TrackedElement + 'static>(element: &Rc<T>) -> Rc<dyn TrackedElement> {
    element.clone()
}

/// The action that a [`Mock`] runs on each call.
type ActionFn = Rc<dyn Fn(&ElementArg)>;

/// `UNCALLED_MOCK_CALLBACK` and `EXPECT_CALL`: records the element that each
/// call receives (zero for none), and runs an optional action.
#[derive(Default)]
struct Mock {
    calls: RefCell<Vec<usize>>,
    action: RefCell<Option<ActionFn>>,
}

impl Mock {
    fn callback(self: &Rc<Self>) -> Callback {
        let mock = Rc::clone(self);
        Rc::new(move |element: ElementArg| {
            mock.calls.borrow_mut().push(addr_opt(element.clone()));
            let action = mock.action.borrow().clone();
            if let Some(action) = action {
                action(&element);
            }
        })
    }

    fn set_action(&self, action: impl Fn(&ElementArg) + 'static) {
        *self.action.borrow_mut() = Some(Rc::new(action));
    }

    fn take(&self) -> Vec<usize> {
        std::mem::take(&mut *self.calls.borrow_mut())
    }

    /// `EXPECT_CALL_IN_SCOPE`: the calls made by `f` are exactly `expected`.
    fn in_scope(&self, expected: &[usize], f: impl FnOnce()) {
        assert!(self.calls.borrow().is_empty(), "unexpected call");
        f();
        assert_eq!(expected.to_vec(), self.take());
    }

    /// `UNCALLED_MOCK_CALLBACK`: no call happened since the last check.
    fn verify_uncalled(&self) {
        assert!(self.calls.borrow().is_empty(), "unexpected call");
    }
}

#[test]
fn tracked_element_is_a() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e1: Rc<dyn TrackedElement> = e1;
    let e2: Rc<dyn TrackedElement> = e2;
    assert!(e1.is_a::<TestElement>());
    assert!(!e1.is_a::<TestElementOtherFramework>());
    assert!(!e2.is_a::<TestElement>());
    assert!(e2.is_a::<TestElementOtherFramework>());
}

#[test]
fn tracked_element_as_a() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    let d1 = dynamic(&e1);
    let d2 = dynamic(&e2);
    assert!(d1
        .as_a::<TestElement>()
        .is_some_and(|t| std::ptr::eq(t, e1.as_ref())));
    assert!(d1.as_a::<TestElementOtherFramework>().is_none());
    assert!(d2.as_a::<TestElement>().is_none());
    assert!(d2
        .as_a::<TestElementOtherFramework>()
        .is_some_and(|t| std::ptr::eq(t, e2.as_ref())));
}

#[test]
fn get_unique_element() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let t = tracker();
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1)
        .is_none());
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1)
        .is_none());
    show(&e1);
    assert_eq!(
        addr(e1.as_ref()),
        addr_opt(t.get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1)
        .is_none());
    show(&e2);
    assert_eq!(
        addr(e1.as_ref()),
        addr_opt(t.get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        addr(e2.as_ref()),
        addr_opt(t.get_unique_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    hide(&e1);
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1)
        .is_none());
    assert_eq!(
        addr(e2.as_ref()),
        addr_opt(t.get_unique_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    hide(&e2);
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1)
        .is_none());
    assert!(t
        .get_unique_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1)
        .is_none());
}

#[test]
fn get_first_matching_element() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let t = tracker();
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    show(&e1);
    assert_eq!(
        addr(e1.as_ref()),
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    show(&e2);
    assert_eq!(
        addr(e1.as_ref()),
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        addr(e2.as_ref()),
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    hide(&e1);
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        addr(e2.as_ref()),
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
    hide(&e2);
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1))
    );
    assert_eq!(
        0,
        addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1))
    );
}

#[test]
fn get_first_matching_element_with_multiple_elements() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let t = tracker();
    let first = || addr_opt(t.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert_eq!(0, first());
    show(&e1);
    assert_eq!(addr(e1.as_ref()), first());
    show(&e2);
    assert_eq!(addr(e1.as_ref()), first());
    hide(&e1);
    assert_eq!(addr(e2.as_ref()), first());
    show(&e1);
    assert_eq!(addr(e2.as_ref()), first());
    hide(&e2);
    assert_eq!(addr(e1.as_ref()), first());
    hide(&e1);
    assert_eq!(0, first());
}

#[test]
fn get_all_matching_elements() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let t = tracker();
    let all = || addrs(&t.get_all_matching_elements(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert_eq!(Vec::<usize>::new(), all());
    show(&e1);
    assert_eq!(vec![addr(e1.as_ref())], all());
    show(&e2);
    assert_eq!(vec![addr(e1.as_ref()), addr(e2.as_ref())], all());
    hide(&e1);
    assert_eq!(vec![addr(e2.as_ref())], all());
    show(&e1);
    assert_eq!(vec![addr(e2.as_ref()), addr(e1.as_ref())], all());
    hide(&e2);
    assert_eq!(vec![addr(e1.as_ref())], all());
    hide(&e1);
    assert_eq!(Vec::<usize>::new(), all());
}

#[test]
fn get_all_matching_elements_in_any_context() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let t = tracker();
    let any1 = || {
        sorted(addrs(
            &t.get_all_matching_elements_in_any_context(ELEMENT_IDENTIFIER1),
        ))
    };
    let any2 = || {
        sorted(addrs(
            &t.get_all_matching_elements_in_any_context(ELEMENT_IDENTIFIER2),
        ))
    };
    assert_eq!(Vec::<usize>::new(), any1());
    show(&e1);
    assert_eq!(vec![addr(e1.as_ref())], any1());
    show(&e2);
    show(&e3);
    show(&e4);
    assert_eq!(
        sorted(vec![
            addr(e1.as_ref()),
            addr(e2.as_ref()),
            addr(e3.as_ref())
        ]),
        any1()
    );
    hide(&e1);
    assert_eq!(sorted(vec![addr(e2.as_ref()), addr(e3.as_ref())]), any1());
    assert_eq!(vec![addr(e4.as_ref())], any2());
    hide(&e4);
    assert_eq!(Vec::<usize>::new(), any2());
}

#[test]
fn get_element_in_any_context() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let t = tracker();
    let any1 = || addr_opt(t.get_element_in_any_context(ELEMENT_IDENTIFIER1));
    assert_eq!(0, any1());
    show(&e1);
    assert_eq!(addr(e1.as_ref()), any1());
    show(&e2);
    show(&e3);
    show(&e4);
    let candidates = [addr(e1.as_ref()), addr(e2.as_ref()), addr(e3.as_ref())];
    assert!(candidates.contains(&any1()));
    hide(&e1);
    let candidates = [addr(e2.as_ref()), addr(e3.as_ref())];
    assert!(candidates.contains(&any1()));
    assert_eq!(
        addr(e4.as_ref()),
        addr_opt(t.get_element_in_any_context(ELEMENT_IDENTIFIER2))
    );
    hide(&e4);
    assert_eq!(
        0,
        addr_opt(t.get_element_in_any_context(ELEMENT_IDENTIFIER2))
    );
}

#[test]
fn is_element_visible() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let t = tracker();
    let visible = |id, ctx| t.is_element_visible(id, ctx);
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    show(&e1);
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    show(&e2);
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    show(&e3);
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    hide(&e2);
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    hide(&e1);
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
    hide(&e3);
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1));
    assert!(!visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2));
}

#[test]
fn add_element_shown_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_shown_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    mock.in_scope(&[addr(e1.as_ref())], || show(&e1));
    show(&e2);
    show(&e3);
    activate(&e1);
    hide(&e1);
    mock.in_scope(&[addr(e4.as_ref())], || show(&e4));
    drop(subscription);
    mock.verify_uncalled();
}

#[test]
fn add_element_shown_in_any_context_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_shown_in_any_context_callback(ELEMENT_IDENTIFIER1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    mock.in_scope(&[addr(e1.as_ref())], || show(&e1));
    show(&e2);
    mock.in_scope(&[addr(e3.as_ref())], || show(&e3));
    activate(&e1);
    hide(&e1);
    mock.in_scope(&[addr(e4.as_ref())], || show(&e4));
    drop(subscription);
}

#[test]
fn add_element_activated_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_activated_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    show(&e2);
    show(&e3);
    show(&e4);
    mock.in_scope(&[addr(e1.as_ref())], || activate(&e1));
    mock.in_scope(&[addr(e4.as_ref())], || activate(&e4));
    mock.in_scope(&[addr(e1.as_ref())], || activate(&e1));
    activate(&e2);
    activate(&e3);
    drop(subscription);
}

#[test]
fn add_element_activated_in_any_context_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_activated_in_any_context_callback(ELEMENT_IDENTIFIER1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    show(&e1);
    show(&e2);
    show(&e3);
    mock.in_scope(&[addr(e1.as_ref())], || activate(&e1));
    activate(&e2);
    mock.in_scope(&[addr(e3.as_ref())], || activate(&e3));
    drop(subscription);
}

#[test]
fn add_element_hidden_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_hidden_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e4 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    show(&e2);
    show(&e3);
    show(&e4);
    activate(&e1);
    activate(&e4);
    hide(&e2);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    hide(&e3);
    mock.in_scope(&[addr(e4.as_ref())], || hide(&e4));
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    drop(subscription);
}

#[test]
fn add_element_hidden_in_any_context_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_hidden_in_any_context_callback(ELEMENT_IDENTIFIER1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    let e3 = TestElementOtherFramework::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    show(&e1);
    show(&e2);
    show(&e3);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    hide(&e2);
    mock.in_scope(&[addr(e3.as_ref())], || hide(&e3));
    drop(subscription);
}

#[test]
fn add_custom_event_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_custom_event_callback(CUSTOM_EVENT_TYPE1, ELEMENT_CONTEXT1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    show(&e1);
    show(&e2);
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE1)
    });
    notify_custom_event(&e2, CUSTOM_EVENT_TYPE1);
    mock.verify_uncalled();
    drop(subscription);
}

#[test]
fn add_custom_event_callback_with_id() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription = t.add_custom_event_callback_with_id(
        CUSTOM_EVENT_TYPE1,
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        mock.callback(),
    );
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT1);
    show(&e1);
    show(&e2);
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE1)
    });
    notify_custom_event(&e2, CUSTOM_EVENT_TYPE1);
    mock.verify_uncalled();
    drop(subscription);
}

#[test]
fn add_custom_event_in_any_context_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_custom_event_in_any_context_callback(CUSTOM_EVENT_TYPE1, mock.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    show(&e1);
    show(&e2);
    // These elements have different identifiers and contexts, but both trigger the callback.
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE1)
    });
    mock.in_scope(&[addr(e2.as_ref())], || {
        notify_custom_event(&e2, CUSTOM_EVENT_TYPE1)
    });
    drop(subscription);
}

#[test]
fn add_custom_event_in_any_context_callback_with_id() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription = t.add_custom_event_in_any_context_callback_with_id(
        CUSTOM_EVENT_TYPE1,
        ELEMENT_IDENTIFIER1,
        mock.callback(),
    );
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    show(&e1);
    show(&e2);
    show(&e3);
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE1)
    });
    mock.in_scope(&[addr(e2.as_ref())], || {
        notify_custom_event(&e2, CUSTOM_EVENT_TYPE1)
    });
    // This element does not share the identifier, so it does not trigger the callback.
    notify_custom_event(&e3, CUSTOM_EVENT_TYPE1);
    mock.verify_uncalled();
    drop(subscription);
}

#[test]
fn add_class_custom_event_callback() {
    let mock = Rc::new(Mock::default());
    let t = tracker();
    let subscription = t.add_custom_event_callback(
        EventTestStruct::CUSTOM_EVENT_TYPE2,
        ELEMENT_CONTEXT1,
        mock.callback(),
    );
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, EventTestStruct::CUSTOM_EVENT_TYPE2)
    });
    drop(subscription);
}

#[test]
fn multiple_custom_event_callbacks() {
    crate::unique_identifier_value!(
        CustomElementEventType,
        CUSTOM_EVENT_TYPE2_LOCAL,
        "element_tracker_unittest::kCustomEventType2"
    );
    let mock = Rc::new(Mock::default());
    let mock2 = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_custom_event_callback(CUSTOM_EVENT_TYPE1, ELEMENT_CONTEXT1, mock.callback());
    let subscription2 =
        t.add_custom_event_callback(CUSTOM_EVENT_TYPE2_LOCAL, ELEMENT_CONTEXT1, mock2.callback());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE1)
    });
    mock2.in_scope(&[addr(e1.as_ref())], || {
        notify_custom_event(&e1, CUSTOM_EVENT_TYPE2_LOCAL)
    });
    drop(subscription);
    drop(subscription2);
}

#[test]
fn cleanup_after_element_hidden() {
    // An isolated tracker, so that other tests do not change its data.
    let tracker = ElementTracker::new();
    assert!(tracker.element_data.borrow().is_empty());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    tracker.notify_shown(&dynamic(&e1));
    assert_eq!(1, tracker.element_data.borrow().len());
    {
        let mock = Rc::new(Mock::default());
        let subscription = tracker.add_element_shown_callback(
            ELEMENT_IDENTIFIER1,
            ELEMENT_CONTEXT1,
            mock.callback(),
        );
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    tracker.notify_hidden(&dynamic(&e1));
    assert!(tracker.element_data.borrow().is_empty());
}

#[test]
fn cleanup_after_callbacks_removed() {
    let tracker = ElementTracker::new();
    assert!(tracker.element_data.borrow().is_empty());
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let any = || Rc::new(Mock::default()).callback();

    // Add element shown callback. An element is shown transiently during the subscription.
    {
        let subscription =
            tracker.add_element_shown_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        tracker.notify_shown(&dynamic(&e1));
        assert_eq!(1, tracker.element_data.borrow().len());
        tracker.notify_hidden(&dynamic(&e1));
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    assert!(tracker.element_data.borrow().is_empty());
    // Each other kind of callback creates the data while it lives.
    {
        let subscription =
            tracker.add_element_shown_in_any_context_callback(ELEMENT_IDENTIFIER1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    assert!(tracker.element_data.borrow().is_empty());
    {
        let subscription =
            tracker.add_element_activated_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    assert!(tracker.element_data.borrow().is_empty());
    {
        let subscription =
            tracker.add_element_hidden_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    assert!(tracker.element_data.borrow().is_empty());
    {
        let subscription =
            tracker.add_custom_event_callback(CUSTOM_EVENT_TYPE1, ELEMENT_CONTEXT1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        drop(subscription);
    }
    assert!(tracker.element_data.borrow().is_empty());
    // Add and remove multiple callbacks.
    {
        let sub1 = tracker.add_element_shown_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        let sub2 =
            tracker.add_element_activated_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        let sub3 =
            tracker.add_element_hidden_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, any());
        assert_eq!(1, tracker.element_data.borrow().len());
        drop((sub1, sub2, sub3));
    }
    assert!(tracker.element_data.borrow().is_empty());
}

/// Replaces the subscription in `slot` with nothing, and returns it to be dropped
/// outside the callback.
fn take_subscription(slot: &RefCell<Option<Subscription>>) {
    let old = slot.borrow_mut().take();
    drop(old);
}

#[test]
fn remove_callback_during_remove() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let mock = Rc::new(Mock::default());
    let slot = Rc::new(RefCell::new(None));
    *slot.borrow_mut() = Some(tracker().add_element_hidden_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        mock.callback(),
    ));
    let action_slot = Rc::clone(&slot);
    mock.set_action(move |_| take_subscription(&action_slot));
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    show(&e1);
    hide(&e1);
    mock.verify_uncalled();
}

#[test]
fn remove_and_then_add_callback_during_remove() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let mock = Rc::new(Mock::default());
    let slot = Rc::new(RefCell::new(None));
    *slot.borrow_mut() = Some(tracker().add_element_hidden_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        mock.callback(),
    ));
    let action_slot = Rc::clone(&slot);
    let callback = mock.callback();
    mock.set_action(move |_| {
        take_subscription(&action_slot);
        let new_sub = tracker().add_element_hidden_callback(
            ELEMENT_IDENTIFIER1,
            ELEMENT_CONTEXT1,
            Rc::clone(&callback),
        );
        *action_slot.borrow_mut() = Some(new_sub);
    });
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    take_subscription(&slot);
}

#[test]
fn remove_and_then_add_different_callback_during_remove() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let mock = Rc::new(Mock::default());
    let shown_mock = Rc::new(Mock::default());
    let slot = Rc::new(RefCell::new(None));
    *slot.borrow_mut() = Some(tracker().add_element_hidden_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        mock.callback(),
    ));
    let action_slot = Rc::clone(&slot);
    let shown_callback = shown_mock.callback();
    mock.set_action(move |_| {
        take_subscription(&action_slot);
        let new_sub = tracker().add_element_shown_callback(
            ELEMENT_IDENTIFIER1,
            ELEMENT_CONTEXT1,
            Rc::clone(&shown_callback),
        );
        *action_slot.borrow_mut() = Some(new_sub);
    });
    show(&e1);
    mock.in_scope(&[addr(e1.as_ref())], || hide(&e1));
    shown_mock.in_scope(&[addr(e1.as_ref())], || show(&e1));
    hide(&e1);
    take_subscription(&slot);
}

#[test]
fn multiple_callbacks_for_same_event() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let mock = Rc::new(Mock::default());
    let mock2 = Rc::new(Mock::default());
    let t = tracker();
    let subscription =
        t.add_element_hidden_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, mock.callback());
    let subscription2 =
        t.add_element_hidden_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, mock2.callback());
    show(&e1);
    hide(&e1);
    // The order of the two callbacks is not specified, so only their sets of calls are checked.
    assert_eq!(vec![addr(e1.as_ref())], mock.take());
    assert_eq!(vec![addr(e1.as_ref())], mock2.take());
    drop(subscription);
    drop(subscription2);
}

#[test]
fn hide_during_show_callback() {
    // An isolated tracker, so that the cleanup can be checked.
    let tracker = ElementTracker::new();
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let slot: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
    let weak_tracker = Rc::downgrade(&tracker);
    let action_slot = Rc::clone(&slot);
    let e1_address = addr(e1.as_ref());
    let callback: Callback = Rc::new(move |_element: ElementArg| {
        take_subscription(&action_slot);
        if let Some(tracker) = weak_tracker.upgrade() {
            tracker.notify_hidden_parts(
                ELEMENT_IDENTIFIER1.identifier(),
                ELEMENT_CONTEXT1,
                e1_address,
                None,
            );
        }
    });
    *slot.borrow_mut() =
        Some(tracker.add_element_shown_callback(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1, callback));
    tracker.notify_shown(&dynamic(&e1));
    // Cleanup still happens after all callbacks return.
    assert!(tracker.element_data.borrow().is_empty());
}

#[test]
fn hide_during_show_callback_multiple_listeners() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let called1 = Rc::new(Cell::new(false));
    let called2 = Rc::new(Cell::new(false));
    let weak_e1 = Rc::downgrade(&e1);
    let e1_address = addr(e1.as_ref());
    let flag1 = Rc::clone(&called1);
    // The first callback is called normally, and hides the element.
    let subscription1 = tracker().add_element_shown_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        Rc::new(move |element: ElementArg| {
            assert_eq!(e1_address, addr_opt(element));
            flag1.set(true);
            if let Some(e1) = weak_e1.upgrade() {
                hide(&e1);
            }
        }),
    );
    // The second callback is still called, because of how the callback list works,
    // but it receives no element.
    let flag2 = Rc::clone(&called2);
    let subscription2 = tracker().add_element_shown_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        Rc::new(move |element: ElementArg| {
            assert!(element.is_none());
            flag2.set(true);
        }),
    );
    // The any-context callbacks are not called once the element is gone.
    let subscription3 = tracker().add_element_shown_in_any_context_callback(
        ELEMENT_IDENTIFIER1,
        Rc::new(|_element: ElementArg| panic!("unexpected call")),
    );
    show(&e1);
    assert!(called1.get());
    assert!(called2.get());
    drop((subscription1, subscription2, subscription3));
}

#[test]
fn get_all_contexts_for_testing() {
    let t = tracker();
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    assert!(t.get_all_contexts_for_testing().is_empty());
    show(&e1);
    assert_eq!(
        BTreeSet::from([ELEMENT_CONTEXT1]),
        t.get_all_contexts_for_testing()
    );
    show(&e2);
    show(&e3);
    assert_eq!(
        BTreeSet::from([ELEMENT_CONTEXT1, ELEMENT_CONTEXT2]),
        t.get_all_contexts_for_testing()
    );
    hide(&e1);
    assert_eq!(
        BTreeSet::from([ELEMENT_CONTEXT2]),
        t.get_all_contexts_for_testing()
    );
}

#[test]
fn get_all_elements_for_testing_in_any_context() {
    let t = tracker();
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    assert!(t.get_all_elements_for_testing(None).is_empty());
    show(&e1);
    assert_eq!(
        vec![addr(e1.as_ref())],
        sorted(addrs(&t.get_all_elements_for_testing(None)))
    );
    show(&e2);
    show(&e3);
    assert_eq!(
        sorted(vec![
            addr(e1.as_ref()),
            addr(e2.as_ref()),
            addr(e3.as_ref())
        ]),
        sorted(addrs(&t.get_all_elements_for_testing(None)))
    );
    hide(&e1);
    assert_eq!(
        sorted(vec![addr(e2.as_ref()), addr(e3.as_ref())]),
        sorted(addrs(&t.get_all_elements_for_testing(None)))
    );
}

#[test]
fn get_all_elements_for_testing_in_specific_contexts() {
    let t = tracker();
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    let e2 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT2);
    let e3 = TestElement::new(ELEMENT_IDENTIFIER2, ELEMENT_CONTEXT2);
    let in_context = |context| sorted(addrs(&t.get_all_elements_for_testing(Some(context))));
    assert!(in_context(ELEMENT_CONTEXT1).is_empty());
    assert!(in_context(ELEMENT_CONTEXT2).is_empty());
    show(&e1);
    assert_eq!(vec![addr(e1.as_ref())], in_context(ELEMENT_CONTEXT1));
    assert!(in_context(ELEMENT_CONTEXT2).is_empty());
    show(&e2);
    show(&e3);
    assert_eq!(vec![addr(e1.as_ref())], in_context(ELEMENT_CONTEXT1));
    assert_eq!(
        sorted(vec![addr(e2.as_ref()), addr(e3.as_ref())]),
        in_context(ELEMENT_CONTEXT2)
    );
    hide(&e1);
    assert!(in_context(ELEMENT_CONTEXT1).is_empty());
    assert_eq!(
        sorted(vec![addr(e2.as_ref()), addr(e3.as_ref())]),
        in_context(ELEMENT_CONTEXT2)
    );
}

#[test]
fn safe_element_reference_element_remains_visible() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference = SafeElementReference::from_element(&dynamic(&e1));
    assert!(reference.is_set());
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
    activate(&e1);
    assert!(reference.is_set());
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
}

#[test]
fn safe_element_reference_element_hidden() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference = SafeElementReference::from_element(&dynamic(&e1));
    assert!(reference.is_set());
    hide(&e1);
    assert!(!reference.is_set());
    assert!(reference.get().is_none());
}

#[test]
fn safe_element_reference_get_as() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference = SafeElementReference::from_element(&dynamic(&e1));
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.with_as::<TestElement, _>(addr)
    );
    assert_eq!(
        None,
        reference.with_as::<TestElementOtherFramework, _>(addr)
    );
    hide(&e1);
    assert_eq!(None, reference.with_as::<TestElement, _>(addr));
}

#[test]
fn safe_element_reference_move() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference = SafeElementReference::from_element(&dynamic(&e1));
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
    hide(&e1);
    assert!(reference.get().is_none());
}

#[test]
fn safe_element_reference_move_assign() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference;
    {
        let reference2 = SafeElementReference::from_element(&dynamic(&e1));
        reference = reference2;
    }
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
    hide(&e1);
    assert!(reference.get().is_none());
}

#[test]
fn safe_element_reference_copy() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference2 = SafeElementReference::from_element(&dynamic(&e1));
    let reference = reference2.clone();
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference2.get().map(|e| addr(e.as_ref()))
    );
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
    hide(&e1);
    assert!(reference.get().is_none());
    assert!(reference2.get().is_none());
}

#[test]
fn safe_element_reference_copy_assign() {
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    show(&e1);
    let reference2 = SafeElementReference::from_element(&dynamic(&e1));
    let reference = reference2.clone();
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference2.get().map(|e| addr(e.as_ref()))
    );
    assert_eq!(
        Some(addr(e1.as_ref())),
        reference.get().map(|e| addr(e.as_ref()))
    );
    hide(&e1);
    assert!(reference.get().is_none());
    assert!(reference2.get().is_none());
}

#[test]
fn element_identifier_show_registers_identifier() {
    UniqueIdentifier::clear_known_identifiers_for_testing();
    let e1 = TestElement::new(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1);
    assert!(!ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME).is_set());
    show(&e1);
    assert_eq!(
        ELEMENT_IDENTIFIER1,
        ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME)
    );
    hide(&e1);
    assert_eq!(
        ELEMENT_IDENTIFIER1,
        ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME)
    );
}

#[test]
fn element_identifier_add_listener_registers_identifier() {
    UniqueIdentifier::clear_known_identifiers_for_testing();
    assert!(!ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME).is_set());
    let subscription = tracker().add_element_shown_callback(
        ELEMENT_IDENTIFIER1,
        ELEMENT_CONTEXT1,
        Rc::new(|_| {}),
    );
    assert_eq!(
        ELEMENT_IDENTIFIER1,
        ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME)
    );
    drop(subscription);
    assert_eq!(
        ELEMENT_IDENTIFIER1,
        ElementIdentifier::from_name(ELEMENT_IDENTIFIER1_NAME)
    );
}

/// An element that does not hide itself when it is dropped.
struct ForgetfulElement;

crate::safe_castable_class!(ForgetfulElement);

impl TrackedElement for ForgetfulElement {
    fn identifier(&self) -> ElementIdentifier {
        ELEMENT_IDENTIFIER1
    }

    fn context(&self) -> ElementContext {
        ELEMENT_CONTEXT1
    }

    fn get_secondary_identifier(&self) -> String {
        format!("address:{:#x}", address_of(self))
    }
}

/// Not in the C++ test, whose elements can't be dropped while they are shown.
#[test]
fn lookups_ignore_elements_dropped_without_being_hidden() {
    let tracker = ElementTracker::new();
    let first: Rc<dyn TrackedElement> = Rc::new(ForgetfulElement);
    tracker.notify_shown(&first);
    drop(first);
    assert!(!tracker.is_element_visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    assert!(tracker
        .get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1)
        .is_none());

    let second: Rc<dyn TrackedElement> = Rc::new(ForgetfulElement);
    tracker.notify_shown(&second);
    assert!(tracker.is_element_visible(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1));
    for found in [
        tracker.get_unique_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1),
        tracker.get_first_matching_element(ELEMENT_IDENTIFIER1, ELEMENT_CONTEXT1),
        tracker.get_element_in_any_context(ELEMENT_IDENTIFIER1),
    ] {
        assert!(found.is_some_and(|element| Rc::ptr_eq(&element, &second)));
    }
}
