// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/impl/typed_data_collection_unittest.cc`.
//!
//! The C++ `raw_ptr<std::string>` test value is an `Rc<String>` here, and the
//! pointer comparisons of the C++ tests are `Rc::ptr_eq`.

use std::rc::Rc;

use super::test_support::ScopedTypedData;
use super::{OwnedTypedDataCollection, UnownedTypedDataCollection};
use crate::typed_data::{TypedData, UntypedIdentifier};

ui_base_s3::typed_identifier_value!(UntypedIdentifier, i32, K_INTEGER_DATA, "kIntegerData");
ui_base_s3::typed_identifier_value!(UntypedIdentifier, Rc<String>, K_STRING_DATA, "kStringData");
ui_base_s3::typed_identifier_value!(
    UntypedIdentifier,
    Rc<String>,
    K_REFERENCE_DATA,
    "kReferenceData"
);
ui_base_s3::typed_identifier_value!(UntypedIdentifier, f32, K_FLOAT_DATA, "kFloatData");

fn string(value: &str) -> Rc<String> {
    Rc::new(String::from(value))
}

/// The collection of `UnownedTypedDataCollectionTest::SetUp`.
fn set_up_owned() -> OwnedTypedDataCollection {
    let mut owned = OwnedTypedDataCollection::new();
    owned.emplace(K_INTEGER_DATA, 2);
    let string_data = owned.emplace(K_STRING_DATA, string("foo")).clone();
    owned.emplace(K_REFERENCE_DATA, string_data);
    owned
}

#[test]
fn owned_construct_insert_destruct() {
    let mut coll = OwnedTypedDataCollection::new();
    assert_eq!(0, coll.len());
    assert!(coll.is_empty());

    let int_value = *coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    assert_eq!(1, coll.len());
    assert!(!coll.is_empty());
    assert_eq!(2, int_value);
    assert_eq!(2, *coll.index(K_INTEGER_DATA));

    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    assert_eq!(2, coll.len());
    assert_eq!("foo", string_value.as_str());
    assert_eq!("foo", coll.index(K_STRING_DATA).as_str());

    let ref_value = coll
        .emplace(K_REFERENCE_DATA, Rc::clone(&string_value))
        .clone();
    assert_eq!(3, coll.len());
    assert!(Rc::ptr_eq(&string_value, &ref_value));
    assert!(Rc::ptr_eq(&string_value, &coll.index(K_REFERENCE_DATA)));
}

#[test]
fn owned_get_if_present() {
    let mut coll = OwnedTypedDataCollection::new();
    assert!(coll.get_if_present(K_INTEGER_DATA).is_none());
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());

    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    assert_eq!(Some(2), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());

    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    assert_eq!(Some(2), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert!(Rc::ptr_eq(
        &string_value,
        &coll.get_if_present(K_STRING_DATA).unwrap()
    ));
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());

    let ref_value = coll
        .emplace(K_REFERENCE_DATA, Rc::clone(&string_value))
        .clone();
    assert_eq!(Some(2), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert!(Rc::ptr_eq(
        &ref_value,
        &coll.get_if_present(K_REFERENCE_DATA).unwrap()
    ));
}

#[test]
fn owned_contains() {
    let mut coll = OwnedTypedDataCollection::new();
    assert!(!coll.contains_typed(K_INTEGER_DATA));
    assert!(!coll.contains(K_INTEGER_DATA.identifier()));
    assert!(!coll.contains_typed(K_STRING_DATA));
    assert!(!coll.contains_typed(K_REFERENCE_DATA));

    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.contains(K_INTEGER_DATA.identifier()));
    assert!(!coll.contains_typed(K_STRING_DATA));
    assert!(!coll.contains_typed(K_REFERENCE_DATA));

    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.contains_typed(K_STRING_DATA));
    assert!(!coll.contains_typed(K_REFERENCE_DATA));

    let _ = coll.emplace(K_REFERENCE_DATA, string_value);
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.contains_typed(K_STRING_DATA));
    assert!(coll.contains_typed(K_REFERENCE_DATA));
}

#[test]
fn owned_clear() {
    let mut coll = OwnedTypedDataCollection::new();
    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    let _ = coll.emplace(K_REFERENCE_DATA, string_value);
    coll.free_all();
    assert_eq!(0, coll.len());
    assert!(coll.is_empty());
    assert!(coll.get_if_present(K_INTEGER_DATA).is_none());
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());
}

