// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/cluster_builder.{h,cc}`: builds WebM clusters
//! from blocks, for tests of the WebM cluster parser.
//!
//! The C++ `base::HeapArray` buffer is a `Vec<u8>` here. Its contents beyond
//! `bytes_used` are zero instead of uninitialized, which is not visible through
//! the API.

use webm_parser::constants::UNKNOWN_SIZE;

const CLUSTER_HEADER: [u8; 22] = [
    0x1F, 0x43, 0xB6, 0x75, // CLUSTER ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // cluster(size = 0)
    0xE7, // Timecode ID
    0x88, // timecode(size=8)
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // timecode value
];

const SIMPLE_BLOCK_HEADER: [u8; 9] = [
    0xA3, // SimpleBlock ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // SimpleBlock(size = 0)
];

const BLOCK_GROUP_HEADER: [u8; 28] = [
    0xA0, // BlockGroup ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // BlockGroup(size = 0)
    0x9B, // BlockDuration ID
    0x88, // BlockDuration(size = 8)
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // duration
    0xA1, // Block ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // Block(size = 0)
];

const BLOCK_GROUP_HEADER_WITHOUT_BLOCK_DURATION: [u8; 18] = [
    0xA0, // BlockGroup ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // BlockGroup(size = 0)
    0xA1, // Block ID
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // Block(size = 0)
];

const BLOCK_GROUP_REFERENCE_BLOCK: [u8; 3] = [
    0xFB, // ReferenceBlock ID
    0x81, 0x00, // ReferenceBlock (size=1, value=0)
];

const BLOCK_GROUP_DISCARD_PADDING_HEADER: [u8; 2] = [
    0x75, 0xA2, // DiscardPadding ID
];

const CLUSTER_SIZE_OFFSET: usize = 4;
const CLUSTER_TIMECODE_OFFSET: usize = 14;

const SIMPLE_BLOCK_SIZE_OFFSET: usize = 1;

const BLOCK_GROUP_SIZE_OFFSET: usize = 1;
const BLOCK_GROUP_WITHOUT_BLOCK_DURATION_BLOCK_SIZE_OFFSET: usize = 10;
const BLOCK_GROUP_DURATION_OFFSET: usize = 11;
const BLOCK_GROUP_BLOCK_SIZE_OFFSET: usize = 20;

const INITIAL_BUFFER_SIZE: usize = 32768;

/// The largest discard padding that fits a one-byte EBML size (`kMaxVint1ByteSize`).
const MAX_VINT1_BYTE_SIZE: usize = 126;

/// A finished cluster: the bytes of a cluster, of which the first `bytes_used`
/// are valid.
#[derive(Debug)]
pub struct Cluster {
    data: Vec<u8>,
    bytes_used: i32,
}

impl Cluster {
    /// `Cluster(base::HeapArray<uint8_t> data, int bytes_used)`. The size of
    /// `bytes_used` might be less than the size of `data`.
    pub fn new(data: Vec<u8>, bytes_used: i32) -> Self {
        Self { data, bytes_used }
    }

    /// `bytes_used()`.
    pub fn bytes_used(&self) -> i32 {
        self.bytes_used
    }

    /// `AsSpan()`: the `bytes_used()` valid bytes of the cluster.
    ///
    /// # Panics
    ///
    /// Panics when `bytes_used` is negative (`checked_cast`), or when it is larger
    /// than the data (`first`).
    pub fn as_span(&self) -> &[u8] {
        let n = usize::try_from(self.bytes_used).expect("Cluster::AsSpan: bytes_used is negative");
        &self.data[..n]
    }
}

/// The write position of a `base::SpanWriter` over `buffer[pos..end]`.
#[derive(Clone, Copy, Debug)]
struct Region {
    pos: usize,
    end: usize,
}

impl Region {
    fn remaining(&self) -> usize {
        self.end - self.pos
    }
}

/// Builds one cluster at a time.
#[derive(Debug)]
pub struct ClusterBuilder {
    buffer: Vec<u8>,
    bytes_used: usize,
    cluster_timecode: i64,
}

impl Default for ClusterBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ClusterBuilder {
    /// `ClusterBuilder()`.
    pub fn new() -> Self {
        let mut builder = Self {
            buffer: Vec::new(),
            bytes_used: 0,
            cluster_timecode: -1,
        };
        builder.reset();
        builder
    }

