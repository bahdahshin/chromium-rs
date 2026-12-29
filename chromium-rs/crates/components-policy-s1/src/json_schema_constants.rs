// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants shared by the code that uses JSON schemas.
//!
//! Ports `components/policy/core/common/json_schema_constants.h` and `.cc`.

pub const ADDITIONAL_PROPERTIES: &str = "additionalProperties";
pub const ARRAY: &str = "array";
pub const BOOLEAN: &str = "boolean";
pub const DESCRIPTION: &str = "description";
pub const ENUM: &str = "enum";
pub const ID: &str = "id";
pub const INTEGER: &str = "integer";
pub const ITEMS: &str = "items";
pub const MAXIMUM: &str = "maximum";
pub const MINIMUM: &str = "minimum";
pub const NUMBER: &str = "number";
pub const OBJECT: &str = "object";
pub const PATTERN: &str = "pattern";
pub const PATTERN_PROPERTIES: &str = "patternProperties";
pub const PROPERTIES: &str = "properties";
pub const REF: &str = "$ref";
pub const REQUIRED: &str = "required";
pub const SENSITIVE_VALUE: &str = "sensitiveValue";
pub const STRING: &str = "string";
pub const TITLE: &str = "title";
pub const TYPE: &str = "type";
