// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/indexed_db/scopes/leveldb_scopes_coding.{h,cc}`:
//! the keys of the IndexedDB scopes in LevelDB.
//!
//! Keys are byte strings, so `&[u8]` takes the place of `leveldb::Slice`. The
//! `ScopesEncoder` returns slices into its own buffer, as the C++ does.

use components_services_s1::indexed_db::scopes::varint_coding::{decode_var_int, encode_var_int};

/// The namespace `content::indexed_db::leveldb_scopes`: the bytes and numbers
/// of the keys, and the parsers.
pub mod leveldb_scopes {
    use super::{decode_var_int, encode_var_int, make_string_view};

    /// `kGlobalMetadataByte`.
    pub const GLOBAL_METADATA_BYTE: u8 = 0x00;
    /// `kScopesMetadataByte`.
    pub const SCOPES_METADATA_BYTE: u8 = 0x01;
    /// `kLogByte`.
    pub const LOG_BYTE: u8 = 0x02;

    /// `kUndoTasksByte`: follows `LOG_BYTE` for the undo tasks of a scope.
    pub const UNDO_TASKS_BYTE: u8 = 0x00;
    /// `kCleanupTasksByte`: follows `LOG_BYTE` for the cleanup tasks of a scope.
    pub const CLEANUP_TASKS_BYTE: u8 = 0x01;

    /// `kMinSupportedVersion`.
    pub const MIN_SUPPORTED_VERSION: i64 = 1;
    /// `kCurrentVersion`.
    pub const CURRENT_VERSION: i64 = 1;

    /// `kFirstScopeNumber`.
    pub const FIRST_SCOPE_NUMBER: i64 = 0;
    /// `kFirstSequenceNumberToWrite`: the largest `i64`.
    pub const FIRST_SEQUENCE_NUMBER_TO_WRITE: i64 = i64::MAX;

    /// `ParseScopeMetadataId`. Returns whether `key` is a scope metadata key
    /// under `scopes_prefix`, and the scope number that it holds.
    ///
    /// The scope number is returned even when the VarInt is invalid, as the
    /// C++ returns it.
    pub fn parse_scope_metadata_id(key: &[u8], scopes_prefix: &[u8]) -> (bool, i64) {
        let prefix_size = scopes_prefix.len() + /*sizeof(kScopesMetadataByte)=*/ 1;

        // The key must be larger than the prefix.
        if key.len() <= prefix_size {
            return (false, 0);
        }

        // The key must start with the prefix.
        if !key.starts_with(scopes_prefix) {
            return (false, 0);
        }

        // The metadata byte must be correct.
        if key[scopes_prefix.len()] != SCOPES_METADATA_BYTE {
            return (false, 0);
        }

        let mut scope_id = 0;
        let mut key_without_prefix = &key[prefix_size..];
        let decode_success = decode_var_int(&mut key_without_prefix, &mut scope_id);
        debug_assert!(scope_id >= 0);
        (decode_success, scope_id)
    }

