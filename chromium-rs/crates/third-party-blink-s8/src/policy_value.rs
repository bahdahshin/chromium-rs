// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/permissions_policy/policy_value.h`.
//!
//! The header declares the class `PolicyValue`. Its `.cc` file is in another
//! slice. The methods are ported here too, because the class is needed
//! wherever the header is used.

use chromium_mojom::third_party::blink::public::mojom::permissions_policy::policy_value::PolicyValueType;

/// `blink::PolicyValue`: the value of a permissions or document policy, which
/// is null, a bool, a double or an enum number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PolicyValue {
    /// `std::monostate`: no value.
    #[default]
    Null,
    Bool(bool),
    DecDouble(f64),
    Enum(i32),
}

impl PolicyValue {
    /// `PolicyValue::CreateBool`.
    pub fn create_bool(value: bool) -> Self {
        Self::Bool(value)
    }

    /// `PolicyValue::CreateDecDouble`.
    pub fn create_dec_double(value: f64) -> Self {
        Self::DecDouble(value)
    }

    /// `PolicyValue::CreateEnum`.
    pub fn create_enum(value: i32) -> Self {
        Self::Enum(value)
    }

    /// `PolicyValue::CreateMaxPolicyValue`. Returns `None` where the C++
    /// `NOTREACHED()` is: for the types null and enum.
    pub fn create_max_policy_value(type_: PolicyValueType) -> Option<Self> {
        match type_ {
            PolicyValueType::kBool => Some(Self::create_bool(true)),
            PolicyValueType::kDecDouble => Some(Self::create_dec_double(f64::INFINITY)),
            _ => None,
        }
    }

    /// `PolicyValue::CreateMinPolicyValue`. Returns `None` where the C++
    /// `NOTREACHED()` is: for the types null and enum.
    pub fn create_min_policy_value(type_: PolicyValueType) -> Option<Self> {
        match type_ {
            PolicyValueType::kBool => Some(Self::create_bool(false)),
            PolicyValueType::kDecDouble => Some(Self::create_dec_double(0.0)),
            _ => None,
        }
    }

    /// `PolicyValue::Type()`.
    pub fn type_(&self) -> PolicyValueType {
        match self {
            Self::Null => PolicyValueType::kNull,
            Self::Bool(_) => PolicyValueType::kBool,
            Self::DecDouble(_) => PolicyValueType::kDecDouble,
            Self::Enum(_) => PolicyValueType::kEnum,
        }
    }

    /// `PolicyValue::BoolValue()`. Returns `false` if the value is not a bool,
    /// where the C++ `std::get` throws.
    pub fn bool_value(&self) -> bool {
        matches!(self, Self::Bool(true))
    }

    /// `PolicyValue::DoubleValue()`. Returns `0.0` if the value is not a double.
    pub fn double_value(&self) -> f64 {
        match self {
            Self::DecDouble(value) => *value,
            _ => 0.0,
        }
    }

    /// `PolicyValue::EnumValue()`. Returns `0` if the value is not an enum.
    pub fn enum_value(&self) -> i32 {
        match self {
            Self::Enum(value) => *value,
            _ => 0,
        }
    }

    /// `PolicyValue::GetIfBool()`.
    pub fn get_if_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// `PolicyValue::GetIfDouble()`.
    pub fn get_if_double(&self) -> Option<f64> {
        match self {
            Self::DecDouble(value) => Some(*value),
            _ => None,
        }
    }

    /// `PolicyValue::GetIfEnum()`.
    pub fn get_if_enum(&self) -> Option<i32> {
        match self {
            Self::Enum(value) => Some(*value),
            _ => None,
        }
    }

    /// `PolicyValue::Visit(visitor)`: calls the function for the alternative
    /// that holds the value, and returns its result.
    pub fn visit<R>(
        &self,
        on_null: impl FnOnce() -> R,
        on_bool: impl FnOnce(bool) -> R,
        on_double: impl FnOnce(f64) -> R,
        on_enum: impl FnOnce(i32) -> R,
    ) -> R {
        match *self {
            Self::Null => on_null(),
            Self::Bool(value) => on_bool(value),
            Self::DecDouble(value) => on_double(value),
            Self::Enum(value) => on_enum(value),
        }
    }

    /// `PolicyValue::IsCompatibleWith(required)`.
    pub fn is_compatible_with(&self, required: &PolicyValue) -> bool {
        match (self, required) {
            (Self::Bool(b), Self::Bool(req_b)) => !b || *req_b,
            (Self::DecDouble(d), Self::DecDouble(req_d)) => d <= req_d,
            (Self::Enum(i), Self::Enum(req_i)) => i == req_i,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_read_back() {
        assert_eq!(PolicyValue::create_bool(true).get_if_bool(), Some(true));
        assert_eq!(
            PolicyValue::create_dec_double(1.5).get_if_double(),
            Some(1.5)
        );
        assert_eq!(PolicyValue::create_enum(3).get_if_enum(), Some(3));
        assert_eq!(PolicyValue::create_enum(3).get_if_bool(), None);
        assert_eq!(PolicyValue::default().type_(), PolicyValueType::kNull);
    }

    #[test]
    fn max_and_min_values() {
        assert_eq!(
            PolicyValue::create_max_policy_value(PolicyValueType::kBool),
            Some(PolicyValue::create_bool(true))
        );
        assert_eq!(
            PolicyValue::create_min_policy_value(PolicyValueType::kDecDouble),
            Some(PolicyValue::create_dec_double(0.0))
        );
        assert_eq!(
            PolicyValue::create_max_policy_value(PolicyValueType::kEnum),
            None
        );
    }

    #[test]
    fn compatibility_rules() {
        assert!(PolicyValue::create_bool(false).is_compatible_with(&PolicyValue::create_bool(true)));
        assert!(
            !PolicyValue::create_bool(true).is_compatible_with(&PolicyValue::create_bool(false))
        );
        assert!(PolicyValue::create_dec_double(1.0)
            .is_compatible_with(&PolicyValue::create_dec_double(2.0)));
        assert!(!PolicyValue::create_dec_double(3.0)
            .is_compatible_with(&PolicyValue::create_dec_double(2.0)));
        assert!(PolicyValue::create_enum(1).is_compatible_with(&PolicyValue::create_enum(1)));
        assert!(!PolicyValue::create_enum(1).is_compatible_with(&PolicyValue::create_bool(true)));
    }

    #[test]
    fn visit_calls_the_matching_function() {
        let value = PolicyValue::create_enum(7);
        let result = value.visit(|| 0, |_| 1, |_| 2, |e| e);
        assert_eq!(result, 7);
    }
}
