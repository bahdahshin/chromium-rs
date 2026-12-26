// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/ml/chrome_ml_tool_types.h` and `.cc`.
//!
//! The C++ structs have copy, move and assignment operators that are the
//! defaults, so they are plain structs with derived traits.

/// `ml::ToolCall`: the model asks for a tool to run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    /// JSON-serialized arguments.
    pub arguments_json: String,
}

/// `ml::ToolResponse`: the result of running a tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolResponse {
    pub call_id: String,
    pub name: String,
    /// JSON-serialized result data. Empty if there was an error.
    pub result_json: String,
    /// Error message. Empty if the tool succeeded.
    pub error_message: String,
}

/// `ml::ToolDeclaration`: a tool that the model may call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolDeclaration {
    pub name: String,
    pub description: String,
    /// JSON-serialized input schema.
    pub input_schema_json: String,
}
