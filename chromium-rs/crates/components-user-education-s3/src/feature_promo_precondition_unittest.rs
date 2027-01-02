// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/feature_promo_precondition_unittest.cc`.
//!
//! The C++ gmock callbacks are closures that return the values queued for them.
//! The C++ `EXPECT_CHECK_DEATH` is `should_panic`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use components_user_education_s1::feature_promo_result::{Failure, FeaturePromoResult};

use super::{
    CachingFeaturePromoPrecondition, CallbackFeaturePromoPrecondition, CheckResult,
    FeaturePromoPrecondition, FeaturePromoPreconditionList, ForwardingFeaturePromoPrecondition,
    PreconditionIdentifier,
};
use crate::typed_data::UntypedIdentifier;
use crate::typed_data_collection::test_support::ScopedTypedData;
use crate::typed_data_collection::{OwnedTypedDataCollection, UnownedTypedDataCollection};
use ui_base_s3::typed_identifier::TypedIdentifier;

ui_base_s3::unique_identifier_value!(PreconditionIdentifier, K_TEST_ID, "kTestId");
ui_base_s3::unique_identifier_value!(PreconditionIdentifier, K_TEST_ID2, "kTestId2");
ui_base_s3::unique_identifier_value!(PreconditionIdentifier, K_TEST_ID3, "kTestId3");

const K_PRECOND_FAILURE: Failure = Failure::Error;
const K_PRECOND_FAILURE2: Failure = Failure::BlockedByContext;
const K_PRECOND_FAILURE3: Failure = Failure::BlockedByUi;
const K_PRECOND_NAME: &str = "Precond";
const K_PRECOND_NAME2: &str = "Precond2";
const K_PRECOND_NAME3: &str = "Precond3";

ui_base_s3::typed_identifier_value!(UntypedIdentifier, i32, K_INTEGER_DATA, "kIntegerData");
ui_base_s3::typed_identifier_value!(UntypedIdentifier, String, K_STRING_DATA, "kStringData");

fn failure(reason: Failure) -> FeaturePromoResult {
    FeaturePromoResult::from(reason)
}

fn success() -> FeaturePromoResult {
    FeaturePromoResult::success()
}

/// A [`CachingFeaturePromoPrecondition`] that a test can change after it has
/// been added to a list, as the C++ test keeps a pointer to it.
struct SharedCaching {
    identifier: PreconditionIdentifier,
    description: String,
    inner: Rc<RefCell<CachingFeaturePromoPrecondition>>,
}

impl SharedCaching {
    fn new(
        identifier: PreconditionIdentifier,
        description: &str,
    ) -> (Self, Rc<RefCell<CachingFeaturePromoPrecondition>>) {
        let inner = Rc::new(RefCell::new(CachingFeaturePromoPrecondition::new(
            identifier,
            description.to_string(),
            success(),
        )));
        let precondition = Self {
            identifier,
            description: description.to_string(),
            inner: Rc::clone(&inner),
        };
        (precondition, inner)
    }
}

impl FeaturePromoPrecondition for SharedCaching {
    fn get_identifier(&self) -> PreconditionIdentifier {
        self.identifier
    }

    fn get_description(&self) -> &str {
        &self.description
    }

    fn check_precondition(&self, data: &mut UnownedTypedDataCollection) -> FeaturePromoResult {
        self.inner.borrow().check_precondition(data)
    }

    fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        self.inner.borrow_mut().extract_cached_data(to_add_to);
    }
}

/// `MakeTestPrecondition`: a precondition that is allowed, whose state can be
/// changed through the returned handle.
fn make_test_precondition(
    identifier: PreconditionIdentifier,
    description: &str,
) -> (
    Box<dyn FeaturePromoPrecondition>,
    Rc<RefCell<CachingFeaturePromoPrecondition>>,
) {
    let (precondition, inner) = SharedCaching::new(identifier, description);
    (Box::new(precondition), inner)
}

/// `TestPreconditionWithData`: a caching precondition that computes one cached
/// value for the later preconditions of the list.
struct TestPreconditionWithData<T: 'static> {
    caching: CachingFeaturePromoPrecondition,
    data_id: TypedIdentifier<UntypedIdentifier, T>,
}

