// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/xml/dom_builder.h` and `.cc`: the functions that the
//! Rust XML decoder calls to build a `xml_dom` tree.
//!
//! The C++ versions pass `std::unique_ptr<Node>` across the cxx bridge. Here the
//! nodes are `Rc<Node>`, as in `xml_dom`.

use std::rc::Rc;

use crate::xml_dom::Node;

/// `DomBuilder`: holds the `base::PassKey` that lets this file call the
/// `Node` FFI helpers. The pass key only limits who may call them, so Rust
/// does not need it.
pub struct DomBuilder;

/// `create_element`.
pub fn create_element(local_name: &str, prefix: &str) -> Rc<Node> {
    Node::create_element(local_name.to_string(), prefix.to_string())
}

/// `create_text_node`.
pub fn create_text_node(text_content: &str) -> Rc<Node> {
    Node::create_text_node(text_content.to_string())
}

/// `create_cdata_node`.
pub fn create_cdata_node(text_content: &str) -> Rc<Node> {
    Node::create_cdata_node(text_content.to_string())
}

/// `set_attribute`.
pub fn set_attribute(element: &Node, local_name: &str, prefix: &str, value: &str) {
    element.set_attribute(
        local_name.to_string(),
        prefix.to_string(),
        value.to_string(),
    );
}

/// `set_namespace`.
pub fn set_namespace(element: &Node, prefix: &str, uri: &str) {
    element.set_namespace(prefix.to_string(), uri.to_string());
}

/// `add_child`.
pub fn add_child(parent: &Rc<Node>, child: Rc<Node>) {
    Node::add_child(parent, child);
}
