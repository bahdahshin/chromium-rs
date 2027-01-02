// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/permissions_policy/policy_value_mojom_traits.h`
//! and of `policy_value_mojom_traits.cc`.
//!
//! The C++ traits convert between `blink::PolicyValue` and the mojom union
//! `blink::mojom::PolicyValue`. The union has no null alternative: a null
//! `PolicyValue` is sent as a null union, which in Rust is `Option::None`.

use super::policy_value::PolicyValue;
use chromium_mojom::third_party::blink::public::mojom::permissions_policy::policy_value::PolicyValue as MojomPolicyValue;

/// `mojo::UnionTraits<PolicyValueDataView, PolicyValue>::GetTag()`'s result: the
/// tag of a union alternative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyValueTag {
    BoolValue,
    DecDoubleValue,
    EnumValue,
}

/// `UnionTraits::GetTag`. Returns `None` for a null value, where the C++ hits
/// `NOTREACHED()`: a null value is never sent as a tag.
pub fn get_tag(value: &PolicyValue) -> Option<PolicyValueTag> {
    match value {
        PolicyValue::Null => None,
        PolicyValue::Bool(_) => Some(PolicyValueTag::BoolValue),
        PolicyValue::DecDouble(_) => Some(PolicyValueTag::DecDoubleValue),
        PolicyValue::Enum(_) => Some(PolicyValueTag::EnumValue),
    }
}

/// `UnionTraits::bool_value`.
pub fn bool_value(value: &PolicyValue) -> bool {
    value.bool_value()
}

/// `UnionTraits::dec_double_value`.
pub fn dec_double_value(value: &PolicyValue) -> f64 {
    value.double_value()
}

/// `UnionTraits::enum_value`.
pub fn enum_value(value: &PolicyValue) -> i32 {
    value.enum_value()
}

/// `UnionTraits::Read`: converts a mojom union into a `PolicyValue`.
pub fn read(input: &MojomPolicyValue) -> PolicyValue {
    match *input {
        MojomPolicyValue::BoolValue(value) => PolicyValue::create_bool(value),
        MojomPolicyValue::DecDoubleValue(value) => PolicyValue::create_dec_double(value),
        MojomPolicyValue::EnumValue(value) => PolicyValue::create_enum(value),
    }
}

/// `UnionTraits::IsNull`.
pub fn is_null(value: &PolicyValue) -> bool {
    *value == PolicyValue::Null
}

/// `UnionTraits::SetToNull`.
pub fn set_to_null(out: &mut PolicyValue) {
    *out = PolicyValue::Null;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_converts_each_alternative() {
        assert_eq!(
            read(&MojomPolicyValue::BoolValue(true)),
            PolicyValue::Bool(true)
        );
        assert_eq!(
            read(&MojomPolicyValue::DecDoubleValue(2.5)),
            PolicyValue::DecDouble(2.5)
        );
        assert_eq!(read(&MojomPolicyValue::EnumValue(4)), PolicyValue::Enum(4));
    }

    #[test]
    fn tags_and_getters() {
        let value = PolicyValue::create_dec_double(0.5);
        assert_eq!(get_tag(&value), Some(PolicyValueTag::DecDoubleValue));
        assert_eq!(dec_double_value(&value), 0.5);
        assert_eq!(get_tag(&PolicyValue::Null), None);
        assert!(bool_value(&PolicyValue::create_bool(true)));
        assert_eq!(enum_value(&PolicyValue::create_enum(9)), 9);
    }

    #[test]
    fn null_round_trip() {
        let mut value = PolicyValue::create_bool(true);
        assert!(!is_null(&value));
        set_to_null(&mut value);
        assert!(is_null(&value));
    }
}
