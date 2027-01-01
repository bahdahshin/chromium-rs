// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `user_data_factory_unittest.cc`.
//!
//! The C++ classes with subclasses are ported as constructors: `Concrete*` and
//! `Test*` are functions that create the base type with the values that the C++
//! subclass would pass to its base class.

use std::rc::Rc;

use super::*;
use crate::scoped_unowned_user_data::ScopedUnownedUserData;
use crate::unowned_user_data_host::UnownedUserDataHost;

const INT_VAL1: i32 = 3;
const INT_VAL2: i32 = 10;
const SUM: i32 = INT_VAL1 + INT_VAL2;
const STRING_VAL1: &str = "foo";
const STRING_VAL2: &str = "bar";
const CONCAT: &str = "foobar";
const DOUBLE_VAL: f64 = 12.34;
const ROUNDED_VAL: &str = "12";
const TEST_VALUE: i32 = 999;
const TEST_VALUE1: f64 = -333.3;
const TEST_VALUE2: &str = "The quick brown fox";

struct ScopedUserData1 {
    value: i32,
    _scoped: ScopedUnownedUserData<Self>,
}

impl ScopedUserData1 {
    fn new(host: &Rc<UnownedUserDataHost>, value: i32) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            value,
            _scoped: ScopedUnownedUserData::new(Rc::clone(host), weak.clone()),
        })
    }
}

crate::user_data!(ScopedUserData1);

struct ScopedUserData2 {
    value: String,
    _scoped: ScopedUnownedUserData<Self>,
}

impl ScopedUserData2 {
    fn new(host: &Rc<UnownedUserDataHost>, value: &str) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            value: value.to_string(),
            _scoped: ScopedUnownedUserData::new(Rc::clone(host), weak.clone()),
        })
    }
}

crate::user_data!(ScopedUserData2);

struct ScopedUserData3 {
    value1: f64,
    value2: String,
    _scoped: ScopedUnownedUserData<Self>,
}

impl ScopedUserData3 {
    fn new(host: &Rc<UnownedUserDataHost>, value1: f64, value2: &str) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            value1,
            value2: value2.to_string(),
            _scoped: ScopedUnownedUserData::new(Rc::clone(host), weak.clone()),
        })
    }

    /// `ConcreteScopedUserData3`: the second value is the rounded first value.
    fn new_concrete(host: &Rc<UnownedUserDataHost>, value1: f64) -> Rc<Self> {
        Self::new(host, value1, &format!("{}", value1.round()))
    }
}

crate::user_data!(ScopedUserData3);

/// The `TestFeatures` owner. It creates its data with the factory of this thread.
struct TestFeatures {
    host: Rc<UnownedUserDataHost>,
    data1: Option<Rc<ScopedUserData1>>,
    data2: Option<Rc<ScopedUserData2>>,
    data3: Option<Rc<ScopedUserData3>>,
}

thread_local! {
    static DATA_FACTORY: UserDataFactoryWithOwner<TestFeatures> = UserDataFactoryWithOwner::new();
}

fn data_factory() -> UserDataFactoryWithOwner<TestFeatures> {
    DATA_FACTORY.with(Clone::clone)
}

impl TestFeatures {
    fn new() -> Self {
        let host = Rc::new(UnownedUserDataHost::new());
        let factory = data_factory();
        let mut features = Self {
            host: Rc::clone(&host),
            data1: None,
            data2: None,
            data3: None,
        };
        let data1 = factory.create_instance(&features, || {
            ScopedUserData1::new(&host, INT_VAL1 + INT_VAL2)
        });
        features.data1 = Some(data1);
        let data2 = factory.create_instance(&features, || {
            ScopedUserData2::new(&host, &format!("{STRING_VAL1}{STRING_VAL2}"))
        });
        features.data2 = Some(data2);
        let data3 = factory.create_instance_with_factory_method(&features, || {
            ScopedUserData3::new_concrete(&host, DOUBLE_VAL)
        });
        features.data3 = Some(data3);
        features
    }
}

fn data1_of(features: &TestFeatures) -> Option<Rc<ScopedUserData1>> {
    ScopedUserData1::get(&features.host)
}

fn data2_of(features: &TestFeatures) -> Option<Rc<ScopedUserData2>> {
    ScopedUserData2::get(&features.host)
}

fn data3_of(features: &TestFeatures) -> Option<Rc<ScopedUserData3>> {
    ScopedUserData3::get(&features.host)
}

fn override_data1(
    host_of: fn(&TestFeatures) -> &Rc<UnownedUserDataHost>,
) -> crate::user_data_factory::ScopedOverride {
    data_factory().add_override_for_testing::<ScopedUserData1>(Rc::new(move |features| {
        ScopedUserData1::new(host_of(features), TEST_VALUE)
    }))
}

