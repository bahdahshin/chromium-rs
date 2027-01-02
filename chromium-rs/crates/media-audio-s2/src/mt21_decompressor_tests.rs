// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `media/gpu/v4l2/mt21/mt21_decompressor_unittest.cc`.
//!
//! The C++ test generates random compressed frames, and checks that the
//! decompressor gives back the NV12 frame that was generated. Here the random
//! numbers come from a generator with a fixed seed, and the detiling that the
//! C++ test gets from libyuv is a reference in this file.

use std::sync::{Arc, Mutex};

use ui_gfx_s1::geometry::size::Size;

use crate::mt21_decompressor::{MT21Decompressor, PlaneDetiler, ThreadAffinity};

const BITS_IN_BYTE: usize = 8;
const SUBBLOCK_WIDTH: usize = 16;
const SUBBLOCK_HEIGHT: usize = 4;
const SUBBLOCK_SIZE: usize = SUBBLOCK_WIDTH * SUBBLOCK_HEIGHT;
const BLOCK_SIZE: usize = 2 * SUBBLOCK_SIZE;
const TILE_HEIGHT: usize = 32;
const Y_FOOTER_ALIGNMENT: usize = 4096;
const UV_FOOTER_ALIGNMENT: usize = Y_FOOTER_ALIGNMENT / 2;
const TILE_WIDTH: usize = 16;

/// The number of iterations of the decompression that the C++ test times.
/// The port runs fewer, because every iteration is checked here too.
const ITERATIONS: usize = 3;

/// A small deterministic generator, in place of `base::RandInt`.
struct TestRng(u64);

impl TestRng {
    fn next_u64(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `low..=high`, as `base::RandIntInclusive`.
    fn rand_int_inclusive(&mut self, low: i32, high: i32) -> i32 {
        let span = (i64::from(high) - i64::from(low) + 1) as u64;
        (i64::from(low) + (self.next_u64() % span) as i64) as i32
    }

    fn rand_bool(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
}

/// The reference detiling of the tests. Tiles are `16` samples wide and
/// `tile_height` rows tall, and they are stored one after another in raster
/// order of tiles.
struct ReferenceDetiler;

impl PlaneDetiler for ReferenceDetiler {
    fn detile_plane(
        &self,
        src: &[u8],
        _src_stride: usize,
        dst: &mut [u8],
        dst_stride: usize,
        width: usize,
        height: usize,
        tile_height: usize,
    ) {
        let tiles_per_row = width / TILE_WIDTH;
        for y in 0..height {
            let tile_row = y / tile_height;
            let row_in_tile = y % tile_height;
            for x in 0..width {
                let tile_col = x / TILE_WIDTH;
                let col_in_tile = x % TILE_WIDTH;
                let tile_index = tile_row * tiles_per_row + tile_col;
                let src_index =
                    tile_index * TILE_WIDTH * tile_height + row_in_tile * TILE_WIDTH + col_in_tile;
                let value = src.get(src_index).copied().unwrap_or(0);
                if let Some(out) = dst.get_mut(y * dst_stride + x) {
                    *out = value;
                }
            }
        }
    }
}

/// Records the CPUs that each thread is restricted to.
#[derive(Default)]
struct RecordingAffinity {
    calls: Mutex<Vec<Vec<usize>>>,
}

impl ThreadAffinity for RecordingAffinity {
    fn set_current_thread_affinity(&self, cpus: &[usize]) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(cpus.to_vec());
        }
    }
}

/// Utility to write a compressed MT21 block. Used to generate synthetic
/// compressed frames. Bits are written into the block with OR, as the C++ does.
struct MT21BlockWriter<'a> {
    block: &'a mut [u8],
    bit_idx: usize,
}

impl<'a> MT21BlockWriter<'a> {
    fn new(block: &'a mut [u8]) -> Self {
        Self { block, bit_idx: 0 }
    }

    fn write_bit(&mut self, bit: bool) -> bool {
        let byte_idx = self.bit_idx / BITS_IN_BYTE;
        if byte_idx >= BLOCK_SIZE {
            return false;
        }
        let row = byte_idx / SUBBLOCK_WIDTH;
        let col = (SUBBLOCK_WIDTH - 1) - (byte_idx % SUBBLOCK_WIDTH);
        let index = row * SUBBLOCK_WIDTH + col;
        let shift = (BITS_IN_BYTE - 1) - (self.bit_idx % BITS_IN_BYTE);
        if let Some(byte) = self.block.get_mut(index) {
            *byte |= (u8::from(bit)) << shift;
        }
        self.bit_idx += 1;
        true
    }

    fn write_n_bits(&mut self, val: i32, n: i32) -> bool {
        for i in (0..n).rev() {
            if !self.write_bit((val >> i) & 0x1 != 0) {
                return false;
            }
        }
        true
    }

