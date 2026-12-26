// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/public/cpp/xml_dom.h` and `.cc`.
//!
//! A node has a parent pointer in C++. Here the tree is made of `Rc<Node>`, and
//! the parent is a `Weak<Node>`, so no unsafe code is needed. Children and
//! attributes sit in `RefCell`s, because the tree is built after its nodes
//! exist.

use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::{
    XmlParser_kAttributesKey, XmlParser_kCDataNodeType, XmlParser_kChildrenKey,
    XmlParser_kElementType, XmlParser_kNamespacesKey, XmlParser_kTagKey, XmlParser_kTextKey,
    XmlParser_kTextNodeType, XmlParser_kTypeKey,
};

/// `data_decoder::xml::Name`: a qualified name, as defined in
/// <https://www.w3.org/TR/xml-names/>. Used for element and attribute names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'a> {
    pub local_name: &'a str,
    pub prefix: &'a str,
}

/// `data_decoder::xml::OwnedName`: a `Name` that owns its fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct OwnedName {
    pub local_name: String,
    pub prefix: String,
}

impl PartialEq<Name<'_>> for OwnedName {
    fn eq(&self, other: &Name<'_>) -> bool {
        self.local_name == other.local_name && self.prefix == other.prefix
    }
}

/// `Node::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeType {
    Element,
    Text,
    Cdata,
}

enum Kind {
    Element(OwnedName),
    Text(String),
    Cdata(String),
}

/// `data_decoder::xml::Node`. Only element, text and CDATA nodes exist.
///
/// Namespaces and attributes are not nodes: they are data on element nodes.
pub struct Node {
    kind: Kind,
    attributes: RefCell<HashMap<OwnedName, String>>,
    namespaces: RefCell<HashMap<String, String>>,
    children: RefCell<Vec<Rc<Node>>>,
    parent: RefCell<Weak<Node>>,
}

/// `data_decoder::xml::Document`: a parsed tree with a root node.
pub struct Document {
    root: Rc<Node>,
}

/// `DepthFirstSearch`: the first node, in depth-first order, for which `f`
/// returns true.
fn depth_first_search<F: Fn(&Node) -> bool>(node: &Rc<Node>, f: &F) -> Option<Rc<Node>> {
    if f(node) {
        return Some(Rc::clone(node));
    }
    let children = node.children.borrow();
    for child in children.iter() {
        if let Some(result) = depth_first_search(child, f) {
            return Some(result);
        }
    }
    None
}

/// The Rust XML decoder that `xml_dom_parser.cc` calls through cxx:
/// `ffi::decode_xml_bytes` and `ffi::decode_xml_str`. That decoder is not in
/// the source tree or in any crate, so the caller supplies it. It builds its
/// nodes with the `dom_builder` module.
pub trait XmlDecoder {
    /// `ffi::decode_xml_bytes`: the root node of `bytes`, or the error message.
    fn decode_xml_bytes(&self, bytes: &[u8]) -> Result<Rc<Node>, String>;

    /// `ffi::decode_xml_str`: the root node of `text`, or the error message.
    fn decode_xml_str(&self, text: &str) -> Result<Rc<Node>, String>;
}

impl Document {
    /// `Document::Document(std::unique_ptr<Node> root)`. The root is never null
    /// in Rust, so the C++ `CHECK(root_)` has nothing to check.
    pub fn new(root: Rc<Node>) -> Self {
        Self { root }
    }

    /// `Document::FromBytes`. `decoder` is the XML decoder that the C++ calls
    /// through the FFI. The error message is the decoder's.
    pub fn from_bytes(decoder: &dyn XmlDecoder, bytes: &[u8]) -> Result<Document, String> {
        decoder.decode_xml_bytes(bytes).map(Document::new)
    }

    /// `Document::FromUtf8`. The C++ takes a `std::string_view` that must be
    /// UTF-8. Here the argument is a `&str`, so that is true by construction.
    pub fn from_utf8(decoder: &dyn XmlDecoder, text: &str) -> Result<Document, String> {
        decoder.decode_xml_str(text).map(Document::new)
    }

    /// `Document::GetRoot`.
    pub fn get_root(&self) -> &Node {
        &self.root
    }

    /// `Document::FindFirstElementByTagName`. Depth-first search for the first
    /// element with a matching `name`.
    pub fn find_first_element_by_tag_name(&self, name: Name<'_>) -> Option<Rc<Node>> {
        depth_first_search(&self.root, &|node: &Node| {
            node.get_name().is_some_and(|node_name| *node_name == name)
        })
    }

    /// `Document::ToValueForTesting`: the tree as a value, in the format of
    /// `safe_xml_parser.h`.
    pub fn to_value_for_testing(&self) -> Value {
        self.root.to_value_for_testing()
    }
}

