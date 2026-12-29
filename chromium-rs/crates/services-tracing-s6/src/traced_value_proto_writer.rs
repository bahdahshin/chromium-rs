// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/perfetto/traced_value_proto_writer.{h,cc}`.
//!
//! The writer encodes a `TracedValue` as a `DebugAnnotation.NestedValue`
//! message. Each open dictionary or array is a node on a stack. The fields of
//! a node are written as the calls come, in the order that protozero writes
//! them. A child node is added to its parent when it closes. The finished
//! root is handed to a [`ProtoAppender`].
//!
//! ## Differences from the C++
//!
//! - The generated protobuf classes of Perfetto are not in the source tree,
//!   so their field numbers and enum values are passed in as
//!   [`NestedValueFields`]. The caller takes them from the generated header.
//! - The protozero message handles and the scattered heap buffer are not
//!   ported. Each open node is a `Vec<u8>` that grows as its fields are
//!   written. The wire format is the same protobuf encoding, with the fields
//!   in the same order as the C++ writes them. The initial size of the output
//!   buffer is used as the capacity of the root.
//! - The `TracedValue::Writer` interface is the trait [`TracedValueWriter`].
//!   `base::trace_event::TracedValue` itself is not ported. The factory that
//!   `RegisterTracedValueProtoWriter()` installs is handed to the caller
//!   through [`register_traced_value_proto_writer`].
//! - `TracedValue::ProtoAppender` is the trait [`ProtoAppender`].
//! - `SetValueWithCopiedName` and the `const char*` overloads stop a name at
//!   its first NUL byte, as the C string version does. The `string_view`
//!   overloads keep the whole name.
//! - Where the C++ has a DCHECK on an empty node stack, this port does
//!   nothing and asserts in debug builds.

use std::any::Any;

/// Field numbers and enum values of `DebugAnnotation` and its
/// `NestedValue` message, from the generated Perfetto headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NestedValueFields {
    /// `DebugAnnotation::kNestedValueFieldNumber`.
    pub nested_value: u32,
    /// `NestedValue::nested_type`.
    pub nested_type: u32,
    /// `NestedValue::dict_keys`.
    pub dict_keys: u32,
    /// `NestedValue::dict_values`.
    pub dict_values: u32,
    /// `NestedValue::array_values`.
    pub array_values: u32,
    /// `NestedValue::int_value`.
    pub int_value: u32,
    /// `NestedValue::double_value`.
    pub double_value: u32,
    /// `NestedValue::bool_value`.
    pub bool_value: u32,
    /// `NestedValue::string_value`.
    pub string_value: u32,
    /// `NestedValue::DICT`.
    pub dict_type: u64,
    /// `NestedValue::ARRAY`.
    pub array_type: u64,
}

/// `base::trace_event::TracedValue::ProtoAppender`: receives the encoded
/// bytes of a value and adds them to a proto.
pub trait ProtoAppender {
    /// Adds one buffer. The buffers are copied in the order they were added.
    fn add_buffer(&mut self, buffer: &[u8]);

    /// Copies the buffers added so far into the proto as field `field_id`,
    /// and returns the number of bytes written.
    fn finalize(&mut self, field_id: u32) -> usize;
}

/// `base::trace_event::TracedValue::Writer`.
pub trait TracedValueWriter {
    fn begin_array(&mut self);
    fn begin_dictionary(&mut self);
    fn end_dictionary(&mut self);
    fn end_array(&mut self);

    fn set_integer(&mut self, name: &str, value: i32);
    fn set_double(&mut self, name: &str, value: f64);
    fn set_boolean(&mut self, name: &str, value: bool);
    fn set_string(&mut self, name: &str, value: &str);
    fn set_value(&mut self, name: &str, value: &mut dyn TracedValueWriter);
    fn begin_dictionary_named(&mut self, name: &str);
    fn begin_array_named(&mut self, name: &str);

    fn set_integer_with_copied_name(&mut self, name: &str, value: i32);
    fn set_double_with_copied_name(&mut self, name: &str, value: f64);
    fn set_boolean_with_copied_name(&mut self, name: &str, value: bool);
    fn set_string_with_copied_name(&mut self, name: &str, value: &str);
    fn set_value_with_copied_name(&mut self, name: &str, value: &mut dyn TracedValueWriter);
    fn begin_dictionary_with_copied_name(&mut self, name: &str);
    fn begin_array_with_copied_name(&mut self, name: &str);

