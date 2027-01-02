// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_tree_formatter.h` and `.cc`.
//!
//! The C++ class is an interface. Its implementations, and the accessible
//! node and delegate types it works on, are not in this crate. The delegate
//! and the node are associated types of the trait.

use chromium_base::strings::match_pattern;
use chromium_base::value::Dict;
use ui_accessibility_s1::ax_inspect::{
    AXNodeFilter, AXPropertyFilter, AXPropertyFilterType, AXTreeSelector,
};
use ui_accessibility_s1::ax_tree_id::AXTreeID;

use crate::ax_inspect_scenario::AXInspectScenario;
use crate::ax_script_instruction::AXScriptInstruction;

/// `AXTreeFormatter::PropertyFilterSet`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyFilterSet {
    /// The empty set.
    EmptySet,
    /// The default set of the formatter, which is put before the given filters.
    DefaultSet,
}

/// `AXTreeFormatter`: formats the accessibility tree of a platform.
pub trait AXTreeFormatter {
    /// `AXPlatformNodeDelegate`: the accessible object that a node is formatted
    /// from.
    type Delegate;
    /// `AXNode`: a node of the internal accessibility tree.
    type Node;

    /// `Format(AXPlatformNodeDelegate* root)`: formats the web content tree of
    /// `root`, which must be in web content.
    fn format_root(&self, root: &Self::Delegate) -> String;

    /// `Format(const AXTreeSelector&)`: formats the tree that the selector
    /// identifies.
    fn format_selector(&self, selector: &AXTreeSelector) -> String;

    /// `FormatNode(AXPlatformNodeDelegate* node)`: formats a web node, without
    /// its children.
    fn format_node(&self, node: &Self::Delegate) -> String;

    /// `FormatNode(const AXTreeSelector&)`: formats the element that the
    /// selector identifies.
    fn format_node_for_selector(&self, selector: &AXTreeSelector) -> String;

    /// `BuildNode`: a dictionary for a web node, without its children.
    fn build_node(&self, node: &Self::Delegate) -> Dict;

    /// `BuildNodeForSelector`: a dictionary for the element that the selector
    /// identifies, without its children.
    fn build_node_for_selector(&self, selector: &AXTreeSelector) -> Dict;

    /// `BuildTreeForSelector`: the tree of the window or pattern that the
    /// selector identifies. Each node is a dictionary, with a `children` list
    /// of the dictionaries of its children.
    fn build_tree_for_selector(&self, selector: &AXTreeSelector) -> Dict;

    /// `BuildTreeForNode(AXNode* node)`: the tree of an application, with
    /// `node` as the root.
    fn build_tree_for_node(&self, node: &Self::Node) -> Dict;

    /// `DumpInternalAccessibilityTree`: the internal tree with the given ID.
    fn dump_internal_accessibility_tree(
        &mut self,
        tree_id: AXTreeID,
        property_filters: &[AXPropertyFilter],
    ) -> String;

    /// `FormatTree`: the text of a tree dictionary.
    fn format_tree(&self, tree_node: &Dict) -> String;

    /// `EvaluateScript(const AXTreeSelector&, const AXInspectScenario&)`: runs
    /// the script instructions of the scenario for the selected window.
    fn evaluate_script_for_selector(
        &self,
        selector: &AXTreeSelector,
        scenario: &AXInspectScenario,
    ) -> String;

    /// `EvaluateScript(AXPlatformNodeDelegate*, instructions, start_index,
    /// end_index)`: runs the instructions between the two indexes.
    fn evaluate_script(
        &self,
        root: &Self::Delegate,
        instructions: &[AXScriptInstruction],
        start_index: usize,
        end_index: usize,
    ) -> String;

    /// `SetPropertyFilters`: sets the filters that apply to each property of
    /// every node before it is output. The default set of the formatter, if
    /// given, is put before them.
    fn set_property_filters(
        &mut self,
        property_filters: &[AXPropertyFilter],
        default_filters_set: PropertyFilterSet,
    );

    /// `SetNodeFilters`: sets the filters that apply to every node before it is
    /// output.
    fn set_node_filters(&mut self, node_filters: &[AXNodeFilter]);

