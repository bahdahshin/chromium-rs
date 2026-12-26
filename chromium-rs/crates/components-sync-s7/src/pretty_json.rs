// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The layout of `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`, used by the
//! debug strings of this crate.

use chromium_base::value::Value;

/// `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`, without the line break that
/// `WriteWithOptions` appends at the end. Dictionaries are indented by three
/// spaces per level, one member per line. An empty dictionary is a line break
/// and the indent of its level before the closing brace. Lists are written as
/// `[ a, b ]`, as the C++ writes them, with nested values at the same level.
pub(crate) fn write_pretty_json(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push_str("{\n");
            for (index, (key, member)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                push_indent(depth + 1, out);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push_str(": ");
                write_pretty_json(member, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            push_indent(depth, out);
            out.push('}');
        }
        Value::List(items) => {
            out.push_str("[ ");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty_json(item, depth, out);
            }
            out.push_str(" ]");
        }
        _ => out.push_str(&value.to_json()),
    }
}

fn push_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("   ");
    }
}