    /// `KeyToDebugString`: a readable form of a key, given without its prefix.
    pub fn key_to_debug_string(key_without_prefix: &[u8]) -> String {
        let mut result = String::from("{");
        if key_without_prefix.is_empty() {
            result.push_str("<Empty Scopes Key>}");
            return result;
        }
        let type_byte = key_without_prefix[0];
        let mut key_after_type = make_string_view(&key_without_prefix[1..]);
        match type_byte {
            GLOBAL_METADATA_BYTE => {
                result.push_str("GlobalMetadata");
            }
            SCOPES_METADATA_BYTE => {
                result.push_str("ScopesMetadataByte, scope: ");
                if key_without_prefix.is_empty() {
                    result.push_str("<No Scope Number>");
                } else {
                    let mut scope_id = 0;
                    if !decode_var_int(&mut key_after_type, &mut scope_id) {
                        result.push_str("<Invalid Scope Number>");
                    } else {
                        result.push_str(&scope_id.to_string());
                    }
                }
            }
            LOG_BYTE => {
                result.push_str("LogByte, scope: ");
                if key_without_prefix.is_empty() {
                    result.push_str("<No Scope Number>");
                } else {
                    let mut scope_id = 0;
                    if !decode_var_int(&mut key_after_type, &mut scope_id) {
                        result.push_str("<Invalid Scope Number>, <Error>");
                    } else {
                        result.push_str(&scope_id.to_string());
                        result.push_str(", seq_num: ");
                        if key_after_type.len() < std::mem::size_of::<i64>() {
                            result.push_str("<Invalid Seq Num>");
                        } else {
                            let mut eight = [0u8; 8];
                            eight.copy_from_slice(&key_after_type[..8]);
                            // `U64FromBigEndian` gives a `uint64_t`, which the C++
                            // stores in an `int64_t`.
                            let seq_num = u64::from_be_bytes(eight) as i64;
                            result.push_str(&seq_num.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
        result.push('}');
        result
    }

    /// `EncodeVarInt` on a key buffer, shared with the encoder.
    pub(super) fn append_var_int(scope_number: i64, into: &mut Vec<u8>) {
        encode_var_int(scope_number, into);
    }
}

use leveldb_scopes::{
    CLEANUP_TASKS_BYTE, GLOBAL_METADATA_BYTE, LOG_BYTE, SCOPES_METADATA_BYTE, UNDO_TASKS_BYTE,
};

/// `MakeStringView`: the bytes of a span, as a view. Keys are byte slices here,
/// so the view is the slice itself.
fn make_string_view(bytes: &[u8]) -> &[u8] {
    bytes
}

/// `EncodeBigEndianFixed64`: appends the 8 bytes of `number`, most significant
/// first.
fn encode_big_endian_fixed64(number: u64, output: &mut Vec<u8>) {
    output.extend_from_slice(&number.to_be_bytes());
}

/// `ScopesEncoder`. This class helps the re-use of one byte buffer. Every call
/// modifies the internal buffer and returns a slice of it, so a slice returned
/// by an earlier call is invalid after the next call. The borrow checker
/// enforces this.
#[derive(Debug, Default)]
pub struct ScopesEncoder {
    key_buffer: Vec<u8>,
}

impl ScopesEncoder {
    /// Creates an encoder with an empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the buffer with `scopes_prefix`, as the C++ does first in
    /// every call.
    fn start(&mut self, scopes_prefix: &[u8]) -> &mut Vec<u8> {
        self.key_buffer.clear();
        self.key_buffer.extend_from_slice(scopes_prefix);
        &mut self.key_buffer
    }

    /// The key of the global metadata. The value is a `LevelDBScopesMetadata`.
    pub fn global_metadata_key(&mut self, scopes_prefix: &[u8]) -> &[u8] {
        self.start(scopes_prefix).push(GLOBAL_METADATA_BYTE);
        &self.key_buffer
    }

    /// The key of the metadata of one scope. The value is a
    /// `LevelDBScopesScopeMetadata`.
    pub fn scope_metadata_key(&mut self, scopes_prefix: &[u8], scope_number: i64) -> &[u8] {
        let buffer = self.start(scopes_prefix);
        buffer.push(SCOPES_METADATA_BYTE);
        debug_assert!(scope_number >= 0);
        leveldb_scopes::append_var_int(scope_number, buffer);
        &self.key_buffer
    }

    /// A key prefix that only scope metadata keys use. It starts an iterator
    /// that enumerates every metadata entry. Each value is a
    /// `LevelDBScopesScopeMetadata`.
    pub fn scope_metadata_prefix(&mut self, scopes_prefix: &[u8]) -> &[u8] {
        self.start(scopes_prefix).push(SCOPES_METADATA_BYTE);
        &self.key_buffer
    }

    /// A key prefix for all scope tasks of all scopes. It is for tests that
    /// check that no task data is left after cleanup.
    pub fn tasks_key_prefix(&mut self, scopes_prefix: &[u8]) -> &[u8] {
        self.start(scopes_prefix).push(LOG_BYTE);
        &self.key_buffer
    }

    /// A key prefix for the tasks of one scope. It is for deleting all tasks,
    /// or for an iterator over all tasks. There are two task types under it:
    /// undo tasks and cleanup tasks.
    pub fn tasks_key_prefix_for_scope(&mut self, scopes_prefix: &[u8], scope_number: i64) -> &[u8] {
        let buffer = self.start(scopes_prefix);
        buffer.push(LOG_BYTE);
        debug_assert!(scope_number >= 0);
        leveldb_scopes::append_var_int(scope_number, buffer);
        &self.key_buffer
    }

    /// A key prefix for the undo tasks of one scope. It starts an iterator
    /// over those tasks. The value is a `LevelDBScopesUndoTask`.
    pub fn undo_task_key_prefix(&mut self, scopes_prefix: &[u8], scope_number: i64) -> &[u8] {
        self.undo_task_prefix_into_buffer(scopes_prefix, scope_number);
        &self.key_buffer
    }

    /// A key prefix for the cleanup tasks of one scope. It starts an iterator
    /// over those tasks. The value is a `LevelDBScopesCleanupTask`.
    pub fn cleanup_task_key_prefix(&mut self, scopes_prefix: &[u8], scope_number: i64) -> &[u8] {
        self.cleanup_task_prefix_into_buffer(scopes_prefix, scope_number);
        &self.key_buffer
    }

    /// The key of one undo task. The value is a `LevelDBScopesUndoTask`.
    pub fn undo_task_key(
        &mut self,
        scopes_prefix: &[u8],
        scope_number: i64,
        undo_sequence_number: i64,
    ) -> &[u8] {
        self.undo_task_prefix_into_buffer(scopes_prefix, scope_number);
        encode_big_endian_fixed64(undo_sequence_number as u64, &mut self.key_buffer);
        &self.key_buffer
    }

    /// The key of one cleanup task. The value is a `LevelDBScopesCleanupTask`.
    pub fn cleanup_task_key(
        &mut self,
        scopes_prefix: &[u8],
        scope_number: i64,
        cleanup_sequence_number: i64,
    ) -> &[u8] {
        self.cleanup_task_prefix_into_buffer(scopes_prefix, scope_number);
        encode_big_endian_fixed64(cleanup_sequence_number as u64, &mut self.key_buffer);
        &self.key_buffer
    }

    fn undo_task_prefix_into_buffer(&mut self, scopes_prefix: &[u8], scope_number: i64) {
        let buffer = self.start(scopes_prefix);
        buffer.push(LOG_BYTE);
        debug_assert!(scope_number >= 0);
        leveldb_scopes::append_var_int(scope_number, buffer);
        buffer.push(UNDO_TASKS_BYTE);
    }

    fn cleanup_task_prefix_into_buffer(&mut self, scopes_prefix: &[u8], scope_number: i64) {
        let buffer = self.start(scopes_prefix);
        buffer.push(LOG_BYTE);
        debug_assert!(scope_number >= 0);
        leveldb_scopes::append_var_int(scope_number, buffer);
        buffer.push(CLEANUP_TASKS_BYTE);
    }
}

#[cfg(test)]
mod tests {
    use super::leveldb_scopes::{key_to_debug_string, parse_scope_metadata_id};
    use super::ScopesEncoder;

    const PREFIX: &[u8] = b"AB";

    #[test]
    fn global_metadata_key() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(encoder.global_metadata_key(PREFIX), b"AB\x00");
    }

    #[test]
    fn scope_metadata_key() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(
            encoder.scope_metadata_key(PREFIX, 0x0201),
            b"AB\x01\x81\x04"
        );
    }

    #[test]
    fn scope_metadata_prefix() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(encoder.scope_metadata_prefix(PREFIX), b"AB\x01");
    }

    #[test]
    fn tasks_key_prefix() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(encoder.tasks_key_prefix(PREFIX), b"AB\x02");
    }

    #[test]
    fn tasks_key_with_scope_prefix() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(
            encoder.tasks_key_prefix_for_scope(PREFIX, 0x0401),
            b"AB\x02\x81\x08"
        );
    }

    #[test]
    fn undo_task_key_prefix() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(
            encoder.undo_task_key_prefix(PREFIX, 0x0401),
            b"AB\x02\x81\x08\x00"
        );
    }