#[test]
fn owned_clear_and_re_add() {
    let mut coll = OwnedTypedDataCollection::new();
    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    let _ = coll.emplace(K_REFERENCE_DATA, string_value);
    coll.free_all();
    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 3));
    assert_eq!(1, coll.len());
    assert_eq!(3, *coll.index(K_INTEGER_DATA));
}

#[test]
fn owned_insert_or_assign() {
    ui_base_s3::typed_identifier_value!(
        UntypedIdentifier,
        Option<Box<i32>>,
        LOCAL_PTR_DATA,
        "kPtrData"
    );
    let mut coll = OwnedTypedDataCollection::new();
    coll.insert_or_assign(K_INTEGER_DATA, 2);
    assert_eq!(2, *coll.index(K_INTEGER_DATA));
    coll.insert_or_assign(K_INTEGER_DATA, 5);
    assert_eq!(5, *coll.index(K_INTEGER_DATA));

    coll.insert_or_assign(K_STRING_DATA, string("something"));
    assert_eq!("something", coll.index(K_STRING_DATA).as_str());
    coll.insert_or_assign(K_STRING_DATA, string("something else"));
    assert_eq!("something else", coll.index(K_STRING_DATA).as_str());

    coll.insert_or_assign(LOCAL_PTR_DATA, Some(Box::new(3)));
    assert_eq!(Some(3), coll.index(LOCAL_PTR_DATA).as_deref().copied());
    coll.insert_or_assign(LOCAL_PTR_DATA, Some(Box::new(-1)));
    assert_eq!(Some(-1), coll.index(LOCAL_PTR_DATA).as_deref().copied());
}

#[test]
fn owned_move_constructor() {
    let mut coll = OwnedTypedDataCollection::new();
    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    let ref_value = coll
        .emplace(K_REFERENCE_DATA, Rc::clone(&string_value))
        .clone();
    let coll2 = std::mem::take(&mut coll);
    assert!(coll.is_empty());
    assert!(coll.get_if_present(K_INTEGER_DATA).is_none());
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());
    assert_eq!(3, coll2.len());
    assert_eq!(2, *coll2.index(K_INTEGER_DATA));
    assert!(Rc::ptr_eq(&string_value, &coll2.index(K_STRING_DATA)));
    assert!(Rc::ptr_eq(&ref_value, &coll2.index(K_REFERENCE_DATA)));
}

#[test]
fn owned_move_assignment() {
    let mut coll = OwnedTypedDataCollection::new();
    let _ = coll.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    let mut coll2 = OwnedTypedDataCollection::new();
    let _ = coll2.emplace(K_REFERENCE_DATA, Rc::clone(&string_value));
    coll2 = std::mem::take(&mut coll);
    assert_eq!(2, coll2.len());
    assert_eq!(2, *coll2.index(K_INTEGER_DATA));
    assert!(Rc::ptr_eq(&string_value, &coll2.index(K_STRING_DATA)));
    assert!(coll2.get_if_present(K_REFERENCE_DATA).is_none());
}

#[test]
fn owned_append() {
    let mut coll = OwnedTypedDataCollection::new();
    let string_value = coll
        .insert(TypedData::new(K_STRING_DATA, string("foo")))
        .clone();
    let _ = coll.emplace(K_REFERENCE_DATA, Rc::clone(&string_value));
    let mut coll2 = OwnedTypedDataCollection::new();
    let _ = coll2.insert_data(TypedData::new(K_INTEGER_DATA, 2));
    coll2.append(std::mem::take(&mut coll));
    assert!(coll.is_empty());
    assert!(coll.get_if_present(K_INTEGER_DATA).is_none());
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    assert!(coll.get_if_present(K_REFERENCE_DATA).is_none());
    assert_eq!(3, coll2.len());
    assert_eq!(2, *coll2.index(K_INTEGER_DATA));
    assert!(Rc::ptr_eq(&string_value, &coll2.index(K_STRING_DATA)));
    assert!(coll2.get_if_present(K_REFERENCE_DATA).is_some());
}

#[test]
#[should_panic(expected = "Expected collection to contain element")]
fn owned_lookup_fails_if_not_present() {
    let mut coll = OwnedTypedDataCollection::new();
    coll.insert(TypedData::new(K_STRING_DATA, string("foo")));
    let _ = coll.index(K_STRING_DATA);
    let _ = coll.index(K_INTEGER_DATA);
}

#[test]
#[should_panic(expected = "Duplicate value in collection")]
fn owned_add_duplicate_data_fails() {
    let mut coll = OwnedTypedDataCollection::new();
    coll.insert(TypedData::new(K_STRING_DATA, string("foo")));
    coll.insert(TypedData::new(K_STRING_DATA, string("bar")));
}

