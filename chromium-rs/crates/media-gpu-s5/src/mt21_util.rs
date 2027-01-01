// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/v4l2/mt21/mt21_util.h`.
//!
//! The MT21 decompression algorithm, in a scalar version and a vector version.
//! The C++ vector version uses Arm NEON intrinsics. Here each NEON register is
//! an array of lanes, and each intrinsic is the same operation applied to every
//! lane. The shift rules of `vshlq_u32` (a signed count from the low byte, and
//! a result of zero for counts of 32 or more) are kept.
//!
//! The vector version works in one scratch memory of 4096 bytes. Each lane
//! (subblock) gets 64 bytes after a 1 KiB red zone, and the output is written
//! after them. The C++ reads past the ends of these areas into the red zones,
//! and past the end of a subblock into garbage. The port reads zero for every
//! byte outside the memory it is given, and writes outside it are dropped.
//! Valid streams do not use those bytes.
//!
//! Source and destination addresses are offsets. Each subblock holds its
//! source as a slice, and its destination as an offset into the output buffer
//! that the caller passes in.

/// `kNumOutputLanes`.
pub const NUM_OUTPUT_LANES: usize = 16;
/// `kMT21TileWidth`.
pub const MT21_TILE_WIDTH: usize = 16;
/// `kMT21TileHeight`.
pub const MT21_TILE_HEIGHT: usize = 32;
/// `kMT21TileSize`.
pub const MT21_TILE_SIZE: usize = MT21_TILE_WIDTH * MT21_TILE_HEIGHT;
/// `kMT21BlockWidth`.
pub const MT21_BLOCK_WIDTH: usize = MT21_TILE_WIDTH;
/// `kMT21BlockHeight`.
pub const MT21_BLOCK_HEIGHT: usize = MT21_TILE_HEIGHT / 4;
/// `kMT21BlockSize`.
pub const MT21_BLOCK_SIZE: usize = MT21_BLOCK_WIDTH * MT21_BLOCK_HEIGHT;
/// `kMT21SubblocksInBlock`.
pub const MT21_SUBBLOCKS_IN_BLOCK: usize = 2;
/// `kMT21SubblockWidth`.
pub const MT21_SUBBLOCK_WIDTH: usize = MT21_BLOCK_WIDTH;
/// `kMT21SubblockHeight`.
pub const MT21_SUBBLOCK_HEIGHT: usize = MT21_BLOCK_HEIGHT / MT21_SUBBLOCKS_IN_BLOCK;
/// `kMT21SubblockSize`.
pub const MT21_SUBBLOCK_SIZE: usize = MT21_SUBBLOCK_WIDTH * MT21_SUBBLOCK_HEIGHT;

/// `kMaxKValue`.
const MAX_K_VALUE: usize = 8;
/// `kGolombRiceTableLookaheadLen`.
const GOLOMB_RICE_TABLE_LOOKAHEAD_LEN: usize = 10;
/// `kGolombRiceTableSize`.
const GOLOMB_RICE_TABLE_SIZE: usize = 1 << GOLOMB_RICE_TABLE_LOOKAHEAD_LEN;
/// `kGolombRiceCacheSize`.
pub const GOLOMB_RICE_CACHE_SIZE: usize = GOLOMB_RICE_TABLE_SIZE * (MAX_K_VALUE - 1);
/// `kBitsInByte`.
const BITS_IN_BYTE: usize = 8;

/// `kMT21ScratchMemorySize`.
pub const MT21_SCRATCH_MEMORY_SIZE: usize = 4096;
/// `kMT21RedZoneSize`.
pub const MT21_RED_ZONE_SIZE: usize = 1024;
/// `kMT21YFooterAlignment`.
pub const MT21_Y_FOOTER_ALIGNMENT: usize = 4096;
/// `kMT21UVFooterAlignment`.
pub const MT21_UV_FOOTER_ALIGNMENT: usize = 2048;

/// Reads the little-endian `u32` at `index`. Bytes past the end read as zero.
fn read_u32_le(buf: &[u8], index: isize) -> u32 {
    let mut bytes = [0u8; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        if let Some(value) = usize::try_from(index + i as isize)
            .ok()
            .and_then(|at| buf.get(at))
        {
            *byte = *value;
        }
    }
    u32::from_le_bytes(bytes)
}

/// Reads the byte at `index`, or zero outside `buf`.
fn byte_at(buf: &[u8], index: isize) -> u8 {
    usize::try_from(index)
        .ok()
        .and_then(|at| buf.get(at))
        .copied()
        .unwrap_or(0)
}

/// Writes `value` at `index`. Writes outside `buf` are dropped.
fn set_byte(buf: &mut [u8], index: isize, value: u8) {
    if let Some(slot) = usize::try_from(index).ok().and_then(|at| buf.get_mut(at)) {
        *slot = value;
    }
}

/// Efficient scalar reader for MT21 bitstreams. The C++ `MT21BitstreamReader`.
///
/// The reader keeps a 64-bit accumulator and loads 4 bytes at a time. It cannot
/// read more than 32 bits at a time.
pub struct MT21BitstreamReader<'a> {
    buf: &'a [u8],
    consumed_bits: usize,
    accumulator: u64,
    byte_idx: usize,
    outstanding_reads: u8,
}

impl<'a> MT21BitstreamReader<'a> {
    /// Creates a reader over `buf`. The accumulator starts with the 8 bytes at
    /// offset 8.
    pub fn new(buf: &'a [u8]) -> Self {
        let mut bytes = [0u8; 8];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = byte_at(buf, 8 + i as isize);
        }
        Self {
            buf,
            consumed_bits: 0,
            accumulator: u64::from_le_bytes(bytes),
            byte_idx: 4,
            outstanding_reads: 0,
        }
    }

    /// Looks ahead `n` bits, without discarding them. `n` must not be 0.
    pub fn peek_n_bits(&self, n: i32) -> i32 {
        // A shift by 64 is undefined in C++. The port returns zero for it.
        let shift = (64 - n) as u32;
        self.accumulator.checked_shr(shift).unwrap_or(0) as i32
    }

    /// Discards `n` bits, and loads more bytes into the accumulator if needed.
    pub fn discard_n_bits(&mut self, n: i32) {
        let n = n as u32;
        self.accumulator = self.accumulator.checked_shl(n).unwrap_or(0);
        self.outstanding_reads = self.outstanding_reads.wrapping_add(n as u8);
        self.consumed_bits += n as usize;
        self.maybe_refill_accumulator();
    }

    /// Combined peek and discard. Returns the bits read.
    pub fn read_n_bits(&mut self, n: i32) -> i32 {
        if n == 0 {
            return 0;
        }
        let ret = self.peek_n_bits(n);
        self.discard_n_bits(n);
        ret
    }

    /// Returns the total number of bits consumed. Useful for filling in the
    /// Golomb-Rice lookup tables.
    pub fn get_consumed_bits(&self) -> usize {
        self.consumed_bits
    }

    /// Keeps the accumulator full.
    fn maybe_refill_accumulator(&mut self) {
        if self.outstanding_reads >= 32 {
            let next_dword = read_u32_le(self.buf, self.byte_idx as isize);
            self.outstanding_reads -= 32;
            self.accumulator |= u64::from(next_dword) << self.outstanding_reads;

            // Advance to the next row once the current one is used up. Rows are
            // read right to left.
            if self.byte_idx & 0xF == 0 {
                self.byte_idx += 32;
            }
            self.byte_idx = self.byte_idx.wrapping_sub(4);
        }
    }
}

/// The entry of the Golomb-Rice lookup table. The C++ `GolombRiceTableEntry`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GolombRiceTableEntry {
    /// Size of the compressed symbol. Zero marks a cache miss.
    pub in_size: i8,
    /// Value of the symbol.
    pub symbol: i8,
}

