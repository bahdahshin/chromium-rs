// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for the generated messages of the feature configs, for the tests
//! of the substitutions.
//!
//! The generated protocol buffers of `compose.proto`, `history_answer.proto`,
//! `prompt_api.proto` and `example_for_testing.proto` are not in the Rust tree.
//! This module gives the same field numbers and the same types for the fields
//! that the C++ tests use, so that the tests read the same paths. Each message
//! has every singular message field and every scalar field set to its default,
//! as protobuf reports them: a field that was not set has its default value.

use std::collections::BTreeMap;

use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoField, Value, Value_TypeOneof,
};
use components_optimization_guide_s2::multimodal_message::MultimodalProto;
use components_optimization_guide_s2::on_device_model_execution_proto_status::ProtoStatus;

/// The message types of the fake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `optimization_guide.proto.ComposeRequest`.
    Compose,
    /// `optimization_guide.proto.ComposeRequest.ComposePageMetadata`.
    ComposePageMetadata,
    /// `optimization_guide.proto.ComposeRequest.GenerateParams`.
    ComposeGenerateParams,
    /// `optimization_guide.proto.ComposeRequest.RewriteParams`.
    ComposeRewriteParams,
    /// `optimization_guide.proto.HistoryAnswerRequest`.
    HistoryAnswer,
    /// `optimization_guide.proto.Passage`.
    Passage,
    /// `optimization_guide.proto.PromptApiRequest`.
    PromptApi,
    /// `optimization_guide.proto.PromptApiPrompt`.
    PromptApiPrompt,
    /// `optimization_guide.proto.ExampleForTestingRequest`.
    ExampleRequest,
    /// `optimization_guide.proto.ExampleForTestingMessage`.
    ExampleMessage,
    /// `optimization_guide.proto.Media`, the type of a media field.
    Media,
}

/// The type of a scalar field of the fake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scalar {
    Str,
    Int32,
    Bool,
}

/// The fields of a message type: scalars, singular messages and repeated
/// messages, each by field number.
struct Schema {
    scalars: &'static [(i32, Scalar)],
    messages: &'static [(i32, Kind)],
    repeated: &'static [(i32, Kind)],
}

fn schema(kind: Kind) -> Schema {
    match kind {
        Kind::Compose => Schema {
            scalars: &[],
            messages: &[
                (3, Kind::ComposePageMetadata),
                (7, Kind::ComposeGenerateParams),
                (8, Kind::ComposeRewriteParams),
            ],
            repeated: &[],
        },
        Kind::ComposePageMetadata => Schema {
            scalars: &[(2, Scalar::Str)],
            messages: &[],
            repeated: &[],
        },
        Kind::ComposeGenerateParams => Schema {
            scalars: &[(1, Scalar::Str)],
            messages: &[],
            repeated: &[],
        },
        Kind::ComposeRewriteParams => Schema {
            scalars: &[(2, Scalar::Int32), (3, Scalar::Int32), (4, Scalar::Bool)],
            messages: &[],
            repeated: &[],
        },
        Kind::HistoryAnswer => Schema {
            scalars: &[(1, Scalar::Str)],
            messages: &[],
            repeated: &[(2, Kind::Passage)],
        },
        Kind::Passage => Schema {
            scalars: &[(1, Scalar::Str), (3, Scalar::Str)],
            messages: &[],
            repeated: &[],
        },
        Kind::PromptApi => Schema {
            scalars: &[],
            messages: &[],
            repeated: &[
                (1, Kind::PromptApiPrompt),
                (2, Kind::PromptApiPrompt),
                (3, Kind::PromptApiPrompt),
            ],
        },
        Kind::PromptApiPrompt => Schema {
            scalars: &[(1, Scalar::Int32), (2, Scalar::Str)],
            messages: &[],
            repeated: &[],
        },
        Kind::ExampleRequest => Schema {
            scalars: &[(1, Scalar::Bool), (2, Scalar::Str), (3, Scalar::Int32)],
            messages: &[(4, Kind::ExampleMessage), (5, Kind::ExampleMessage)],
            repeated: &[(6, Kind::ExampleMessage)],
        },
        Kind::ExampleMessage => Schema {
            scalars: &[(1, Scalar::Bool), (2, Scalar::Str), (3, Scalar::Int32)],
            messages: &[(4, Kind::Media)],
            repeated: &[],
        },
        Kind::Media => Schema {
            scalars: &[],
            messages: &[],
            repeated: &[],
        },
    }
}