impl<T: 'static> TestPreconditionWithData<T> {
    fn new(
        identifier: PreconditionIdentifier,
        description: &str,
        initial_state: FeaturePromoResult,
        data_id: TypedIdentifier<UntypedIdentifier, T>,
        value: T,
    ) -> Self {
        let mut caching = CachingFeaturePromoPrecondition::new(
            identifier,
            description.to_string(),
            initial_state,
        );
        caching.base_mut().init_cached_data(data_id, value);
        Self { caching, data_id }
    }
}

impl<T: 'static> FeaturePromoPrecondition for TestPreconditionWithData<T> {
    fn get_identifier(&self) -> PreconditionIdentifier {
        self.caching.get_identifier()
    }

    fn get_description(&self) -> &str {
        self.caching.get_description()
    }

    fn check_precondition(&self, data: &mut UnownedTypedDataCollection) -> FeaturePromoResult {
        let _ = self
            .caching
            .base()
            .get_cached_data_for_computation(data, self.data_id);
        self.caching.check_precondition(data)
    }

    fn extract_cached_data(&mut self, to_add_to: &mut OwnedTypedDataCollection) {
        self.caching.extract_cached_data(to_add_to);
    }
}

fn check(result: FeaturePromoResult, failed: PreconditionIdentifier) -> CheckResult {
    CheckResult::new(result, failed)
}

#[test]
fn set_and_get_cached_data() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut data = UnownedTypedDataCollection::new();
    precond1.base_mut().init_cache(K_INTEGER_DATA);
    precond1
        .base_mut()
        .init_cached_data(K_STRING_DATA, String::from("foo"));
    assert_eq!(
        0,
        *precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_INTEGER_DATA)
    );
    assert_eq!(
        "foo",
        precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_STRING_DATA)
            .as_str()
    );
    assert_eq!(0, *data.index(K_INTEGER_DATA));
    assert_eq!("foo", data.index(K_STRING_DATA).as_str());

    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA) = 2;
    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_STRING_DATA) = String::from("3");
    assert_eq!(
        2,
        *precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_INTEGER_DATA)
    );
    assert_eq!(
        "3",
        precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_STRING_DATA)
            .as_str()
    );
    assert_eq!(2, *data.index(K_INTEGER_DATA));
    assert_eq!("3", data.index(K_STRING_DATA).as_str());
}

#[test]
fn set_and_get_cached_data_different_preconditions() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut precond2 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID2,
        K_PRECOND_NAME2.to_string(),
        failure(K_PRECOND_FAILURE2),
    );
    let mut data = UnownedTypedDataCollection::new();
    precond1.base_mut().init_cache(K_INTEGER_DATA);
    precond2
        .base_mut()
        .init_cached_data(K_STRING_DATA, String::from("foo"));
    assert_eq!(
        0,
        *precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_INTEGER_DATA)
    );
    assert_eq!(
        "foo",
        precond2
            .base()
            .get_cached_data_for_computation(&mut data, K_STRING_DATA)
            .as_str()
    );
    assert_eq!(0, *data.index(K_INTEGER_DATA));
    assert_eq!("foo", data.index(K_STRING_DATA).as_str());

    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA) = 2;
    *precond2
        .base()
        .get_cached_data_for_computation(&mut data, K_STRING_DATA) = String::from("3");
    assert_eq!(
        2,
        *precond1
            .base()
            .get_cached_data_for_computation(&mut data, K_INTEGER_DATA)
    );
    assert_eq!(
        "3",
        precond2
            .base()
            .get_cached_data_for_computation(&mut data, K_STRING_DATA)
            .as_str()
    );
    assert_eq!(2, *data.index(K_INTEGER_DATA));
    assert_eq!("3", data.index(K_STRING_DATA).as_str());
}

#[test]
#[should_panic(expected = "Did not find expected entry in source")]
fn get_cached_data_crashes_if_data_not_present() {
    let precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut data = UnownedTypedDataCollection::new();
    let _ = precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA);
}

#[test]
#[should_panic(expected = "Duplicate value in collection")]
fn get_cached_data_crashes_if_cache_collision() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    precond1.base_mut().init_cache(K_INTEGER_DATA);
    let mut data = UnownedTypedDataCollection::new();
    let _other_data = ScopedTypedData::new(&mut data, K_INTEGER_DATA, 1);
    let _ = precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA);
}

