// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_inspect_scenario.h` and `.cc`.

use std::path::Path;

use chromium_base::strings::trim_ascii_whitespace;
use ui_accessibility_s1::ax_inspect::{AXNodeFilter, AXPropertyFilter, AXPropertyFilterType};

use crate::ax_script_instruction::AXScriptInstruction;

/// `ui::AXInspectScenario`: the directives of a test file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AXInspectScenario {
    /// URLs of resources that are never expected to load, for example a broken
    /// image URL, which would otherwise make a test fail.
    pub no_load_expected: Vec<String>,
    /// Strings that must be present in the formatted tree before the test
    /// starts.
    pub wait_for: Vec<String>,
    /// Elements the default accessible action is performed on before the test
    /// starts.
    pub default_action_on: Vec<String>,
    /// JavaScript functions to run in order. A value that a function returns
    /// must be present in a formatted tree before the next function runs.
    pub execute: Vec<String>,
    /// Property filters that define the generated output of a formatted tree.
    pub property_filters: Vec<AXPropertyFilter>,
    /// Filters for the subtrees that are left out of a formatted tree.
    pub node_filters: Vec<AXNodeFilter>,
    /// Scripting instructions.
    pub script_instructions: Vec<AXScriptInstruction>,
    /// Whether to dump the accessibility tree in events tests, which normally
    /// show only the events.
    pub events_tree_dump_enabled: bool,
    /// A pattern to match for dumping only a subtree. When it is set, only the
    /// subtree that starts at the first node matching it is dumped.
    pub subtree_pattern: String,
}

/// `AXInspectScenario::Directive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Directive {
    /// No directive.
    None,
    /// Do not wait for the document to load for the URL.
    NoLoadExpected,
    /// Delay the test until the string is present in the dump.
    WaitFor,
    /// Delay the test until a string that a script returns is present in the
    /// dump.
    ExecuteAndWaitFor,
    /// Invoke the default action on an accessible object.
    DefaultActionOn,
    /// Property filter directives, see `AXPropertyFilter`.
    PropertyFilterAllow,
    PropertyFilterAllowEmpty,
    PropertyFilterDeny,
    /// A scripting instruction.
    Script,
    /// A node filter directive, see `AXNodeFilter`.
    NodeFilter,
    /// Enables the dump of the accessibility tree in events tests.
    EventsTreeDump,
}

impl AXInspectScenario {
    /// `AXInspectScenario::AXInspectScenario(default_filters)`.
    pub fn new(default_filters: &[AXPropertyFilter]) -> Self {
        Self {
            property_filters: default_filters.to_vec(),
            ..Self::default()
        }
    }

    /// `AXInspectScenario::From(directive_prefix, lines, default_filters)`.
    ///
    /// Each directive has the form `@directive:value`, with one value per line.
    /// A line without `@` continues the most recent directive, until an empty
    /// line (except for scripts, which run until the next directive).
    pub fn from_lines(
        directive_prefix: &str,
        lines: &[impl AsRef<str>],
        default_filters: &[AXPropertyFilter],
    ) -> Self {
        let mut scenario = Self::new(default_filters);
        let mut directive = Directive::None;
        for line in lines {
            let line = line.as_ref();

            // An empty line ends a multiline directive, except a script.
            if line.is_empty() && directive != Directive::Script {
                directive = Directive::None;
            }

            // An implicit directive continues the most recent directive.
            if !line.starts_with('@') {
                if directive != Directive::None {
                    let trimmed_value = trim_ascii_whitespace(line);
                    if !trimmed_value.is_empty() {
                        scenario.process_directive(directive, trimmed_value);
                    }
                }
                continue;
            }

            // A directive. One without a colon, such as `@EVENTS-TREE-DUMP`,
            // has an empty value.
            let (name, value) = line.split_once(':').unwrap_or((line, ""));
            directive = Self::parse_directive(directive_prefix, name);
            if directive == Directive::None {
                continue;
            }
            if !value.is_empty() || directive == Directive::EventsTreeDump {
                scenario.process_directive(directive, value);
            }
        }
        scenario
    }