/// "Slow" method of reading a Golomb-Rice symbol. Needed for populating the
/// lookup table, and as the fallback when the symbol is not in the table.
pub fn read_golomb_rice_symbol(reader: &mut MT21BitstreamReader<'_>, k: i32) -> i32 {
    let escape_sequence_num = 7 + k;
    let mut num_ones = 0i32;
    let mut ret: i32;

    // Read the unary component.
    loop {
        let curr_bit = reader.read_n_bits(1);
        if curr_bit != 0 {
            num_ones += 1;
            if num_ones == escape_sequence_num {
                break;
            }
        } else {
            break;
        }
    }

    if num_ones == escape_sequence_num {
        // The escape sequence: switch to limited length mode.
        ret = reader.read_n_bits(8 - i32::from(k >= 4));
        ret = ret.wrapping_add(num_ones.wrapping_mul(1 << k));
    } else if num_ones != 0 {
        ret = num_ones
            .wrapping_mul(1 << k)
            .wrapping_add(reader.read_n_bits(k));
    } else {
        // A unary component of 0 has no sign bit.
        ret = reader.read_n_bits(k - 1);
        if ret != 0 {
            ret = ret.wrapping_shl(1);
            ret = ret.wrapping_add(reader.read_n_bits(1));
        }
    }

    // Map the unsigned symbol to a signed one.
    if ret & 1 != 0 {
        ret.wrapping_shr(1).wrapping_neg()
    } else {
        ret >> 1
    }
}

/// Initializes the lookup tables for all k values. `cache` must hold
/// [`GOLOMB_RICE_CACHE_SIZE`] entries.
pub fn populate_golomb_rice_cache(cache: &mut [GolombRiceTableEntry]) {
    let mut tmp_buf = [0u8; MT21_SUBBLOCK_SIZE];
    for k in 1..MAX_K_VALUE {
        let table_start = (k - 1) * GOLOMB_RICE_TABLE_SIZE;
        for lookahead_val in 0..(1usize << GOLOMB_RICE_TABLE_LOOKAHEAD_LEN) {
            // Compressed symbol size 0 indicates a cache miss.
            let mut entry = GolombRiceTableEntry {
                in_size: 0,
                symbol: 0,
            };

            // A fake subblock whose first 2 bytes hold the target value.
            tmp_buf[MT21_SUBBLOCK_WIDTH - 1] =
                (lookahead_val >> (GOLOMB_RICE_TABLE_LOOKAHEAD_LEN - BITS_IN_BYTE)) as u8;
            tmp_buf[MT21_SUBBLOCK_WIDTH - 2] = ((lookahead_val
                << (BITS_IN_BYTE - (GOLOMB_RICE_TABLE_LOOKAHEAD_LEN - BITS_IN_BYTE)))
                & 0xFF) as u8;

            let mut reader = MT21BitstreamReader::new(&tmp_buf);

            // Read a symbol. If it is small enough, it goes in the table.
            let symbol = read_golomb_rice_symbol(&mut reader, k as i32);
            if reader.get_consumed_bits() <= GOLOMB_RICE_TABLE_LOOKAHEAD_LEN {
                entry.in_size = reader.get_consumed_bits() as i8;
                entry.symbol = symbol as i8;
            }
            if let Some(slot) = cache.get_mut(table_start + lookahead_val) {
                *slot = entry;
            }
        }
    }
}

/// "Fast" method of reading a Golomb-Rice symbol. It uses a lookahead window
/// and the lookup table. It falls back to the slow method on a cache miss.
pub fn fast_read_golomb_rice_symbol(
    reader: &mut MT21BitstreamReader<'_>,
    k: i32,
    table: &[GolombRiceTableEntry],
) -> i32 {
    let lookahead_window = reader.peek_n_bits(GOLOMB_RICE_TABLE_LOOKAHEAD_LEN as i32);
    match table.get(lookahead_window as usize) {
        Some(entry) if entry.in_size != 0 => {
            reader.discard_n_bits(i32::from(entry.in_size));
            i32::from(entry.symbol)
        }
        _ => read_golomb_rice_symbol(reader, k),
    }
}

// Prediction functions for the 4 subblock regions.

/// `FirstRowPrediction`.
pub fn first_row_prediction(right: u8) -> u8 {
    right
}

/// `LastColPrediction`.
pub fn last_col_prediction(up: u8) -> u8 {
    up
}

/// `FirstColPrediction`.
pub fn first_col_prediction(up: u8, up_right: u8, right: u8) -> u8 {
    let max_up_right = up.max(right);
    let min_up_right = up.min(right);
    let horiz_grad_prediction = (i32::from(right) + (i32::from(up) - i32::from(up_right))) as u8;
    let idx = (usize::from(up_right > max_up_right) << 1) | usize::from(up_right < min_up_right);
    match idx {
        0b01 => min_up_right,
        0b10 => max_up_right,
        // 0b00 and the impossible 0b11.
        _ => horiz_grad_prediction,
    }
}

/// `BodyPrediction`.
pub fn body_prediction(up_left: u8, up: u8, up_right: u8, right: u8) -> u8 {
    let max_up_right = up.max(right);
    let min_up_right = up.min(right);
    let right_grad = (i32::from(right) + (i32::from(up) - i32::from(up_right))) as u8;
    let left_grad = (i32::from(right) + (i32::from(up) - i32::from(up_left))) as u8;
    let use_right_grad = up_right <= max_up_right && up_right >= min_up_right;
    let idx = (usize::from(use_right_grad) * 0b11)
        | (usize::from(up_left > max_up_right) << 1)
        | usize::from(up_left < min_up_right);
    match idx {
        0b00 => left_grad,
        0b01 => min_up_right,
        0b10 => max_up_right,
        _ => right_grad,
    }
}

/// A subblock of a Y plane. The C++ `MT21YSubblock`.
#[derive(Clone, Copy, Debug)]
pub struct MT21YSubblock<'a> {
    pub src: &'a [u8],
    pub dest: usize,
    pub len: usize,
}

/// A subblock of a UV plane. The C++ `MT21UVSubblock`.
#[derive(Clone, Copy, Debug)]
pub struct MT21UVSubblock<'a> {
    pub src: &'a [u8],
    pub dest: usize,
    pub len: usize,
}

/// The common part of the subblock types. The C++ `MT21Subblock` and the two
/// types that derive from it.
pub trait Mt21Subblock<'a>: Copy {
    /// True for the UV subblock type.
    const IS_UV: bool;

    /// Builds a subblock.
    fn new(src: &'a [u8], dest: usize, len: usize) -> Self;
    /// The compressed data, from the start of the subblock to the end of the
    /// source.
    fn src(&self) -> &'a [u8];
    /// The offset of the decompressed data in the output buffer.
    fn dest(&self) -> usize;
    /// The compressed length of the subblock, in bytes.
    fn len(&self) -> usize;
    /// True if the compressed length is zero.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<'a> Mt21Subblock<'a> for MT21YSubblock<'a> {
    const IS_UV: bool = false;
    fn new(src: &'a [u8], dest: usize, len: usize) -> Self {
        Self { src, dest, len }
    }
    fn src(&self) -> &'a [u8] {
        self.src
    }
    fn dest(&self) -> usize {
        self.dest
    }
    fn len(&self) -> usize {
        self.len
    }
}

impl<'a> Mt21Subblock<'a> for MT21UVSubblock<'a> {
    const IS_UV: bool = true;
    fn new(src: &'a [u8], dest: usize, len: usize) -> Self {
        Self { src, dest, len }
    }
    fn src(&self) -> &'a [u8] {
        self.src
    }
    fn dest(&self) -> usize {
        self.dest
    }
    fn len(&self) -> usize {
        self.len
    }
}

