// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/inspect/ax_property_node.h` and `.cc`.
//!
//! The C++ parser works on `std::string` iterators. Here the positions are
//! byte offsets into a `&str`. Every cut is made at an ASCII delimiter, so the
//! cuts fall on character boundaries, except the cut that ends the lvalue of an
//! assignment, which is moved back to a character boundary.

use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use ui_accessibility_s1::ax_inspect::AXPropertyFilter;

/// `ui::AXPropertyNode`: a parsed property such as `textbox.AXRole` or
/// `Text({loc: 3, len: 2})`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AXPropertyNode {
    /// Key name in case of a `{ key: value }` dictionary.
    pub key: String,
    /// Value or a property (method) name, for example `3` or `AXLineForIndex`.
    pub name_or_value: String,
    /// Arguments if it is a method, for example the single value `3` in
    /// `AXLineForIndex(3)`.
    pub arguments: Vec<AXPropertyNode>,
    /// Next property node in a chain, if any.
    pub next: Option<Box<AXPropertyNode>>,
    /// Rvalue, if any.
    pub rvalue: Option<Box<AXPropertyNode>>,
    /// The original unparsed property, including invocation arguments if any.
    pub original_property: String,
    /// The line indexes of accessible objects the property is allowed to be
    /// called for, used if no property target is provided.
    pub line_indexes: Vec<String>,
}

/// `AXPropertyNode::ParseState`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParseState {
    Argument,
    Chain,
}

/// The C++ `std::string(begin, end)` for a range of a string. A reversed range
/// gives an empty string.
fn sub(src: &str, begin: usize, end: usize) -> &str {
    src.get(begin..end).unwrap_or("")
}

/// Moves `index` back to the start of the character that contains it.
fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// `base::SplitString(input, ",", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`.
fn split_trimmed_nonempty(input: &str, separator: char) -> Vec<String> {
    input
        .split(separator)
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect()
}

impl AXPropertyNode {
    /// `AXPropertyNode::AXPropertyNode(key_begin, key_end, name_or_value)`,
    /// with the key and the value given as ranges of `src`.
    fn from_ranges(src: &str, key: (usize, usize), value: (usize, usize)) -> Self {
        Self {
            key: sub(src, key.0, key.1).to_string(),
            name_or_value: sub(src, value.0, value.1).to_string(),
            ..Self::default()
        }
    }

    /// `AXPropertyNode::From(property, line_indexes)`: parses a property
    /// string, with an optional assignment `lvalue = rvalue`.
    pub fn from(property: &str, line_indexes: &[String]) -> Self {
        let mut lvalue_end = property.len();
        let mut rvalue_begin = property.len();

        // Find the rvalue start, if any. For example, in the statement
        // `textarea.AXSelectedTextMarkerRange = textarea_range`, the
        // `textarea_range` is the rvalue. A `=` that follows a `:` is the
        // variable assignment `:=` instead, so it is not split at.
        if let Some(index) = property.rfind('=') {
            if index > 0 && property.as_bytes()[index - 1] != b':' {
                lvalue_end = floor_char_boundary(property, index - 1);
                rvalue_begin = property[index..]
                    .find(|c: char| c != '=' && c != ' ')
                    .map_or(property.len(), |offset| index + offset);
            }
        }

        // The lvalue.
        let mut lvalue_root = AXPropertyNode::default();
        parse(&mut lvalue_root, property, 0, lvalue_end);
        if lvalue_root.arguments.is_empty() {
            return lvalue_root;
        }
        let mut lvalue = lvalue_root.arguments.remove(0);
        lvalue.original_property = sub(property, 0, lvalue_end).to_string();
        lvalue.line_indexes = line_indexes.to_vec();

        // The rvalue, if any. It is connected to the last lvalue in a chain.
        // When the assignment has no value, the C++ reads an empty vector;
        // here no rvalue is set.
        if lvalue_end != property.len() {
            let mut rvalue_root = AXPropertyNode::default();
            parse(&mut rvalue_root, property, rvalue_begin, property.len());
            if !rvalue_root.arguments.is_empty() {
                let rvalue = rvalue_root.arguments.remove(0);
                lvalue.last_in_chain_mut().rvalue = Some(Box::new(rvalue));
            }
        }

        lvalue
    }

