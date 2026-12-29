// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/perfetto_trace_merger.h` and
//! `remoting/base/perfetto_trace_merger.cc`, in part.
//!
//! The merger reads the `Trace` and `TracePacket` messages of Perfetto with
//! `protozero::ProtoDecoder`, and it checks the field numbers of
//! `TracePacket` and `ClockSnapshot`. Perfetto's headers and protocol buffers
//! are not in the source tree, and neither is `protozero`, so those numbers
//! cannot be compared with the C++. The functions that need them are
//! `missing` in `PORTED.tsv`: `MergePerfettoTraces`,
//! `RewritePacketSequenceId`, `EmitPacket`, `IsValidKnownPacketFieldWireType`,
//! `ShouldDropPacketField`, `ClassifyClockSnapshot` and `FieldSubspan`.
//!
//! The rest is ported here: the constants, the options, the varint and packet
//! writers (with `Trace.packet` at field 1, which the C++ comments give), the
//! sequence-ID allocator, and the gzip step.
//!
//! Differences from the C++:
//!
//! - zlib is not in the tree. [`gzip_compress_perfetto_trace`] takes it as the
//!   trait [`GzipCompressor`], which the caller supplies.
//! - `absl::flat_hash_map` is a `std::collections::HashMap`.
//! - The writers that append to a `std::vector` append to a `Vec<u8>`.

use std::collections::HashMap;

/// The default largest merged or compressed trace: 128 MiB.
/// `kDefaultMaxMergedPerfettoTraceBytes`.
pub const DEFAULT_MAX_MERGED_PERFETTO_TRACE_BYTES: usize = 128 * 1024 * 1024;

/// The field of `Trace` that holds one packet. The C++ comment gives it as
/// `Trace.packet` (field 1).
const TRACE_PACKET_FIELD_NUMBER: u32 = 1;

/// The wire type of a varint.
const WIRETYPE_VARINT: u32 = 0;
/// The wire type of a length-delimited field.
const WIRETYPE_LENGTH_DELIMITED: u32 = 2;

/// The most sequences that one input trace may use. Guards the map against
/// adversarial input. `kMaxSequencesPerTrace`.
pub const MAX_SEQUENCES_PER_TRACE: usize = 16_384;

/// `PerfettoTraceMergeOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerfettoTraceMergeOptions {
    /// The largest uncompressed output. Merging fails if it is exceeded, or if
    /// it is zero.
    pub max_output_bytes: usize,
}

impl Default for PerfettoTraceMergeOptions {
    fn default() -> Self {
        Self {
            max_output_bytes: DEFAULT_MAX_MERGED_PERFETTO_TRACE_BYTES,
        }
    }
}