    /// `SetClusterTimecode`: writes the timecode into the cluster header.
    pub fn set_cluster_timecode(&mut self, cluster_timecode: i64) {
        debug_assert_eq!(self.cluster_timecode, -1);

        self.cluster_timecode = cluster_timecode;

        // Write the timecode into the header.
        self.buffer[CLUSTER_TIMECODE_OFFSET..CLUSTER_TIMECODE_OFFSET + 8]
            .copy_from_slice(&cluster_timecode.to_be_bytes());
    }

    /// `AddSimpleBlock`: appends a SimpleBlock.
    ///
    /// # Panics
    ///
    /// Panics when the timecode delta or the flags do not fit the block format
    /// (`CHECK` in `WriteBlock`).
    pub fn add_simple_block(&mut self, track_num: i32, timecode: i64, flags: i32, data: &[u8]) {
        let block_size = data.len() + 4;
        let bytes_needed = SIMPLE_BLOCK_HEADER.len() + block_size;
        if bytes_needed > self.buffer.len() - self.bytes_used {
            self.extend_buffer(bytes_needed);
        }

        let block_offset = self.bytes_used;
        let mut writer = Region {
            pos: block_offset,
            end: block_offset + bytes_needed,
        };
        assert!(self.write_into(&mut writer, &SIMPLE_BLOCK_HEADER));
        self.update_uint64(
            block_offset + SIMPLE_BLOCK_SIZE_OFFSET,
            i64::try_from(block_size).expect("block size fits i64"),
        );
        self.write_block(&mut writer, track_num, timecode, flags, data);
        assert_eq!(writer.remaining(), 0);

        self.bytes_used += bytes_needed;
    }

