// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/actor/core/tool_declaration.{h,cc}`.
//!
//! `optimization_guide::proto::ToolDeclaration` is in no crate. The wire
//! message is the [`ToolDeclarationProto`] of this module, with the fields
//! that `ToProto` sets.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};

/// `actor::ArgumentResolution`: how the server resolves an argument before it
/// sends a tool call to the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentResolution {
    /// Converts a node ID into a `{document_id, dom_node_id}` object.
    DomNode,
}

/// `optimization_guide::proto::ToolDeclaration::ArgumentResolution`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentResolutionProto {
    /// `ARGUMENT_RESOLUTION_DOM_NODE`.
    DomNode,
}

/// The wire message `optimization_guide::proto::ToolDeclaration`, with the
/// fields that [`ToolDeclaration::to_proto`] sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolDeclarationProto {
    /// `name`.
    pub name: String,
    /// `description`.
    pub description: String,
    /// `parameters_json_schema`, present only when it is set.
    pub parameters_json_schema: Option<String>,
    /// `resolved_arguments`: parameter name to resolution.
    pub resolved_arguments: BTreeMap<String, ArgumentResolutionProto>,
}

/// `actor::ToolDeclaration`: metadata and the parameter schema of a tool
/// that the model can call.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolDeclaration {
    /// The model-facing name of the tool, such as "navigate".
    pub name: String,
    /// What the tool does and when to invoke it.
    pub description: String,
    /// The JSON Schema object that describes the input parameters.
    pub parameters_json_schema: Dict,
    /// Maps parameter names to the resolution that the server performs.
    pub resolved_arguments: BTreeMap<String, ArgumentResolution>,
}

impl ToolDeclaration {
    /// The constructor `ToolDeclaration(name, description, schema,
    /// resolved_arguments)`.
    pub fn new(
        name: String,
        description: String,
        parameters_json_schema: Dict,
        resolved_arguments: BTreeMap<String, ArgumentResolution>,
    ) -> Self {
        Self {
            name,
            description,
            parameters_json_schema,
            resolved_arguments,
        }
    }

    /// `ToolDeclaration::ToProto`. Serializes `parameters_json_schema` as
    /// compact JSON when it declares at least one parameter under
    /// `"properties"`, and omits it for a tool without parameters.
    pub fn to_proto(&self) -> ToolDeclarationProto {
        let has_properties = self
            .parameters_json_schema
            .get("properties")
            .and_then(Value::as_dict)
            .is_some_and(|properties| !properties.is_empty());
        ToolDeclarationProto {
            name: self.name.clone(),
            description: self.description.clone(),
            parameters_json_schema: has_properties
                .then(|| Value::Dict(self.parameters_json_schema.clone()).to_json()),
            resolved_arguments: self
                .resolved_arguments
                .iter()
                .map(|(param, resolution)| {
                    let resolution = match resolution {
                        ArgumentResolution::DomNode => ArgumentResolutionProto::DomNode,
                    };
                    (param.clone(), resolution)
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dictionary from key-value pairs, as `base::DictValue().Set(...)`.
    fn dict(entries: Vec<(&str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    #[test]
    fn clone_preserves_fields() {
        let schema = dict(vec![
            ("type", "object".into()),
            (
                "properties",
                dict(vec![(
                    "dom_node_id",
                    dict(vec![("type", "integer".into())]).into(),
                )])
                .into(),
            ),
        ]);
        let decl = ToolDeclaration::new(
            "click".to_string(),
            "Clicks an element.".to_string(),
            schema.clone(),
            BTreeMap::from([("dom_node_id".to_string(), ArgumentResolution::DomNode)]),
        );

        let clone = decl.clone();
        assert_eq!(clone.name, "click");
        assert_eq!(clone.description, "Clicks an element.");
        assert_eq!(clone.parameters_json_schema, schema);
        assert_eq!(clone.resolved_arguments, decl.resolved_arguments);
    }

    #[test]
    fn to_proto_serializes_parameters_json_schema() {
        let decl = ToolDeclaration::new(
            "open_url".to_string(),
            "Opens a URL.".to_string(),
            dict(vec![
                ("type", "object".into()),
                (
                    "properties",
                    dict(vec![(
                        "url",
                        dict(vec![
                            ("type", "string".into()),
                            ("description", "Destination URL.".into()),
                        ])
                        .into(),
                    )])
                    .into(),
                ),
                ("required", vec![Value::from("url")].into()),
                ("additionalProperties", false.into()),
            ]),
            BTreeMap::new(),
        );

        let proto = decl.to_proto();
        assert_eq!(proto.name, "open_url");
        assert_eq!(proto.description, "Opens a URL.");
        assert_eq!(
            proto.parameters_json_schema.as_deref(),
            Some(
                r#"{"additionalProperties":false,"properties":{"url":{"description":"Destination URL.","type":"string"}},"required":["url"],"type":"object"}"#
            )
        );
        assert!(proto.resolved_arguments.is_empty());
    }

    #[test]
    fn to_proto_populates_resolved_arguments() {
        let decl = ToolDeclaration::new(
            "drag_and_release".to_string(),
            "Drags one element onto another.".to_string(),
            dict(vec![
                ("type", "object".into()),
                (
                    "properties",
                    dict(vec![
                        (
                            "from_dom_node_id",
                            dict(vec![("type", "integer".into())]).into(),
                        ),
                        (
                            "to_dom_node_id",
                            dict(vec![("type", "integer".into())]).into(),
                        ),
                    ])
                    .into(),
                ),
            ]),
            BTreeMap::from([
                ("from_dom_node_id".to_string(), ArgumentResolution::DomNode),
                ("to_dom_node_id".to_string(), ArgumentResolution::DomNode),
            ]),
        );

        let proto = decl.to_proto();
        assert_eq!(
            proto.resolved_arguments,
            BTreeMap::from([
                (
                    "from_dom_node_id".to_string(),
                    ArgumentResolutionProto::DomNode
                ),
                (
                    "to_dom_node_id".to_string(),
                    ArgumentResolutionProto::DomNode
                ),
            ])
        );
    }

    #[test]
    fn to_proto_omits_parameters_json_schema_without_properties_dict() {
        let decl = ToolDeclaration::new(
            "go_back".to_string(),
            "Navigates back.".to_string(),
            dict(vec![("type", "object".into())]),
            BTreeMap::new(),
        );

        let proto = decl.to_proto();
        assert_eq!(proto.name, "go_back");
        assert_eq!(proto.description, "Navigates back.");
        assert_eq!(proto.parameters_json_schema, None);
    }

    #[test]
    fn to_proto_omits_parameters_json_schema_for_empty_object_schema() {
        let decl = ToolDeclaration::new(
            "go_back".to_string(),
            "Navigates back.".to_string(),
            dict(vec![
                ("type", "object".into()),
                ("properties", dict(vec![]).into()),
                ("additionalProperties", false.into()),
            ]),
            BTreeMap::new(),
        );

        assert_eq!(decl.to_proto().parameters_json_schema, None);
    }
}