    fn append_integer(&mut self, value: i32);
    fn append_double(&mut self, value: f64);
    fn append_boolean(&mut self, value: bool);
    fn append_string(&mut self, value: &str);

    fn append_as_trace_format(&self, out: &mut String);

    /// The C++ default returns `false`.
    fn append_to_proto(&mut self, appender: &mut dyn ProtoAppender) -> bool {
        let _ = appender;
        false
    }

    fn is_pickle_writer(&self) -> bool;
    fn is_proto_writer(&self) -> bool;

    /// Gives the concrete writer, so that a proto writer can read the bytes
    /// of another proto writer passed to [`TracedValueWriter::set_value`].
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// C++ `kDefaultSliceSize`: the buffer size used when the caller gives 0.
const DEFAULT_SLICE_SIZE: usize = 128;

/// Which list of the parent node a closed child is added to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attach {
    /// The bottom of the stack. The encoded bytes become the proto.
    Root,
    /// Added to `dict_values`. The key was added when the child opened.
    DictValue,
    /// Added to `array_values`.
    ArrayValue,
}

/// A `NestedValue` that is still open. `body` holds its encoded fields so far,
/// in the order they were written. The parent gets the bytes when it closes.
#[derive(Debug)]
struct OpenNode {
    attach: Attach,
    body: Vec<u8>,
}

/// C++ `ProtoWriter`.
struct ProtoWriter {
    fields: NestedValueFields,
    node_stack: Vec<OpenNode>,
    /// The encoded root message, once the root has been closed.
    finalized: Option<Vec<u8>>,
}

impl ProtoWriter {
    fn new(fields: NestedValueFields, initial_slice_size_bytes: usize) -> Self {
        let capacity = if initial_slice_size_bytes != 0 {
            initial_slice_size_bytes
        } else {
            DEFAULT_SLICE_SIZE
        };
        let mut root = Vec::with_capacity(capacity);
        put_varint_field(&mut root, fields.nested_type, fields.dict_type);
        ProtoWriter {
            fields,
            node_stack: vec![OpenNode {
                attach: Attach::Root,
                body: root,
            }],
            finalized: None,
        }
    }

    /// Closes the innermost open node and attaches its bytes to its parent.
    fn pop_node(&mut self) {
        let fields = self.fields;
        let Some(node) = self.node_stack.pop() else {
            return;
        };
        match node.attach {
            Attach::Root => self.finalized = Some(node.body),
            Attach::DictValue => {
                if let Some(parent) = self.node_stack.last_mut() {
                    put_bytes_field(&mut parent.body, fields.dict_values, &node.body);
                }
            }
            Attach::ArrayValue => {
                if let Some(parent) = self.node_stack.last_mut() {
                    put_bytes_field(&mut parent.body, fields.array_values, &node.body);
                }
            }
        }
    }

    /// Closes every open node and returns the size of the encoded root.
    /// Calling it again returns the same size.
    fn finalize(&mut self) -> usize {
        while !self.node_stack.is_empty() {
            self.pop_node();
        }
        self.finalized.as_ref().map_or(0, Vec::len)
    }

    /// Adds a key and an already encoded value to the top node, as the C++
    /// `AddDictEntry` does: the key is written first, then the value.
    fn add_dict_entry(&mut self, name: &[u8], value: Vec<u8>) {
        let fields = self.fields;
        let Some(top) = self.node_stack.last_mut() else {
            debug_assert!(false, "a value was added after the proto was finalized");
            return;
        };
        put_bytes_field(&mut top.body, fields.dict_keys, name);
        put_bytes_field(&mut top.body, fields.dict_values, &value);
    }

    /// Adds an already encoded value to the array of the top node.
    fn add_array_entry(&mut self, value: Vec<u8>) {
        let fields = self.fields;
        let Some(top) = self.node_stack.last_mut() else {
            debug_assert!(false, "a value was added after the proto was finalized");
            return;
        };
        put_bytes_field(&mut top.body, fields.array_values, &value);
    }

    /// Opens a child node. Its key, if it has one, is written to the top node
    /// now, and its bytes are added to the top node when it closes.
    fn open_child(&mut self, attach: Attach, name: Option<&[u8]>, nested_type: u64) {
        let fields = self.fields;
        let Some(top) = self.node_stack.last_mut() else {
            debug_assert!(false, "a node was opened after the proto was finalized");
            return;
        };
        if let Some(name) = name {
            put_bytes_field(&mut top.body, fields.dict_keys, name);
        }
        let mut body = Vec::new();
        put_varint_field(&mut body, fields.nested_type, nested_type);
        self.node_stack.push(OpenNode { attach, body });
    }

