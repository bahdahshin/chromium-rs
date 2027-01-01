// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/public/resource_attribution/type_helpers.h`.
//!
//! The C++ helpers look up an alternative `T` of a `std::variant` `V`, in one
//! variant and in a vector of variants. Rust has no `std::variant`: a Rust
//! enum is the variant, and each enum implements `VariantAlternative` for its
//! alternatives. The helpers below take that trait.
//!
//! The C++ overloads for `T` and `const T` are one function here, since a
//! shared reference gives both. The C++ extended `operator==` between an
//! alternative and a variant is `alternative_eq_variant` and
//! `variant_eq_alternative`.

/// `internal::kIsVariantAlternative`: an alternative `Self` of the variant `V`.
pub trait VariantAlternative<V>: Sized {
    /// Returns the alternative if `variant` currently holds one, as
    /// `std::get_if<T>` does.
    fn from_variant(variant: &V) -> Option<&Self>;

    /// Returns the alternative if `variant` currently holds one, as
    /// `std::get_if<T>` does.
    fn from_variant_mut(variant: &mut V) -> Option<&mut Self>;
}

/// `GetAsOptional`: a copy of the alternative `T` of `v`, if `v` holds one.
pub fn get_as_optional<T, V>(v: &V) -> Option<T>
where
    T: VariantAlternative<V> + Clone,
{
    T::from_variant(v).cloned()
}

/// `VariantVectorContains`: true iff any element of `vs` holds an alternative
/// `T`.
pub fn variant_vector_contains<T, V>(vs: &[V]) -> bool
where
    T: VariantAlternative<V>,
{
    vs.iter().any(|v| T::from_variant(v).is_some())
}

/// `GetFromVariantVector`: a reference to the alternative `T` of the first
/// element of `vs` that holds one, or `None`.
pub fn get_from_variant_vector<T, V>(vs: &[V]) -> Option<&T>
where
    T: VariantAlternative<V>,
{
    vs.iter().find_map(T::from_variant)
}

/// `GetFromVariantVector`, mutable: a mutable reference to the alternative `T`
/// of the first element of `vs` that holds one, or `None`.
pub fn get_from_variant_vector_mut<T, V>(vs: &mut [V]) -> Option<&mut T>
where
    T: VariantAlternative<V>,
{
    vs.iter_mut().find_map(T::from_variant_mut)
}

/// The C++ `operator==(const T& a, const V& b)`: `b` holds an alternative `T`,
/// and it equals `a`.
pub fn alternative_eq_variant<T, V>(a: &T, b: &V) -> bool
where
    T: VariantAlternative<V> + PartialEq,
{
    T::from_variant(b).is_some_and(|b| a == b)
}

/// The C++ `operator==(const V& a, const T& b)`: `a` holds an alternative `T`,
/// and it equals `b`.
pub fn variant_eq_alternative<T, V>(a: &V, b: &T) -> bool
where
    T: VariantAlternative<V> + PartialEq,
{
    T::from_variant(a).is_some_and(|a| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Value {
        Number(i32),
        Text(String),
    }

    impl VariantAlternative<Value> for i32 {
        fn from_variant(variant: &Value) -> Option<&Self> {
            match variant {
                Value::Number(number) => Some(number),
                Value::Text(_) => None,
            }
        }

        fn from_variant_mut(variant: &mut Value) -> Option<&mut Self> {
            match variant {
                Value::Number(number) => Some(number),
                Value::Text(_) => None,
            }
        }
    }

    impl VariantAlternative<Value> for String {
        fn from_variant(variant: &Value) -> Option<&Self> {
            match variant {
                Value::Text(text) => Some(text),
                Value::Number(_) => None,
            }
        }

        fn from_variant_mut(variant: &mut Value) -> Option<&mut Self> {
            match variant {
                Value::Text(text) => Some(text),
                Value::Number(_) => None,
            }
        }
    }

    #[test]
    fn get_as_optional_returns_a_copy_of_the_held_alternative() {
        assert_eq!(get_as_optional::<i32, Value>(&Value::Number(4)), Some(4));
        assert_eq!(
            get_as_optional::<i32, Value>(&Value::Text("a".into())),
            None
        );
        assert_eq!(
            get_as_optional::<String, Value>(&Value::Text("a".into())),
            Some("a".to_string())
        );
    }

    #[test]
    fn variant_vector_contains_checks_every_element() {
        let vs = vec![Value::Text("a".into()), Value::Number(1)];
        assert!(variant_vector_contains::<i32, Value>(&vs));
        assert!(variant_vector_contains::<String, Value>(&vs));
        let numbers = vec![Value::Number(1), Value::Number(2)];
        assert!(variant_vector_contains::<i32, Value>(&numbers));
        assert!(!variant_vector_contains::<String, Value>(&numbers));
        assert!(!variant_vector_contains::<i32, Value>(&[]));
    }

    #[test]
    fn get_from_variant_vector_returns_the_first_match() {
        let mut vs = vec![Value::Text("a".into()), Value::Number(1), Value::Number(2)];
        assert_eq!(get_from_variant_vector::<i32, Value>(&vs), Some(&1));
        assert_eq!(
            get_from_variant_vector::<String, Value>(&vs),
            Some(&"a".to_string())
        );
        assert_eq!(get_from_variant_vector::<i32, Value>(&[]), None);

        if let Some(number) = get_from_variant_vector_mut::<i32, Value>(&mut vs) {
            *number = 10;
        }
        assert_eq!(vs[1], Value::Number(10));
        assert_eq!(vs[2], Value::Number(2));
    }

    #[test]
    fn extended_equality_compares_with_the_held_alternative() {
        assert!(alternative_eq_variant(&4, &Value::Number(4)));
        assert!(!alternative_eq_variant(&5, &Value::Number(4)));
        assert!(!alternative_eq_variant(&4, &Value::Text("4".into())));
        assert!(variant_eq_alternative(&Value::Number(4), &4));
        assert!(!variant_eq_alternative(&Value::Number(5), &4));
        assert!(!variant_eq_alternative(&Value::Text("4".into()), &4));
    }
}
