// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_optional.h`.
//!
//! The C++ class is a template over a pointer type, where a null pointer means
//! "no value". Here `None` is the null value.

/// `AXOptional::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// A valid value, which can be null.
    Value,
    /// An error, such as a call or a parser error.
    Error,
    /// The called property is not applicable to the object.
    NotApplicable,
    /// The property cannot have an associated object.
    Unsupported,
}

/// `ui::AXOptional<ValueType>`: a value, or the reason there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AXOptional<ValueType> {
    value: Option<ValueType>,
    state: State,
    state_text: String,
}

impl<ValueType> AXOptional<ValueType> {
    /// `AXOptional::Unsupported`.
    pub fn unsupported() -> Self {
        Self::with_state(None, State::Unsupported, "")
    }

    /// `AXOptional::Error()`.
    pub fn error() -> Self {
        Self::with_state(None, State::Error, "")
    }

    /// `AXOptional::Error(error_text)`.
    pub fn error_with_text(error_text: &str) -> Self {
        Self::with_state(None, State::Error, error_text)
    }

    /// `AXOptional::NotApplicable`.
    pub fn not_applicable() -> Self {
        Self::with_state(None, State::NotApplicable, "")
    }

    /// `AXOptional::NotNullOrError`: a value if it is not null, else an error.
    pub fn not_null_or_error(other_value: Option<ValueType>) -> Self {
        let state = if other_value.is_some() {
            State::Value
        } else {
            State::Error
        };
        Self::with_state(other_value, state, "")
    }

    /// `AXOptional::NotNullOrNotApplicable`: a value if it is not null, else
    /// not applicable.
    pub fn not_null_or_not_applicable(other_value: Option<ValueType>) -> Self {
        let state = if other_value.is_some() {
            State::Value
        } else {
            State::NotApplicable
        };
        Self::with_state(other_value, state, "")
    }

    /// `AXOptional(const ValueType&)`: a value, which can be null.
    pub fn new(value: Option<ValueType>) -> Self {
        Self::with_state(value, State::Value, "")
    }

    /// `AXOptional(ValueType value, State state)` and the constructor with a
    /// state and a state text.
    fn with_state(value: Option<ValueType>, state: State, state_text: &str) -> Self {
        Self {
            value,
            state,
            state_text: state_text.to_string(),
        }
    }

    /// `IsUnsupported`.
    pub fn is_unsupported(&self) -> bool {
        self.state == State::Unsupported
    }

    /// `IsNotApplicable`.
    pub fn is_not_applicable(&self) -> bool {
        self.state == State::NotApplicable
    }

    /// `IsError`.
    pub fn is_error(&self) -> bool {
        self.state == State::Error
    }

    /// `IsNotNull`: the value is not null.
    pub fn is_not_null(&self) -> bool {
        self.value.is_some()
    }

    /// `HasValue`: the state is a value, which can be null.
    pub fn has_value(&self) -> bool {
        self.state == State::Value
    }

    /// `operator*` and `operator->`: the value, which is `None` for a null
    /// value and for every state other than a value.
    pub fn value(&self) -> Option<&ValueType> {
        self.value.as_ref()
    }

    /// `HasStateText`.
    pub fn has_state_text(&self) -> bool {
        !self.state_text.is_empty()
    }

    /// `StateText`.
    pub fn state_text(&self) -> &str {
        &self.state_text
    }

    /// `ToString`: `<value>` for a non-null value, else the state.
    pub fn to_text(&self) -> String {
        if self.is_not_null() {
            return "<value>".to_string();
        }
        self.state_to_text()
    }

    /// `StateToString`.
    pub fn state_to_text(&self) -> String {
        if self.is_not_applicable() {
            return "<n/a>".to_string();
        }
        if self.is_unsupported() {
            return "<unsupported>".to_string();
        }
        if self.is_error() {
            return "<error>".to_string();
        }
        if !self.is_not_null() {
            return "<null>".to_string();
        }
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_text() {
        let unsupported: AXOptional<u32> = AXOptional::unsupported();
        assert!(unsupported.is_unsupported());
        assert_eq!(unsupported.to_text(), "<unsupported>");

        let error: AXOptional<u32> = AXOptional::error_with_text("bad");
        assert!(error.is_error());
        assert!(error.has_state_text());
        assert_eq!(error.state_text(), "bad");
        assert_eq!(error.to_text(), "<error>");

        let not_applicable: AXOptional<u32> = AXOptional::not_applicable();
        assert!(not_applicable.is_not_applicable());
        assert_eq!(not_applicable.state_to_text(), "<n/a>");

        let value = AXOptional::new(Some(3u32));
        assert!(value.has_value());
        assert_eq!(value.value(), Some(&3));
        assert_eq!(value.to_text(), "<value>");

        let null: AXOptional<u32> = AXOptional::new(None);
        assert!(null.has_value());
        assert_eq!(null.to_text(), "<null>");
    }

    #[test]
    fn not_null_constructors() {
        let null: AXOptional<u32> = AXOptional::not_null_or_error(None);
        assert!(null.is_error());
        let value = AXOptional::not_null_or_error(Some(1u32));
        assert!(value.has_value());
        let na: AXOptional<u32> = AXOptional::not_null_or_not_applicable(None);
        assert!(na.is_not_applicable());
        assert_eq!(na.state_to_text(), "<n/a>");
    }
}
