// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/anchored_dialog_registry_unittest.cc`.
//!
//! `test::TestElement` and `test::TestElementOtherFramework` come from
//! `element_test_util`, which is not ported. Small elements stand in for them
//! here, with the same identifier and context.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::{AnchoredDialogRegistry, Backend, FocusTarget, Registration};
use ui_base_s3::element_identifier::{ElementContext, ElementIdentifier};
use ui_base_s3::element_tracker::TrackedElement;
use ui_base_s3::safe_castable::SafeCastableExt;
use ui_base_s6::implementation_list::Implementation;

ui_base_s3::unique_identifier_value!(ElementIdentifier, K_ANCHOR_ID, "kAnchorId");

const ELEMENT_CONTEXT: ElementContext = ElementContext::create_fake_context_for_testing(1);

/// `test::TestElement`.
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

/// `test::TestElementOtherFramework`.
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

#[derive(Default)]
struct TestFocusTarget {
    calls: RefCell<Vec<bool>>,
}

impl TestFocusTarget {
    fn calls(&self) -> Vec<bool> {
        self.calls.borrow().clone()
    }
}

impl FocusTarget for TestFocusTarget {
    fn focus_from_anchor(&self, reverse: bool) -> bool {
        self.calls.borrow_mut().push(reverse);
        true
    }
}

type Registered = Rc<RefCell<Vec<Weak<dyn FocusTarget>>>>;

/// The targets in `registered`, in registration order, that are still alive.
fn registered_targets(registered: &Registered) -> Vec<Rc<dyn FocusTarget>> {
    let entries: Vec<Weak<dyn FocusTarget>> = registered.borrow().clone();
    entries.iter().filter_map(Weak::upgrade).collect()
}

/// `FocusMostRecent`: enters the most recently registered dialog.
fn focus_most_recent(registered: &Registered, reverse: bool) -> bool {
    // The list is not borrowed while the target runs.
    let most_recent = registered.borrow().last().and_then(Weak::upgrade);
    match most_recent {
        Some(target) => target.focus_from_anchor(reverse),
        None => false,
    }
}

/// `TestRegistration`: removes its target from the backend when dropped.
struct TestRegistration {
    registered: Registered,
    target: Weak<dyn FocusTarget>,
}

impl Registration for TestRegistration {}

impl Drop for TestRegistration {
    fn drop(&mut self) {
        self.registered
            .borrow_mut()
            .retain(|entry| !Weak::ptr_eq(entry, &self.target));
    }
}

/// `TestBackendBase<ElementType>`, instantiated for one element type.
macro_rules! test_backend {
    ($name:ident, $element:ty) => {
        #[derive(Default)]
        struct $name {
            registered: Registered,
        }

        ui_base_s3::safe_castable_class!($name);

        impl Implementation<dyn Backend> for $name {
            fn into_base(self: Box<Self>) -> Box<dyn Backend> {
                self
            }
        }

        impl Backend for $name {
            fn register(
                &self,
                anchor: &dyn TrackedElement,
                target: &Rc<dyn FocusTarget>,
            ) -> Option<Box<dyn Registration>> {
                if !anchor.is_a::<$element>() {
                    return None;
                }
                self.registered.borrow_mut().push(Rc::downgrade(target));
                Some(Box::new(TestRegistration {
                    registered: Rc::clone(&self.registered),
                    target: Rc::downgrade(target),
                }))
            }
        }
    };
}

test_backend!(TestBackend, TestElement);
test_backend!(TestOtherBackend, TestElementOtherFramework);

fn make_element() -> Box<TestElement> {
    Box::new(TestElement {
        identifier: K_ANCHOR_ID,
        context: ELEMENT_CONTEXT,
    })
}

fn make_other_element() -> Box<TestElementOtherFramework> {
    Box::new(TestElementOtherFramework {
        identifier: K_ANCHOR_ID,
        context: ELEMENT_CONTEXT,
    })
}

#[test]
fn null_anchor() {
    let mut registry = AnchoredDialogRegistry::make_instance_for_testing();
    registry.maybe_register_backend(TestBackend::default());
    let target: Rc<dyn FocusTarget> = Rc::new(TestFocusTarget::default());
    assert!(registry.register(None, &target).is_none());
}

#[test]
fn no_supporting_backend() {
    let mut registry = AnchoredDialogRegistry::make_instance_for_testing();
    let anchor = make_element();
    let target = Rc::new(TestFocusTarget::default());
    let dyn_target: Rc<dyn FocusTarget> = target.clone();

    // No backends at all.
    assert!(registry.register(Some(&*anchor), &dyn_target).is_none());

    // Only a backend for a different framework.
    registry.maybe_register_backend(TestOtherBackend::default());
    assert!(registry.register(Some(&*anchor), &dyn_target).is_none());
    let other = registry
        .get_backend::<TestOtherBackend>()
        .expect("the other backend is registered");
    assert!(registered_targets(&other.registered).is_empty());
}

#[test]
fn registration_lifetime() {
    let mut registry = AnchoredDialogRegistry::make_instance_for_testing();
    registry.maybe_register_backend(TestBackend::default());
    let backend = registry
        .get_backend::<TestBackend>()
        .expect("the backend is registered");

    let anchor = make_element();
    let target = Rc::new(TestFocusTarget::default());
    let dyn_target: Rc<dyn FocusTarget> = target.clone();

    let registration = registry.register(Some(&*anchor), &dyn_target);
    assert!(registration.is_some());
    let entries = registered_targets(&backend.registered);
    assert_eq!(entries.len(), 1);
    assert!(Rc::ptr_eq(&entries[0], &dyn_target));

    assert!(focus_most_recent(&backend.registered, false));
    assert!(focus_most_recent(&backend.registered, true));
    assert_eq!(target.calls(), vec![false, true]);

    drop(registration);
    assert!(registered_targets(&backend.registered).is_empty());
    assert!(!focus_most_recent(&backend.registered, false));
}

#[test]
fn multiple_frameworks() {
    let mut registry = AnchoredDialogRegistry::make_instance_for_testing();
    registry.maybe_register_backend(TestBackend::default());
    registry.maybe_register_backend(TestOtherBackend::default());
    // Registering the same backend type again is a no-op.
    registry.maybe_register_backend(TestBackend::default());

    let anchor = make_element();
    let other_anchor = make_other_element();
    let target = Rc::new(TestFocusTarget::default());
    let other_target = Rc::new(TestFocusTarget::default());
    let dyn_target: Rc<dyn FocusTarget> = target.clone();
    let dyn_other_target: Rc<dyn FocusTarget> = other_target.clone();

    let registration = registry.register(Some(&*anchor), &dyn_target);
    let other_registration = registry.register(Some(&*other_anchor), &dyn_other_target);
    assert!(registration.is_some());
    assert!(other_registration.is_some());

    let backend = registry
        .get_backend::<TestBackend>()
        .expect("the backend is registered");
    let entries = registered_targets(&backend.registered);
    assert_eq!(entries.len(), 1);
    assert!(Rc::ptr_eq(&entries[0], &dyn_target));

    let other_backend = registry
        .get_backend::<TestOtherBackend>()
        .expect("the other backend is registered");
    let other_entries = registered_targets(&other_backend.registered);
    assert_eq!(other_entries.len(), 1);
    assert!(Rc::ptr_eq(&other_entries[0], &dyn_other_target));
}