    /// `AddBlockGroup`: appends a BlockGroup with a BlockDuration, and optional
    /// ReferenceBlock (for non-key frames) and DiscardPadding.
    ///
    /// # Panics
    ///
    /// Panics when the discard padding is longer than 126 bytes, or on the
    /// conditions of `add_block_group_internal`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_block_group(
        &mut self,
        track_num: i32,
        timecode: i64,
        duration: i32,
        flags: i32,
        is_key_frame: bool,
        data: &[u8],
        discard_padding: Option<&[u8]>,
    ) {
        self.add_block_group_internal(
            track_num,
            timecode,
            true,
            duration,
            flags,
            is_key_frame,
            data,
            discard_padding,
        );
    }

    /// `AddBlockGroupWithoutBlockDuration`: appends a BlockGroup with no
    /// BlockDuration.
    pub fn add_block_group_without_block_duration(
        &mut self,
        track_num: i32,
        timecode: i64,
        flags: i32,
        is_key_frame: bool,
        data: &[u8],
    ) {
        self.add_block_group_internal(
            track_num,
            timecode,
            false,
            0,
            flags,
            is_key_frame,
            data,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn add_block_group_internal(
        &mut self,
        track_num: i32,
        timecode: i64,
        include_block_duration: bool,
        duration: i32,
        flags: i32,
        is_key_frame: bool,
        data: &[u8],
        discard_padding: Option<&[u8]>,
    ) {
        const VINT1_BYTE_FLAG: u8 = 0x80;

        let block_size = data.len() + 4;
        let mut bytes_needed = block_size;
        if include_block_duration {
            bytes_needed += BLOCK_GROUP_HEADER.len();
        } else {
            bytes_needed += BLOCK_GROUP_HEADER_WITHOUT_BLOCK_DURATION.len();
        }
        if !is_key_frame {
            bytes_needed += BLOCK_GROUP_REFERENCE_BLOCK.len();
        }
        if let Some(padding) = discard_padding {
            assert!(padding.len() <= MAX_VINT1_BYTE_SIZE);
            bytes_needed += BLOCK_GROUP_DISCARD_PADDING_HEADER.len() + 1 + padding.len();
        }

        let block_group_size = bytes_needed - 9;

        if bytes_needed > self.buffer.len() - self.bytes_used {
            self.extend_buffer(bytes_needed);
        }

        let block_group_offset = self.bytes_used;
        let mut writer = Region {
            pos: block_group_offset,
            end: block_group_offset + bytes_needed,
        };
        let block_size_i64 = i64::try_from(block_size).expect("block size fits i64");
        if include_block_duration {
            assert!(self.write_into(&mut writer, &BLOCK_GROUP_HEADER));
            self.update_uint64(
                block_group_offset + BLOCK_GROUP_DURATION_OFFSET,
                i64::from(duration),
            );
            self.update_uint64(
                block_group_offset + BLOCK_GROUP_BLOCK_SIZE_OFFSET,
                block_size_i64,
            );
        } else {
            assert!(self.write_into(&mut writer, &BLOCK_GROUP_HEADER_WITHOUT_BLOCK_DURATION));
            self.update_uint64(
                block_group_offset + BLOCK_GROUP_WITHOUT_BLOCK_DURATION_BLOCK_SIZE_OFFSET,
                block_size_i64,
            );
        }

        self.update_uint64(
            block_group_offset + BLOCK_GROUP_SIZE_OFFSET,
            i64::try_from(block_group_size).expect("block group size fits i64"),
        );

        // Make sure the 4 most-significant bits are 0.
        // http://www.matroska.org/technical/specs/index.html#block_structure
        let flags = flags & 0x0f;

        self.write_block(&mut writer, track_num, timecode, flags, data);

        if !is_key_frame {
            assert!(self.write_into(&mut writer, &BLOCK_GROUP_REFERENCE_BLOCK));
        }
        if let Some(padding) = discard_padding {
            assert!(self.write_into(&mut writer, &BLOCK_GROUP_DISCARD_PADDING_HEADER));
            let size_byte = VINT1_BYTE_FLAG | (padding.len() as u8);
            assert!(self.write_into(&mut writer, &[size_byte]));
            assert!(self.write_into(&mut writer, padding));
        }
        assert_eq!(writer.remaining(), 0);

        self.bytes_used += bytes_needed;
    }

    /// `WriteBlock`: writes the block header and the data at the writer position.
    ///
    /// # Panics
    ///
    /// Panics when the timecode delta does not fit an `i16`, or when the flags do
    /// not fit a byte (`CHECK` in the C++ `checked_cast`).
    fn write_block(
        &mut self,
        writer: &mut Region,
        track_num: i32,
        timecode: i64,
        flags: i32,
        data: &[u8],
    ) {
        debug_assert!(track_num >= 0);
        debug_assert!(track_num <= 126);
        debug_assert!(flags >= 0);
        debug_assert!(flags <= 0xff);
        debug_assert_ne!(self.cluster_timecode, -1);

        let timecode_delta = timecode.wrapping_sub(self.cluster_timecode);
        debug_assert!(timecode_delta >= -32768);
        debug_assert!(timecode_delta <= 32767);

        let track_byte = (0x80 | (track_num & 0x7F)) as u8;
        assert!(self.write_into(writer, &[track_byte]));
        let delta16 = i16::try_from(timecode_delta)
            .expect("WriteBlock: timecode delta does not fit an int16");
        assert!(self.write_into(writer, &delta16.to_be_bytes()));
        let flags8 = u8::try_from(flags).expect("WriteBlock: flags do not fit a byte");
        assert!(self.write_into(writer, &[flags8]));
        assert!(self.write_into(writer, data));
    }

    /// Writes `bytes` at the writer position. Returns false when they do not fit
    /// the region (`base::SpanWriter::Write`).
    fn write_into(&mut self, writer: &mut Region, bytes: &[u8]) -> bool {
        if bytes.len() > writer.remaining() {
            return false;
        }
        self.buffer[writer.pos..writer.pos + bytes.len()].copy_from_slice(bytes);
        writer.pos += bytes.len();
        true
    }

    /// `Finish`: fills in the cluster size, and returns the cluster. The builder is
    /// then reset.
    ///
    /// # Panics
    ///
    /// Panics when no cluster timecode was set.
    pub fn finish(&mut self) -> Box<Cluster> {
        debug_assert_ne!(self.cluster_timecode, -1);

        let size = (self.bytes_used - (CLUSTER_SIZE_OFFSET + 8)) as i64;
        self.update_uint64(CLUSTER_SIZE_OFFSET, size);

        let data = std::mem::take(&mut self.buffer);
        let ret = Box::new(Cluster::new(
            data,
            i32::try_from(self.bytes_used).expect("cluster size fits an int"),
        ));
        self.reset();
        ret
    }

    /// `FinishWithUnknownSize`: returns the cluster with the size field set to
    /// the unknown-size marker. The builder is then reset.
    ///
    /// # Panics
    ///
    /// Panics when no cluster timecode was set.
    pub fn finish_with_unknown_size(&mut self) -> Box<Cluster> {
        debug_assert_ne!(self.cluster_timecode, -1);

        self.update_uint64(CLUSTER_SIZE_OFFSET, UNKNOWN_SIZE as i64);

        let data = std::mem::take(&mut self.buffer);
        let ret = Box::new(Cluster::new(
            data,
            i32::try_from(self.bytes_used).expect("cluster size fits an int"),
        ));
        self.reset();
        ret
    }

    /// `Reset`: starts an empty cluster.
    fn reset(&mut self) {
        self.buffer = vec![0u8; INITIAL_BUFFER_SIZE];
        self.buffer[..CLUSTER_HEADER.len()].copy_from_slice(&CLUSTER_HEADER);
        self.bytes_used = CLUSTER_HEADER.len();
        self.cluster_timecode = -1;
    }

    /// `ExtendBuffer`: doubles the buffer until `bytes_needed` more bytes fit.
    ///
    /// # Panics
    ///
    /// Panics when the new size overflows `usize`.
    fn extend_buffer(&mut self, bytes_needed: usize) {
        let mut new_buffer_size = self
            .buffer
            .len()
            .checked_mul(2)
            .expect("ExtendBuffer: buffer size overflows");

        while new_buffer_size - self.bytes_used < bytes_needed {
            new_buffer_size = new_buffer_size
                .checked_mul(2)
                .expect("ExtendBuffer: buffer size overflows");
        }

        let mut new_buffer = vec![0u8; new_buffer_size];
        new_buffer[..self.bytes_used].copy_from_slice(&self.buffer[..self.bytes_used]);
        self.buffer = new_buffer;
    }

    /// `UpdateUInt64`: writes the last 7 bytes of `value`, big-endian, into the
    /// 8-byte EBML size field at `offset`. The first byte, the length marker, is
    /// kept.
    ///
    /// # Panics
    ///
    /// Panics when the field runs past the end of the buffer (`DCHECK`, and the
    /// slice index).
    fn update_uint64(&mut self, offset: usize, value: i64) {
        debug_assert!(offset + 8 <= self.buffer.len());

        // Fill the last 7 bytes of size field in big-endian order.
        let bytes = value.to_be_bytes();
        self.buffer[offset + 1..offset + 8].copy_from_slice(&bytes[1..8]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cluster_bytes(cluster: &Cluster) -> Vec<u8> {
        cluster.as_span().to_vec()
    }

    #[test]
    fn empty_cluster_finish() {
        let mut builder = ClusterBuilder::new();
        builder.set_cluster_timecode(0);
        let cluster = builder.finish();
        // The header only: the size field is 22 - 12 = 10.
        assert_eq!(cluster.bytes_used(), 22);
        assert_eq!(
            cluster_bytes(&cluster),
            vec![
                0x1F, 0x43, 0xB6, 0x75, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0A, 0xE7, 0x88,
                0, 0, 0, 0, 0, 0, 0, 0,
            ]
        );
    }

    #[test]
    fn simple_block_is_written_after_header() {
        let mut builder = ClusterBuilder::new();
        builder.set_cluster_timecode(1000);
        builder.add_simple_block(1, 1005, 0x80, &[0xAA, 0xBB]);
        let cluster = builder.finish();
        let span = cluster_bytes(&cluster);
        // Simple block: ID, 8-byte size (4 + data), track, timecode delta, flags, data.
        assert_eq!(
            &span[22..],
            &[
                0xA3, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06, // header, size 6
                0x81, 0x00, 0x05, 0x80, 0xAA, 0xBB,
            ]
        );
        // Cluster size: bytes_used - 12 = 22 + 15 - 12 = 25.
        assert_eq!(span[11], 25);
        assert_eq!(&span[14..22], &1000i64.to_be_bytes());
    }

    #[test]
    fn block_group_with_reference_and_padding() {
        let mut builder = ClusterBuilder::new();
        builder.set_cluster_timecode(0);
        builder.add_block_group(2, 10, 33, 0xFF, false, &[1, 2, 3], Some(&[9u8][..]));
        let cluster = builder.finish();
        let span = cluster_bytes(&cluster);
        // Block group header (28 bytes), then the block (4 + 3 bytes), reference
        // block (3 bytes), discard padding (2 + 1 + 1 bytes): 42 bytes in all.
        assert_eq!(span.len(), 22 + 42);
        assert_eq!(span[22], 0xA0);
        // The block starts after the header, at 50, with track 2 and timecode 10.
        assert_eq!(span[50], 0x82);
        assert_eq!(&span[51..53], &[0x00, 0x0A]);
        // Flags are masked to the low 4 bits: 0xFF -> 0x0F.
        assert_eq!(span[53], 0x0F);
        assert_eq!(&span[54..57], &[1, 2, 3]);
        // Reference block: ID, size 1, value 0.
        assert_eq!(&span[57..60], &[0xFB, 0x81, 0x00]);
        // Block group size: bytes_needed - 9 = 33, in the size field at 23..31.
        assert_eq!(span[30], 33);
        // Discard padding: ID, flag 0x80 | size 1, then the padding byte.
        assert_eq!(&span[span.len() - 4..], &[0x75, 0xA2, 0x81, 0x09]);
    }
}