#[test]
#[should_panic(expected = "Duplicate value in collection")]
fn owned_append_duplicate_data_fails() {
    let mut coll = OwnedTypedDataCollection::new();
    let mut coll2 = OwnedTypedDataCollection::new();
    coll.insert(TypedData::new(K_STRING_DATA, string("foo")));
    coll2.insert(TypedData::new(K_STRING_DATA, string("bar")));
    coll2.append(std::mem::take(&mut coll));
}

#[test]
fn owned_change_value() {
    let mut coll = OwnedTypedDataCollection::new();
    coll.emplace(K_STRING_DATA, string("foo"));
    *coll.index_mut(K_STRING_DATA) = string("bar");
    assert_eq!("bar", coll.index(K_STRING_DATA).as_str());
}

#[test]
fn unowned_construct() {
    let coll = UnownedTypedDataCollection::new();
    assert!(coll.is_empty());
    assert_eq!(0, coll.len());
    assert!(!coll.contains(K_INTEGER_DATA.identifier()));
    assert!(!coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
}

#[test]
fn unowned_construct_from_owned() {
    let owned = set_up_owned();
    let coll = UnownedTypedDataCollection::from_owned(&owned);
    assert!(!coll.is_empty());
    assert_eq!(3, coll.len());
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.contains(K_INTEGER_DATA.identifier()));
    assert!(Rc::ptr_eq(
        &owned.index(K_STRING_DATA),
        &coll.index(K_STRING_DATA)
    ));
}

#[test]
fn unowned_add() {
    let mut coll = UnownedTypedDataCollection::new();
    let int_data = Rc::new(std::cell::RefCell::new(TypedData::new(K_INTEGER_DATA, 3)));
    let string_data = Rc::new(std::cell::RefCell::new(TypedData::new(
        K_STRING_DATA,
        string("bar"),
    )));
    assert!(!coll.contains_typed(K_INTEGER_DATA));
    coll.add(&int_data);
    assert_eq!(3, *coll.index(K_INTEGER_DATA));
    coll.add(&string_data);
    assert_eq!("bar", coll.index(K_STRING_DATA).as_str());
    assert_eq!(2, coll.len());
}

#[test]
fn unowned_add_all() {
    let owned = set_up_owned();
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_all(&owned);
    assert!(!coll.is_empty());
    assert_eq!(3, coll.len());
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(Rc::ptr_eq(
        &owned.index(K_STRING_DATA),
        &coll.index(K_STRING_DATA)
    ));
}

#[test]
fn unowned_add_from() {
    let owned = set_up_owned();
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_from(K_INTEGER_DATA.identifier(), &owned);
    assert!(!coll.is_empty());
    assert_eq!(1, coll.len());
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(!coll.contains_typed(K_STRING_DATA));
    coll.add_from_typed(K_STRING_DATA, &owned);
    assert!(!coll.is_empty());
    assert_eq!(2, coll.len());
    assert!(coll.contains_typed(K_INTEGER_DATA));
    assert!(coll.contains_typed(K_STRING_DATA));
}

#[test]
fn unowned_add_same_data_succeeds() {
    let owned = set_up_owned();
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_from_typed(K_INTEGER_DATA, &owned);
    coll.add_from_typed(K_INTEGER_DATA, &owned);
    assert!(!coll.is_empty());
    assert_eq!(1, coll.len());
    assert!(coll.contains_typed(K_INTEGER_DATA));
}

#[test]
#[should_panic(expected = "Duplicate value in collection")]
fn unowned_add_duplicate_id_fails() {
    let owned = set_up_owned();
    let mut owned2 = OwnedTypedDataCollection::new();
    owned2.emplace(K_INTEGER_DATA, 3);
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_from_typed(K_INTEGER_DATA, &owned);
    coll.add_from_typed(K_INTEGER_DATA, &owned2);
}

#[test]
#[should_panic(expected = "Duplicate value in collection")]
fn unowned_add_all_with_duplicate_ids_fails() {
    let owned = set_up_owned();
    let mut owned2 = OwnedTypedDataCollection::new();
    owned2.emplace(K_INTEGER_DATA, 3);
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_all(&owned);
    coll.add_all(&owned2);
}

#[test]
fn unowned_release_references() {
    let owned = set_up_owned();
    let mut coll = UnownedTypedDataCollection::new();
    coll.add_all(&owned);
    coll.release_all_references();
    assert!(coll.is_empty());
}