    fn pad_to_row(&mut self) {
        self.bit_idx = align_up(self.bit_idx, SUBBLOCK_WIDTH * BITS_IN_BYTE);
    }

    fn get_num_rows(&self) -> usize {
        align_up(self.bit_idx, SUBBLOCK_WIDTH * BITS_IN_BYTE) / (SUBBLOCK_WIDTH * BITS_IN_BYTE)
    }

    fn set_pos(&mut self, bit_idx: usize) {
        self.bit_idx = bit_idx;
    }

    fn get_pos(&self) -> usize {
        self.bit_idx
    }
}

fn align_up(value: usize, alignment: usize) -> usize {
    value.div_ceil(alignment) * alignment
}

/// A random number with a double sided geometric distribution. Outputs further
/// from zero are exponentially less likely.
fn geometric_random_num(rng: &mut TestRng) -> i32 {
    let uniform_random_num = rng.rand_int_inclusive(0, i32::MAX) as u32;
    let ret = uniform_random_num.leading_zeros() as i32;
    // The algorithm only gives positive numbers, so the sign is random too.
    if rng.rand_bool() {
        -ret
    } else {
        ret
    }
}

/// Encodes a value with MT21's Golomb-Rice variant.
fn golomb_rice_encode(writer: &mut MT21BlockWriter<'_>, symbol: i32, k: i32) {
    if symbol == 0 {
        writer.write_n_bits(0, k);
        return;
    }
    let base = 1 << k;
    let mut symbol = if symbol < 0 {
        symbol * -2 + 1
    } else {
        symbol * 2
    };
    let escape_sequence = 7 + k;
    if symbol / base >= escape_sequence {
        writer.write_n_bits((1 << escape_sequence) - 1, escape_sequence);
        writer.write_n_bits(
            symbol - (escape_sequence * base),
            if k >= 4 { 7 } else { 8 },
        );
        return;
    }
    while symbol >= base {
        writer.write_bit(true);
        symbol -= base;
    }
    writer.write_bit(false);
    writer.write_n_bits(symbol, k);
}

/// The unoptimized pixel prediction of the C++ test, from a copy of the
/// algorithm of the MT21 converter.
fn predict_pixel_value(subblock: &[u8], x: usize, y: usize, width: usize) -> u8 {
    let at = |xx: usize, yy: usize| -> i32 {
        i32::from(subblock.get(yy * width + xx).copied().unwrap_or(0))
    };
    let value: i32 = if y == 0 {
        at(x + 1, 0)
    } else if x == width - 1 {
        at(x, y - 1)
    } else if x == 0 {
        let up_right = at(x + 1, y - 1);
        let up = at(x, y - 1);
        let right = at(x + 1, y);
        let max_up_right = up.max(right);
        let min_up_right = up.min(right);
        if up_right <= max_up_right && up_right >= min_up_right {
            right + up - up_right
        } else if up_right > max_up_right {
            max_up_right
        } else {
            min_up_right
        }
    } else {
        let up_left = at(x - 1, y - 1);
        let up_right = at(x + 1, y - 1);
        let up = at(x, y - 1);
        let right = at(x + 1, y);
        let max_up_right = up.max(right);
        let min_up_right = up.min(right);
        if up_right <= max_up_right && up_right >= min_up_right {
            right + up - up_right
        } else if up_left <= max_up_right && up_left >= min_up_right {
            up - up_left + right
        } else if up_left >= max_up_right {
            max_up_right
        } else {
            min_up_right
        }
    };
    value as u8
}

/// Generates a random subblock of `width` samples, and encodes it. The golden
/// samples are written to `golden`.
fn generate_random_subblock(
    rng: &mut TestRng,
    writer: &mut MT21BlockWriter<'_>,
    golden: &mut [u8],
    width: usize,
) {
    const K: i32 = 1;
    let top_right = (rng.rand_int_inclusive(0, 0x7F) + 0x7F) as u8;
    if let Some(sample) = golden.get_mut(width - 1) {
        *sample = top_right;
    }
    writer.write_n_bits(K - 1, 3);
    writer.write_n_bits(i32::from(top_right), 8);
    for y in 0..SUBBLOCK_HEIGHT {
        let start_x = if y != 0 { width - 1 } else { width - 2 };
        for x in (0..=start_x).rev() {
            let random_delta = geometric_random_num(rng);
            golomb_rice_encode(writer, random_delta, K);
            let predicted = i32::from(predict_pixel_value(golden, x, y, width));
            let value = (predicted + random_delta) as u8;
            if let Some(sample) = golden.get_mut(y * width + x) {
                *sample = value;
            }
        }
    }
}