/// Core scalar decompression of one subblock of `WIDTH` by 4 pixels, written
/// to `dest` with rows of `WIDTH` bytes. The C++ `DecompressSubblock<width>`.
fn decompress_subblock<const WIDTH: usize>(
    reader: &mut MT21BitstreamReader<'_>,
    dest: &mut [u8],
    dest_off: usize,
    symbol_cache: &[GolombRiceTableEntry],
) {
    let at = |index: usize| dest_off as isize + index as isize;
    let k = reader.read_n_bits(3) + 1;
    set_byte(dest, at(WIDTH - 1), reader.read_n_bits(8) as u8);

    if k == 8 {
        // A solid colour block: every pixel equals the top right value.
        let value = byte_at(dest, at(WIDTH - 1));
        for i in 0..WIDTH * MT21_SUBBLOCK_HEIGHT {
            set_byte(dest, at(i), value);
        }
        return;
    }

    // The table for this k.
    let table_start = (k as usize - 1) * GOLOMB_RICE_TABLE_SIZE;
    let symbol_table = symbol_cache.get(table_start..).unwrap_or(&[]);

    // Pixels are processed right to left, top to bottom.
    let mut up = byte_at(dest, at(WIDTH - 1));
    let mut right = up;
    for x in (0..=WIDTH - 2).rev() {
        let curr = ((i32::from(first_row_prediction(right)))
            .wrapping_add(fast_read_golomb_rice_symbol(reader, k, symbol_table)))
            as u8;
        right = curr;
        set_byte(dest, at(x), curr);
    }
    for y in 1..MT21_SUBBLOCK_HEIGHT {
        up = byte_at(dest, at(y * WIDTH - 1));
        let curr = ((i32::from(last_col_prediction(up)))
            .wrapping_add(fast_read_golomb_rice_symbol(reader, k, symbol_table)))
            as u8;
        set_byte(dest, at(y * WIDTH + WIDTH - 1), curr);
        right = curr;
        let mut up_right = up;
        up = byte_at(dest, at(y * WIDTH - 2));
        for x in (1..=WIDTH - 2).rev() {
            let up_left = byte_at(dest, at(y * WIDTH - WIDTH + x - 1));
            let curr = ((i32::from(body_prediction(up_left, up, up_right, right)))
                .wrapping_add(fast_read_golomb_rice_symbol(reader, k, symbol_table)))
                as u8;
            set_byte(dest, at(y * WIDTH + x), curr);
            right = curr;
            up_right = up;
            up = up_left;
        }
        let first_col = (i32::from(first_col_prediction(up, up_right, right)))
            .wrapping_add(fast_read_golomb_rice_symbol(reader, k, symbol_table))
            as u8;
        set_byte(dest, at(y * WIDTH), first_col);
    }
}

/// Scalar decompression of one Y subblock. The C++ `DecompressSubblockHelper`
/// for `MT21YSubblock`.
pub fn decompress_y_subblock(
    subblock: &MT21YSubblock<'_>,
    symbol_cache: &[GolombRiceTableEntry],
    out: &mut [u8],
) {
    let mut reader = MT21BitstreamReader::new(subblock.src);
    decompress_subblock::<MT21_SUBBLOCK_WIDTH>(&mut reader, out, subblock.dest, symbol_cache);
}

/// Interleaves a U and a V subblock into a UV subblock. The C++
/// `InterleaveUVSubblock`: `dest[2i] = u[i]` and `dest[2i + 1] = v[i]`.
fn interleave_uv_subblock(src_u: &[u8], src_v: &[u8], dest_uv: &mut [u8], dest_off: usize) {
    for i in 0..MT21_SUBBLOCK_SIZE / 2 {
        set_byte(
            dest_uv,
            (dest_off + 2 * i) as isize,
            byte_at(src_u, i as isize),
        );
        set_byte(
            dest_uv,
            (dest_off + 2 * i + 1) as isize,
            byte_at(src_v, i as isize),
        );
    }
}

/// Scalar decompression of one UV subblock. The C++ `DecompressSubblockHelper`
/// for `MT21UVSubblock`.
pub fn decompress_uv_subblock(
    subblock: &MT21UVSubblock<'_>,
    symbol_cache: &[GolombRiceTableEntry],
    out: &mut [u8],
) {
    let mut reader = MT21BitstreamReader::new(subblock.src);
    let mut scratch_u = [0u8; MT21_SUBBLOCK_SIZE / 2];
    let mut scratch_v = [0u8; MT21_SUBBLOCK_SIZE / 2];
    decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }>(
        &mut reader,
        &mut scratch_v,
        0,
        symbol_cache,
    );
    decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }>(
        &mut reader,
        &mut scratch_u,
        0,
        symbol_cache,
    );
    interleave_uv_subblock(&scratch_u, &scratch_v, out, subblock.dest);
}

/// Decompresses one subblock with the scalar algorithm, for either plane.
/// The C++ `DecompressSubblockHelper` template.
pub fn decompress_subblock_helper<'a, T: Mt21Subblock<'a>>(
    subblock: T,
    symbol_cache: &[GolombRiceTableEntry],
    out: &mut [u8],
) {
    let mut reader = MT21BitstreamReader::new(subblock.src());
    if T::IS_UV {
        let mut scratch_u = [0u8; MT21_SUBBLOCK_SIZE / 2];
        let mut scratch_v = [0u8; MT21_SUBBLOCK_SIZE / 2];
        decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }>(
            &mut reader,
            &mut scratch_v,
            0,
            symbol_cache,
        );
        decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }>(
            &mut reader,
            &mut scratch_u,
            0,
            symbol_cache,
        );
        interleave_uv_subblock(&scratch_u, &scratch_v, out, subblock.dest());
    } else {
        decompress_subblock::<MT21_SUBBLOCK_WIDTH>(&mut reader, out, subblock.dest(), symbol_cache);
    }
}

// Vector (NEON) part. A vector of 4 u32 lanes, and a vector of 16 u8 lanes.

/// `uint32x4_t`.
type V32 = [u32; 4];
/// `uint8x16_t`.
type V8 = [u8; 16];

/// A comparison mask for one lane: all ones if `b`, else zero.
fn mask32(b: bool) -> u32 {
    if b {
        u32::MAX
    } else {
        0
    }
}

fn mask8(b: bool) -> u8 {
    if b {
        u8::MAX
    } else {
        0
    }
}

/// `vshlq_u32` with a signed count in each lane. The count is the low byte of
/// the lane, read as signed. A count of 32 or more gives zero.
fn shl_signed(a: u32, count: u32) -> u32 {
    let sh = i32::from(count as u8 as i8);
    if sh >= 0 {
        if sh >= 32 {
            0
        } else {
            a << sh
        }
    } else {
        let r = -sh;
        if r >= 32 {
            0
        } else {
            a >> r
        }
    }
}

fn vadd32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| a[i].wrapping_add(b[i]))
}

fn vsub32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| a[i].wrapping_sub(b[i]))
}

fn vand32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| a[i] & b[i])
}

fn vmvn32(a: V32) -> V32 {
    std::array::from_fn(|i| !a[i])
}

fn vmin32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| a[i].min(b[i]))
}

fn vclz32(a: V32) -> V32 {
    std::array::from_fn(|i| a[i].leading_zeros())
}

fn vceq32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| mask32(a[i] == b[i]))
}

fn vcle32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| mask32(a[i] <= b[i]))
}

fn vcge32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| mask32(a[i] >= b[i]))
}

fn vclt32(a: V32, b: V32) -> V32 {
    std::array::from_fn(|i| mask32(a[i] < b[i]))
}

fn vshr32_n(a: V32, n: u32) -> V32 {
    std::array::from_fn(|i| a[i].checked_shr(n).unwrap_or(0))
}

fn vshl32_n(a: V32, n: u32) -> V32 {
    std::array::from_fn(|i| a[i].checked_shl(n).unwrap_or(0))
}

/// `vshlq_u32` with a vector of signed counts.
fn vshl32(a: V32, counts: V32) -> V32 {
    std::array::from_fn(|i| shl_signed(a[i], counts[i]))
}

fn vmin8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].min(b[i]))
}

fn vmax8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].max(b[i]))
}

fn vadd8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].wrapping_add(b[i]))
}

fn vsub8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].wrapping_sub(b[i]))
}

fn vand8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i] & b[i])
}

fn vorr8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i] | b[i])
}

fn veor8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i] ^ b[i])
}

fn vshr8_n(a: V8, n: u32) -> V8 {
    std::array::from_fn(|i| a[i].checked_shr(n).unwrap_or(0))
}

/// `vtstq_u8`: all ones in the lanes where `a & b` is not zero.
fn vtst8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| mask8(a[i] & b[i] != 0))
}

fn vcgt8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| mask8(a[i] > b[i]))
}

fn vclt8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| mask8(a[i] < b[i]))
}

fn vcle8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| mask8(a[i] <= b[i]))
}

fn vcge8(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| mask8(a[i] >= b[i]))
}

/// `vbslq_u8`: takes the bits of `a` where `mask` is set, and of `b` elsewhere.
fn vbsl8(mask: V8, a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| (mask[i] & a[i]) | (!mask[i] & b[i]))
}

/// `NarrowToU8`: the low byte of each of the 16 lanes, from `vec1` first.
fn narrow_to_u8(vec1: V32, vec2: V32, vec3: V32, vec4: V32) -> V8 {
    let parts = [vec1, vec2, vec3, vec4];
    std::array::from_fn(|i| parts[i / 4][i % 4] as u8)
}