fn host_of(features: &TestFeatures) -> &Rc<UnownedUserDataHost> {
    &features.host
}

#[test]
fn creates_defaults() {
    let features = TestFeatures::new();
    let data1 = data1_of(&features).expect("data1");
    let data2 = data2_of(&features).expect("data2");
    let data3 = data3_of(&features).expect("data3");
    assert_ne!(Rc::as_ptr(&data1) as usize, Rc::as_ptr(&data2) as usize);
    assert_ne!(Rc::as_ptr(&data1) as usize, Rc::as_ptr(&data3) as usize);
    assert_ne!(Rc::as_ptr(&data2) as usize, Rc::as_ptr(&data3) as usize);
    assert_eq!(SUM, data1.value);
    assert_eq!(CONCAT, data2.value);
    assert_eq!(DOUBLE_VAL, data3.value1);
    assert_eq!(ROUNDED_VAL, data3.value2);
}

#[test]
fn override_first() {
    let _factory_override = override_data1(host_of);
    // Only the first data is overridden.
    let features = TestFeatures::new();
    assert_eq!(TEST_VALUE, data1_of(&features).expect("data1").value);
    assert_eq!(CONCAT, data2_of(&features).expect("data2").value);
    // The override extends to other features objects that are created.
    let features2 = TestFeatures::new();
    assert_eq!(
        TEST_VALUE,
        ScopedUserData1::get(&features2.host).expect("data1").value
    );
}

#[test]
fn override_factory_method() {
    let _factory_override = data_factory().add_override_for_testing::<ScopedUserData3>(Rc::new(
        |features: &TestFeatures| ScopedUserData3::new(&features.host, TEST_VALUE1, TEST_VALUE2),
    ));
    // Only the third data is overridden.
    let features = TestFeatures::new();
    let data3 = data3_of(&features).expect("data3");
    assert_eq!(TEST_VALUE1, data3.value1);
    assert_eq!(TEST_VALUE2, data3.value2);
    // The override extends to other features objects that are created.
    let features2 = TestFeatures::new();
    assert_eq!(
        TEST_VALUE1,
        ScopedUserData3::get(&features2.host).expect("data3").value1
    );
}

#[test]
fn scoped_override_goes_out_of_scope() {
    {
        let _factory_override = override_data1(host_of);
        let features = TestFeatures::new();
        assert_eq!(TEST_VALUE, data1_of(&features).expect("data1").value);
        assert_eq!(CONCAT, data2_of(&features).expect("data2").value);
    }
    // After the override ends, new features objects get the default behavior.
    let features2 = TestFeatures::new();
    assert_eq!(
        SUM,
        ScopedUserData1::get(&features2.host).expect("data1").value
    );
}

#[test]
fn scoped_override_copy_and_reset() {
    let mut factory_override = override_data1(host_of);
    // Only the first data is overridden.
    let features = TestFeatures::new();
    assert_eq!(TEST_VALUE, data1_of(&features).expect("data1").value);
    assert_eq!(CONCAT, data2_of(&features).expect("data2").value);
    // Resetting to the default override ends the first one.
    drop(std::mem::take(&mut factory_override));
    // After the override is reset, the default behavior is restored.
    let features2 = TestFeatures::new();
    assert_eq!(
        SUM,
        ScopedUserData1::get(&features2.host).expect("data1").value
    );
}

#[test]
fn override_second() {
    let _factory_override = data_factory().add_override_for_testing::<ScopedUserData2>(Rc::new(
        |features: &TestFeatures| {
            // Use the value of another object already in the host.
            let value1 = data1_of(features).expect("data1").value;
            ScopedUserData2::new(&features.host, &value1.to_string())
        },
    ));
    // The expected string is the value of the first data, as text.
    const EXPECTED: &str = "13";
    // Only the second data is overridden.
    let features = TestFeatures::new();
    assert_eq!(SUM, data1_of(&features).expect("data1").value);
    assert_eq!(EXPECTED, data2_of(&features).expect("data2").value);
    // The override extends to other features objects that are created.
    let features2 = TestFeatures::new();
    assert_eq!(
        EXPECTED,
        ScopedUserData2::get(&features2.host).expect("data2").value
    );
}

#[test]
fn override_both() {
    let _factory_override = override_data1(host_of);
    let _factory_override2 = data_factory().add_override_for_testing::<ScopedUserData2>(Rc::new(
        |features: &TestFeatures| {
            let value1 = data1_of(features).expect("data1").value;
            ScopedUserData2::new(&features.host, &value1.to_string())
        },
    ));
    // The expected string is the overridden value of the first data, as text.
    const EXPECTED: &str = "999";
    let features = TestFeatures::new();
    assert_eq!(TEST_VALUE, data1_of(&features).expect("data1").value);
    assert_eq!(EXPECTED, data2_of(&features).expect("data2").value);
}
