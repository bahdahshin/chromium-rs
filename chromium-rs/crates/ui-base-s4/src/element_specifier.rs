// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/element_specifier.{h,cc}`.

use std::fmt;

use ui_base_s3::element_identifier::ElementIdentifier;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum SpecifierType {
    #[default]
    Empty,
    Identifier(ElementIdentifier),
    Name(String),
}

/// Names an element, either by identifier or by name. An empty specifier names
/// no element.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ElementSpecifier {
    specifier: SpecifierType,
}

impl ElementSpecifier {
    /// Creates an empty specifier.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true if the specifier names an element. `ElementSpecifier`
    /// converts to `bool` in C++.
    pub fn is_set(&self) -> bool {
        self.specifier != SpecifierType::Empty
    }

    /// Returns true if the specifier is empty.
    pub fn is_empty_specifier(&self) -> bool {
        !self.is_set()
    }

    /// Returns true if the specifier holds an identifier.
    pub fn is_identifier(&self) -> bool {
        matches!(self.specifier, SpecifierType::Identifier(_))
    }

    /// Returns the identifier, or the unset identifier if there is none.
    pub fn identifier(&self) -> ElementIdentifier {
        match &self.specifier {
            SpecifierType::Identifier(id) => *id,
            _ => ElementIdentifier::default(),
        }
    }

    /// Returns true if the specifier holds a name.
    pub fn is_name(&self) -> bool {
        matches!(self.specifier, SpecifierType::Name(_))
    }

    /// Returns the name, or the empty string if there is none.
    pub fn name(&self) -> &str {
        match &self.specifier {
            SpecifierType::Name(name) => name,
            _ => "",
        }
    }
}

impl From<ElementIdentifier> for ElementSpecifier {
    /// An unset identifier gives an empty specifier.
    fn from(id: ElementIdentifier) -> Self {
        let specifier = if id.is_set() {
            SpecifierType::Identifier(id)
        } else {
            SpecifierType::Empty
        };
        ElementSpecifier { specifier }
    }
}

impl From<&str> for ElementSpecifier {
    /// An empty name gives an empty specifier.
    fn from(name: &str) -> Self {
        let specifier = if name.is_empty() {
            SpecifierType::Empty
        } else {
            SpecifierType::Name(name.to_string())
        };
        ElementSpecifier { specifier }
    }
}

impl From<String> for ElementSpecifier {
    fn from(name: String) -> Self {
        Self::from(name.as_str())
    }
}

impl fmt::Display for ElementSpecifier {
    /// Prints an identifier as is, a name in quotes, and `[null]` otherwise.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_identifier() {
            write!(f, "{}", self.identifier())
        } else if self.is_name() {
            write!(f, "\"{}\"", self.name())
        } else {
            write!(f, "[null]")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s3::element_identifier::ElementIdentifier;

    ui_base_s3::unique_identifier_value!(pub ElementIdentifier, TEST_ID_ONE, "kTestIdOne");
    ui_base_s3::unique_identifier_value!(pub ElementIdentifier, TEST_ID_TWO, "kTestIdTwo");

    #[test]
    fn default_is_empty() {
        let spec = ElementSpecifier::new();
        assert!(!spec.is_set());
        assert!(spec.is_empty_specifier());
        assert!(!spec.is_identifier());
        assert!(!spec.is_name());
        assert_eq!(spec.name(), "");
        assert_eq!(spec.identifier(), ElementIdentifier::default());
        assert_eq!(spec.to_string(), "[null]");
    }

    #[test]
    fn empty_name_and_unset_identifier_are_empty() {
        assert!(!ElementSpecifier::from("").is_set());
        assert!(!ElementSpecifier::from(ElementIdentifier::default()).is_set());
    }

    #[test]
    fn name_is_kept_and_printed_quoted() {
        let spec = ElementSpecifier::from("button");
        assert!(spec.is_set());
        assert!(spec.is_name());
        assert!(!spec.is_identifier());
        assert_eq!(spec.name(), "button");
        assert_eq!(spec.to_string(), "\"button\"");
        assert_eq!(ElementSpecifier::from(String::from("button")), spec);
    }

    #[test]
    fn identifier_is_kept() {
        let id = TEST_ID_ONE;
        let spec = ElementSpecifier::from(id);
        assert!(spec.is_set());
        assert!(spec.is_identifier());
        assert!(!spec.is_name());
        assert_eq!(spec.identifier(), id);
        assert_eq!(spec.name(), "");
    }

    #[test]
    fn equality_and_order_follow_the_variant() {
        let id = ElementSpecifier::from(TEST_ID_TWO);
        let name = ElementSpecifier::from("a");
        assert_eq!(ElementSpecifier::new(), ElementSpecifier::new());
        assert_ne!(id, name);
        // The variants order as in C++: empty, identifier, then name.
        assert!(ElementSpecifier::new() < id);
        assert!(id < name);
        assert!(ElementSpecifier::from("a") < ElementSpecifier::from("b"));
    }
}
