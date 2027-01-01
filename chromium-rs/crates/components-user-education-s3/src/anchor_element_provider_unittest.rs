// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/anchor_element_provider_unittest.cc`.
//!
//! The C++ test shows a `ui::test::TestElement`. Its Rust counterpart is
//! [`FakeElement`], a tracked element that is shown through the framework delegate
//! of the element tracker, as the C++ `Show()` does.

use std::rc::Rc;

use super::{AnchorElementProvider, AnchorElementProviderCommon};
use ui_base_s3::element_identifier::{ElementContext, ElementIdentifier};
use ui_base_s3::element_tracker::{ElementList, ElementTracker, TrackedElement};

ui_base_s3::unique_identifier_value!(ElementIdentifier, K_TEST_ELEMENT_ID1, "kTestElementId1");
ui_base_s3::unique_identifier_value!(ElementIdentifier, K_TEST_ELEMENT_ID2, "kTestElementId2");

const K_TEST_ELEMENT_CONTEXT1: ElementContext = ElementContext::create_fake_context_for_testing(1);
const K_TEST_ELEMENT_CONTEXT2: ElementContext = ElementContext::create_fake_context_for_testing(2);

/// `ui::test::TestElement`: a tracked element that the test shows.
struct FakeElement {
    identifier: ElementIdentifier,
    context: ElementContext,
}

ui_base_s3::safe_castable_class!(FakeElement);

impl TrackedElement for FakeElement {
    fn identifier(&self) -> ElementIdentifier {
        self.identifier
    }

    fn context(&self) -> ElementContext {
        self.context
    }
}

impl FakeElement {
    /// `Show()`: tells the element tracker that the element is shown.
    fn show(self: &Rc<Self>) {
        let element: Rc<dyn TrackedElement> = self.clone();
        ElementTracker::get_framework_delegate().notify_element_shown(&element);
    }
}

#[test]
fn common_provider_retrieves_a_single_element() {
    let el = Rc::new(FakeElement {
        identifier: K_TEST_ELEMENT_ID1,
        context: K_TEST_ELEMENT_CONTEXT1,
    });
    let el_dyn: Rc<dyn TrackedElement> = el.clone();
    let provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);

    // No visible element, so returns nothing.
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());

    el.show();
    // Finds the visible element.
    let found = provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .expect("the shown element is found");
    assert!(Rc::ptr_eq(&found, &el_dyn));

    // Does not find the element in the wrong context.
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT2, None, None)
        .is_none());

    // A wrong identifier does not find the element.
    let provider2 = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID2);
    assert!(provider2
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());

    // Finds an element that the filter accepts.
    let accept_el = el_dyn.clone();
    let accepting: super::AnchorElementFilter = Some(Rc::new(move |elements: &ElementList| {
        elements
            .first()
            .filter(|element| Rc::ptr_eq(element, &accept_el))
            .cloned()
    }));
    let found = provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, accepting, None)
        .expect("the filter accepts the element");
    assert!(Rc::ptr_eq(&found, &el_dyn));

    // Does not find an element that the filter rejects.
    let reject_el = el_dyn.clone();
    let rejecting: super::AnchorElementFilter = Some(Rc::new(move |elements: &ElementList| {
        elements
            .first()
            .filter(|element| !Rc::ptr_eq(element, &reject_el))
            .cloned()
    }));
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, rejecting, None)
        .is_none());
}

#[test]
fn common_provider_finds_no_element_when_none_is_shown() {
    let provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT2, None, None)
        .is_none());
    // A provider for another identifier finds nothing too.
    let provider2 = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID2);
    assert!(provider2
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());
}

#[test]
fn common_provider_in_any_context_finds_no_element_when_none_is_shown() {
    let mut provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    provider.set_in_any_context(true);
    assert!(provider.in_any_context());
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());
}

#[test]
fn common_provider_with_filter_finds_no_element_when_none_is_shown() {
    let mut provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    provider
        .set_anchor_element_filter(Some(std::rc::Rc::new(|elements| elements.first().cloned())));
    assert!(provider.anchor_element_filter().is_some());
    assert!(provider
        .get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None)
        .is_none());
}

#[test]
fn common_provider_keeps_its_identifier() {
    let provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    assert_eq!(K_TEST_ELEMENT_ID1, provider.anchor_element_id());
    assert!(!provider.in_any_context());
    assert!(provider.anchor_element_filter().is_none());
}

#[test]
#[should_panic(expected = "Cannot call GetAnchorElement on default-constructed object.")]
fn default_provider_cannot_get_an_anchor_element() {
    let provider = AnchorElementProviderCommon::new();
    let _ = provider.get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, None);
}

#[test]
#[should_panic(expected = "Cannot specify an index for a default anchor element provider.")]
fn common_provider_rejects_an_index() {
    let provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    let _ = provider.get_anchor_element(K_TEST_ELEMENT_CONTEXT1, None, Some(1));
}

#[test]
#[should_panic(expected = "Should never call on default anchor element provider.")]
fn common_provider_has_no_next_valid_index() {
    let provider = AnchorElementProviderCommon::with_anchor_element_id(K_TEST_ELEMENT_ID1);
    let _ = provider.get_next_valid_index(0);
}