/// Loads the 4 bytes at `ptr` as a `u32`, the C++ `LoadUnalignedDword`.
fn load_unaligned_dword(mem: &[u8], ptr: isize) -> u32 {
    read_u32_le(mem, ptr)
}

/// Loads 16 bytes at `addr`, the C++ `vld1q_u8`.
fn vld1q_u8(mem: &[u8], addr: isize) -> V8 {
    std::array::from_fn(|i| byte_at(mem, addr + i as isize))
}

/// Stores 16 bytes at `addr`, the C++ `vst1q_u8`.
fn vst1q_u8(mem: &mut [u8], addr: isize, value: V8) {
    for (i, byte) in value.iter().enumerate() {
        set_byte(mem, addr + i as isize, *byte);
    }
}

/// Helpful utility for managing the accumulator. Discards `discard_size` bits
/// of lane `i` and loads in more bytes as needed. The C++
/// `VectorManageAccumulator`.
#[allow(clippy::needless_range_loop)]
fn vector_manage_accumulator(
    accumulator: &mut [V32; 4],
    outstanding_reads: &mut [V32; 4],
    discard_size: V32,
    i: usize,
    compressed_ptr: &mut [isize; NUM_OUTPUT_LANES],
    mem: &[u8],
) {
    // A fresh dword is always loaded, which is slower but vectorises well.
    outstanding_reads[i] = vadd32(outstanding_reads[i], discard_size);
    let offsets = vshr32_n(outstanding_reads[i], 3);
    for j in 0..4 {
        compressed_ptr[i * 4 + j] -= offsets[j] as isize;
    }
    outstanding_reads[i] = vand32(outstanding_reads[i], [7; 4]);
    for j in 0..4 {
        accumulator[i][j] = load_unaligned_dword(mem, compressed_ptr[i * 4 + j]);
    }
    accumulator[i] = vshl32(accumulator[i], outstanding_reads[i]);
}

/// Golomb-Rice decompression of 16 lanes at once. The C++
/// `VectorReadGolombRiceSymbol`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn vector_read_golomb_rice_symbol(
    accumulator: &mut [V32; 4],
    outstanding_reads: &mut [V32; 4],
    escape_codes: &[V32; 4],
    escape_binary_len_diff: &[V32; 4],
    k_vals: &[V32; 4],
    dword_solid_color_mask: &[V32; 4],
    compressed_ptr: &mut [isize; NUM_OUTPUT_LANES],
    mem: &[u8],
) -> V8 {
    // leading_ones = min(count_leading_zero(~accumulator), escape_codes)
    // escape_lanes = leading_ones == escape_codes
    let mut leading_ones = [[0u32; 4]; 4];
    let mut escape_lanes = [[0u32; 4]; 4];
    for i in 0..4 {
        leading_ones[i] = vmin32(vclz32(vmvn32(accumulator[i])), escape_codes[i]);
        escape_lanes[i] = vceq32(leading_ones[i], escape_codes[i]);
    }

    // binary_len = k + (escape_lanes & (8 - k))
    // unary_len = leading_ones + !escape_lanes
    let mut binary_len = [[0u32; 4]; 4];
    let mut unary_len = [[0u32; 4]; 4];
    for i in 0..4 {
        binary_len[i] = vadd32(
            k_vals[i],
            vand32(escape_lanes[i], escape_binary_len_diff[i]),
        );
        unary_len[i] = vadd32(leading_ones[i], vand32([1; 4], vmvn32(escape_lanes[i])));
    }

    // output = (leading_ones << k) + ((accumulator << unary_len) >> (32 - binary_len))
    let mut dword_output = [[0u32; 4]; 4];
    for i in 0..4 {
        let shifted = vshl32(accumulator[i], unary_len[i]);
        let right_count = vsub32(binary_len[i], [32; 4]);
        dword_output[i] = vadd32(
            vshl32(leading_ones[i], k_vals[i]),
            vshl32(shifted, right_count),
        );
    }

    // total_len = unary_len + binary_len - (output <= 1), and 0 outside the
    // solid colour lanes.
    let mut total_len = [[0u32; 4]; 4];
    for i in 0..4 {
        total_len[i] = vsub32(
            vadd32(unary_len[i], binary_len[i]),
            vand32([1; 4], vcle32(dword_output[i], [1; 4])),
        );
        total_len[i] = vand32(total_len[i], dword_solid_color_mask[i]);
    }

    // Handle the accumulator.
    for i in 0..4 {
        vector_manage_accumulator(
            accumulator,
            outstanding_reads,
            total_len[i],
            i,
            compressed_ptr,
            mem,
        );
    }

    // output = (output / 2) * (output % 2 ? -1 : 1), by two's complement.
    let output = narrow_to_u8(
        dword_output[0],
        dword_output[1],
        dword_output[2],
        dword_output[3],
    );
    let negative_lanes = vand8(output, [1; 16]);
    vadd8(
        veor8(vshr8_n(output, 1), vtst8(negative_lanes, negative_lanes)),
        negative_lanes,
    )
}

/// Initializes the accumulator with the first 4 bytes of the data. The C++
/// `VectorInitializeAccumulator`.
fn vector_initialize_accumulator(
    accumulator: &mut [V32; 4],
    compressed_ptr: &[isize; NUM_OUTPUT_LANES],
    mem: &[u8],
) {
    for i in 0..4 {
        for j in 0..4 {
            accumulator[i][j] = load_unaligned_dword(mem, compressed_ptr[i * 4 + j]);
        }
    }
}

/// Reads the 11 bit header of the compressed data, and sets up the vectors.
/// Returns the top right pixel of each lane. The C++
/// `VectorReadCompressedHeader`.
#[allow(clippy::too_many_arguments)]
fn vector_read_compressed_header(
    accumulator: &mut [V32; 4],
    outstanding_reads: &mut [V32; 4],
    escape_codes: &mut [V32; 4],
    escape_binary_len_diff: &mut [V32; 4],
    k_vals: &mut [V32; 4],
    dword_solid_color_mask: &mut [V32; 4],
    solid_color_mask: &mut V8,
    compressed_ptr: &mut [isize; NUM_OUTPUT_LANES],
    mem: &[u8],
) -> V8 {
    // k = (accumulator >> 29) + 1
    for i in 0..4 {
        k_vals[i] = vadd32(vshr32_n(accumulator[i], 32 - 3), [1; 4]);
    }

    // escape_codes = k + 7
    for i in 0..4 {
        escape_codes[i] = vadd32(k_vals[i], [7; 4]);
    }

    // escaped_binary_len_diff = 8 - k - (k >= 4)
    for i in 0..4 {
        escape_binary_len_diff[i] = vadd32(vsub32([8; 4], k_vals[i]), vcge32(k_vals[i], [4; 4]));
    }

    // solid_color_mask = 0xFF * (k < 8)
    for i in 0..4 {
        dword_solid_color_mask[i] = vclt32(k_vals[i], [8; 4]);
    }
    *solid_color_mask = narrow_to_u8(
        dword_solid_color_mask[0],
        dword_solid_color_mask[1],
        dword_solid_color_mask[2],
        dword_solid_color_mask[3],
    );

    // The top right pixel: accumulator <<= 3, top_right = accumulator >> 24,
    // accumulator <<= 8.
    let mut top_right = [[0u32; 4]; 4];
    for i in 0..4 {
        accumulator[i] = vshl32_n(accumulator[i], 3);
        top_right[i] = vshr32_n(accumulator[i], 24);
        accumulator[i] = vshl32_n(accumulator[i], 8);
    }

    // Shift in new bits if possible. The U subblocks are appended to the V
    // subblocks without padding, so the data may not start on a byte boundary.
    for i in 0..4 {
        vector_manage_accumulator(
            accumulator,
            outstanding_reads,
            [11; 4],
            i,
            compressed_ptr,
            mem,
        );
    }

    narrow_to_u8(top_right[0], top_right[1], top_right[2], top_right[3])
}

/// `VectorFirstRowPrediction`.
pub fn vector_first_row_prediction(right: V8) -> V8 {
    right
}

/// `VectorLastColPrediction`.
pub fn vector_last_col_prediction(up: V8) -> V8 {
    up
}