    /// `AXPropertyNode::From(filter)`: parses the property of a filter. The
    /// filter's line indexes are given as `:1,:5` and any trailing `*` of the
    /// property is dropped.
    pub fn from_filter(filter: &AXPropertyFilter) -> Self {
        let property = match filter.property_str.rfind('*') {
            Some(index) => &filter.property_str[..index],
            None => filter.property_str.as_str(),
        };
        Self::from(property, &split_trimmed_nonempty(&filter.filter_str, ','))
    }

    /// `operator bool`: true if the node has a name or value.
    pub fn is_set(&self) -> bool {
        !self.name_or_value.is_empty()
    }

    /// `AXPropertyNode::ConnectTo`: appends the node to the arguments, or
    /// chains it to the last argument.
    pub fn connect_to(&mut self, chained: bool, node: AXPropertyNode) {
        if chained {
            self.chain_to_last_argument(node);
        } else {
            self.append_to_arguments(node);
        }
    }

    /// `AXPropertyNode::AppendToArguments`. Returns the appended argument.
    pub fn append_to_arguments(&mut self, node: AXPropertyNode) -> Option<&mut AXPropertyNode> {
        self.arguments.push(node);
        self.arguments.last_mut()
    }

    /// `AXPropertyNode::ChainToLastArgument`. Returns the chained node.
    ///
    /// The C++ reads the last argument without checking that there is one.
    /// Here the node is appended instead in that case.
    pub fn chain_to_last_argument(&mut self, node: AXPropertyNode) -> Option<&mut AXPropertyNode> {
        if self.arguments.is_empty() {
            return self.append_to_arguments(node);
        }
        let last = self.arguments.last_mut()?.last_in_chain_mut();
        last.next = Some(Box::new(node));
        last.next.as_deref_mut()
    }

    /// The last node of the chain that starts at this node.
    fn last_in_chain_mut(&mut self) -> &mut AXPropertyNode {
        let mut current = self;
        loop {
            match current.next {
                Some(ref mut next) => current = next,
                None => return current,
            }
        }
    }

    /// `AXPropertyNode::IsMatching`: compares the text before any `*` of the
    /// name or value with the pattern.
    pub fn is_matching(&self, pattern: &str) -> bool {
        let end = self
            .name_or_value
            .rfind('*')
            .unwrap_or(self.name_or_value.len());
        sub(&self.name_or_value, 0, end) == pattern
    }

    /// `AXPropertyNode::IsTarget`: true if the node has a chain.
    pub fn is_target(&self) -> bool {
        self.next.is_some()
    }

    /// `AXPropertyNode::IsArray`: true for `[]`.
    pub fn is_array(&self) -> bool {
        self.name_or_value == "[]"
    }

    /// `AXPropertyNode::IsDict`: true for `{}`.
    pub fn is_dict(&self) -> bool {
        self.name_or_value == "{}"
    }

    /// `AXPropertyNode::AsInt`.
    pub fn as_int(&self) -> Option<i32> {
        string_to_int(&self.name_or_value)
    }

    /// `AXPropertyNode::AsString`: the value without its surrounding single
    /// quotes.
    pub fn as_string(&self) -> String {
        let bytes = self.name_or_value.as_bytes();
        if bytes.len() > 1 && bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'' {
            return sub(&self.name_or_value, 1, self.name_or_value.len() - 1).to_string();
        }
        self.name_or_value.clone()
    }

    /// `AXPropertyNode::FindKey`: the first argument with the given key.
    pub fn find_key(&self, refkey: &str) -> Option<&AXPropertyNode> {
        self.arguments.iter().find(|param| param.key == refkey)
    }

