// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/proto_string_bytes_conversion.h` and
//! `.cc`.
//!
//! A protobuf `bytes` field is a `std::string` in C++ and a `Vec<u8>` in
//! `chromium-proto`, so both functions work on bytes.

/// `AssignBytesToProtoString`: replaces the contents of a protobuf bytes field
/// with `bytes`.
pub fn assign_bytes_to_proto_string(bytes: &[u8], bytes_proto_field: &mut Vec<u8>) {
    bytes_proto_field.clear();
    bytes_proto_field.extend_from_slice(bytes);
}

/// `ProtoStringToBytes`: a copy of the bytes of a protobuf bytes field.
pub fn proto_string_to_bytes(bytes_string: &[u8]) -> Vec<u8> {
    bytes_string.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_assign_bytes_to_proto_string() {
        let mut proto_string = Vec::new();
        assign_bytes_to_proto_string(&[65, 66, 67], &mut proto_string);
        assert_eq!(proto_string, b"ABC");
    }

    #[test]
    fn should_convert_proto_string_to_bytes() {
        assert_eq!(proto_string_to_bytes(b"ABC"), vec![65, 66, 67]);
    }
}