    fn set_value_named(&mut self, name: &[u8], value: &mut dyn TracedValueWriter) {
        let fields = self.fields;
        let Some(child) = value.as_any_mut().downcast_mut::<ProtoWriter>() else {
            debug_assert!(false, "SetValue needs a proto writer");
            return;
        };
        let full_child_size = child.finalize();
        let bytes = child.finalized.clone().unwrap_or_default();
        debug_assert_eq!(full_child_size, bytes.len());

        let Some(top) = self.node_stack.last_mut() else {
            debug_assert!(false, "a value was added after the proto was finalized");
            return;
        };
        put_bytes_field(&mut top.body, fields.dict_keys, name);
        put_bytes_field(&mut top.body, fields.dict_values, &bytes);
    }

    fn append_to_proto_impl(&mut self, appender: &mut dyn ProtoAppender) -> bool {
        let full_size = self.finalize();
        let Some(bytes) = self.finalized.as_deref() else {
            return false;
        };
        appender.add_buffer(bytes);
        let appended_size = appender.finalize(self.fields.nested_value);
        debug_assert_eq!(full_size, appended_size);
        true
    }
}

/// The bytes of `name` up to its first NUL byte.
fn c_str_bytes(name: &str) -> &[u8] {
    let bytes = name.as_bytes();
    match bytes.iter().position(|&b| b == 0) {
        Some(end) => bytes.get(..end).unwrap_or(bytes),
        None => bytes,
    }
}

impl TracedValueWriter for ProtoWriter {
    fn begin_array(&mut self) {
        self.open_child(Attach::ArrayValue, None, self.fields.array_type);
    }

    fn begin_dictionary(&mut self) {
        self.open_child(Attach::ArrayValue, None, self.fields.dict_type);
    }

    fn end_dictionary(&mut self) {
        if self.node_stack.len() >= 2 {
            self.pop_node();
        } else {
            debug_assert!(false, "EndDictionary without BeginDictionary");
        }
    }

    fn end_array(&mut self) {
        if self.node_stack.len() >= 2 {
            self.pop_node();
        } else {
            debug_assert!(false, "EndArray without BeginArray");
        }
    }

    fn set_integer(&mut self, name: &str, value: i32) {
        let leaf = leaf_int(self.fields, value);
        self.add_dict_entry(c_str_bytes(name), leaf);
    }

    fn set_double(&mut self, name: &str, value: f64) {
        let leaf = leaf_double(self.fields, value);
        self.add_dict_entry(c_str_bytes(name), leaf);
    }

    fn set_boolean(&mut self, name: &str, value: bool) {
        let leaf = leaf_bool(self.fields, value);
        self.add_dict_entry(c_str_bytes(name), leaf);
    }

    fn set_string(&mut self, name: &str, value: &str) {
        let leaf = leaf_string(self.fields, value);
        self.add_dict_entry(c_str_bytes(name), leaf);
    }

    fn set_value(&mut self, name: &str, value: &mut dyn TracedValueWriter) {
        self.set_value_named(c_str_bytes(name), value);
    }

    fn begin_dictionary_named(&mut self, name: &str) {
        self.open_child(
            Attach::DictValue,
            Some(c_str_bytes(name)),
            self.fields.dict_type,
        );
    }

    fn begin_array_named(&mut self, name: &str) {
        self.open_child(
            Attach::DictValue,
            Some(c_str_bytes(name)),
            self.fields.array_type,
        );
    }

    fn set_integer_with_copied_name(&mut self, name: &str, value: i32) {
        let leaf = leaf_int(self.fields, value);
        self.add_dict_entry(name.as_bytes(), leaf);
    }

    fn set_double_with_copied_name(&mut self, name: &str, value: f64) {
        let leaf = leaf_double(self.fields, value);
        self.add_dict_entry(name.as_bytes(), leaf);
    }

    fn set_boolean_with_copied_name(&mut self, name: &str, value: bool) {
        let leaf = leaf_bool(self.fields, value);
        self.add_dict_entry(name.as_bytes(), leaf);
    }

    fn set_string_with_copied_name(&mut self, name: &str, value: &str) {
        let leaf = leaf_string(self.fields, value);
        self.add_dict_entry(name.as_bytes(), leaf);
    }

