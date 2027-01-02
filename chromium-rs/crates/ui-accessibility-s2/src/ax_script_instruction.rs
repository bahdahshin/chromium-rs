// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_script_instruction.h` and
//! `.cc`.

use crate::ax_property_node::AXPropertyNode;

const PRINT_TREE: &str = "print tree";
const WAIT_FOR: &str = "wait for ";
const PRESS: &str = "press ";

/// `ui::AXScriptInstruction`: one line of a test script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AXScriptInstruction {
    instruction: String,
}

impl AXScriptInstruction {
    /// `AXScriptInstruction::AXScriptInstruction`.
    pub fn new(instruction: impl Into<String>) -> Self {
        Self {
            instruction: instruction.into(),
        }
    }

    /// `IsEvent`: the instruction waits for an event.
    pub fn is_event(&self) -> bool {
        !self.is_comment() && self.event_name_start_index().is_some()
    }

    /// `IsKeyEvent`: the instruction presses a key.
    pub fn is_key_event(&self) -> bool {
        self.instruction.starts_with(PRESS)
    }

    /// `IsScript`: any other instruction is a script.
    pub fn is_script(&self) -> bool {
        !self.is_comment() && !self.is_event() && !self.is_key_event() && !self.is_print_tree()
    }

    /// `IsComment`: the instruction starts with `//`.
    pub fn is_comment(&self) -> bool {
        self.instruction.starts_with("//")
    }

    /// `IsPrintTree`: the instruction is `print tree`.
    pub fn is_print_tree(&self) -> bool {
        self.instruction == PRINT_TREE
    }

    /// `AsScript`.
    ///
    /// # Panics
    ///
    /// Panics if the instruction is an event, as the C++ `CHECK` does.
    pub fn as_script(&self) -> AXPropertyNode {
        assert!(!self.is_event(), "AsScript on an event instruction");
        AXPropertyNode::from(&self.instruction, &[])
    }

    /// `AsDomKeyString`: a key name from the DOM Level 3 key values, or a
    /// single character.
    ///
    /// # Panics
    ///
    /// Panics if the instruction is not a key press.
    pub fn as_dom_key_string(&self) -> String {
        assert!(
            self.is_key_event(),
            "AsDomKeyString on a non-key instruction"
        );
        self.instruction
            .get(PRESS.len()..)
            .unwrap_or_default()
            .to_string()
    }

    /// `AsEvent`: the text after the nine bytes of `wait for `. The C++ skips
    /// the length of the prefix, not the position where it is found.
    ///
    /// # Panics
    ///
    /// Panics if the instruction is not an event.
    pub fn as_event(&self) -> String {
        assert!(self.is_event(), "AsEvent on a non-event instruction");
        self.instruction
            .get(WAIT_FOR.len()..)
            .unwrap_or_default()
            .to_string()
    }

    /// `AsComment`: the whole instruction, including the `//`.
    ///
    /// # Panics
    ///
    /// Panics if the instruction is not a comment.
    pub fn as_comment(&self) -> String {
        assert!(self.is_comment(), "AsComment on a non-comment instruction");
        self.instruction.clone()
    }

    /// `EventNameStartIndex`: the byte position of `wait for `, if any.
    fn event_name_start_index(&self) -> Option<usize> {
        self.instruction.find(WAIT_FOR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        let script = AXScriptInstruction::new("textbox.AXRole");
        assert!(script.is_script());
        assert!(!script.is_key_event());
        assert!(!script.is_key_event());
        assert!(!script.is_comment());
        assert!(!script.is_print_tree());
        assert_eq!(script.as_script().to_text(), "textbox.AXRole");

        let event = AXScriptInstruction::new("wait for AXTitleChange");
        assert!(event.is_event());
        assert!(!event.is_key_event());
        assert!(!event.is_script());
        assert!(!event.is_comment());
        assert!(!event.is_print_tree());
        assert_eq!(event.as_event(), "AXTitleChange");

        let event2 = AXScriptInstruction::new("wait for AXTitleChange on AXButton");
        assert!(event2.is_event());
        assert!(!event2.is_key_event());
        assert!(!event2.is_script());
        assert!(!event2.is_comment());
        assert!(!event2.is_print_tree());
        assert_eq!(event2.as_event(), "AXTitleChange on AXButton");

        let print_tree = AXScriptInstruction::new("print tree");
        assert!(!print_tree.is_event());
        assert!(!print_tree.is_key_event());
        assert!(!print_tree.is_script());
        assert!(!print_tree.is_comment());
        assert!(print_tree.is_print_tree());

        let comment = AXScriptInstruction::new("// wait for AXTitleChange");
        assert!(comment.is_comment());
        assert!(!comment.is_event());
        assert!(!comment.is_key_event());
        assert!(!comment.is_script());
        assert!(!comment.is_print_tree());
        assert_eq!(comment.as_comment(), "// wait for AXTitleChange");

        let comment2 = AXScriptInstruction::new("// press Enter");
        assert!(comment2.is_comment());
        assert!(!comment2.is_event());
        assert!(!comment2.is_key_event());
        assert!(!comment2.is_script());
        assert!(!comment2.is_print_tree());
        assert_eq!(comment2.as_comment(), "// press Enter");

        let keypress = AXScriptInstruction::new("press Enter");
        assert!(keypress.is_key_event());
        assert!(!keypress.is_comment());
        assert!(!keypress.is_event());
        assert!(!keypress.is_script());
        assert!(!keypress.is_print_tree());
        assert_eq!(keypress.as_dom_key_string(), "Enter");
    }
}
