// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/xml_parser.h` and `.cc`.
//!
//! libxml is not ported and no crate has it. Its reader is the [`XmlReader`]
//! trait, which the caller supplies. The state machine that turns the reader's
//! events into the value that `XmlParser` returns is ported here.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::{
    XmlParser as XmlParserMojom, XmlParser_WhitespaceBehavior, XmlParser_kAttributesKey,
    XmlParser_kCDataNodeType, XmlParser_kChildrenKey, XmlParser_kElementType,
    XmlParser_kNamespacesKey, XmlParser_kTagKey, XmlParser_kTextKey, XmlParser_kTextNodeType,
    XmlParser_kTypeKey,
};

/// The libxml reader calls that [`XmlParser`] makes (`third_party/libxml/chromium/
/// xml_reader.h`). The caller supplies an implementation.
///
/// libxml's error handler is not a global here: the reader keeps the messages
/// that libxml reports, and [`XmlReader::errors`] returns them. Those messages
/// are the `libxml_error` text in the parser's error answers.
pub trait XmlReader {
    /// `XmlReader::Load`: starts reading `xml`. Returns false if it cannot be
    /// loaded.
    fn load(&mut self, xml: &str) -> bool;

    /// `XmlReader::Read`: moves to the next node. Returns false at the end of
    /// the document or on an error.
    fn read(&mut self) -> bool;

    /// `XmlReader::IsClosingElement`.
    fn is_closing_element(&self) -> bool;

    /// `XmlReader::IsElement`.
    fn is_element(&self) -> bool;

    /// `XmlReader::IsEmptyElement`: an element with no close tag, such as
    /// `<a/>`.
    fn is_empty_element(&self) -> bool;

    /// `XmlReader::NodeFullName`: the element name with its prefix, if any.
    fn node_full_name(&self) -> String;

    /// `XmlReader::GetTextIfTextElement`: the text of the current node, or `None`
    /// if it is not a text node. The bytes come from libxml and are not checked.
    fn get_text_if_text_element(&self) -> Option<Vec<u8>>;

    /// `XmlReader::GetTextIfCDataElement`: as above, for CDATA nodes.
    fn get_text_if_cdata_element(&self) -> Option<Vec<u8>>;

    /// `XmlReader::GetTextIfSignificantWhitespaceElement`: the whitespace of the
    /// current node, or `None` if it is not significant whitespace. Whitespace
    /// is made of XML space characters, so it is always UTF-8.
    fn get_text_if_significant_whitespace_element(&self) -> Option<String>;

    /// `XmlReader::GetAllDeclaredNamespaces`: prefix to URI for the namespaces
    /// declared on the current element. `None` on failure.
    fn get_all_declared_namespaces(&self) -> Option<BTreeMap<String, String>>;

    /// `XmlReader::GetAllNodeAttributes`: name to value for the attributes of
    /// the current element. `None` on failure.
    fn get_all_node_attributes(&self) -> Option<BTreeMap<String, String>>;

    /// The error messages that libxml reported so far, in order.
    fn errors(&self) -> &str;
}