#[test]
fn extract_cached_data() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut coll = OwnedTypedDataCollection::new();
    // This should still be valid until `coll` is dropped.
    let mut data = UnownedTypedDataCollection::new();
    precond1.base_mut().init_cache(K_INTEGER_DATA);
    precond1.base_mut().init_cache(K_STRING_DATA);
    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA) = 2;
    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_STRING_DATA) = String::from("3");
    precond1.extract_cached_data(&mut coll);
    assert_eq!(2, *coll.index(K_INTEGER_DATA));
    assert_eq!("3", coll.index(K_STRING_DATA).as_str());
    // The data is not moved from its memory location.
    assert_eq!(*data.index(K_INTEGER_DATA), *coll.index(K_INTEGER_DATA));
    assert!(std::ptr::eq(
        &*coll.index(K_INTEGER_DATA),
        &*data.index(K_INTEGER_DATA)
    ));
}

#[test]
#[should_panic(expected = "Did not find expected entry in source")]
fn get_after_extract_cached_data_fails() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut coll = OwnedTypedDataCollection::new();
    // This should still be valid until `coll` is dropped.
    let mut data = UnownedTypedDataCollection::new();
    precond1.base_mut().init_cache(K_INTEGER_DATA);
    precond1.base_mut().init_cache(K_STRING_DATA);
    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_INTEGER_DATA) = 2;
    *precond1
        .base()
        .get_cached_data_for_computation(&mut data, K_STRING_DATA) = String::from("3");
    precond1.extract_cached_data(&mut coll);
    let mut data2 = UnownedTypedDataCollection::new();
    let _ = precond1
        .base()
        .get_cached_data_for_computation(&mut data2, K_INTEGER_DATA);
}

#[test]
fn caching_feature_promo_precondition() {
    let mut precond1 = CachingFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        failure(K_PRECOND_FAILURE),
    );
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(K_TEST_ID, precond1.get_identifier());
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond1.check_precondition(&mut data)
    );
    assert_eq!(K_PRECOND_NAME, precond1.get_description());
    precond1.set_check_result_for_testing(success());
    assert_eq!(success(), precond1.check_precondition(&mut data));
    precond1.set_check_result_for_testing(failure(K_PRECOND_FAILURE));
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond1.check_precondition(&mut data)
    );

    let precond2 =
        CachingFeaturePromoPrecondition::new(K_TEST_ID, K_PRECOND_NAME.to_string(), success());
    assert_eq!(success(), precond2.check_precondition(&mut data));
}

#[test]
fn callback_feature_promo_precondition() {
    let results = Rc::new(RefCell::new(VecDeque::from(vec![
        success(),
        failure(K_PRECOND_FAILURE),
    ])));
    let queue = Rc::clone(&results);
    let precond = CallbackFeaturePromoPrecondition::new(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        Box::new(move || {
            queue
                .borrow_mut()
                .pop_front()
                .expect("the callback is called more often than expected")
        }),
    );
    assert_eq!(K_TEST_ID, precond.get_identifier());
    assert_eq!(K_PRECOND_NAME, precond.get_description());
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(success(), precond.check_precondition(&mut data));
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond.check_precondition(&mut data)
    );
    assert!(results.borrow().is_empty());
}

#[test]
fn callback_feature_promo_precondition_with_data() {
    ui_base_s3::typed_identifier_value!(UntypedIdentifier, i32, K_INT_VALUE_ID, "kIntValueId");
    // The first call sees the data and succeeds; the second call fails. As in
    // the C++ mocks, the data is checked only by the first call.
    let calls = Rc::new(RefCell::new(0));
    let call_count = Rc::clone(&calls);
    let precond = CallbackFeaturePromoPrecondition::new_with_data(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        Box::new(move |data: &mut UnownedTypedDataCollection| {
            let call = {
                let mut count = call_count.borrow_mut();
                *count += 1;
                *count
            };
            if call == 1 {
                assert_eq!(1, *data.index(K_INT_VALUE_ID));
                success()
            } else {
                failure(K_PRECOND_FAILURE)
            }
        }),
    );
    let mut data = UnownedTypedDataCollection::new();
    let int_data = ScopedTypedData::new(&mut data, K_INT_VALUE_ID, 1);
    assert_eq!(K_TEST_ID, precond.get_identifier());
    assert_eq!(K_PRECOND_NAME, precond.get_description());
    assert_eq!(success(), precond.check_precondition(&mut data));
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond.check_precondition(&mut data)
    );
    assert_eq!(2, *calls.borrow());
    int_data.end(&mut data);
}