fn type_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Compose => "optimization_guide.proto.ComposeRequest",
        Kind::ComposePageMetadata => "optimization_guide.proto.ComposeRequest.ComposePageMetadata",
        Kind::ComposeGenerateParams => "optimization_guide.proto.ComposeRequest.GenerateParams",
        Kind::ComposeRewriteParams => "optimization_guide.proto.ComposeRequest.RewriteParams",
        Kind::HistoryAnswer => "optimization_guide.proto.HistoryAnswerRequest",
        Kind::Passage => "optimization_guide.proto.Passage",
        Kind::PromptApi => "optimization_guide.proto.PromptApiRequest",
        Kind::PromptApiPrompt => "optimization_guide.proto.PromptApiPrompt",
        Kind::ExampleRequest => "optimization_guide.proto.ExampleForTestingRequest",
        Kind::ExampleMessage => "optimization_guide.proto.ExampleForTestingMessage",
        Kind::Media => "optimization_guide.proto.Media",
    }
}

fn default_value(scalar: Scalar) -> Value {
    let value = match scalar {
        Scalar::Str => Value_TypeOneof::StringValue(String::new()),
        Scalar::Int32 => Value_TypeOneof::Int32Value(0),
        Scalar::Bool => Value_TypeOneof::BooleanValue(false),
    };
    Value {
        r#type: Some(value),
        ..Default::default()
    }
}

fn is_default(value: &Value) -> bool {
    match &value.r#type {
        Some(Value_TypeOneof::StringValue(text)) => text.is_empty(),
        Some(Value_TypeOneof::Int32Value(number)) => *number == 0,
        Some(Value_TypeOneof::BooleanValue(flag)) => !*flag,
        _ => true,
    }
}

/// A message of the fake. Every field of its type is present.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FakeProto {
    kind: Kind,
    scalars: BTreeMap<i32, Value>,
    messages: BTreeMap<i32, FakeProto>,
    repeated: BTreeMap<i32, Vec<FakeProto>>,
}

impl FakeProto {
    /// A new message of `kind` with every field at its default.
    pub(crate) fn new(kind: Kind) -> Self {
        let schema = schema(kind);
        Self {
            kind,
            scalars: schema
                .scalars
                .iter()
                .map(|(tag, scalar)| (*tag, default_value(*scalar)))
                .collect(),
            messages: schema
                .messages
                .iter()
                .map(|(tag, child)| (*tag, FakeProto::new(*child)))
                .collect(),
            repeated: schema
                .repeated
                .iter()
                .map(|(tag, _)| (*tag, Vec::new()))
                .collect(),
        }
    }

    /// Sets the string field at `tags` (a path of field numbers).
    pub(crate) fn with_string(mut self, tags: &[i32], text: &str) -> Self {
        self.set_scalar(tags, Value_TypeOneof::StringValue(text.to_owned()));
        self
    }

    /// Sets the int32 field at `tags`.
    pub(crate) fn with_int32(mut self, tags: &[i32], number: i32) -> Self {
        self.set_scalar(tags, Value_TypeOneof::Int32Value(number));
        self
    }

    /// Appends `child` to the repeated field `tag`.
    pub(crate) fn with_repeated(mut self, tag: i32, child: FakeProto) -> Self {
        self.repeated.entry(tag).or_default().push(child);
        self
    }