    /// `SetSubtreePattern`: when set, only the subtree that starts at the first
    /// node matching the pattern is dumped.
    fn set_subtree_pattern(&mut self, pattern: &str);

    /// `set_show_ids`: whether the internal accessibility ID of each node is in
    /// its output.
    fn set_show_ids(&mut self, show_ids: bool);
}

/// `AXTreeFormatter::MatchesPropertyFilters`: whether the text passes the
/// property filters. Returns the default result if no filter matches.
pub fn matches_property_filters(
    property_filters: &[AXPropertyFilter],
    text: &str,
    default_result: bool,
) -> bool {
    let mut allow = default_result;
    for filter in property_filters {
        // Either the line matches the filter pattern, for example the filter
        // `AXSubrole=*` matches the line `AXSubrole=AXTerm`, or a property on
        // the line is exactly the filter pattern, for example the filter
        // `AXSubrole` matches the line `AXSubrole=AXTerm`.
        let matches_pattern = match_pattern(text, &filter.match_str);
        let matches_property = !filter.match_str.is_empty()
            && !filter.match_str.contains('=')
            && !filter.match_str.ends_with('*')
            && match_pattern(text, format!("{}=*", filter.match_str));
        if matches_pattern || matches_property {
            match filter.type_ {
                AXPropertyFilterType::AllowEmpty | AXPropertyFilterType::Script => allow = true,
                AXPropertyFilterType::Allow => allow = !match_pattern(text, "*=''"),
                AXPropertyFilterType::Deny => allow = false,
            }
        }
    }
    allow
}

/// `AXTreeFormatter::MatchesNodeFilters`: whether the dictionary matches one of
/// the node filters.
pub fn matches_node_filters(node_filters: &[AXNodeFilter], dict: &Dict) -> bool {
    node_filters.iter().any(|filter| {
        if filter.property == "*" {
            return true;
        }
        dict.get(&filter.property)
            .and_then(chromium_base::value::Value::as_str)
            .is_some_and(|value| match_pattern(value, &filter.pattern))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(text: &str, type_: AXPropertyFilterType) -> AXPropertyFilter {
        AXPropertyFilter::new(text, type_)
    }

    #[test]
    fn property_filters_match_a_line() {
        let filters = [filter("AXSubrole=*", AXPropertyFilterType::Allow)];
        assert!(matches_property_filters(
            &filters,
            "AXSubrole=AXTerm",
            false
        ));
        assert!(!matches_property_filters(
            &filters,
            "AXRole=AXButton",
            false
        ));
        assert!(matches_property_filters(&filters, "AXRole=AXButton", true));
    }

    #[test]
    fn deny_filter_wins_and_default_is_kept() {
        let filters = [
            filter("AXTitle", AXPropertyFilterType::Allow),
            filter("AXTitle", AXPropertyFilterType::Deny),
        ];
        assert!(!matches_property_filters(&filters, "AXTitle=Hello", true));
        assert!(matches_property_filters(&[], "AXTitle=Hello", true));
    }

    #[test]
    fn allow_rejects_empty_values() {
        let filters = [filter("AXTitle", AXPropertyFilterType::Allow)];
        assert!(!matches_property_filters(&filters, "AXTitle=''", true));
        let allow_empty = [filter("AXTitle", AXPropertyFilterType::AllowEmpty)];
        assert!(matches_property_filters(&allow_empty, "AXTitle=''", false));
    }

    #[test]
    fn node_filters_match_a_dictionary() {
        let mut dict = Dict::new();
        dict.insert(
            "AXRole".to_string(),
            chromium_base::value::Value::String("AXCheckBox".into()),
        );
        let filters = [AXNodeFilter::new("AXRole", "AXCheckBox")];
        assert!(matches_node_filters(&filters, &dict));
        assert!(matches_node_filters(&[AXNodeFilter::new("*", "x")], &dict));
        assert!(!matches_node_filters(
            &[AXNodeFilter::new("AXName", "*")],
            &dict
        ));
    }
}