#[test]
fn callback_with_data_failure() {
    let precond = CallbackFeaturePromoPrecondition::new_with_data(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        Box::new(|_data: &mut UnownedTypedDataCollection| failure(K_PRECOND_FAILURE)),
    );
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond.check_precondition(&mut data)
    );
}

#[test]
fn forwarding_feature_promo_precondition() {
    let (source, handle) = make_test_precondition(K_TEST_ID, K_PRECOND_NAME);
    handle
        .borrow_mut()
        .set_check_result_for_testing(failure(K_PRECOND_FAILURE));
    let precond2 = ForwardingFeaturePromoPrecondition::new(&*source);
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(K_TEST_ID, precond2.get_identifier());
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond2.check_precondition(&mut data)
    );
    assert_eq!(K_PRECOND_NAME, precond2.get_description());
    handle.borrow_mut().set_check_result_for_testing(success());
    assert_eq!(success(), precond2.check_precondition(&mut data));
    handle
        .borrow_mut()
        .set_check_result_for_testing(failure(K_PRECOND_FAILURE));
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond2.check_precondition(&mut data)
    );
}

#[test]
fn forwarding_feature_promo_precondition_with_data() {
    let mut data = UnownedTypedDataCollection::new();
    // `testing::Ref(data)`: the callback must get the collection that was passed.
    let data_address = &data as *const UnownedTypedDataCollection;
    let precond1 = CallbackFeaturePromoPrecondition::new_with_data(
        K_TEST_ID,
        K_PRECOND_NAME.to_string(),
        Box::new(move |data: &mut UnownedTypedDataCollection| {
            assert!(std::ptr::eq(&*data, data_address));
            failure(K_PRECOND_FAILURE)
        }),
    );
    let precond2 = ForwardingFeaturePromoPrecondition::new(&precond1);
    assert_eq!(K_TEST_ID, precond2.get_identifier());
    assert_eq!(K_PRECOND_NAME, precond2.get_description());
    assert_eq!(
        failure(K_PRECOND_FAILURE),
        precond2.check_precondition(&mut data)
    );
}

#[test]
fn forwarding_feature_promo_precondition_after_invalidate() {
    let source =
        CachingFeaturePromoPrecondition::new(K_TEST_ID, K_PRECOND_NAME.to_string(), success());
    let forwarding = ForwardingFeaturePromoPrecondition::new(&source);
    forwarding.invalidate();
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(K_TEST_ID, forwarding.get_identifier());
    assert_eq!(K_PRECOND_NAME, forwarding.get_description());
    assert_eq!(
        failure(Failure::Error),
        forwarding.check_precondition(&mut data)
    );
}

#[test]
fn list_computes_data() {
    let precond1 =
        TestPreconditionWithData::new(K_TEST_ID, K_PRECOND_NAME, success(), K_INTEGER_DATA, 2);
    let precond2 = TestPreconditionWithData::new(
        K_TEST_ID2,
        K_PRECOND_NAME2,
        success(),
        K_STRING_DATA,
        String::from("3"),
    );
    let mut list = FeaturePromoPreconditionList::new();
    list.add_precondition(Box::new(precond1));
    list.add_precondition(Box::new(precond2));
    let mut data = UnownedTypedDataCollection::new();
    let _ = list.check_preconditions(&mut data);
    assert_eq!(2, *data.index(K_INTEGER_DATA));
    assert_eq!("3", data.index(K_STRING_DATA).as_str());
}

/// The checks of `FeaturePromoPreconditionList` in the order of the C++ test:
/// the list of `n` preconditions is changed step by step.
#[test]
fn list_check_preconditions() {
    let (p1, h1) = make_test_precondition(K_TEST_ID, K_PRECOND_NAME);
    let (p2, h2) = make_test_precondition(K_TEST_ID2, K_PRECOND_NAME2);
    let (p3, h3) = make_test_precondition(K_TEST_ID3, K_PRECOND_NAME3);
    let mut list = FeaturePromoPreconditionList::new();
    list.add_precondition(p1);
    list.add_precondition(p2);
    list.add_precondition(p3);
    check_list_steps(&list, &h1, &h2, &h3);
}