#[test]
fn unowned_scoped_data_for_testing() {
    ui_base_s3::typed_identifier_value!(UntypedIdentifier, f32, LOCAL_FLOAT, "kFloatData");
    let mut coll = UnownedTypedDataCollection::new();
    let float_data = ScopedTypedData::new(&mut coll, LOCAL_FLOAT, 4.2f32);
    assert_eq!(4.2f32, *coll.index(LOCAL_FLOAT));
    assert_eq!(4.2f32, *float_data.get());
    *float_data.get_mut() = 1.1f32;
    assert_eq!(1.1f32, *coll.index(LOCAL_FLOAT));
    float_data.end(&mut coll);
    assert!(!coll.contains_typed(LOCAL_FLOAT));
}

#[test]
fn unowned_scoped_data_replaces_and_restores_existing_value() {
    let owned = set_up_owned();
    let mut coll = UnownedTypedDataCollection::from_owned(&owned);
    let int_data = ScopedTypedData::new(&mut coll, K_INTEGER_DATA, 4);
    assert_eq!(4, *coll.index(K_INTEGER_DATA));
    int_data.end(&mut coll);
    assert_eq!(2, *coll.index(K_INTEGER_DATA));
}

#[test]
fn unowned_get_if_present() {
    let mut coll = UnownedTypedDataCollection::new();
    assert!(coll.get_if_present(K_INTEGER_DATA).is_none());
    let int_data = ScopedTypedData::new(&mut coll, K_INTEGER_DATA, 3);
    assert_eq!(Some(3), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    let string_data = ScopedTypedData::new(&mut coll, K_STRING_DATA, string("bar"));
    assert_eq!(Some(3), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert_eq!("bar", coll.get_if_present(K_STRING_DATA).unwrap().as_str());
    string_data.end(&mut coll);
    assert_eq!(Some(3), coll.get_if_present(K_INTEGER_DATA).map(|v| *v));
    assert!(coll.get_if_present(K_STRING_DATA).is_none());
    int_data.end(&mut coll);
}

#[test]
fn unowned_lookup() {
    let mut coll = UnownedTypedDataCollection::new();
    let int_data = ScopedTypedData::new(&mut coll, K_INTEGER_DATA, 3);
    assert_eq!(3, *coll.index(K_INTEGER_DATA));
    let string_data = ScopedTypedData::new(&mut coll, K_STRING_DATA, string("bar"));
    assert_eq!(3, *coll.index(K_INTEGER_DATA));
    assert_eq!("bar", coll.index(K_STRING_DATA).as_str());
    *coll.index_mut(K_INTEGER_DATA) = 4;
    assert_eq!(4, *coll.index(K_INTEGER_DATA));
    string_data.end(&mut coll);
    assert_eq!(4, *coll.index(K_INTEGER_DATA));
    int_data.end(&mut coll);
}

#[test]
#[should_panic(expected = "Expected collection to contain element")]
fn unowned_lookup_fails() {
    let mut coll = UnownedTypedDataCollection::new();
    let _int_data = ScopedTypedData::new(&mut coll, K_INTEGER_DATA, 3);
    let _ = coll.index(K_STRING_DATA);
}

/// A value that records its name in `log` when it is dropped.
struct DropRecorder {
    name: &'static str,
    log: Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl Drop for DropRecorder {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.name);
    }
}

ui_base_s3::typed_identifier_value!(UntypedIdentifier, DropRecorder, K_DROP_A, "kDropA");
ui_base_s3::typed_identifier_value!(UntypedIdentifier, DropRecorder, K_DROP_B, "kDropB");
ui_base_s3::typed_identifier_value!(UntypedIdentifier, DropRecorder, K_DROP_C, "kDropC");

#[test]
fn owned_drop_destroys_data_in_reverse_order_of_addition() {
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    {
        let mut coll = OwnedTypedDataCollection::new();
        let recorder = |name| DropRecorder {
            name,
            log: Rc::clone(&log),
        };
        coll.emplace(K_DROP_A, recorder("a"));
        coll.emplace(K_DROP_B, recorder("b"));
        coll.emplace(K_DROP_C, recorder("c"));
        assert!(log.borrow().is_empty());
    }
    assert_eq!(vec!["c", "b", "a"], *log.borrow());
}

#[test]
fn owned_free_all_destroys_data_in_reverse_order_of_addition() {
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut coll = OwnedTypedDataCollection::new();
    let recorder = |name| DropRecorder {
        name,
        log: Rc::clone(&log),
    };
    coll.emplace(K_DROP_A, recorder("a"));
    coll.emplace(K_DROP_B, recorder("b"));
    coll.free_all();
    assert_eq!(vec!["b", "a"], *log.borrow());
    assert!(coll.is_empty());
}