/// `protozero::proto_utils::WriteVarInt`: appends `value` as a base-128 varint.
pub fn append_var_int(value: u64, out: &mut Vec<u8>) {
    let mut value = value;
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// `AppendVarIntField`: appends the tag of `field_id` with wire type varint,
/// then `value`.
pub fn append_var_int_field(field_id: u32, value: u64, out: &mut Vec<u8>) {
    append_var_int((u64::from(field_id) << 3) | u64::from(WIRETYPE_VARINT), out);
    append_var_int(value, out);
}

/// `AppendTracePacket`: appends `payload` as a `Trace.packet`, which is a
/// length-delimited field. Returns false without changing `out` if
/// `max_output_bytes` would be exceeded.
pub fn append_trace_packet(payload: &[u8], max_output_bytes: usize, out: &mut Vec<u8>) -> bool {
    let mut header = Vec::with_capacity(16);
    append_var_int(
        (u64::from(TRACE_PACKET_FIELD_NUMBER) << 3) | u64::from(WIRETYPE_LENGTH_DELIMITED),
        &mut header,
    );
    append_var_int(payload.len() as u64, &mut header);
    let header_len = header.len();
    if header_len > max_output_bytes
        || payload.len() > max_output_bytes - header_len
        || out.len() > max_output_bytes - header_len - payload.len()
    {
        return false;
    }
    out.extend_from_slice(&header);
    out.extend_from_slice(payload);
    true
}

/// `SequenceAllocState`: gives each sequence of each input a number that no
/// other input uses. Zero is never given out, since it means no sequence.
#[derive(Clone, Debug)]
pub struct SequenceAllocState {
    next_seq_id: u32,
}

impl Default for SequenceAllocState {
    fn default() -> Self {
        Self { next_seq_id: 1 }
    }
}

impl SequenceAllocState {
    /// `Remap`: the number for `original_seq_id` in one trace. `trace_seq_map`
    /// holds the numbers that this trace has been given. Returns `None` if the
    /// trace has too many sequences, or the numbers have run out.
    pub fn remap(
        &mut self,
        original_seq_id: u32,
        trace_seq_map: &mut HashMap<u32, u32>,
    ) -> Option<u32> {
        if original_seq_id == 0 {
            return Some(0);
        }
        if let Some(assigned) = trace_seq_map.get(&original_seq_id) {
            return Some(*assigned);
        }
        if trace_seq_map.len() >= MAX_SEQUENCES_PER_TRACE || self.next_seq_id == 0 {
            return None;
        }
        let assigned = self.next_seq_id;
        self.next_seq_id = self.next_seq_id.wrapping_add(1);
        trace_seq_map.insert(original_seq_id, assigned);
        Some(assigned)
    }
}

/// `zlib`'s gzip compression, which the merger needs for
/// [`gzip_compress_perfetto_trace`]. The implementation must write a gzip
/// stream (with the gzip header and trailer, as `deflateInit2` with
/// `MAX_WBITS + 16` does), with the default compression level.
pub trait GzipCompressor {
    /// Compresses `data` into one gzip stream. `None` if compression fails.
    fn gzip_compress(&self, data: &[u8]) -> Option<Vec<u8>>;
}

/// `GzipCompressPerfettoTrace`: gzip-compresses serialized `.pftrace` bytes into
/// `.pftrace.gz` format. Returns `None` if `max_output_bytes` is zero, if the
/// size of `trace_bytes` does not fit the 32-bit size of a gzip trailer, if the
/// compression fails, or if the compressed output is larger than
/// `max_output_bytes`.
pub fn gzip_compress_perfetto_trace(
    compressor: &impl GzipCompressor,
    trace_bytes: &[u8],
    max_output_bytes: usize,
) -> Option<Vec<u8>> {
    if max_output_bytes == 0 || u32::try_from(trace_bytes.len()).is_err() {
        return None;
    }
    let compressed = compressor.gzip_compress(trace_bytes)?;
    if compressed.len() > max_output_bytes {
        return None;
    }
    Some(compressed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_max_is_128_mib() {
        assert_eq!(DEFAULT_MAX_MERGED_PERFETTO_TRACE_BYTES, 128 * 1024 * 1024);
        assert_eq!(
            PerfettoTraceMergeOptions::default().max_output_bytes,
            128 * 1024 * 1024
        );
    }

    #[test]
    fn var_int_encodes_base_128() {
        let mut out = Vec::new();
        append_var_int(0, &mut out);
        append_var_int(127, &mut out);
        append_var_int(128, &mut out);
        append_var_int(300, &mut out);
        assert_eq!(out, vec![0x00, 0x7f, 0x80, 0x01, 0xac, 0x02]);
    }

    #[test]
    fn var_int_field_writes_tag_then_value() {
        let mut out = Vec::new();
        append_var_int_field(10, 5, &mut out);
        // Field 10 with wire type 0 is the tag 80, which is 0x50.
        assert_eq!(out, vec![0x50, 0x05]);
    }

    #[test]
    fn trace_packet_is_length_delimited_field_one() {
        let mut out = Vec::new();
        assert!(append_trace_packet(b"abc", 100, &mut out));
        assert_eq!(out, vec![0x0a, 0x03, b'a', b'b', b'c']);
    }

    #[test]
    fn trace_packet_refused_when_it_would_exceed_the_limit() {
        let mut out = vec![0u8; 3];
        // The header is two bytes and the payload is three, so the packet needs
        // five bytes beyond the three that are there: 3 + 5 = 8.
        assert!(!append_trace_packet(b"abc", 7, &mut out));
        assert_eq!(out.len(), 3);
        assert!(append_trace_packet(b"abc", 8, &mut out));
        assert_eq!(out.len(), 8);
    }

    #[test]
    fn remap_gives_new_ids_and_keeps_zero() {
        let mut alloc = SequenceAllocState::default();
        let mut map = HashMap::new();
        assert_eq!(alloc.remap(0, &mut map), Some(0));
        assert_eq!(alloc.remap(42, &mut map), Some(1));
        assert_eq!(alloc.remap(7, &mut map), Some(2));
        assert_eq!(alloc.remap(42, &mut map), Some(1));

        // Another trace gets new numbers, so the ids never collide.
        let mut other_map = HashMap::new();
        assert_eq!(alloc.remap(42, &mut other_map), Some(3));
    }

    #[test]
    fn remap_refuses_too_many_sequences_in_one_trace() {
        let mut alloc = SequenceAllocState::default();
        let mut map = HashMap::new();
        for id in 1..=MAX_SEQUENCES_PER_TRACE as u32 {
            assert!(alloc.remap(id, &mut map).is_some());
        }
        assert_eq!(alloc.remap(u32::MAX, &mut map), None);
        // A sequence that is already mapped is still given its number.
        assert_eq!(alloc.remap(1, &mut map), Some(1));
    }

    /// A compressor that returns a fixed output, for the size checks.
    struct FixedCompressor(Option<Vec<u8>>);

    impl GzipCompressor for FixedCompressor {
        fn gzip_compress(&self, _data: &[u8]) -> Option<Vec<u8>> {
            self.0.clone()
        }
    }

    #[test]
    fn gzip_refuses_zero_limit_and_failed_compression() {
        let ok = FixedCompressor(Some(vec![1, 2, 3]));
        assert_eq!(gzip_compress_perfetto_trace(&ok, b"x", 0), None);
        let failed = FixedCompressor(None);
        assert_eq!(gzip_compress_perfetto_trace(&failed, b"x", 10), None);
    }

    #[test]
    fn gzip_refuses_output_over_the_limit() {
        let big = FixedCompressor(Some(vec![0; 10]));
        assert_eq!(gzip_compress_perfetto_trace(&big, b"x", 9), None);
        assert_eq!(
            gzip_compress_perfetto_trace(&big, b"x", 10),
            Some(vec![0; 10])
        );
    }
}