    #[test]
    fn cleanup_task_key_prefix() {
        let mut encoder = ScopesEncoder::new();
        assert_eq!(
            encoder.cleanup_task_key_prefix(PREFIX, 0x0401),
            b"AB\x02\x81\x08\x01"
        );
    }

    #[test]
    fn undo_task_key() {
        let mut encoder = ScopesEncoder::new();
        let expected = b"AB\x02\x81\x08\x00\x00\x00\x00\x00\x00\x00\x04\x01";
        assert_eq!(encoder.undo_task_key(PREFIX, 0x0401, 0x0401), expected);
    }

    #[test]
    fn cleanup_task_key() {
        let mut encoder = ScopesEncoder::new();
        let expected = b"AB\x02\x81\x08\x01\x00\x00\x00\x00\x00\x00\x04\x01";
        assert_eq!(encoder.cleanup_task_key(PREFIX, 0x0401, 0x0401), expected);
    }

    #[test]
    fn parse_scope_metadata_id_test() {
        let (success, scope_id) = parse_scope_metadata_id(b"AB\x01\x81\x08", PREFIX);
        assert!(success);
        assert_eq!(0x0401, scope_id);
    }

    #[test]
    fn invalid_metadata_byte() {
        // Wrong metadata byte.
        let (success, _) = parse_scope_metadata_id(b"AB\x02\x81\x08", PREFIX);
        assert!(!success);
    }