/// Generates a random Y block: two subblocks in the MT21 block `mt21_block`,
/// and their samples in `mm21_block`. Returns the lengths of the subblocks, in
/// rows.
fn generate_random_y_block(
    rng: &mut TestRng,
    mt21_block: &mut [u8],
    mm21_block: &mut [u8],
) -> (usize, usize) {
    let mut writer = MT21BlockWriter::new(mt21_block);
    // There's a chance we generate a subblock that is too entropic to compress,
    // so we just re-do until we get a good subblock.
    loop {
        writer.set_pos(0);
        generate_random_subblock(
            rng,
            &mut writer,
            &mut mm21_block[..SUBBLOCK_SIZE],
            SUBBLOCK_WIDTH,
        );
        if writer.get_num_rows() < SUBBLOCK_HEIGHT {
            break;
        }
    }
    let subblock_len1 = writer.get_num_rows();
    writer.pad_to_row();
    let bit_idx = writer.get_pos();

    loop {
        writer.set_pos(bit_idx);
        generate_random_subblock(
            rng,
            &mut writer,
            &mut mm21_block[SUBBLOCK_SIZE..2 * SUBBLOCK_SIZE],
            SUBBLOCK_WIDTH,
        );
        if writer.get_num_rows().saturating_sub(subblock_len1) < SUBBLOCK_HEIGHT {
            break;
        }
    }
    let subblock_len2 = writer.get_num_rows() - subblock_len1;
    (subblock_len1, subblock_len2)
}

/// Interleaves a U and a V subblock into a UV subblock: `dest[2i] = u[i]` and
/// `dest[2i + 1] = v[i]`.
fn interleave_uv(mm21_subblock: &mut [u8], u_subblock: &[u8], v_subblock: &[u8]) {
    for i in 0..SUBBLOCK_WIDTH * SUBBLOCK_HEIGHT / 2 {
        if let Some(out) = mm21_subblock.get_mut(2 * i) {
            *out = u_subblock.get(i).copied().unwrap_or(0);
        }
        if let Some(out) = mm21_subblock.get_mut(2 * i + 1) {
            *out = v_subblock.get(i).copied().unwrap_or(0);
        }
    }
}

/// Generates a random UV block, and returns the lengths of its subblocks.
fn generate_random_uv_block(
    rng: &mut TestRng,
    mt21_block: &mut [u8],
    mm21_block: &mut [u8],
) -> (usize, usize) {
    let mut writer = MT21BlockWriter::new(mt21_block);
    let mut v_subblock = [0u8; SUBBLOCK_WIDTH / 2 * SUBBLOCK_HEIGHT];
    let mut u_subblock = [0u8; SUBBLOCK_WIDTH / 2 * SUBBLOCK_HEIGHT];
    loop {
        writer.set_pos(0);
        generate_random_subblock(rng, &mut writer, &mut v_subblock, SUBBLOCK_WIDTH / 2);
        generate_random_subblock(rng, &mut writer, &mut u_subblock, SUBBLOCK_WIDTH / 2);
        if writer.get_num_rows() < SUBBLOCK_HEIGHT {
            break;
        }
    }
    writer.pad_to_row();
    let subblock_len1 = writer.get_num_rows();
    interleave_uv(mm21_block, &u_subblock, &v_subblock);
    let bit_idx = writer.get_pos();

    loop {
        writer.set_pos(bit_idx);
        generate_random_subblock(rng, &mut writer, &mut v_subblock, SUBBLOCK_WIDTH / 2);
        generate_random_subblock(rng, &mut writer, &mut u_subblock, SUBBLOCK_WIDTH / 2);
        if writer.get_num_rows().saturating_sub(subblock_len1) < SUBBLOCK_HEIGHT {
            break;
        }
    }
    let subblock_len2 = writer.get_num_rows() - subblock_len1;
    if let Some(second) = mm21_block.get_mut(SUBBLOCK_SIZE..) {
        interleave_uv(second, &u_subblock, &v_subblock);
    }
    (subblock_len1, subblock_len2)
}

/// Stores the two subblock lengths of a block in the footer byte, as the C++
/// test does. Each length is stored in 2 bits.
fn store_footer(footer: &mut [u8], block_index: usize, len1: usize, len2: usize) {
    let (index, bits) = (block_index / 2, block_index % 2);
    if let Some(byte) = footer.get_mut(index) {
        if bits == 0 {
            *byte |= (len1 | (len2 << 2)) as u8;
        } else {
            *byte |= ((len1 << 4) | (len2 << 6)) as u8;
        }
    }
}

/// Generates a random compressed frame: the MT21 planes and the NV12 planes
/// that they decompress to.
struct GeneratedFrame {
    mt21_y: Vec<u8>,
    mt21_uv: Vec<u8>,
    nv12_y: Vec<u8>,
    nv12_uv: Vec<u8>,
}