/// `VectorFirstColPrediction`.
pub fn vector_first_col_prediction(up: V8, up_right: V8, right: V8) -> V8 {
    let min_pred = vmin8(up, right);
    let max_pred = vmax8(up, right);
    let right_grad = vadd8(right, vsub8(up, up_right));
    let up_right_above_max = vcgt8(up_right, max_pred);
    let up_right_below_min = vclt8(up_right, min_pred);
    let pred = vbsl8(up_right_above_max, max_pred, min_pred);
    vbsl8(
        vorr8(up_right_above_max, up_right_below_min),
        pred,
        right_grad,
    )
}

/// `VectorBodyPrediction`.
pub fn vector_body_prediction(up_left: V8, up: V8, up_right: V8, right: V8) -> V8 {
    let min_pred = vmin8(up, right);
    let max_pred = vmax8(up, right);
    let right_grad = vadd8(right, vsub8(up, up_right));
    let left_grad = vadd8(right, vsub8(up, up_left));
    let up_left_above_max = vcgt8(up_left, max_pred);
    let up_left_below_min = vclt8(up_left, min_pred);
    let use_right_grad = vand8(vcle8(up_right, max_pred), vcge8(up_right, min_pred));
    let pred = vbsl8(up_left_above_max, max_pred, min_pred);
    let pred = vbsl8(vorr8(up_left_above_max, up_left_below_min), pred, left_grad);
    vbsl8(use_right_grad, right_grad, pred)
}

/// Gathers the compressed data of 16 subblocks into the scratch memory, with
/// each row in reverse order. The C++ `SubblockGather`.
///
/// The scratch memory is `mem`. The first red zone is skipped, and each lane
/// gets 64 bytes. `compressed_ptr[i]` ends at the last 4 bytes of its lane.
/// The subblock lengths are 16, 32, 48 or 64 bytes, and a larger length is
/// treated as 64.
#[allow(clippy::needless_range_loop)]
fn subblock_gather<'a, T: Mt21Subblock<'a>>(
    subblock_list: &[T],
    start_idx: usize,
    mem: &mut [u8],
    compressed_ptr: &mut [isize; NUM_OUTPUT_LANES],
) {
    let mut lane_base = MT21_RED_ZONE_SIZE as isize;
    for i in 0..NUM_OUTPUT_LANES {
        compressed_ptr[i] = lane_base;
        lane_base += MT21_SUBBLOCK_SIZE as isize;
        let Some(subblock) = subblock_list.get(i + start_idx) else {
            continue;
        };
        let src = subblock.src();
        let mut j = 0usize;
        let len = subblock.len().min(MT21_SUBBLOCK_SIZE);
        while j < len {
            let dst = compressed_ptr[i] + 3 * MT21_SUBBLOCK_WIDTH as isize - j as isize;
            for k in 0..MT21_SUBBLOCK_WIDTH {
                set_byte(mem, dst + k as isize, byte_at(src, (j + k) as isize));
            }
            j += MT21_SUBBLOCK_WIDTH;
        }
        compressed_ptr[i] += (MT21_SUBBLOCK_SIZE - std::mem::size_of::<u32>()) as isize;
    }
}

/// The 4x4 transposes of the 16x16 block in `src` (at `*src`) are written to
/// the 16 destinations. The C++ `SubblockTransposeScatter`.
///
/// `*src` moves back by 256 bytes. The data is read from `mem`, and written to
/// `out`. The `vtbl2_u8` of NEON keeps the index pattern of the C++ tables.
#[allow(clippy::needless_range_loop)]
fn subblock_transpose_scatter(
    mem: &[u8],
    src: &mut isize,
    out: &mut [u8],
    decompressed_ptr: &mut [usize; NUM_OUTPUT_LANES],
) {
    // load_regs[i].val[k]: the deinterleaved 4 by 4 blocks.
    let mut load_regs = [[[0u32; 4]; 4]; 4];
    for (i, regs) in load_regs.iter_mut().enumerate() {
        let base = *src + 64 * i as isize;
        let mut elements = [0u32; 16];
        for (m, element) in elements.iter_mut().enumerate() {
            *element = read_u32_le(mem, base + 4 * m as isize);
        }
        for (k, val) in regs.iter_mut().enumerate() {
            for (j, lane) in val.iter_mut().enumerate() {
                *lane = elements[4 * j + k];
            }
        }
    }

    // The source pointer moves to the next row: the loads moved it by 4 * 64,
    // and the C++ then subtracts 2 * 16 * 16, a net of -256.
    *src -= 2 * MT21_SUBBLOCK_WIDTH as isize * NUM_OUTPUT_LANES as isize - 4 * 64;

    // 4x4 transposes. Each 16 byte register becomes the bytes 0, 4, 8, 12, 1,
    // 5, 9, 13, and then 2, 6, 10, 14, 3, 7, 11, 15.
    const UPPER: [usize; 8] = [0, 4, 8, 12, 1, 5, 9, 13];
    const LOWER: [usize; 8] = [2, 6, 10, 14, 3, 7, 11, 15];
    for i in 0..16 {
        let reg = load_regs[i / 4][i % 4];
        let mut bytes = [0u8; 16];
        for (j, lane) in reg.iter().enumerate() {
            bytes[4 * j..4 * j + 4].copy_from_slice(&lane.to_le_bytes());
        }
        let mut new_bytes = [0u8; 16];
        for (j, &idx) in UPPER.iter().enumerate() {
            new_bytes[j] = bytes[idx];
        }
        for (j, &idx) in LOWER.iter().enumerate() {
            new_bytes[8 + j] = bytes[idx];
        }
        for (j, lane) in load_regs[i / 4][i % 4].iter_mut().enumerate() {
            *lane = u32::from_le_bytes([
                new_bytes[4 * j],
                new_bytes[4 * j + 1],
                new_bytes[4 * j + 2],
                new_bytes[4 * j + 3],
            ]);
        }
    }

    // Rearrange the 4x4 blocks: store[i / 4].val[i % 4] = load[i % 4].val[i / 4].
    let mut store_regs = [[[0u32; 4]; 4]; 4];
    for (g, group) in store_regs.iter_mut().enumerate() {
        for (k, val) in group.iter_mut().enumerate() {
            *val = load_regs[k][g];
        }
    }

    // vst4q_lane_u32: lane L of the four vectors of group g, into destination
    // g * 4 + L, as 16 bytes.
    for (k, dest) in decompressed_ptr.iter().enumerate() {
        let (g, lane) = (k / 4, k % 4);
        for m in 0..4 {
            let bytes = store_regs[g][m][lane].to_le_bytes();
            for (b, byte) in bytes.iter().enumerate() {
                set_byte(out, (*dest + 4 * m + b) as isize, *byte);
            }
        }
    }
}

