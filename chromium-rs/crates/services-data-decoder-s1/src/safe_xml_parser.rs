// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/public/cpp/safe_xml_parser.h` and `.cc`: accessors
//! for the value that `XmlParser` returns. The values are the ones that
//! `xml_parser` builds, so these functions only read them.

use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::{
    XmlParser_kAttributesKey, XmlParser_kCDataNodeType, XmlParser_kChildrenKey,
    XmlParser_kNamespacesKey, XmlParser_kTagKey, XmlParser_kTextKey, XmlParser_kTextNodeType,
    XmlParser_kTypeKey,
};

/// `dict[key]` as a string, or `None` if the key is missing or not a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key)?.as_str()
}

/// Returns all the children of `element`.
pub fn get_xml_element_children(element: &Value) -> Option<&List> {
    element.as_dict()?.get(XmlParser_kChildrenKey)?.as_list()
}

/// Returns the qualified name `name_space:name`, or simply `name` if
/// `name_space` is empty.
pub fn get_xml_qualified_name(name_space: &str, name: &str) -> String {
    if name_space.is_empty() {
        name.to_string()
    } else {
        format!("{name_space}:{name}")
    }
}

/// Returns true if `element` is an XML element with a tag name `name`.
pub fn is_xml_element_named(element: &Value, name: &str) -> bool {
    let Some(dict) = element.as_dict() else {
        return false;
    };
    find_string(dict, XmlParser_kTagKey) == Some(name)
}

/// Returns true if `element` is an XML element with the type `type_`.
pub fn is_xml_element_of_type(element: &Value, type_: &str) -> bool {
    let Some(dict) = element.as_dict() else {
        return false;
    };
    find_string(dict, XmlParser_kTypeKey) == Some(type_)
}

/// Sets `tag_name` to the tag name of `element` and returns true. Returns false,
/// and leaves `tag_name` alone, if `element` has no tag.
pub fn get_xml_element_tag_name(element: &Value, tag_name: &mut String) -> bool {
    let Some(dict) = element.as_dict() else {
        return false;
    };
    let Some(tag_text) = find_string(dict, XmlParser_kTagKey) else {
        return false;
    };
    tag_name.clear();
    tag_name.push_str(tag_text);
    true
}

/// Sets `text` to the text of `element` and returns true. Returns false if
/// `element` has no text or CDATA child.
pub fn get_xml_element_text(element: &Value, text: &mut String) -> bool {
    let Some(children) = get_xml_element_children(element) else {
        return false;
    };

    let Some(text_node) = children.iter().find(|value| {
        is_xml_element_of_type(value, XmlParser_kTextNodeType)
            || is_xml_element_of_type(value, XmlParser_kCDataNodeType)
    }) else {
        return false;
    };
    let Some(node_dict) = text_node.as_dict() else {
        return false;
    };

    text.clear();
    if let Some(text_value) = find_string(node_dict, XmlParser_kTextKey) {
        text.push_str(text_value);
    }
    true
}

/// If a namespace with the URI `namespace_uri` is defined in `element`, sets
/// `prefix` to its prefix and returns true. The default namespace has the empty
/// prefix. Returns false if no such namespace is defined.
///
/// `prefix` is cleared only when `element` is a dictionary, as in C++.
pub fn get_xml_element_namespace_prefix(
    element: &Value,
    namespace_uri: &str,
    prefix: &mut String,
) -> bool {
    let Some(dict) = element.as_dict() else {
        return false;
    };

    prefix.clear();
    let Some(namespaces) = dict.get(XmlParser_kNamespacesKey).and_then(Value::as_dict) else {
        return false;
    };

    // The namespaces dictionary is prefix -> URI, so this is a reverse lookup.
    // A non-string URI is never a match. C++ would CHECK-fail on it, but this
    // crate builds those values itself, with strings only.
    for (item_prefix, item_uri) in namespaces {
        if item_uri.as_str() == Some(namespace_uri) {
            prefix.clear();
            prefix.push_str(item_prefix);
            return true;
        }
    }
    false
}

/// Returns the number of children of `element` named `name`.
pub fn get_xml_element_children_count(element: &Value, name: &str) -> i32 {
    let Some(children) = get_xml_element_children(element) else {
        return 0;
    };
    let mut child_count = 0;
    for value in children {
        let mut tag_name = String::new();
        let success = get_xml_element_tag_name(value, &mut tag_name);
        if success && tag_name == name {
            child_count += 1;
        }
    }
    child_count
}

/// Returns the first child of `element` with the type `type_`, or `None` if
/// there are no children with that type.
pub fn get_xml_element_child_with_type<'a>(element: &'a Value, type_: &str) -> Option<&'a Value> {
    get_xml_element_children(element)?
        .iter()
        .find(|value| is_xml_element_of_type(value, type_))
}

/// Returns the first child of `element` with the tag `tag`, or `None` if there
/// are no children with that tag.
pub fn get_xml_element_child_with_tag<'a>(element: &'a Value, tag: &str) -> Option<&'a Value> {
    get_xml_element_children(element)?
        .iter()
        .find(|value| is_xml_element_named(value, tag))
}

/// Adds all the children of `element` with the tag `tag` to `children_out`.
/// Returns true if such elements were found, false otherwise.
pub fn get_all_xml_element_children_with_tag<'a>(
    element: &'a Value,
    tag: &str,
    children_out: &mut Vec<&'a Value>,
) -> bool {
    let Some(children) = get_xml_element_children(element) else {
        return false;
    };
    let mut found = false;
    for child in children {
        if is_xml_element_named(child, tag) {
            found = true;
            children_out.push(child);
        }
    }
    found
}

/// Returns the value of the element path `path` starting at `element`, or `None`
/// if any element in `path` is missing. If more than one element matches a part
/// of the path, the first one is used and `unique_path` is set to false.
/// Otherwise it is set to true. It may be `None` if not needed.
pub fn find_xml_element_path<'a>(
    element: &'a Value,
    path: &[&str],
    mut unique_path: Option<&mut bool>,
) -> Option<&'a Value> {
    if let Some(flag) = unique_path.as_deref_mut() {
        *flag = true;
    }

    let mut cur: Option<&'a Value> = None;
    for &component in path {
        let Some(current) = cur else {
            // The first element has to match the current node.
            if !is_xml_element_named(element, component) {
                return None;
            }
            cur = Some(element);
            continue;
        };

        let new_cur = get_xml_element_child_with_tag(current, component)?;

        if let Some(flag) = unique_path.as_deref_mut() {
            if *flag && get_xml_element_children_count(current, component) > 1 {
                *flag = false;
            }
        }

        cur = Some(new_cur);
    }
    cur
}

/// Returns the value of the attribute `element_name` of `element`, or an empty
/// string if there is no such attribute.
pub fn get_xml_element_attribute(element: &Value, element_name: &str) -> String {
    let Some(dict) = element.as_dict() else {
        return String::new();
    };
    let Some(attributes) = dict.get(XmlParser_kAttributesKey).and_then(Value::as_dict) else {
        return String::new();
    };
    find_string(attributes, element_name)
        .unwrap_or_default()
        .to_string()
}
