// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_inspect.h` and `.cc`.

use ui_gfx_s1::native_ui_types::AcceleratedWidget;

/// `AXTreeSelector`: which accessibility trees to inspect. `types` is a bit
/// set of the `AXTreeSelector::Type` constants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AXTreeSelector {
    pub types: i32,
    pub pattern: String,
    pub widget: AcceleratedWidget,
}

impl AXTreeSelector {
    /// `None`: no browser or tree selector.
    pub const NONE: i32 = 0;
    // Browsers.
    pub const CHROME: i32 = 1 << 0;
    pub const CHROMIUM: i32 = 1 << 1;
    pub const EDGE: i32 = 1 << 2;
    pub const FIREFOX: i32 = 1 << 3;
    pub const SAFARI: i32 = 1 << 4;
    // Tree selectors.
    pub const ACTIVE_TAB: i32 = 1 << 5;
    pub const ID_OR_CLASS: i32 = 1 << 6;

    /// A selector for a widget.
    pub fn from_widget(widget: AcceleratedWidget) -> Self {
        Self {
            widget,
            ..Self::default()
        }
    }

    /// A selector for a widget with a filter.
    pub fn from_widget_and_filter(widget: AcceleratedWidget, filter: i32) -> Self {
        Self {
            types: filter,
            widget,
            pattern: String::new(),
        }
    }

    /// A selector for a pattern and types.
    pub fn from_types_and_pattern(types: i32, pattern: impl Into<String>) -> Self {
        Self {
            types,
            pattern: pattern.into(),
            widget: 0,
        }
    }

    /// A selector for types, a pattern and a widget.
    pub fn from_types_pattern_and_widget(
        types: i32,
        pattern: impl Into<String>,
        widget: AcceleratedWidget,
    ) -> Self {
        Self {
            types,
            pattern: pattern.into(),
            widget,
        }
    }

    /// Whether the selector selects nothing. `ActiveTab` alone does not count.
    pub fn empty(&self) -> bool {
        (self.types & !Self::ACTIVE_TAB) == Self::NONE
            && self.widget == 0
            && self.pattern.is_empty()
    }

    /// The name of the application of the first browser type that is set, or
    /// "Unknown" if none is set.
    pub fn app_name(&self) -> &'static str {
        if self.types & Self::CHROME != 0 {
            return "Chrome";
        }
        if self.types & Self::CHROMIUM != 0 {
            return "Chromium";
        }
        if self.types & Self::EDGE != 0 {
            return "Edge";
        }
        if self.types & Self::FIREFOX != 0 {
            return "Firefox";
        }
        if self.types & Self::SAFARI != 0 {
            return "Safari";
        }
        "Unknown"
    }
}

/// `AXPropertyFilter::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AXPropertyFilterType {
    Allow,
    AllowEmpty,
    Deny,
    Script,
}

/// `AXPropertyFilter`: a filter on a property, written as
/// `filter;property=match`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AXPropertyFilter {
    pub match_str: String,
    pub property_str: String,
    pub filter_str: String,
    pub type_: AXPropertyFilterType,
}

impl AXPropertyFilter {
    /// Splits `str` at its first `;` and at its last `=`. A `=` that follows a
    /// `:` starts a variable definition, not a value, so it is not split at.
    pub fn new(str: &str, type_: AXPropertyFilterType) -> Self {
        let mut match_str = str.to_string();
        let mut filter_str = String::new();
        if let Some(index) = str.find(';') {
            filter_str = str[..index].to_string();
            if index + 1 < str.len() {
                match_str = str[index + 1..].to_string();
            }
        }
        // The property is the text before the last `=`, unless that `=` follows
        // a `:` (`:=` defines a variable).
        let property_end = match match_str.rfind('=') {
            Some(index) if index != 0 && match_str.as_bytes()[index - 1] == b':' => None,
            other => other,
        };
        let property_str = match property_end {
            Some(index) => match_str[..index].to_string(),
            None => match_str.clone(),
        };
        Self {
            match_str,
            property_str,
            filter_str,
            type_,
        }
    }
}

/// `AXNodeFilter`: a property and the pattern that it must match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AXNodeFilter {
    pub property: String,
    pub pattern: String,
}

impl AXNodeFilter {
    pub fn new(property: impl Into<String>, pattern: impl Into<String>) -> Self {
        Self {
            property: property.into(),
            pattern: pattern.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_selectors() {
        assert!(AXTreeSelector::default().empty());
        assert!(!AXTreeSelector::from_widget(7).empty());
        assert!(AXTreeSelector::from_types_and_pattern(AXTreeSelector::ACTIVE_TAB, "").empty());
        assert!(!AXTreeSelector::from_types_and_pattern(AXTreeSelector::CHROME, "").empty());
        assert!(!AXTreeSelector::from_types_and_pattern(0, "x").empty());
    }

    #[test]
    fn app_names_use_the_first_browser() {
        assert_eq!(AXTreeSelector::default().app_name(), "Unknown");
        let both = AXTreeSelector::from_types_and_pattern(
            AXTreeSelector::EDGE | AXTreeSelector::CHROME,
            "",
        );
        assert_eq!(both.app_name(), "Chrome");
        let safari = AXTreeSelector::from_widget_and_filter(1, AXTreeSelector::SAFARI);
        assert_eq!(safari.app_name(), "Safari");
        assert_eq!(safari.widget, 1);
    }

    #[test]
    fn property_filter_with_filter_and_value() {
        let filter = AXPropertyFilter::new("role;name=button", AXPropertyFilterType::Allow);
        assert_eq!(filter.filter_str, "role");
        assert_eq!(filter.match_str, "name=button");
        assert_eq!(filter.property_str, "name");
    }

    #[test]
    fn property_filter_without_semicolon() {
        let filter = AXPropertyFilter::new("name", AXPropertyFilterType::Deny);
        assert_eq!(filter.filter_str, "");
        assert_eq!(filter.match_str, "name");
        assert_eq!(filter.property_str, "name");
    }

    #[test]
    fn property_filter_keeps_assignments() {
        let filter = AXPropertyFilter::new("a;x:=1", AXPropertyFilterType::Script);
        assert_eq!(filter.match_str, "x:=1");
        assert_eq!(filter.property_str, "x:=1");
    }

    #[test]
    fn property_filter_semicolon_at_end_keeps_whole_string() {
        let filter = AXPropertyFilter::new("role;", AXPropertyFilterType::AllowEmpty);
        assert_eq!(filter.filter_str, "role");
        assert_eq!(filter.match_str, "role;");
        assert_eq!(filter.property_str, "role;");
    }

    #[test]
    fn property_filter_equals_at_start() {
        let filter = AXPropertyFilter::new("=v", AXPropertyFilterType::Allow);
        assert_eq!(filter.property_str, "");
    }

    #[test]
    fn node_filter() {
        let filter = AXNodeFilter::new("name", "btn");
        assert_eq!(filter.property, "name");
        assert_eq!(filter.pattern, "btn");
    }
}