    /// Sets the scalar at the end of `tags`, walking the singular messages
    /// before it. Panics if the path does not exist: the tests build only
    /// valid paths.
    fn set_scalar(&mut self, tags: &[i32], value: Value_TypeOneof) {
        match tags {
            [leaf] => {
                let entry = self
                    .scalars
                    .get_mut(leaf)
                    .expect("the test sets a field that the message has");
                entry.r#type = Some(value);
            }
            [first, rest @ ..] => {
                let child = self
                    .messages
                    .get_mut(first)
                    .expect("the test walks a message field that the message has");
                child.set_scalar(rest, value);
            }
            [] => panic!("a field path has at least one tag"),
        }
    }

    fn scalar_schema(&self, tag: i32) -> Option<Scalar> {
        schema(self.kind)
            .scalars
            .iter()
            .find(|(number, _)| *number == tag)
            .map(|(_, scalar)| *scalar)
    }

    fn merge_scalar(&mut self, tag: i32, value: &Value) {
        if !is_default(value) {
            self.scalars.insert(tag, value.clone());
        }
    }
}

/// The tags of a field path.
fn tags_of(proto_field: &ProtoField) -> Vec<i32> {
    proto_field
        .proto_descriptors
        .iter()
        .map(|descriptor| descriptor.tag_number)
        .collect()
}

impl MultimodalProto for FakeProto {
    fn type_name(&self) -> &str {
        type_name(self.kind)
    }

    fn new_empty(&self) -> Self {
        FakeProto::new(self.kind)
    }

    fn check_type_and_merge_from(&mut self, other: &Self) {
        assert_eq!(self.kind, other.kind, "merging messages of different types");
        for (tag, value) in &other.scalars {
            self.merge_scalar(*tag, value);
        }
        for (tag, child) in &other.messages {
            if let Some(mine) = self.messages.get_mut(tag) {
                mine.check_type_and_merge_from(child);
            }
        }
        for (tag, children) in &other.repeated {
            self.repeated
                .entry(*tag)
                .or_default()
                .extend(children.iter().cloned());
        }
    }

    fn proto_value(&self, proto_field: &ProtoField) -> Option<Value> {
        let tags = tags_of(proto_field);
        let (leaf, prefix) = tags.split_last()?;
        let mut current = self;
        for tag in prefix {
            current = current.messages.get(tag)?;
        }
        current.scalars.get(leaf).cloned()
    }

    fn proto_message(&self, tag: i32) -> Option<&Self> {
        self.messages.get(&tag)
    }

    fn proto_mutable_message(&mut self, tag: i32) -> Option<&mut Self> {
        self.messages.get_mut(&tag)
    }

    fn proto_repeated_size(&self, tag: i32) -> usize {
        self.repeated.get(&tag).map_or(0, Vec::len)
    }

    fn proto_repeated_message(&self, tag: i32, offset: usize) -> Option<&Self> {
        self.repeated.get(&tag)?.get(offset)
    }

    fn proto_mutable_repeated_message(&mut self, tag: i32, offset: usize) -> Option<&mut Self> {
        self.repeated.get_mut(&tag)?.get_mut(offset)
    }

    fn add_proto_message(&mut self, tag: i32) -> usize {
        let child_kind = schema(self.kind)
            .repeated
            .iter()
            .find(|(number, _)| *number == tag)
            .map(|(_, kind)| *kind);
        let Some(child_kind) = child_kind else {
            return 0;
        };
        let children = self.repeated.entry(tag).or_default();
        children.push(FakeProto::new(child_kind));
        children.len()
    }

    fn set_proto_field(&mut self, tag: i32, value: &str) -> ProtoStatus {
        match self.scalar_schema(tag) {
            Some(Scalar::Str) => {
                self.scalars.insert(
                    tag,
                    Value {
                        r#type: Some(Value_TypeOneof::StringValue(value.to_owned())),
                        ..Default::default()
                    },
                );
                ProtoStatus::Ok
            }
            _ => ProtoStatus::Error,
        }
    }
}