/// The size of an MT21 plane, the offset of its footer, and the plane. The C++
/// `AllocateMT21Plane`.
fn allocate_mt21_plane(resolution: (usize, usize), is_chroma: bool) -> (usize, usize) {
    let mut plane_size = resolution.0 * resolution.1;
    let footer_offset = if is_chroma {
        plane_size /= 2;
        align_up(plane_size, UV_FOOTER_ALIGNMENT)
    } else {
        align_up(plane_size, Y_FOOTER_ALIGNMENT)
    };
    let footer_size = align_up(plane_size / SUBBLOCK_SIZE * 2, BITS_IN_BYTE) / BITS_IN_BYTE;
    (footer_offset + footer_size, footer_offset)
}

fn generate_random_compressed_frame(
    rng: &mut TestRng,
    resolution: (usize, usize),
) -> (GeneratedFrame, usize, usize, usize, usize) {
    let (width, height) = resolution;
    let (y_size, y_footer_offset) = allocate_mt21_plane(resolution, false);
    let (uv_size, uv_footer_offset) = allocate_mt21_plane(resolution, true);
    let mut mt21_y = vec![0u8; y_size];
    let mut mt21_uv = vec![0u8; uv_size];

    // The decompressed MM21 planes, before detiling.
    let mut mm21_y = vec![0u8; width * height];
    let mut mm21_uv = vec![0u8; width * height / 2];

    for block in 0..(width * height) / BLOCK_SIZE {
        let offset = block * BLOCK_SIZE;
        let (len1, len2) = generate_random_y_block(
            rng,
            &mut mt21_y[offset..offset + BLOCK_SIZE],
            &mut mm21_y[offset..offset + BLOCK_SIZE],
        );
        let footer = &mut mt21_y[y_footer_offset..];
        store_footer(footer, block, len1 - 1, len2 - 1);
    }

    for block in 0..(width * height / 2) / BLOCK_SIZE {
        let offset = block * BLOCK_SIZE;
        let (len1, len2) = generate_random_uv_block(
            rng,
            &mut mt21_uv[offset..offset + BLOCK_SIZE],
            &mut mm21_uv[offset..offset + BLOCK_SIZE],
        );
        let footer = &mut mt21_uv[uv_footer_offset..];
        store_footer(footer, block, len1 - 1, len2 - 1);
    }

    let detiler = ReferenceDetiler;
    let mut nv12_y = vec![0u8; width * height];
    let mut nv12_uv = vec![0u8; width * height / 2];
    detiler.detile_plane(
        &mm21_y,
        width,
        &mut nv12_y,
        width,
        width,
        height,
        TILE_HEIGHT,
    );
    detiler.detile_plane(
        &mm21_uv,
        width,
        &mut nv12_uv,
        width,
        width,
        height / 2,
        TILE_HEIGHT / 2,
    );

    (
        GeneratedFrame {
            mt21_y,
            mt21_uv,
            nv12_y,
            nv12_uv,
        },
        y_size,
        uv_size,
        y_footer_offset,
        uv_footer_offset,
    )
}

/// The MT21 decompression test of the C++ file. The decompressed planes must
/// equal the generated NV12 planes.
#[test]
fn mt21_decompressor_test() {
    let resolution = (1920usize, 1088usize);
    let mut rng = TestRng(0x5eed_1234_abcd_0001);
    let (frame, y_size, uv_size, _y_footer, _uv_footer) =
        generate_random_compressed_frame(&mut rng, resolution);

    let affinity = Arc::new(RecordingAffinity::default());
    let decompressor = MT21Decompressor::new(
        Size::new(resolution.0 as i32, resolution.1 as i32),
        Arc::clone(&affinity) as Arc<dyn ThreadAffinity>,
        Arc::new(ReferenceDetiler),
    );

    let mut decompressed_y = vec![0u8; resolution.0 * resolution.1];
    let mut decompressed_uv = vec![0u8; resolution.0 * resolution.1 / 2];
    for _ in 0..ITERATIONS {
        decompressor.mt21_to_nv12(
            &frame.mt21_y,
            &frame.mt21_uv,
            y_size,
            uv_size,
            &mut decompressed_y,
            &mut decompressed_uv,
        );
    }

    assert!(decompressed_y == frame.nv12_y, "the luma plane differs");
    assert!(decompressed_uv == frame.nv12_uv, "the chroma plane differs");

    // Each thread is restricted to its group of cores: two on the little
    // cores (0 and 1) and two on the big cores (2 and 3).
    let calls = affinity.calls.lock().map(|c| c.clone()).unwrap_or_default();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls.iter().filter(|c| **c == vec![0, 1]).count(), 2);
    assert_eq!(calls.iter().filter(|c| **c == vec![2, 3]).count(), 2);
}
