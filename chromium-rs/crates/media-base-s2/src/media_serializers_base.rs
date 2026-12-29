// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_serializers_base.h`. The header has no `.cc`.
//!
//! The C++ serializers turn a value into a `base::Value`. A C++ string may
//! hold any bytes, so the string serializer takes `&[u8]`. Bytes that are not
//! UTF-8 become an empty string.

use chromium_base::value::Value;

/// `internal::MediaSerializer<T>::Serialize`: `base::Value(value)`.
pub fn serialize<T: Into<Value>>(value: T) -> Value {
    value.into()
}

/// `internal::MediaSerializerDebug<T>::Serialize`. It is the same as
/// [`serialize`] here, as in the C++.
pub fn serialize_debug<T: Into<Value>>(value: T) -> Value {
    serialize(value)
}

/// `internal::MediaSerializer<std::string>::Serialize`. The text is kept only
/// when it is UTF-8, and noncharacters are allowed, as in
/// `base::IsStringUTF8AllowingNoncharacters`. Otherwise the result is "".
pub fn serialize_string(string: &[u8]) -> Value {
    match std::str::from_utf8(string) {
        Ok(text) => Value::String(text.to_owned()),
        Err(_) => Value::String(String::new()),
    }
}

/// `MediaSerialize`: serializes a value for the media logs.
pub fn media_serialize<T: Into<Value>>(t: T) -> Value {
    serialize(t)
}

/// `MediaSerializeForTesting`: serializes a value for the tests.
pub fn media_serialize_for_testing<T: Into<Value>>(t: T) -> Value {
    serialize_debug(t)
}