    fn set_value_with_copied_name(&mut self, name: &str, value: &mut dyn TracedValueWriter) {
        // C++ builds a std::string and passes its c_str(), so the name ends at
        // the first NUL byte.
        self.set_value_named(c_str_bytes(name), value);
    }

    fn begin_dictionary_with_copied_name(&mut self, name: &str) {
        self.open_child(
            Attach::DictValue,
            Some(name.as_bytes()),
            self.fields.dict_type,
        );
    }

    fn begin_array_with_copied_name(&mut self, name: &str) {
        self.open_child(
            Attach::DictValue,
            Some(name.as_bytes()),
            self.fields.array_type,
        );
    }

    fn append_integer(&mut self, value: i32) {
        let leaf = leaf_int(self.fields, value);
        self.add_array_entry(leaf);
    }

    fn append_double(&mut self, value: f64) {
        let leaf = leaf_double(self.fields, value);
        self.add_array_entry(leaf);
    }

    fn append_boolean(&mut self, value: bool) {
        let leaf = leaf_bool(self.fields, value);
        self.add_array_entry(leaf);
    }

    fn append_string(&mut self, value: &str) {
        let leaf = leaf_string(self.fields, value);
        self.add_array_entry(leaf);
    }

    fn append_as_trace_format(&self, _out: &mut String) {
        // The C++ writer does not implement this. The atrace exporter still
        // calls it, and it appends nothing.
    }

    fn append_to_proto(&mut self, appender: &mut dyn ProtoAppender) -> bool {
        self.append_to_proto_impl(appender)
    }

    fn is_pickle_writer(&self) -> bool {
        false
    }

    fn is_proto_writer(&self) -> bool {
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// C++ `CreateNestedValueProtoWriter()`.
pub fn create_nested_value_proto_writer(
    fields: NestedValueFields,
    initial_slice_size_bytes: usize,
) -> Box<dyn TracedValueWriter> {
    Box::new(ProtoWriter::new(fields, initial_slice_size_bytes))
}

/// The factory that the caller installs in its `TracedValue` registry.
pub type WriterFactory = Box<dyn Fn(usize) -> Box<dyn TracedValueWriter>>;

/// C++ `RegisterTracedValueProtoWriter()`. The factory is handed to
/// `set_writer_factory_callback`, which the caller implements with its
/// `TracedValue` registry.
pub fn register_traced_value_proto_writer(
    fields: NestedValueFields,
    set_writer_factory_callback: impl FnOnce(WriterFactory),
) {
    set_writer_factory_callback(Box::new(move |initial_slice_size_bytes| {
        create_nested_value_proto_writer(fields, initial_slice_size_bytes)
    }));
}

// Protobuf wire encoding. Only the wire types that NestedValue uses are
// needed: varint (0), fixed64 (1) and length-delimited (2).

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = u8::try_from(value & 0x7f).unwrap_or(0);
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn put_tag(out: &mut Vec<u8>, field: u32, wire_type: u64) {
    put_varint(out, (u64::from(field) << 3) | wire_type);
}

fn put_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    put_tag(out, field, 0);
    put_varint(out, value);
}

fn put_fixed64_field(out: &mut Vec<u8>, field: u32, bits: u64) {
    put_tag(out, field, 1);
    out.extend_from_slice(&bits.to_le_bytes());
}

fn put_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    put_tag(out, field, 2);
    put_varint(out, u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    out.extend_from_slice(bytes);
}

/// A `NestedValue` with only `int_value` set.
fn leaf_int(fields: NestedValueFields, value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    // int64 values are encoded as two's complement, as protobuf does.
    put_varint_field(&mut out, fields.int_value, i64::from(value) as u64);
    out
}

/// A `NestedValue` with only `double_value` set.
fn leaf_double(fields: NestedValueFields, value: f64) -> Vec<u8> {
    let mut out = Vec::new();
    put_fixed64_field(&mut out, fields.double_value, value.to_bits());
    out
}

/// A `NestedValue` with only `bool_value` set.
fn leaf_bool(fields: NestedValueFields, value: bool) -> Vec<u8> {
    let mut out = Vec::new();
    put_varint_field(&mut out, fields.bool_value, u64::from(value));
    out
}

/// A `NestedValue` with only `string_value` set.
fn leaf_string(fields: NestedValueFields, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    put_bytes_field(&mut out, fields.string_value, value.as_bytes());
    out
}

#[cfg(test)]
mod tests;