    #[test]
    fn invalid_var_int() {
        // Invalid varint.
        let (success, _) = parse_scope_metadata_id(b"AB\x01\xFF", PREFIX);
        assert!(!success);
        let (success, _) = parse_scope_metadata_id(b"AB\x01", PREFIX);
        assert!(!success);
    }

    #[test]
    fn invalid_prefix() {
        // Invalid prefix.
        let (success, _) = parse_scope_metadata_id(b"XX\x01\x81\x08", PREFIX);
        assert!(!success);
        let (success, _) = parse_scope_metadata_id(b"A", PREFIX);
        assert!(!success);
    }

    #[test]
    fn debug_string_of_each_kind() {
        assert_eq!(key_to_debug_string(b""), "{<Empty Scopes Key>}");
        assert_eq!(key_to_debug_string(b"\x00"), "{GlobalMetadata}");
        assert_eq!(
            key_to_debug_string(b"\x01\x81\x08"),
            "{ScopesMetadataByte, scope: 1025}"
        );
        assert_eq!(
            key_to_debug_string(b"\x01\xFF"),
            "{ScopesMetadataByte, scope: <Invalid Scope Number>}"
        );
        assert_eq!(
            key_to_debug_string(b"\x02\x81\x08\x00\x00\x00\x00\x00\x00\x04\x01"),
            "{LogByte, scope: 1025, seq_num: 1025}"
        );
        assert_eq!(
            key_to_debug_string(b"\x02\x81\x08\x00\x01"),
            "{LogByte, scope: 1025, seq_num: <Invalid Seq Num>}"
        );
        assert_eq!(
            key_to_debug_string(b"\x02\xFF"),
            "{LogByte, scope: <Invalid Scope Number>, <Error>}"
        );
        assert_eq!(key_to_debug_string(b"\x07"), "{}");
    }
}