    /// `AXPropertyNode::FindStringKey`.
    pub fn find_string_key(&self, refkey: &str) -> Option<String> {
        self.find_key(refkey)
            .map(|param| param.name_or_value.clone())
    }

    /// `AXPropertyNode::FindIntKey`. A key that is found but is not an
    /// integer gives `None`, as in the C++.
    pub fn find_int_key(&self, refkey: &str) -> Option<i32> {
        self.find_key(refkey).and_then(AXPropertyNode::as_int)
    }

    /// `AXPropertyNode::ToString`: the key if there is one, else the
    /// unparsed property.
    pub fn to_text(&self) -> String {
        if self.key.is_empty() {
            return self.original_property.clone();
        }
        self.key.clone()
    }

    /// `AXPropertyNode::ToFlatString`: the node on one line.
    pub fn to_flat_string(&self) -> String {
        let mut out = String::new();
        for index in &self.line_indexes {
            if !out.is_empty() {
                out.push(',');
            }
            out.push_str(index);
        }
        if !out.is_empty() {
            out.push(';');
        }

        // A dictionary key or a variable.
        if !self.key.is_empty() {
            out.push_str(&self.key);
            out.push_str(": ");
        }

        out.push_str(&self.name_or_value);
        if !self.arguments.is_empty() {
            out.push('(');
            for (i, argument) in self.arguments.iter().enumerate() {
                if i != 0 {
                    out.push_str(", ");
                }
                out.push_str(&argument.to_flat_string());
            }
            out.push(')');
        }

        // Chains.
        if let Some(next) = &self.next {
            out.push('.');
            out.push_str(&next.to_flat_string());
        }

        // Rvalue.
        if let Some(rvalue) = &self.rvalue {
            out.push('=');
            out.push_str(&rvalue.to_flat_string());
        }
        out
    }

    /// `AXPropertyNode::ToTreeString`: the node as an indented tree.
    pub fn to_tree_string(&self, indent: &str) -> String {
        let mut out = indent.to_string();
        if !self.key.is_empty() {
            out.push_str(&self.key);
            out.push(':');
        }
        out.push_str(&self.name_or_value);
        if !self.arguments.is_empty() {
            out.push_str("(\n");
            let child_indent = format!("{indent}  ");
            for (i, argument) in self.arguments.iter().enumerate() {
                if i != 0 {
                    out.push_str(",\n");
                }
                out.push_str(&argument.to_tree_string(&child_indent));
            }
            out.push('\n');
            out.push_str(indent);
            out.push(')');
        }
        if let Some(next) = &self.next {
            out.push_str(".\n");
            out.push_str(&next.to_tree_string(indent));
        }
        if let Some(rvalue) = &self.rvalue {
            out.push_str("=\n");
            out.push_str(&rvalue.to_tree_string(indent));
        }
        out
    }
}

