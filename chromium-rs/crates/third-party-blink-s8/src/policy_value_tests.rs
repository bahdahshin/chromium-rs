// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/permissions_policy/policy_value_unittest.cc`.

use super::policy_value::PolicyValue;
use chromium_mojom::third_party::blink::public::mojom::permissions_policy::policy_value::PolicyValueType;

#[test]
fn test_null_values() {
    let null_value = PolicyValue::default();
    assert_eq!(null_value.type_(), PolicyValueType::kNull);
    assert!(null_value == PolicyValue::default());
    assert!(null_value != PolicyValue::create_bool(false));
}

#[test]
fn test_can_create_bool_values() {
    let false_value = PolicyValue::create_bool(false);
    let true_value = PolicyValue::create_bool(true);
    let min_value =
        PolicyValue::create_min_policy_value(PolicyValueType::kBool).expect("a bool has a minimum");
    let max_value =
        PolicyValue::create_max_policy_value(PolicyValueType::kBool).expect("a bool has a maximum");
    assert_eq!(false_value.type_(), PolicyValueType::kBool);
    assert_eq!(true_value.type_(), PolicyValueType::kBool);
    assert!(!false_value.bool_value());
    assert!(true_value.bool_value());
    assert!(!min_value.bool_value());
    assert!(max_value.bool_value());
}

#[test]
fn test_can_compare_bool_values() {
    let false_value = PolicyValue::create_bool(false);
    let true_value = PolicyValue::create_bool(true);

    assert!(false_value == false_value);
    assert!(!(false_value != false_value));
    assert!(false_value.is_compatible_with(&false_value));

    assert!(!(false_value == true_value));
    assert!(false_value != true_value);
    assert!(false_value.is_compatible_with(&true_value));

    assert!(!(true_value == false_value));
    assert!(true_value != false_value);
    assert!(!true_value.is_compatible_with(&false_value));

    assert!(true_value == true_value);
    assert!(!(true_value != true_value));
    assert!(true_value.is_compatible_with(&true_value));
}

#[test]
fn test_can_create_double_values() {
    let zero_value = PolicyValue::create_dec_double(0.0);
    let one_value = PolicyValue::create_dec_double(1.0);
    let min_value = PolicyValue::create_min_policy_value(PolicyValueType::kDecDouble)
        .expect("a double has a minimum");
    let max_value = PolicyValue::create_max_policy_value(PolicyValueType::kDecDouble)
        .expect("a double has a maximum");
    assert_eq!(zero_value.type_(), PolicyValueType::kDecDouble);
    assert_eq!(one_value.type_(), PolicyValueType::kDecDouble);
    assert_eq!(zero_value.double_value(), 0.0);
    assert_eq!(one_value.double_value(), 1.0);
    assert_eq!(min_value.double_value(), 0.0);
    assert_eq!(max_value.double_value(), f64::INFINITY);
}

#[test]
fn test_can_compare_double_values() {
    let low_value = PolicyValue::create_dec_double(1.0);
    let high_value = PolicyValue::create_dec_double(2.0);

    assert!(low_value == low_value);
    assert!(!(low_value != low_value));
    assert!(low_value.is_compatible_with(&low_value));

    assert!(!(low_value == high_value));
    assert!(low_value != high_value);
    assert!(low_value.is_compatible_with(&high_value));

    assert!(!(high_value == low_value));
    assert!(high_value != low_value);
    assert!(!high_value.is_compatible_with(&low_value));

    assert!(high_value == high_value);
    assert!(!(high_value != high_value));
    assert!(high_value.is_compatible_with(&high_value));
}

#[test]
fn test_can_create_enum_values() {
    let enum_value_a = PolicyValue::create_enum(1);
    let enum_value_b = PolicyValue::create_enum(2);
    assert_eq!(enum_value_a.type_(), PolicyValueType::kEnum);
    assert_eq!(enum_value_b.type_(), PolicyValueType::kEnum);
    assert_eq!(enum_value_a.enum_value(), 1);
    assert_eq!(enum_value_b.enum_value(), 2);
}

#[test]
fn test_can_compare_enum_values() {
    let enum_value_a = PolicyValue::create_enum(1);
    let enum_value_b = PolicyValue::create_enum(2);

    assert!(enum_value_a == enum_value_a);
    assert!(!(enum_value_a != enum_value_a));
    assert!(enum_value_a.is_compatible_with(&enum_value_a));

    assert!(!(enum_value_b == enum_value_a));
    assert!(enum_value_b != enum_value_a);
    assert!(!enum_value_b.is_compatible_with(&enum_value_a));

    assert!(!(enum_value_a == enum_value_b));
    assert!(enum_value_a != enum_value_b);
    assert!(!enum_value_a.is_compatible_with(&enum_value_b));

    assert!(enum_value_b == enum_value_b);
    assert!(!(enum_value_b != enum_value_b));
    assert!(enum_value_b.is_compatible_with(&enum_value_b));
}

#[test]
fn test_incompatible_types_are_not_compatible() {
    let bool_val = PolicyValue::create_bool(true);
    let double_val = PolicyValue::create_dec_double(1.0);
    let enum_val = PolicyValue::create_enum(1);
    let null_val = PolicyValue::default();

    assert!(!bool_val.is_compatible_with(&double_val));
    assert!(!double_val.is_compatible_with(&enum_val));
    assert!(!enum_val.is_compatible_with(&bool_val));
    assert!(!null_val.is_compatible_with(&null_val));
    assert!(!null_val.is_compatible_with(&bool_val));
    assert!(!bool_val.is_compatible_with(&null_val));
}

#[test]
fn test_get_if() {
    let bool_val = PolicyValue::create_bool(true);
    let double_val = PolicyValue::create_dec_double(1.5);
    let enum_val = PolicyValue::create_enum(42);
    let null_val = PolicyValue::default();

    assert_eq!(bool_val.get_if_bool(), Some(true));
    assert_eq!(bool_val.get_if_double(), None);
    assert_eq!(bool_val.get_if_enum(), None);

    assert_eq!(double_val.get_if_bool(), None);
    assert_eq!(double_val.get_if_double(), Some(1.5));
    assert_eq!(double_val.get_if_enum(), None);

    assert_eq!(enum_val.get_if_bool(), None);
    assert_eq!(enum_val.get_if_double(), None);
    assert_eq!(enum_val.get_if_enum(), Some(42));

    assert_eq!(null_val.get_if_bool(), None);
    assert_eq!(null_val.get_if_double(), None);
    assert_eq!(null_val.get_if_enum(), None);
}