    /// `AXInspectScenario::From(directive_prefix, scenario_path,
    /// default_filters)`.
    ///
    /// A file with the `.html` extension has its directives in the first
    /// `<!-- -->` comment. Any other file holds only directives. Gives `None`
    /// if the file cannot be read as UTF-8 text.
    pub fn from_file(
        directive_prefix: &str,
        scenario_path: &Path,
        default_filters: &[AXPropertyFilter],
    ) -> Option<Self> {
        let file_contents = std::fs::read_to_string(scenario_path).ok()?;

        // If the file is an HTML file, the directives are in the first comment.
        let lines: Vec<&str> = if scenario_path
            .extension()
            .is_some_and(|ext| ext == std::ffi::OsStr::new("html"))
        {
            let comment_start = file_contents.find("<!--");
            let comment_end = comment_start.and_then(|start| {
                file_contents
                    .get(start..)
                    .and_then(|rest| rest.find("-->"))
                    .map(|offset| start + offset)
            });
            match (comment_start, comment_end) {
                (Some(start), Some(end)) => file_contents[start..end].split('\n').collect(),
                _ => Vec::new(),
            }
        } else {
            split_lines(&file_contents)
        };
        let lines: Vec<String> = lines
            .into_iter()
            .map(|line| trim_ascii_whitespace(line).to_string())
            .collect();
        Some(Self::from_lines(directive_prefix, &lines, default_filters))
    }

    /// `AXInspectScenario::ParseDirective`.
    fn parse_directive(directive_prefix: &str, directive: &str) -> Directive {
        if !directive.starts_with('@') {
            return Directive::None;
        }

        // The prefix of the platform is dropped, for example `@MAC-`.
        let trimmed_directive = match directive.strip_prefix(directive_prefix) {
            Some(rest) => rest,
            None => &directive[1..],
        };
        match trimmed_directive {
            "NO-LOAD-EXPECTED" => Directive::NoLoadExpected,
            "WAIT-FOR" => Directive::WaitFor,
            "EXECUTE-AND-WAIT-FOR" => Directive::ExecuteAndWaitFor,
            "DEFAULT-ACTION-ON" => Directive::DefaultActionOn,
            "ALLOW" => Directive::PropertyFilterAllow,
            "ALLOW-EMPTY" => Directive::PropertyFilterAllowEmpty,
            "DENY" => Directive::PropertyFilterDeny,
            "SCRIPT" => Directive::Script,
            "DENY-NODE" => Directive::NodeFilter,
            "EVENTS-TREE-DUMP" => Directive::EventsTreeDump,
            _ => Directive::None,
        }
    }

    /// `AXInspectScenario::ProcessDirective`: adds the value to the scenario.
    fn process_directive(&mut self, directive: Directive, value: &str) {
        match directive {
            Directive::NoLoadExpected => self.no_load_expected.push(value.to_string()),
            Directive::WaitFor => self.wait_for.push(value.to_string()),
            Directive::ExecuteAndWaitFor => self.execute.push(value.to_string()),
            Directive::DefaultActionOn => self.default_action_on.push(value.to_string()),
            Directive::PropertyFilterAllow => self
                .property_filters
                .push(AXPropertyFilter::new(value, AXPropertyFilterType::Allow)),
            Directive::PropertyFilterAllowEmpty => self.property_filters.push(
                AXPropertyFilter::new(value, AXPropertyFilterType::AllowEmpty),
            ),
            Directive::PropertyFilterDeny => self
                .property_filters
                .push(AXPropertyFilter::new(value, AXPropertyFilterType::Deny)),
            Directive::Script => self
                .script_instructions
                .push(AXScriptInstruction::new(value)),
            Directive::NodeFilter => {
                // A node filter without `=` is left out; the C++ logs a warning.
                if let Some((property, pattern)) = value.split_once('=') {
                    self.node_filters.push(AXNodeFilter::new(
                        trim_ascii_whitespace(property),
                        trim_ascii_whitespace(pattern),
                    ));
                }
            }
            Directive::EventsTreeDump => self.events_tree_dump_enabled = true,
            // The C++ `NOTREACHED` for `kNone`. No caller passes it.
            Directive::None => {}
        }
    }
}