impl Node {
    fn new(kind: Kind) -> Rc<Self> {
        Rc::new(Self {
            kind,
            attributes: RefCell::new(HashMap::new()),
            namespaces: RefCell::new(HashMap::new()),
            children: RefCell::new(Vec::new()),
            parent: RefCell::new(Weak::new()),
        })
    }

    /// `Node::GetType`.
    pub fn get_type(&self) -> NodeType {
        match self.kind {
            Kind::Element(_) => NodeType::Element,
            Kind::Text(_) => NodeType::Text,
            Kind::Cdata(_) => NodeType::Cdata,
        }
    }

    /// `Node::parent`. `None` for a root or a node that is not yet added.
    pub fn parent(&self) -> Option<Rc<Node>> {
        self.parent.borrow().upgrade()
    }

    /// `Node::GetName`. `None` on non-element nodes.
    pub fn get_name(&self) -> Option<&OwnedName> {
        match &self.kind {
            Kind::Element(name) => Some(name),
            _ => None,
        }
    }

    /// `Node::GetLocalName`. `None` on non-element nodes.
    pub fn get_local_name(&self) -> Option<&str> {
        self.get_name().map(|name| name.local_name.as_str())
    }

    /// `Node::GetNamespacePrefix`. `None` on non-element nodes.
    pub fn get_namespace_prefix(&self) -> Option<&str> {
        self.get_name().map(|name| name.prefix.as_str())
    }