/// Decompresses one block of lanes, `WIDTH` pixels wide and `STRIDE` bytes per
/// row. UV subblocks are half as wide and skip every other pixel. The C++
/// `VectorDecompressSubblock`.
#[allow(clippy::too_many_arguments)]
fn vector_decompress_subblock<const WIDTH: usize, const STRIDE: usize>(
    compressed_ptr: &mut [isize; NUM_OUTPUT_LANES],
    mut output_buf: isize,
    mem: &mut [u8],
    accumulator: &mut [V32; 4],
    outstanding_reads: &mut [V32; 4],
) {
    let pixel_distance = (STRIDE / WIDTH) as isize;
    let lanes = NUM_OUTPUT_LANES as isize;

    let mut escape_codes = [[0u32; 4]; 4];
    let mut escape_binary_len_diff = [[0u32; 4]; 4];
    let mut k_vals = [[0u32; 4]; 4];
    let mut dword_solid_color_mask = [[0u32; 4]; 4];
    let mut solid_color_mask: V8 = [0; 16];

    let mut output = vector_read_compressed_header(
        accumulator,
        outstanding_reads,
        &mut escape_codes,
        &mut escape_binary_len_diff,
        &mut k_vals,
        &mut dword_solid_color_mask,
        &mut solid_color_mask,
        compressed_ptr,
        mem,
    );
    let mut right = output;
    vst1q_u8(mem, output_buf, output);
    output_buf -= pixel_distance * lanes;

    // The first row.
    for _ in 0..WIDTH - 1 {
        let symbol = vector_read_golomb_rice_symbol(
            accumulator,
            outstanding_reads,
            &escape_codes,
            &escape_binary_len_diff,
            &k_vals,
            &dword_solid_color_mask,
            compressed_ptr,
            mem,
        );
        output = vand8(symbol, solid_color_mask);
        output = vadd8(output, vector_first_row_prediction(right));
        right = output;
        vst1q_u8(mem, output_buf, output);
        output_buf -= pixel_distance * lanes;
    }

    for _y in 1..MT21_SUBBLOCK_HEIGHT {
        // The last column.
        let mut up = vld1q_u8(mem, output_buf + STRIDE as isize * lanes);
        let symbol = vector_read_golomb_rice_symbol(
            accumulator,
            outstanding_reads,
            &escape_codes,
            &escape_binary_len_diff,
            &k_vals,
            &dword_solid_color_mask,
            compressed_ptr,
            mem,
        );
        output = vand8(symbol, solid_color_mask);
        output = vadd8(output, vector_last_col_prediction(up));
        let mut up_right = up;
        right = output;
        vst1q_u8(mem, output_buf, output);
        output_buf -= pixel_distance * lanes;

        up = vld1q_u8(mem, output_buf + STRIDE as isize * lanes);

        // The body.
        for _x in (1..=WIDTH - 2).rev() {
            let up_left = vld1q_u8(mem, output_buf + (STRIDE as isize - pixel_distance) * lanes);
            let symbol = vector_read_golomb_rice_symbol(
                accumulator,
                outstanding_reads,
                &escape_codes,
                &escape_binary_len_diff,
                &k_vals,
                &dword_solid_color_mask,
                compressed_ptr,
                mem,
            );
            output = vand8(symbol, solid_color_mask);
            output = vadd8(output, vector_body_prediction(up_left, up, up_right, right));
            right = output;
            up_right = up;
            up = up_left;
            vst1q_u8(mem, output_buf, output);
            output_buf -= pixel_distance * lanes;
        }

        // The first column.
        let symbol = vector_read_golomb_rice_symbol(
            accumulator,
            outstanding_reads,
            &escape_codes,
            &escape_binary_len_diff,
            &k_vals,
            &dword_solid_color_mask,
            compressed_ptr,
            mem,
        );
        output = vand8(symbol, solid_color_mask);
        output = vadd8(output, vector_first_col_prediction(up, up_right, right));
        vst1q_u8(mem, output_buf, output);
        output_buf -= pixel_distance * lanes;
    }
}

/// The start of the output area in the scratch memory, for the first pass.
/// The C++ `aligned_scratch + 2 * kMT21RedZoneSize + kNumOutputLanes *
/// kMT21SubblockSize - kNumOutputLanes`.
const OUTPUT_BUF_START: isize =
    (2 * MT21_RED_ZONE_SIZE + NUM_OUTPUT_LANES * MT21_SUBBLOCK_SIZE - NUM_OUTPUT_LANES) as isize;

/// Decompresses 16 subblocks of Y with the vector algorithm. The C++
/// `VectorDecompressSubblockHelper` for `MT21YSubblock`. Nothing is written if
/// `subblock_list` has fewer than `start_idx + 16` entries.
fn vector_decompress_y_helper<'a, T: Mt21Subblock<'a>>(
    subblock_list: &[T],
    start_idx: usize,
    aligned_scratch: &mut [u8],
    out: &mut [u8],
) {
    if subblock_list.len() < start_idx + NUM_OUTPUT_LANES {
        return;
    }
    let mut compressed_ptr = [0isize; NUM_OUTPUT_LANES];
    let mut decompressed_ptr = [0usize; NUM_OUTPUT_LANES];
    let mut outstanding_reads = [[0u32; 4]; 4];
    let mut accumulator = [[0u32; 4]; 4];

    subblock_gather(
        subblock_list,
        start_idx,
        aligned_scratch,
        &mut compressed_ptr,
    );
    for (i, dest) in decompressed_ptr.iter_mut().enumerate() {
        *dest = subblock_list[start_idx + i].dest();
    }

    vector_initialize_accumulator(&mut accumulator, &compressed_ptr, aligned_scratch);

    let mut output_buf = OUTPUT_BUF_START;
    vector_decompress_subblock::<MT21_SUBBLOCK_WIDTH, MT21_SUBBLOCK_WIDTH>(
        &mut compressed_ptr,
        output_buf,
        aligned_scratch,
        &mut accumulator,
        &mut outstanding_reads,
    );

    output_buf -= (NUM_OUTPUT_LANES * MT21_SUBBLOCK_WIDTH - NUM_OUTPUT_LANES) as isize;
    for _ in 0..4 {
        subblock_transpose_scatter(aligned_scratch, &mut output_buf, out, &mut decompressed_ptr);
        for dest in decompressed_ptr.iter_mut() {
            *dest += MT21_SUBBLOCK_WIDTH;
        }
    }
}

/// Decompresses 16 subblocks of UV with the vector algorithm. The C++
/// `VectorDecompressSubblockHelper` for `MT21UVSubblock`. Nothing is written if
/// `subblock_list` has fewer than `start_idx + 16` entries.
fn vector_decompress_uv_helper<'a, T: Mt21Subblock<'a>>(
    subblock_list: &[T],
    start_idx: usize,
    aligned_scratch: &mut [u8],
    out: &mut [u8],
) {
    if subblock_list.len() < start_idx + NUM_OUTPUT_LANES {
        return;
    }
    let mut compressed_ptr = [0isize; NUM_OUTPUT_LANES];
    let mut decompressed_ptr = [0usize; NUM_OUTPUT_LANES];
    let mut outstanding_reads = [[0u32; 4]; 4];
    let mut accumulator = [[0u32; 4]; 4];

    subblock_gather(
        subblock_list,
        start_idx,
        aligned_scratch,
        &mut compressed_ptr,
    );
    for (i, dest) in decompressed_ptr.iter_mut().enumerate() {
        *dest = subblock_list[start_idx + i].dest();
    }

    vector_initialize_accumulator(&mut accumulator, &compressed_ptr, aligned_scratch);

    // The U and V halves interleave: the first pass writes one half of the
    // 16 byte slots, and the second pass starts one slot lower.
    let output_buf = OUTPUT_BUF_START;
    vector_decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }, MT21_SUBBLOCK_WIDTH>(
        &mut compressed_ptr,
        output_buf,
        aligned_scratch,
        &mut accumulator,
        &mut outstanding_reads,
    );
    vector_decompress_subblock::<{ MT21_SUBBLOCK_WIDTH / 2 }, MT21_SUBBLOCK_WIDTH>(
        &mut compressed_ptr,
        output_buf - 16,
        aligned_scratch,
        &mut accumulator,
        &mut outstanding_reads,
    );

    let mut output_buf = output_buf - (16 * 16 - 16) as isize;
    for _ in 0..4 {
        subblock_transpose_scatter(aligned_scratch, &mut output_buf, out, &mut decompressed_ptr);
        for dest in decompressed_ptr.iter_mut() {
            *dest += MT21_SUBBLOCK_WIDTH;
        }
    }
}

/// Decompresses the subblocks of `subblock_list`, 16 at a time, with the
/// vector algorithm. The C++ `VectorDecompressSubblockHelper` template: the
/// Y and the UV versions are picked by `T::IS_UV`.
pub fn vector_decompress_subblock_helper<'a, T: Mt21Subblock<'a>>(
    subblock_list: &[T],
    start_idx: usize,
    aligned_scratch: &mut [u8],
    out: &mut [u8],
) {
    if T::IS_UV {
        vector_decompress_uv_helper(subblock_list, start_idx, aligned_scratch, out);
    } else {
        vector_decompress_y_helper(subblock_list, start_idx, aligned_scratch, out);
    }
}

// Footer parsing.

/// `ComputeFooterOffset`. The subtraction wraps as in C++ `size_t`.
pub fn compute_footer_offset(plane_size: usize, buf_size: usize, alignment: usize) -> usize {
    let footer_size = plane_size / MT21_BLOCK_SIZE / 2;
    buf_size.wrapping_sub(footer_size) & !(alignment.wrapping_sub(1))
}