/// `XmlParser`: parses XML text into a value that the `safe_xml_parser` accessors
/// read. Each parse uses a new reader from `new_reader`.
pub struct XmlParser {
    new_reader: Box<dyn Fn() -> Box<dyn XmlReader>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextNodeType {
    Text,
    CData,
}

impl XmlParser {
    /// `XmlParser::XmlParser()`. `new_reader` creates the libxml reader for each
    /// parse.
    pub fn new(new_reader: Box<dyn Fn() -> Box<dyn XmlReader>>) -> Self {
        Self { new_reader }
    }
}

/// `ReportError`: calls back with an error. libxml's messages are appended after
/// `generic_error`, and the trailing spaces, newlines and `^` that libxml uses
/// to point at an error are trimmed.
fn report_error(
    callback: Box<dyn FnOnce(Option<Value>, Option<String>)>,
    generic_error: &str,
    libxml_error: &str,
) {
    let error = if libxml_error.is_empty() {
        generic_error.to_string()
    } else {
        let joined = format!("{generic_error}: {libxml_error}");
        joined
            .trim_matches(|c| c == ' ' || c == '\n' || c == '^')
            .to_string()
    };
    callback(None, Some(error));
}

/// `CaptureXmlErrors`: the libxml error callback. It appends one message to
/// `error`. The C++ formats the message from libxml's printf arguments with
/// `StringAppendV`. Here the message is already formatted by the reader, so
/// the variadic part is not needed.
pub fn capture_xml_errors(error: &mut String, message: &str) {
    error.push_str(message);
}

/// `GetTextFromNode`: the text of the current node, and its kind. `None` if it is
/// neither a text nor a CDATA node. Text is tried first, as in C++.
fn get_text_from_node(reader: &dyn XmlReader) -> Option<(Vec<u8>, TextNodeType)> {
    if let Some(text) = reader.get_text_if_text_element() {
        return Some((text, TextNodeType::Text));
    }
    reader
        .get_text_if_cdata_element()
        .map(|text| (text, TextNodeType::CData))
}

/// `CreateTextNode`: a text or CDATA node.
fn create_text_node(text: String, node_type: TextNodeType) -> Dict {
    let mut element = Dict::new();
    let type_text = match node_type {
        TextNodeType::Text => XmlParser_kTextNodeType,
        TextNodeType::CData => XmlParser_kCDataNodeType,
    };
    element.insert(XmlParser_kTypeKey.to_string(), Value::from(type_text));
    element.insert(XmlParser_kTextKey.to_string(), Value::String(text));
    element
}

/// `CreateNewElement`: an element node with the tag name `name`.
fn create_new_element(name: &str) -> Dict {
    let mut element = Dict::new();
    element.insert(
        XmlParser_kTypeKey.to_string(),
        Value::from(XmlParser_kElementType),
    );
    element.insert(XmlParser_kTagKey.to_string(), Value::from(name));
    element
}

/// `AddChildToElement`: appends `child` to the children of `element`, creating
/// the children list if needed.
fn add_child_to_element(element: &mut Dict, child: Dict) {
    let entry = element
        .entry(XmlParser_kChildrenKey.to_string())
        .or_insert_with(|| Value::List(Vec::new()));
    if !matches!(entry, Value::List(_)) {
        *entry = Value::List(Vec::new());
    }
    if let Value::List(children) = entry {
        children.push(Value::Dict(child));
    }
}

/// Adds a finished node. Under an open element it is appended to that element's
/// children. Otherwise it becomes the root, as the first node in C++.
///
/// The C++ keeps pointers into the tree for the open elements. Here an open
/// element is held by value on `element_stack`, and it is attached to its parent
/// when it closes. The children come out in the same order, because a parent
/// gets no new child while one of its children is open.
fn attach(node: Dict, element_stack: &mut [Dict], root: &mut Option<Dict>) {
    match element_stack.last_mut() {
        Some(parent) => add_child_to_element(parent, node),
        None => *root = Some(node),
    }
}

/// `PopulateNamespaces`: adds the namespaces declared on the current element.
fn populate_namespaces(node_value: &mut Dict, reader: &dyn XmlReader) {
    let Some(namespaces) = reader.get_all_declared_namespaces() else {
        return;
    };
    if namespaces.is_empty() {
        return;
    }

    let namespace_dict: Dict = namespaces
        .into_iter()
        .map(|(prefix, uri)| (prefix, Value::String(uri)))
        .collect();
    node_value.insert(
        XmlParser_kNamespacesKey.to_string(),
        Value::Dict(namespace_dict),
    );
}

/// `PopulateAttributes`: adds the attributes of the current element.
fn populate_attributes(node_value: &mut Dict, reader: &dyn XmlReader) {
    let Some(attributes) = reader.get_all_node_attributes() else {
        return;
    };
    if attributes.is_empty() {
        return;
    }

    let attribute_dict: Dict = attributes
        .into_iter()
        .map(|(name, value)| (name, Value::String(value)))
        .collect();
    node_value.insert(
        XmlParser_kAttributesKey.to_string(),
        Value::Dict(attribute_dict),
    );
}

impl XmlParserMojom for XmlParser {
    /// `XmlParser::Parse`. Calls `callback` once, with the root element or with
    /// an error message.
    fn parse(
        &self,
        xml: String,
        whitespace_behavior: XmlParser_WhitespaceBehavior,
        callback: Box<dyn FnOnce(Option<Value>, Option<String>)>,
    ) {
        let mut reader = (self.new_reader)();
        if !reader.load(&xml) {
            report_error(callback, "Invalid XML: failed to load", reader.errors());
            return;
        }

        // The root, and the open elements from the outermost one inwards.
        let mut root: Option<Dict> = None;
        let mut element_stack: Vec<Dict> = Vec::new();
        while reader.read() {
            if reader.is_closing_element() {
                let Some(finished) = element_stack.pop() else {
                    report_error(
                        callback,
                        "Invalid XML: unbalanced elements",
                        reader.errors(),
                    );
                    return;
                };
                attach(finished, &mut element_stack, &mut root);
                continue;
            }

            if let Some((text_bytes, text_node_type)) = get_text_from_node(reader.as_ref()) {
                let text = String::from_utf8(text_bytes)
                    .ok()
                    .filter(|text| chromium_base::strings::is_string_utf8(text));
                let Some(text) = text else {
                    report_error(callback, "Invalid XML: invalid UTF8 text.", reader.errors());
                    return;
                };
                attach(
                    create_text_node(text, text_node_type),
                    &mut element_stack,
                    &mut root,
                );
            } else if reader.is_element() {
                let mut new_element = create_new_element(&reader.node_full_name());
                populate_namespaces(&mut new_element, reader.as_ref());
                populate_attributes(&mut new_element, reader.as_ref());
                // A self-closing (empty) element has no close tag and no children,
                // so it is not kept open.
                if reader.is_empty_element() {
                    attach(new_element, &mut element_stack, &mut root);
                } else {
                    element_stack.push(new_element);
                }
            } else if whitespace_behavior == XmlParser_WhitespaceBehavior::kPreserveSignificant {
                if let Some(text) = reader.get_text_if_significant_whitespace_element() {
                    attach(
                        create_text_node(text, TextNodeType::Text),
                        &mut element_stack,
                        &mut root,
                    );
                }
            }
            // Other node types (comments, processing instructions, DTDs) are
            // ignored.
        }

        if !element_stack.is_empty() {
            report_error(
                callback,
                "Invalid XML: unbalanced elements",
                reader.errors(),
            );
            return;
        }
        match root {
            Some(root) if !root.is_empty() => {
                callback(Some(Value::Dict(root)), None);
            }
            _ => report_error(callback, "Invalid XML: bad content", reader.errors()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_xml_errors_appends_messages() {
        let mut error = String::from("first: ");
        capture_xml_errors(&mut error, "second");
        capture_xml_errors(&mut error, " third\n");
        assert_eq!(error, "first: second third\n");
    }
}