    /// `Node::GetAttributes`. `None` on non-element nodes.
    pub fn get_attributes(&self) -> Option<Ref<'_, HashMap<OwnedName, String>>> {
        match self.kind {
            Kind::Element(_) => Some(self.attributes.borrow()),
            _ => None,
        }
    }

    /// `Node::GetAttribute`: the value of the attribute `name`, or `None`.
    pub fn get_attribute(&self, name: Name<'_>) -> Option<Ref<'_, String>> {
        self.get_attributes()?;
        Ref::filter_map(self.attributes.borrow(), |attributes| {
            attributes
                .iter()
                .find(|(key, _)| **key == name)
                .map(|(_, value)| value)
        })
        .ok()
    }

    /// `Node::GetNamespaces`. `None` on non-element nodes.
    pub fn get_namespaces(&self) -> Option<Ref<'_, HashMap<String, String>>> {
        match self.kind {
            Kind::Element(_) => Some(self.namespaces.borrow()),
            _ => None,
        }
    }

    /// `Node::GetChildren`. `None` on non-element nodes.
    pub fn get_children(&self) -> Option<Ref<'_, Vec<Rc<Node>>>> {
        match self.kind {
            Kind::Element(_) => Some(self.children.borrow()),
            _ => None,
        }
    }

    /// `Node::GetChildrenByTagName`: the children whose name matches `name`.
    pub fn get_children_by_tag_name(&self, name: Name<'_>) -> Vec<Rc<Node>> {
        let Some(children) = self.get_children() else {
            return Vec::new();
        };
        children
            .iter()
            .filter(|child| {
                child
                    .get_name()
                    .is_some_and(|child_name| *child_name == name)
            })
            .cloned()
            .collect()
    }

    /// `Node::FindFirstChildByTagName`.
    pub fn find_first_child_by_tag_name(&self, name: Name<'_>) -> Option<Rc<Node>> {
        let children = self.get_children()?;
        children
            .iter()
            .find(|child| {
                child
                    .get_name()
                    .is_some_and(|child_name| *child_name == name)
            })
            .cloned()
    }

    /// `Node::GetTextContent`. Only text and CDATA nodes have text. On element
    /// nodes the C++ `NOTREACHED()` is a debug assertion here, and the result
    /// is an empty string.
    pub fn get_text_content(&self) -> &str {
        match &self.kind {
            Kind::Text(text) | Kind::Cdata(text) => text,
            Kind::Element(_) => {
                debug_assert!(false, "GetTextContent() cannot be called on element nodes");
                ""
            }
        }
    }

    /// `Node::ToValueForTesting`: the node as a value, in the format of
    /// `safe_xml_parser.h`.
    pub fn to_value_for_testing(&self) -> Value {
        let mut dict = Dict::new();
        match &self.kind {
            Kind::Element(name) => {
                dict.insert(
                    XmlParser_kTypeKey.to_string(),
                    Value::from(XmlParser_kElementType),
                );
                let tag = if name.prefix.is_empty() {
                    name.local_name.clone()
                } else {
                    format!("{}:{}", name.prefix, name.local_name)
                };
                dict.insert(XmlParser_kTagKey.to_string(), Value::from(tag));

                let attributes = self.attributes.borrow();
                if !attributes.is_empty() {
                    let mut attr_dict = Dict::new();
                    for (attr_name, value) in attributes.iter() {
                        let key = if attr_name.prefix.is_empty() {
                            attr_name.local_name.clone()
                        } else {
                            format!("{}:{}", attr_name.prefix, attr_name.local_name)
                        };
                        attr_dict.insert(key, Value::from(value.as_str()));
                    }
                    dict.insert(XmlParser_kAttributesKey.to_string(), Value::Dict(attr_dict));
                }

                let namespaces = self.namespaces.borrow();
                if !namespaces.is_empty() {
                    let mut ns_dict = Dict::new();
                    for (ns_prefix, uri) in namespaces.iter() {
                        ns_dict.insert(ns_prefix.clone(), Value::from(uri.as_str()));
                    }
                    dict.insert(XmlParser_kNamespacesKey.to_string(), Value::Dict(ns_dict));
                }

                let children = self.children.borrow();
                if !children.is_empty() {
                    let children_list: List = children
                        .iter()
                        .map(|child| child.to_value_for_testing())
                        .collect();
                    dict.insert(
                        XmlParser_kChildrenKey.to_string(),
                        Value::List(children_list),
                    );
                }
            }
            Kind::Text(text) => {
                dict.insert(
                    XmlParser_kTypeKey.to_string(),
                    Value::from(XmlParser_kTextNodeType),
                );
                dict.insert(XmlParser_kTextKey.to_string(), Value::from(text.as_str()));
            }
            Kind::Cdata(text) => {
                dict.insert(
                    XmlParser_kTypeKey.to_string(),
                    Value::from(XmlParser_kCDataNodeType),
                );
                dict.insert(XmlParser_kTextKey.to_string(), Value::from(text.as_str()));
            }
        }
        Value::Dict(dict)
    }

    /// `Node::CreateElement`. The C++ pass key only limits who may call this;
    /// the `dom_builder` module is the caller here.
    pub fn create_element(local_name: String, prefix: String) -> Rc<Node> {
        Self::new(Kind::Element(OwnedName { local_name, prefix }))
    }

    /// `Node::CreateTextNode`.
    pub fn create_text_node(text: String) -> Rc<Node> {
        Self::new(Kind::Text(text))
    }

    /// `Node::CreateCdataNode`.
    pub fn create_cdata_node(text: String) -> Rc<Node> {
        Self::new(Kind::Cdata(text))
    }

    /// `Node::SetAttribute`. C++ `std::get<Element>` throws on other nodes;
    /// here that is a debug assertion, and the call does nothing.
    pub fn set_attribute(&self, local_name: String, prefix: String, value: String) {
        if !matches!(self.kind, Kind::Element(_)) {
            debug_assert!(false, "SetAttribute() on a non-element node");
            return;
        }
        self.attributes
            .borrow_mut()
            .insert(OwnedName { local_name, prefix }, value);
    }

    /// `Node::SetNamespace`. As `set_attribute`, non-element nodes are ignored.
    pub fn set_namespace(&self, prefix: String, uri: String) {
        if !matches!(self.kind, Kind::Element(_)) {
            debug_assert!(false, "SetNamespace() on a non-element node");
            return;
        }
        self.namespaces.borrow_mut().insert(prefix, uri);
    }

    /// `Node::AddChild`. Sets the parent of `child` to `parent`. As with the C++
    /// `AddChild`, `child` must not have a parent yet.
    pub fn add_child(parent: &Rc<Node>, child: Rc<Node>) {
        if !matches!(parent.kind, Kind::Element(_)) {
            debug_assert!(false, "AddChild() on a non-element node");
            return;
        }
        debug_assert!(child.parent().is_none());
        *child.parent.borrow_mut() = Rc::downgrade(parent);
        parent.children.borrow_mut().push(child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder that returns a fixed root for input "ok" and an error otherwise.
    struct FixedDecoder;

    impl XmlDecoder for FixedDecoder {
        fn decode_xml_bytes(&self, bytes: &[u8]) -> Result<Rc<Node>, String> {
            if bytes == b"ok" {
                Ok(Node::create_element("root".to_string(), String::new()))
            } else {
                Err("bad bytes".to_string())
            }
        }

        fn decode_xml_str(&self, text: &str) -> Result<Rc<Node>, String> {
            if text == "ok" {
                Ok(Node::create_element("root".to_string(), String::new()))
            } else {
                Err("bad text".to_string())
            }
        }
    }

    #[test]
    fn from_bytes_wraps_root() {
        let doc = Document::from_bytes(&FixedDecoder, b"ok").expect("decodes");
        assert_eq!(doc.get_root().get_local_name(), Some("root"));
    }

    #[test]
    fn from_bytes_returns_decoder_error() {
        let err = Document::from_bytes(&FixedDecoder, b"no").err();
        assert_eq!(err.as_deref(), Some("bad bytes"));
    }

    #[test]
    fn from_utf8_wraps_root_and_returns_error() {
        let doc = Document::from_utf8(&FixedDecoder, "ok").expect("decodes");
        assert_eq!(doc.get_root().get_type(), NodeType::Element);
        let err = Document::from_utf8(&FixedDecoder, "no").err();
        assert_eq!(err.as_deref(), Some("bad text"));
    }
}