/// `ParseBlockMetadata`: the lengths of the two subblocks of the block at
/// `block_offset`. Each length is 16 to 64 bytes. A footer byte past the end
/// reads as zero.
pub fn parse_block_metadata(footer: &[u8], block_offset: usize) -> (usize, usize) {
    // The footer packs 2-bit fields from the least significant bit: 4
    // subblocks, or 2 blocks, in each byte.
    let block_idx = block_offset / MT21_BLOCK_SIZE;
    let footer_byte = footer.get(block_idx / 2).copied().unwrap_or(0);
    let shift = (block_idx % 2) * 4;
    let subblock1_len =
        MT21_BLOCK_WIDTH * usize::from((footer_byte >> shift) & 0x3) + MT21_BLOCK_WIDTH;
    let subblock2_len =
        MT21_BLOCK_WIDTH * usize::from((footer_byte >> (shift + 2)) & 0x3) + MT21_BLOCK_WIDTH;
    (subblock1_len, subblock2_len)
}

/// `BinSubblocks`: splits the block at `block_offset` into two subblocks, and
/// puts each one in the bin for passthrough (64 bytes) or for decompression.
/// `dest` is the offset of the block in the output buffer.
pub fn bin_subblocks<'a, T: Mt21Subblock<'a>>(
    src: &'a [u8],
    footer: &[u8],
    dest: usize,
    block_offset: usize,
    subblock_bins: &mut [Vec<T>; 2],
) {
    let (subblock1_len, subblock2_len) = parse_block_metadata(footer, block_offset);
    let src1 = src.get(block_offset..).unwrap_or(&[]);
    let subblock1 = T::new(src1, dest + block_offset, subblock1_len);
    let src2 = src1.get(subblock1_len..).unwrap_or(&[]);
    let subblock2 = T::new(
        src2,
        dest + block_offset + MT21_SUBBLOCK_SIZE,
        subblock2_len,
    );
    let subblock1_type = usize::from(subblock1_len == MT21_SUBBLOCK_SIZE);
    let subblock2_type = usize::from(subblock2_len == MT21_SUBBLOCK_SIZE);

    subblock_bins[subblock1_type].push(subblock1);
    subblock_bins[subblock2_type].push(subblock2);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache() -> Vec<GolombRiceTableEntry> {
        let mut cache = vec![GolombRiceTableEntry::default(); GOLOMB_RICE_CACHE_SIZE];
        populate_golomb_rice_cache(&mut cache);
        cache
    }

    #[test]
    fn test_bitstream_reader() {
        let buf: [u8; 64] = [
            0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55,
            0x55, 0x55, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let mut reader = MT21BitstreamReader::new(&buf);

        assert_eq!(reader.read_n_bits(0), 0x00);
        assert_eq!(reader.peek_n_bits(8), 0x55);
        reader.discard_n_bits(1);
        assert_eq!(reader.read_n_bits(7), 0x55);
        reader.discard_n_bits(24);
        reader.discard_n_bits(32);
        reader.discard_n_bits(32);
        reader.discard_n_bits(32);
        assert_eq!(reader.read_n_bits(8), 0xFF);
    }

    #[test]
    fn test_read_golomb_rice_symbol() {
        let k = 2;
        let mut buf = [0u8; 64];
        // 00=0  010=1  011=-1 1000=2  11111111100000001=-18
        buf[15] = 0b0001_0011;
        buf[14] = 0b1000_1111;
        buf[13] = 0b1111_1000;
        buf[12] = 0b0000_1000;
        let mut reader = MT21BitstreamReader::new(&buf);

        assert_eq!(read_golomb_rice_symbol(&mut reader, k), 0);
        assert_eq!(read_golomb_rice_symbol(&mut reader, k), 1);
        assert_eq!(read_golomb_rice_symbol(&mut reader, k), -1);
        assert_eq!(read_golomb_rice_symbol(&mut reader, k), 2);
        assert_eq!(read_golomb_rice_symbol(&mut reader, k), -18);
    }

    #[test]
    fn test_fast_read_golomb_rice_symbol() {
        let cache = cache();
        let k = 2;
        let mut buf = [0u8; 64];
        // 00=0  010=1 011=-1 1000 = 2 11111111100000001=-18
        buf[15] = 0b0001_0011;
        buf[14] = 0b1000_1111;
        buf[13] = 0b1111_1000;
        buf[12] = 0b0000_1000;
        let mut reader = MT21BitstreamReader::new(&buf);
        let table = &cache[(k as usize - 1) * GOLOMB_RICE_TABLE_SIZE..];

        assert_ne!(cache[0].in_size, 0);
        assert_eq!(fast_read_golomb_rice_symbol(&mut reader, k, table), 0);
        assert_eq!(fast_read_golomb_rice_symbol(&mut reader, k, table), 1);
        assert_eq!(fast_read_golomb_rice_symbol(&mut reader, k, table), -1);
        assert_eq!(fast_read_golomb_rice_symbol(&mut reader, k, table), 2);
        assert_eq!(fast_read_golomb_rice_symbol(&mut reader, k, table), -18);
    }

    #[test]
    fn test_prediction_methods() {
        assert_eq!(first_row_prediction(0x80), 0x80);
        assert_eq!(last_col_prediction(0x80), 0x80);

        assert_eq!(first_col_prediction(0x80, 0x7E, 0x70), 0x72);
        assert_eq!(first_col_prediction(0x80, 0x83, 0x70), 0x80);
        assert_eq!(first_col_prediction(0x80, 0x6F, 0x70), 0x70);

        assert_eq!(body_prediction(0x81, 0x80, 0x7E, 0x70), 0x72);
        assert_eq!(body_prediction(0x7F, 0x80, 0x83, 0x70), 0x71);
        assert_eq!(body_prediction(0x82, 0x80, 0x83, 0x70), 0x80);
        assert_eq!(body_prediction(0x6F, 0x80, 0x83, 0x70), 0x70);
    }

    #[test]
    fn test_solid_color_blocks() {
        let cache = cache();
        let mut buf = [0u8; 64];
        let mut dest_buf = [0u8; 64];

        buf[15] = 0xF0;
        buf[14] = 0x1D;
        buf[13] = 0xFC;
        let y_subblock = MT21YSubblock {
            src: &buf,
            dest: 0,
            len: 0,
        };
        decompress_subblock_helper(y_subblock, &cache, &mut dest_buf);
        assert!(dest_buf.iter().all(|&v| v == 0x80));

        let uv_subblock = MT21UVSubblock {
            src: &buf,
            dest: 0,
            len: 0,
        };
        decompress_subblock_helper(uv_subblock, &cache, &mut dest_buf);
        for (i, &v) in dest_buf.iter().enumerate() {
            assert_eq!(v, if i % 2 == 1 { 0x80 } else { 0x7F }, "{i}");
        }
    }

    #[test]
    fn test_compressed_blocks() {
        let cache = cache();
        let buf: [u8; 64] = [
            0x00, 0x00, 0x40, 0x49, 0x01, 0x22, 0x29, 0x02, 0x08, 0x43, 0x41, 0x20, 0x02, 0x08,
            0x48, 0x1A, 0x00, 0x00, 0x00, 0x00, 0x20, 0x08, 0x20, 0x10, 0x80, 0x10, 0x00, 0x84,
            0x45, 0x01, 0x08, 0x1B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let expected_buf: [u8; 64] = [
            0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD3, 0xD3, 0xD3, 0xD3, 0xD3, 0xD3,
            0xD2, 0xD2, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD5, 0xD5, 0xD5, 0xD5, 0xD4, 0xD4, 0xD4,
            0xD4, 0xD4, 0xD3, 0xD3, 0xD5, 0xD5, 0xD5, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6,
            0xD6, 0xD6, 0xD6, 0xD5, 0xD5, 0xD5, 0xD6, 0xD6, 0xD7, 0xD7, 0xD7, 0xD7, 0xD8, 0xD8,
            0xD8, 0xD8, 0xD8, 0xD8, 0xD8, 0xD7, 0xD7, 0xD6,
        ];
        let mut dest_buf = [0u8; 64];

        let y_subblock = MT21YSubblock {
            src: &buf,
            dest: 0,
            len: 0,
        };
        decompress_subblock_helper(y_subblock, &cache, &mut dest_buf);
        assert_eq!(dest_buf, expected_buf);
    }

    #[test]
    fn test_vector_read_golomb_rice_symbol() {
        let mut accumulator = [[0u32; 4]; 4];
        let mut outstanding_reads = [[0u32; 4]; 4];
        let mut escape_codes = [[0u32; 4]; 4];
        let mut escape_binary_len_diff = [[0u32; 4]; 4];
        let mut k_vals = [[0u32; 4]; 4];
        let mut dword_solid_color_mask = [[0u32; 4]; 4];
        let mut solid_color_mask: V8 = [0; 16];
        let mut buf = [0u8; 64];
        // 001=(k=2)  10000000=(top_right=0x80)
        buf[63] = 0b0011_0000;
        // 00=0  010=1
        buf[62] = 0b0000_0010;
        // 011=-1  1000=2  11111111100000001=-18
        buf[61] = 0b0111_0001;
        buf[60] = 0b1111_1111;
        buf[59] = 0b0000_0001;
        let mut compressed_ptr = [60isize; NUM_OUTPUT_LANES];

        vector_initialize_accumulator(&mut accumulator, &compressed_ptr, &buf);

        let top_right = vector_read_compressed_header(
            &mut accumulator,
            &mut outstanding_reads,
            &mut escape_codes,
            &mut escape_binary_len_diff,
            &mut k_vals,
            &mut dword_solid_color_mask,
            &mut solid_color_mask,
            &mut compressed_ptr,
            &buf,
        );
        for i in 0..16 {
            assert_eq!(top_right[i], 0x80);
            assert_eq!(k_vals[i / 4][i % 4], 2);
        }

        for expected in [0i8, 1, -1, 2, -18] {
            let symbol = vector_read_golomb_rice_symbol(
                &mut accumulator,
                &mut outstanding_reads,
                &escape_codes,
                &escape_binary_len_diff,
                &k_vals,
                &dword_solid_color_mask,
                &mut compressed_ptr,
                &buf,
            );
            for lane in symbol {
                assert_eq!(lane as i8, expected);
            }
        }
    }

    #[test]
    fn test_vector_prediction_methods() {
        let pred = vector_first_row_prediction([0x80; 16]);
        assert!(pred.iter().all(|&v| v == 0x80));

        let pred = vector_last_col_prediction([0x80; 16]);
        assert!(pred.iter().all(|&v| v == 0x80));

        let pred = vector_first_col_prediction([0x80; 16], [0x7E; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x72));
        let pred = vector_first_col_prediction([0x80; 16], [0x83; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x80));
        let pred = vector_first_col_prediction([0x80; 16], [0x6F; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x70));

        let pred = vector_body_prediction([0x81; 16], [0x80; 16], [0x7E; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x72));
        let pred = vector_body_prediction([0x7F; 16], [0x80; 16], [0x83; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x71));
        let pred = vector_body_prediction([0x82; 16], [0x80; 16], [0x83; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x80));
        let pred = vector_body_prediction([0x6F; 16], [0x80; 16], [0x83; 16], [0x70; 16]);
        assert!(pred.iter().all(|&v| v == 0x70));
    }

    #[test]
    fn test_subblock_gather() {
        let buf: [u8; 64] = [
            48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 32, 33, 34, 35, 36, 37,
            38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
            28, 29, 30, 31, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        ];
        let mut scratch = [0u8; MT21_SCRATCH_MEMORY_SIZE];
        let subblock_list: Vec<MT21YSubblock> = (0..16)
            .map(|_| MT21YSubblock {
                src: &buf,
                dest: 0,
                len: 64,
            })
            .collect();
        let mut compressed_ptr = [0isize; NUM_OUTPUT_LANES];

        subblock_gather(&subblock_list, 0, &mut scratch, &mut compressed_ptr);

        for i in 0..16 {
            for j in 0..64 {
                assert_eq!(scratch[1024 + 64 * i + j], j as u8);
            }
        }
    }

    #[test]
    fn test_subblock_transpose_scatter() {
        let mut buf = [0u8; 256];
        let mut src: isize = 0;
        let mut dest_buf = [0u8; 256];
        let mut decompressed_ptr = [0usize; NUM_OUTPUT_LANES];
        for (i, dest) in decompressed_ptr.iter_mut().enumerate() {
            *dest = 16 * i;
        }
        for i in 0..16 {
            for j in 0..16 {
                buf[j * 16 + i] = (i * 16 + j) as u8;
            }
        }

        subblock_transpose_scatter(&buf, &mut src, &mut dest_buf, &mut decompressed_ptr);

        for i in 0..16 {
            for j in 0..16 {
                assert_eq!(dest_buf[i * 16 + j], (i * 16 + j) as u8);
            }
        }
    }

    #[test]
    fn test_vector_solid_color_blocks() {
        let mut buf = [0u8; 64];
        let mut dest_buf = [0u8; 64 * 16];
        let mut scratch = [0u8; MT21_SCRATCH_MEMORY_SIZE];

        buf[15] = 0xF0;
        buf[14] = 0x1D;
        buf[13] = 0xFC;
        let y_subblocks: Vec<MT21YSubblock> = (0..16)
            .map(|i| MT21YSubblock {
                src: &buf,
                dest: 64 * i,
                len: 16,
            })
            .collect();
        vector_decompress_subblock_helper(&y_subblocks, 0, &mut scratch, &mut dest_buf);
        assert!(dest_buf.iter().all(|&v| v == 0x80));

        dest_buf = [0u8; 64 * 16];
        let uv_subblocks: Vec<MT21UVSubblock> = (0..16)
            .map(|i| MT21UVSubblock {
                src: &buf,
                dest: 64 * i,
                len: 16,
            })
            .collect();
        vector_decompress_subblock_helper(&uv_subblocks, 0, &mut scratch, &mut dest_buf);
        for (i, &v) in dest_buf.iter().enumerate() {
            assert_eq!(v, if i % 2 == 1 { 0x80 } else { 0x7F }, "{i}");
        }
    }

    #[test]
    fn test_vector_compressed_blocks() {
        let buf: [u8; 64] = [
            0x00, 0x00, 0x40, 0x49, 0x01, 0x22, 0x29, 0x02, 0x08, 0x43, 0x41, 0x20, 0x02, 0x08,
            0x48, 0x1A, 0x00, 0x00, 0x00, 0x00, 0x20, 0x08, 0x20, 0x10, 0x80, 0x10, 0x00, 0x84,
            0x45, 0x01, 0x08, 0x1B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let expected_buf: [u8; 64] = [
            0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD3, 0xD3, 0xD3, 0xD3, 0xD3, 0xD3,
            0xD2, 0xD2, 0xD4, 0xD4, 0xD4, 0xD4, 0xD4, 0xD5, 0xD5, 0xD5, 0xD5, 0xD4, 0xD4, 0xD4,
            0xD4, 0xD4, 0xD3, 0xD3, 0xD5, 0xD5, 0xD5, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6,
            0xD6, 0xD6, 0xD6, 0xD5, 0xD5, 0xD5, 0xD6, 0xD6, 0xD7, 0xD7, 0xD7, 0xD7, 0xD8, 0xD8,
            0xD8, 0xD8, 0xD8, 0xD8, 0xD8, 0xD7, 0xD7, 0xD6,
        ];
        let mut dest_buf = [0u8; 64 * 16];
        let mut scratch = [0u8; MT21_SCRATCH_MEMORY_SIZE];
        let y_subblocks: Vec<MT21YSubblock> = (0..16)
            .map(|i| MT21YSubblock {
                src: &buf,
                dest: 64 * i,
                len: 16,
            })
            .collect();

        vector_decompress_subblock_helper(&y_subblocks, 0, &mut scratch, &mut dest_buf);
        for (i, &v) in dest_buf.iter().enumerate() {
            assert_eq!(v, expected_buf[i % 64], "{i}");
        }
    }

    #[test]
    fn test_subblock_binning() {
        let mut footer = [0u8; MT21_SCRATCH_MEMORY_SIZE];
        footer[0] = 0b0000_0111;
        let src = [0u8; 256];
        let mut bins: [Vec<MT21YSubblock>; 2] = [Vec::new(), Vec::new()];

        assert_eq!(
            compute_footer_offset(512, footer.len(), MT21_Y_FOOTER_ALIGNMENT),
            0
        );

        bin_subblocks(&src, &footer, 0xC0FFEE, 0, &mut bins);

        assert_eq!(bins[0].len(), 1);
        assert_eq!(bins[1].len(), 1);

        assert_eq!(bins[0][0].src.len(), src.len() - 64);
        assert_eq!(bins[0][0].dest, 0xC0FFEE + 64);
        assert_eq!(bins[0][0].len, 32);

        assert_eq!(bins[1][0].src.len(), src.len());
        assert_eq!(bins[1][0].dest, 0xC0FFEE);
        assert_eq!(bins[1][0].len, 64);
    }
}