/// `base::SplitString(text, "\n", TRIM_WHITESPACE, SPLIT_WANT_ALL)` for a file:
/// an empty text has no lines.
fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n').collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenario_from(lines: &[&str]) -> AXInspectScenario {
        AXInspectScenario::from_lines("@MAC-", lines, &[])
    }

    #[test]
    fn no_load_expected() {
        let scenario = scenario_from(&["@NO-LOAD-EXPECTED:broken.jpg"]);
        assert_eq!(scenario.no_load_expected, ["broken.jpg"]);
    }

    #[test]
    fn wait_for() {
        let scenario = scenario_from(&["@WAIT-FOR:(0, 50"]);
        assert_eq!(scenario.wait_for, ["(0, 50"]);
    }

    #[test]
    fn default_action_on() {
        let scenario = scenario_from(&["@DEFAULT-ACTION-ON:Show time picker"]);
        assert_eq!(scenario.default_action_on, ["Show time picker"]);
    }

    #[test]
    fn execute_and_wait_for() {
        let scenario = scenario_from(&["@EXECUTE-AND-WAIT-FOR:open_modal()"]);
        assert_eq!(scenario.execute, ["open_modal()"]);
    }

    #[test]
    fn property_filters() {
        let scenario = scenario_from(&[
            "@MAC-ALLOW:AXRoleDescription",
            "@MAC-ALLOW-EMPTY:AXARIALive",
            "@MAC-DENY:AXTitle",
        ]);
        assert_eq!(scenario.property_filters.len(), 3);
        assert_eq!(
            scenario.property_filters[0].type_,
            AXPropertyFilterType::Allow
        );
        assert_eq!(scenario.property_filters[0].match_str, "AXRoleDescription");
        assert_eq!(
            scenario.property_filters[1].type_,
            AXPropertyFilterType::AllowEmpty
        );
        assert_eq!(scenario.property_filters[1].match_str, "AXARIALive");
        assert_eq!(
            scenario.property_filters[2].type_,
            AXPropertyFilterType::Deny
        );
        assert_eq!(scenario.property_filters[2].match_str, "AXTitle");
    }

    #[test]
    fn property_filters_multiline() {
        let scenario = scenario_from(&["@MAC-ALLOW:", "  AXRoleDescription", "  AXARIALive"]);
        assert_eq!(scenario.property_filters.len(), 2);
        assert_eq!(
            scenario.property_filters[0].type_,
            AXPropertyFilterType::Allow
        );
        assert_eq!(scenario.property_filters[0].match_str, "AXRoleDescription");
        assert_eq!(
            scenario.property_filters[1].type_,
            AXPropertyFilterType::Allow
        );
        assert_eq!(scenario.property_filters[1].match_str, "AXARIALive");
    }

    #[test]
    fn node_filters() {
        let scenario = scenario_from(&["@MAC-DENY-NODE:AXRole=AXCheckBox"]);
        assert_eq!(scenario.node_filters.len(), 1);
        assert_eq!(scenario.node_filters[0].property, "AXRole");
        assert_eq!(scenario.node_filters[0].pattern, "AXCheckBox");
    }

    #[test]
    fn script() {
        let lines = [
            "@MAC-SCRIPT:",
            "  text_range:= textarea.AXTextMarkerRangeForUIElement(textarea)",
            "  textarea.AXSelectedTextMarkerRange(text_range)",
            "  wait for AXSelectedTextChanged",
            "textarea.AXSelectedText",
        ];
        let scenario = scenario_from(&lines);
        assert_eq!(scenario.script_instructions.len(), 4);
        assert_eq!(
            scenario.script_instructions[0].as_script().to_text(),
            "text_range"
        );
        assert_eq!(
            scenario.script_instructions[1].as_script().to_text(),
            "textarea.AXSelectedTextMarkerRange(text_range)"
        );
        assert_eq!(
            scenario.script_instructions[2].as_event(),
            "AXSelectedTextChanged"
        );
        assert_eq!(
            scenario.script_instructions[3].as_script().to_text(),
            "textarea.AXSelectedText"
        );
    }

    #[test]
    fn events_tree_dump() {
        assert!(scenario_from(&["@EVENTS-TREE-DUMP"]).events_tree_dump_enabled);
    }

    #[test]
    fn events_tree_dump_default() {
        assert!(!scenario_from(&[]).events_tree_dump_enabled);
    }

    #[test]
    fn directive_parsing_with_colon() {
        assert_eq!(scenario_from(&["@WAIT-FOR:Ready"]).wait_for, ["Ready"]);
    }

    #[test]
    fn directive_parsing_without_colon() {
        assert!(scenario_from(&["@EVENTS-TREE-DUMP"]).events_tree_dump_enabled);
    }

    #[test]
    fn directive_parsing_with_empty_value() {
        assert!(scenario_from(&["@WAIT-FOR:"]).wait_for.is_empty());
    }
}