/// `AXPropertyNode::Parse`: builds the property node of a `NAME(ARG1, ...,
/// ARGN)` string from `src[begin..end]` into `node`. Returns the position
/// where the parse stopped.
fn parse(node: &mut AXPropertyNode, src: &str, begin: usize, end: usize) -> usize {
    let bytes = src.as_bytes();
    let mut begin = begin;
    let mut iter = begin;
    let mut key_begin = end;
    let mut key_end = end;
    let mut maybe_key_end = end;
    let mut state = ParseState::Argument;
    let chained = |state: ParseState| state == ParseState::Chain;

    while iter != end {
        let c = bytes[iter];

        // A subnode begins: create a new node, record its name and parse its
        // arguments.
        if c == b'(' {
            let mut child = AXPropertyNode::from_ranges(src, (key_begin, key_end), (begin, iter));
            key_begin = end;
            key_end = end;
            iter = parse(&mut child, src, iter + 1, end);
            begin = iter;
            node.connect_to(chained(state), child);
            continue;
        }

        // A subnode begins: an array, which has the `[arg1, ..., argN]` form.
        // A node that ends with an array operator is chained to it, for
        // example `AXChildren[0]`.
        if c == b'[' {
            if begin != iter {
                let head = AXPropertyNode::from_ranges(src, (key_begin, key_end), (begin, iter));
                node.connect_to(chained(state), head);
                key_begin = end;
                key_end = end;
                state = ParseState::Chain;
            }
            let mut child = AXPropertyNode::from_ranges(src, (key_begin, key_end), (end, end));
            child.name_or_value = "[]".to_string();
            key_begin = end;
            key_end = end;
            iter = parse(&mut child, src, iter + 1, end);
            begin = iter;
            node.connect_to(chained(state), child);
            continue;
        }

        // A subnode begins: a dictionary of the `{key1: value1, ..., key2:
        // value2}` form.
        if c == b'{' {
            let mut child = AXPropertyNode::from_ranges(src, (key_begin, key_end), (end, end));
            child.name_or_value = "{}".to_string();
            key_begin = end;
            key_end = end;
            iter = parse(&mut child, src, iter + 1, end);
            begin = iter;
            node.arguments.push(child);
            continue;
        }

        // A subnode ends.
        if c == b')' || c == b']' || c == b'}' {
            if begin != iter {
                let last = AXPropertyNode::from_ranges(src, (key_begin, key_end), (begin, iter));
                node.connect_to(chained(state), last);
            }
            return iter + 1;
        }

        // A possible dictionary key or the end of a variable assignment.
        if c == b':' {
            maybe_key_end = iter;
            iter += 1;
            continue;
        }

        // A possible variable assignment: the `=` is skipped.
        if c == b'=' {
            iter += 1;
            continue;
        }

        // A dictionary key or a variable. If so, get the key and start a new
        // node.
        if c == b' ' {
            if maybe_key_end != end {
                key_begin = begin;
                key_end = maybe_key_end;
                maybe_key_end = end;
            }
            iter += 1;
            begin = iter;
            continue;
        }

        // Not a dictionary key or a variable.
        maybe_key_end = end;

        // Call chains.
        if c == b'.' {
            if begin != iter {
                let last = AXPropertyNode::from_ranges(src, (key_begin, key_end), (begin, iter));
                node.connect_to(chained(state), last);
                key_begin = end;
                key_end = end;
            }
            iter += 1;
            begin = iter;
            state = ParseState::Chain;
            continue;
        }

        // A literal that is followed by another argument.
        if c == b',' {
            if begin != iter {
                let last = AXPropertyNode::from_ranges(src, (key_begin, key_end), (begin, iter));
                node.connect_to(chained(state), last);
                key_begin = end;
                key_end = end;
            }
            state = ParseState::Argument;
            iter += 1;
            begin = iter;
            continue;
        }

        iter += 1;
    }

    // A single scalar argument at the end.
    if begin != iter {
        let last = AXPropertyNode::from_ranges(src, (end, end), (begin, iter));
        node.connect_to(chained(state), last);
    }
    iter
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_accessibility_s1::ax_inspect::AXPropertyFilterType;

    fn parse_filter(input: &str) -> AXPropertyNode {
        AXPropertyNode::from_filter(&AXPropertyFilter::new(input, AXPropertyFilterType::Allow))
    }

    fn get_argument_node(input: &str) -> AXPropertyNode {
        let got = parse_filter(input);
        got.arguments.into_iter().next().unwrap_or_default()
    }

    fn parse_and_check(input: &str, expected: &str) {
        assert_eq!(parse_filter(input).to_flat_string(), expected);
    }

    fn parse_and_check_tree(input: &str, expected: &str) {
        assert_eq!(
            AXPropertyNode::from(input, &[]).to_tree_string(""),
            expected
        );
    }

    #[test]
    fn parse_property() {
        // Properties and methods.
        parse_and_check("Role", "Role");
        parse_and_check("ChildAt(3)", "ChildAt(3)");
        parse_and_check("Cell(3, 4)", "Cell(3, 4)");
        parse_and_check("Volume(3, 4, 5)", "Volume(3, 4, 5)");
        parse_and_check("TableFor(CellBy(id))", "TableFor(CellBy(id))");
        parse_and_check("A(B(1), 2)", "A(B(1), 2)");
        parse_and_check("A(B(1), 2, C(3, 4))", "A(B(1), 2, C(3, 4))");
        parse_and_check("[3, 4]", "[](3, 4)");
        parse_and_check("Cell([3, 4])", "Cell([](3, 4))");

        // Arguments.
        parse_and_check("Text({val: 1})", "Text({}(val: 1))");
        parse_and_check("Text({lat: 1, len: 1})", "Text({}(lat: 1, len: 1))");
        parse_and_check("Text({dict: {val: 1}})", "Text({}(dict: {}(val: 1)))");
        parse_and_check("Text({dict: {val: 1}, 3})", "Text({}(dict: {}(val: 1), 3))");
        parse_and_check("Text({dict: [1, 2]})", "Text({}(dict: [](1, 2)))");
        parse_and_check("Text({dict: ValueFor(1)})", "Text({}(dict: ValueFor(1)))");

        // Nested arguments.
        parse_and_check(
            "AXIndexForTextMarker(AXTextMarkerForIndex(0))",
            "AXIndexForTextMarker(AXTextMarkerForIndex(0))",
        );

        // Line indexes filter.
        parse_and_check(":3,:5;AXDOMClassList", ":3,:5;AXDOMClassList");

        // Wrong format.
        parse_and_check("Role(3", "Role(3)");
        parse_and_check("TableFor(CellBy(id", "TableFor(CellBy(id))");
        parse_and_check("[3, 4", "[](3, 4)");

        // Arguments conversion.
        assert!(get_argument_node("ChildAt([3])").is_array());
        assert!(get_argument_node("Text({loc: 3, len: 2})").is_dict());
        assert!(!get_argument_node("ChildAt(3)").is_dict());
        assert!(!get_argument_node("ChildAt(3)").is_array());
        assert_eq!(get_argument_node("ChildAt(3)").as_int(), Some(3));
        assert_eq!(
            get_argument_node("AXPerformAction(AXPress)").as_string(),
            "AXPress"
        );
        assert_eq!(
            get_argument_node("AXPerformAction('AXPress')").as_string(),
            "AXPress"
        );

        // Dict: FindStringKey.
        assert_eq!(
            get_argument_node("Text({start: :1, dir: forward})")
                .find_string_key("start")
                .as_deref(),
            Some(":1")
        );
        assert_eq!(
            get_argument_node("Text({start: :1, dir: forward})")
                .find_string_key("dir")
                .as_deref(),
            Some("forward")
        );
        assert_eq!(
            get_argument_node("Text({start: :1, dir: forward})").find_string_key("notexists"),
            None
        );

        // Dict: FindIntKey.
        assert_eq!(
            get_argument_node("Text({loc: 3, len: 2})").find_int_key("loc"),
            Some(3)
        );
        assert_eq!(
            get_argument_node("Text({loc: 3, len: 2})").find_int_key("len"),
            Some(2)
        );
        assert_eq!(
            get_argument_node("Text({loc: 3, len: 2})").find_int_key("notexists"),
            None
        );

        // FindKey.
        assert_eq!(
            get_argument_node("Text({anchor: {:1, 0, up}})")
                .find_key("anchor")
                .map(AXPropertyNode::to_flat_string)
                .as_deref(),
            Some("anchor: {}(:1, 0, up)")
        );
        assert!(get_argument_node("Text({anchor: {:1, 0, up}})")
            .find_key("focus")
            .is_none());
        assert_eq!(
            get_argument_node(
                "AXStringForTextMarkerRange({anchor: {:2, 1, down}, focus: {:2, 2, down}})"
            )
            .find_key("anchor")
            .map(AXPropertyNode::to_flat_string)
            .as_deref(),
            Some("anchor: {}(:2, 1, down)")
        );
    }

    #[test]
    fn call_chains() {
        parse_and_check_tree("textbox.name", "textbox.\nname");

        parse_and_check_tree("textbox.parent.name", "textbox.\nparent.\nname");

        parse_and_check_tree(
            "table.rowAt(row.childIndex)",
            "table.\nrowAt(\n  row.\n  childIndex\n)",
        );

        parse_and_check_tree(":1.AXDOMClassList", ":1.\nAXDOMClassList");

        parse_and_check_tree(
            ":1.AXIndexForTextMarker(:1.AXTextMarkerForIndex(0))",
            ":1.\nAXIndexForTextMarker(\n  :1.\n  AXTextMarkerForIndex(\n    0\n  )\n)",
        );

        parse_and_check_tree(
            "table.cellAt(cell.rowIndex, cell.columnIndex)",
            "table.\ncellAt(\n  cell.\n  rowIndex,\n  cell.\n  columnIndex\n)",
        );

        parse_and_check_tree(
            "table.cellAt(table.rowIndexFor(cell), table.columnIndexFor(cell))",
            "table.\ncellAt(\n  table.\n  rowIndexFor(\n    cell\n  ),\n  table.\n  columnIndexFor(\n    cell\n  )\n)",
        );
    }

    #[test]
    fn call_chains_array() {
        parse_and_check_tree("children[3]", "children.\n[](\n  3\n)");

        parse_and_check_tree(
            "textbox.AXChildren[0]",
            "textbox.\nAXChildren.\n[](\n  0\n)",
        );

        parse_and_check_tree(
            "textbox.AXChildrenFor(textbox_child)[0]",
            "textbox.\nAXChildrenFor(\n  textbox_child\n).\n[](\n  0\n)",
        );

        parse_and_check_tree(
            "get(AXChildren[0])",
            "get(\n  AXChildren.\n  [](\n    0\n  )\n)",
        );

        parse_and_check_tree(
            "textbox.AXChildren[0].AXRole",
            "textbox.\nAXChildren.\n[](\n  0\n).\nAXRole",
        );

        parse_and_check_tree(
            "textarea.AXTextMarkerRangeForUIElement(textarea.AXChildren[0])",
            "textarea.\nAXTextMarkerRangeForUIElement(\n  textarea.\n  AXChildren.\n  [](\n    0\n  )\n)",
        );
    }

    #[test]
    fn variables() {
        // Statement.
        parse_and_check_tree(
            "textmarker_range:= textarea.AXTextMarkerRangeForUIElement(textarea)",
            "textmarker_range:textarea.\nAXTextMarkerRangeForUIElement(\n  textarea\n)",
        );

        // Integer array.
        parse_and_check_tree("var:= [3, 4]", "var:[](\n  3,\n  4\n)");

        // Range dictionary.
        parse_and_check_tree("var:= {loc: 3, len: 2}", "var:{}(\n  loc:3,\n  len:2\n)");

        // TextMarker dictionary.
        parse_and_check_tree("var:= {:2, 2, down}", "var:{}(\n  :2,\n  2,\n  down\n)");

        // TextMarker array.
        parse_and_check_tree(
            "var:= [{:2, 2, down}, {:1, 1, up}]",
            "var:[](\n  {}(\n    :2,\n    2,\n    down\n  ),\n  {}(\n    :1,\n    1,\n    up\n  )\n)",
        );

        // TextMarkerRange dictionary.
        parse_and_check_tree(
            "var:= {anchor: {:2, 1, down}, focus: {:2, 2, down} }",
            "var:{}(\n  anchor:{}(\n    :2,\n    1,\n    down\n  ),\n  focus:{}(\n    :2,\n    2,\n    down\n  )\n)",
        );
    }

    #[test]
    fn r_value() {
        parse_and_check_tree(
            "textarea.AXSelectedTextMarkerRange = {loc: 3, len: 2}",
            "textarea.\nAXSelectedTextMarkerRange=\n{}(\n  loc:3,\n  len:2\n)",
        );
    }
}
