// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/macros.h`.
//!
//! The C++ macros are text that the preprocessor pastes into a class. Here
//! they are `macro_rules!`. Where the C++ uses the members `delta_` and
//! `state_` of the calling class, the Rust macro takes the two optional
//! references as expressions, and the field or method names as identifiers.
//! The `return` statements of the C++ macros are kept, so the macros must be
//! used as the last statement of a function that returns the same type.
//!
//! The counting and repetition macros (`ARG_COUNT`, `DOARG1` to `DOARG16`,
//! `FOREACH_`, `GET_ELEM`, `GET_LAST`, `ELEM`) are not needed: `macro_rules!`
//! repetition does that work. The enum-declaring macros `ENUM` and
//! `ENUM_FOR_COMPONENT` are replaced by writing the enums out in full, and
//! `APP_ENUM_TO_STRING` by [`app_enum_to_string`].

/// `SET_OPTIONAL_VALUE(VALUE)`: copies `delta.VALUE` into `state.VALUE` when
/// the delta has a value.
#[macro_export]
macro_rules! set_optional_value {
    ($delta:expr, $state:expr, $value:ident) => {
        if $delta.$value.is_some() {
            $state.$value = $delta.$value.clone();
        }
    };
}

/// `SET_ENUM_VALUE(VALUE, DEFAULT_VALUE)`: copies `delta.VALUE` into
/// `state.VALUE` when it is not the default value.
#[macro_export]
macro_rules! set_enum_value {
    ($delta:expr, $state:expr, $value:ident, $default:expr) => {
        if $delta.$value != $default {
            $state.$value = $delta.$value.clone();
        }
    };
}

/// `GET_VALUE(VALUE)`: returns `delta->VALUE()` when it is set, else
/// `state->VALUE()` when it is set, else `None` (the C++ `nullptr`).
/// `$delta` and `$state` are `Option<&T>`.
#[macro_export]
macro_rules! get_value {
    ($delta:expr, $state:expr, $method:ident) => {{
        if let Some(value) = $delta.and_then(|d| d.$method()) {
            return Some(value);
        }
        if let Some(value) = $state.and_then(|s| s.$method()) {
            return Some(value);
        }
        None
    }};
}

/// `IS_VALUE_CHANGED(VALUE)`: true when the delta has `VALUE()` and it differs
/// from the state's `VALUE()`, or the state has none.
#[macro_export]
macro_rules! is_value_changed {
    ($delta:expr, $state:expr, $method:ident) => {{
        match $delta.and_then(|d| d.$method()) {
            None => false,
            Some(delta_value) => match $state.and_then(|s| s.$method()) {
                None => true,
                Some(state_value) => delta_value != state_value,
            },
        }
    }};
}

/// `GET_VALUE_WITH_FALLBACK(VALUE, FALLBACK_VALUE)`: the delta's optional
/// field if it has a value, else the state's, else `$fallback`.
#[macro_export]
macro_rules! get_value_with_fallback {
    ($delta:expr, $state:expr, $value:ident, $fallback:expr) => {{
        if let Some(value) = $delta.and_then(|d| d.$value.clone()) {
            return value;
        }
        if let Some(value) = $state.and_then(|s| s.$value.clone()) {
            return value;
        }
        $fallback
    }};
}

/// `GET_VALUE_WITH_DEFAULT_VALUE(VALUE, DEFAULT_VALUE)`: the delta's field when
/// it is not the default, else the state's field when there is a state, else
/// `$default`.
#[macro_export]
macro_rules! get_value_with_default_value {
    ($delta:expr, $state:expr, $value:ident, $default:expr) => {{
        if let Some(d) = $delta {
            if d.$value != $default {
                return d.$value.clone();
            }
        }
        if let Some(s) = $state {
            return s.$value.clone();
        }
        $default
    }};
}

/// `IS_VALUE_CHANGED_WITH_DEFAULT_VALUE(VALUE, DEFAULT_VALUE)`.
#[macro_export]
macro_rules! is_value_changed_with_default_value {
    ($delta:expr, $state:expr, $value:ident, $default:expr) => {{
        match $delta {
            None => false,
            Some(d) => {
                d.$value != $default
                    && match $state {
                        None => true,
                        Some(s) => d.$value != s.$value,
                    }
            }
        }
    }};
}

/// `GET_VALUE_WITH_CHECK_AND_DEFAULT_RETURN(VALUE, CHECK, DEFAULT_RETURN)`:
/// the delta's field when `CHECK()` on it is false, else the state's likewise,
/// else `$default_return`.
#[macro_export]
macro_rules! get_value_with_check_and_default_return {
    ($delta:expr, $state:expr, $value:ident, $check:ident, $default_return:expr) => {{
        if let Some(d) = $delta {
            if !d.$value.$check() {
                return d.$value.clone();
            }
        }
        if let Some(s) = $state {
            if !s.$value.$check() {
                return s.$value.clone();
            }
        }
        $default_return
    }};
}

/// `IS_VALUE_CHANGED_WITH_CHECK(VALUE, CHECK)`.
#[macro_export]
macro_rules! is_value_changed_with_check {
    ($delta:expr, $state:expr, $value:ident, $check:ident) => {{
        match $delta {
            None => false,
            Some(d) => {
                !d.$value.$check()
                    && match $state {
                        None => true,
                        Some(s) => d.$value != s.$value,
                    }
            }
        }
    }};
}

/// `RETURN_OPTIONAL_VALUE_CHANGED(VALUE)`: the delta's optional field is set
/// and differs from the state's.
#[macro_export]
macro_rules! return_optional_value_changed {
    ($delta:expr, $state:expr, $value:ident) => {{
        match $delta {
            None => false,
            Some(d) => {
                d.$value.is_some()
                    && match $state {
                        None => true,
                        Some(s) => d.$value != s.$value,
                    }
            }
        }
    }};
}

/// `PRINT_OPTIONAL_BOOL(VALUE)`: "true", "false" or "null".
#[macro_export]
macro_rules! print_optional_bool {
    ($value:expr) => {
        match $value {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        }
    };
}

/// `IS_VECTOR_VALUE_EQUAL(VALUE)`: returns `false` from the enclosing function
/// when `self.VALUE` and `other.VALUE` differ in length or in an element.
#[macro_export]
macro_rules! is_vector_value_equal {
    ($self_:expr, $other:expr, $value:ident) => {
        if $self_.$value.len() != $other.$value.len() {
            return false;
        }
        if $self_
            .$value
            .iter()
            .zip($other.$value.iter())
            .any(|(a, b)| a != b)
        {
            return false;
        }
    };
}

/// `APP_ENUM_TO_STRING(CLASSNAME, ...)`: implements `enum_to_string`, which
/// gives "CLASSNAME::kElement" for each variant. Every variant must be listed.
#[macro_export]
macro_rules! app_enum_to_string {
    ($ty:ident, $($elem:ident),+ $(,)?) => {
        impl $ty {
            /// `EnumToString(CLASSNAME)`.
            pub fn enum_to_string(self) -> String {
                match self {
                    $( $ty::$elem => concat!(stringify!($ty), "::k", stringify!($elem)).to_owned(), )+
                }
            }
        }
    };
}