/// Same as [`list_check_preconditions`], but the preconditions are added from
/// another list.
#[test]
fn list_append_all() {
    let (p1, h1) = make_test_precondition(K_TEST_ID, K_PRECOND_NAME);
    let (p2, h2) = make_test_precondition(K_TEST_ID2, K_PRECOND_NAME2);
    let (p3, h3) = make_test_precondition(K_TEST_ID3, K_PRECOND_NAME3);
    let mut temp = FeaturePromoPreconditionList::new();
    temp.add_precondition(p2);
    temp.add_precondition(p3);
    let mut list = FeaturePromoPreconditionList::new();
    list.add_precondition(p1);
    list.append_all(temp);
    check_list_steps(&list, &h1, &h2, &h3);
}

/// The steps of the C++ checks: a precondition is changed, and the result of the
/// list is the first one that fails.
fn check_list_steps(
    list: &FeaturePromoPreconditionList,
    h1: &Rc<RefCell<CachingFeaturePromoPrecondition>>,
    h2: &Rc<RefCell<CachingFeaturePromoPrecondition>>,
    h3: &Rc<RefCell<CachingFeaturePromoPrecondition>>,
) {
    // true, true, true
    let mut data = UnownedTypedDataCollection::new();
    assert_eq!(
        check(success(), PreconditionIdentifier::default()),
        list.check_preconditions(&mut data)
    );

    h3.borrow_mut()
        .set_check_result_for_testing(failure(K_PRECOND_FAILURE3));
    // true, true, false
    data.release_all_references();
    assert_eq!(
        check(failure(K_PRECOND_FAILURE3), K_TEST_ID3),
        list.check_preconditions(&mut data)
    );

    h1.borrow_mut()
        .set_check_result_for_testing(failure(K_PRECOND_FAILURE));
    // false, true, false
    data.release_all_references();
    assert_eq!(
        check(failure(K_PRECOND_FAILURE), K_TEST_ID),
        list.check_preconditions(&mut data)
    );

    h2.borrow_mut()
        .set_check_result_for_testing(failure(K_PRECOND_FAILURE2));
    // false, false, false
    data.release_all_references();
    assert_eq!(
        check(failure(K_PRECOND_FAILURE), K_TEST_ID),
        list.check_preconditions(&mut data)
    );

    h1.borrow_mut().set_check_result_for_testing(success());
    // true, false, false
    data.release_all_references();
    assert_eq!(
        check(failure(K_PRECOND_FAILURE2), K_TEST_ID2),
        list.check_preconditions(&mut data)
    );

    h3.borrow_mut().set_check_result_for_testing(success());
    // true, false, true
    data.release_all_references();
    assert_eq!(
        check(failure(K_PRECOND_FAILURE2), K_TEST_ID2),
        list.check_preconditions(&mut data)
    );

    h2.borrow_mut().set_check_result_for_testing(success());
    // true, true, true
    data.release_all_references();
    assert_eq!(
        check(success(), PreconditionIdentifier::default()),
        list.check_preconditions(&mut data)
    );
}

#[test]
fn list_extract_cached_data() {
    let mut precond1 =
        CachingFeaturePromoPrecondition::new(K_TEST_ID, K_PRECOND_NAME.to_string(), success());
    let mut precond2 =
        CachingFeaturePromoPrecondition::new(K_TEST_ID2, K_PRECOND_NAME2.to_string(), success());
    precond1.base_mut().init_cached_data(K_INTEGER_DATA, 2);
    precond2
        .base_mut()
        .init_cached_data(K_STRING_DATA, String::from("3"));
    let mut list = FeaturePromoPreconditionList::new();
    list.add_precondition(Box::new(precond1));
    list.add_precondition(Box::new(precond2));
    let mut coll = OwnedTypedDataCollection::new();
    list.extract_cached_data(&mut coll);
    assert_eq!(2, *coll.index(K_INTEGER_DATA));
    assert_eq!("3", coll.index(K_STRING_DATA).as_str());
}
