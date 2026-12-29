// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/h26x_annex_b_bitstream_builder.h` and `.cc`.
//!
//! The builder writes bits into an Annex B byte stream. Bits are collected in
//! a 64-bit register and flushed to the buffer a few bytes at a time.

use h264_parser::types::nal_unit_type;
use media_parsers_s1::h265_nalu_parser::H265Nalu;

/// Size of the bit register in bytes (`kRegByteSize`).
const REG_BYTE_SIZE: usize = 8;
/// Size of the bit register in bits (`kRegBitSize`).
const REG_BIT_SIZE: usize = REG_BYTE_SIZE * 8;
/// Bytes added to the buffer each time it runs out of space (`kGrowBytes`).
const GROW_BYTES: usize = 4096;
/// Emulation prevention byte (spec 7.3.1).
const EMULATION_BYTE: u8 = 0x03;

/// Builds an H.26x Annex B byte stream. The C++ `DCHECK_FINISHED` checks are
/// `debug_assert!`s on the state with no pending bits.
#[derive(Debug)]
pub struct H26xAnnexBBitstreamBuilder {
    /// Whether to insert emulation prevention bytes in RBSP.
    insert_emulation_prevention_bytes: bool,
    /// Whether `begin_nalu` has been called but not `finish_nalu`.
    in_nalu: bool,
    /// Unused bits left in `reg`.
    bits_left_in_reg: usize,
    /// Cache for appended bits. Bits are flushed to `data` with byte
    /// granularity.
    reg: u64,
    /// Current byte offset in `data` (points to the start of unwritten bytes).
    pos: usize,
    /// Number of bits written to `data`, including emulation prevention bytes.
    bits_in_buffer: usize,
    /// Buffer for stream data. Only the bytes before `pos` are meaningful.
    data: Vec<u8>,
}

impl H26xAnnexBBitstreamBuilder {
    /// Creates a builder. `insert_emulation_prevention_bytes` is `false` for
    /// VA-API and `true` for the D3D12 encoder.
    pub fn new(insert_emulation_prevention_bytes: bool) -> Self {
        let mut builder = Self {
            insert_emulation_prevention_bytes,
            in_nalu: false,
            bits_left_in_reg: REG_BIT_SIZE,
            reg: 0,
            pos: 0,
            bits_in_buffer: 0,
            data: Vec::new(),
        };
        builder.reset();
        builder
    }

    /// Discards all data and resets the buffer for reuse.
    pub fn reset(&mut self) {
        self.data = Vec::new();
        self.pos = 0;
        self.bits_in_buffer = 0;
        self.reg = 0;

        self.grow();

        self.bits_left_in_reg = REG_BIT_SIZE;

        self.in_nalu = false;
    }

    /// Allocates `GROW_BYTES` more bytes for the buffer. The bytes that are
    /// already written are kept.
    fn grow(&mut self) {
        self.data.resize(self.data.len() + GROW_BYTES, 0);
    }

    /// Flushes all bytes that have at least one bit cached, but not more.
    /// On `flush`, `reg` may not be full.
    ///
    /// # Panics
    ///
    /// Panics if emulation prevention is on and the cached bits are not a
    /// whole number of bytes. The C++ `CHECK` is the same.
    fn flush_reg(&mut self) {
        let bits_in_reg = REG_BIT_SIZE - self.bits_left_in_reg;
        if bits_in_reg == 0 {
            return;
        }

        let bytes_in_reg = bits_in_reg.div_ceil(8);
        // `bits_in_reg` is in 1..=64, so the shift is in 0..=63.
        self.reg <<= (REG_BIT_SIZE - bits_in_reg) as u32;

        // Convert to MSB and append as such to the stream.
        let reg_be = self.reg.to_be_bytes();

        if self.insert_emulation_prevention_bytes && self.in_nalu {
            // The EPB only works on complete bytes being flushed.
            assert_eq!(bits_in_reg % 8, 0);

            for &byte in reg_be.iter().take(bytes_in_reg) {
                // This may check the NALU header byte. The CHECK in `begin_nalu`
                // makes sure that the NALU type is not 0.
                if self.pos >= 2
                    && self.byte_at(self.pos - 2) == 0
                    && self.byte_at(self.pos - 1) == 0
                    && byte <= EMULATION_BYTE
                {
                    if self.pos + 1 > self.data.len() {
                        self.grow();
                    }
                    self.set_byte(self.pos, EMULATION_BYTE);
                    self.pos += 1;
                    self.bits_in_buffer += 8;
                }
                if self.pos + 1 > self.data.len() {
                    self.grow();
                }
                self.set_byte(self.pos, byte);
                self.pos += 1;
                self.bits_in_buffer += 8;
            }
        } else {
            // Make sure we have enough space.
            if self.pos + bytes_in_reg > self.data.len() {
                self.grow();
            }
            for (i, &byte) in reg_be.iter().take(bytes_in_reg).enumerate() {
                self.set_byte(self.pos + i, byte);
            }
            self.bits_in_buffer = self.pos * 8 + bits_in_reg;
            self.pos += bytes_in_reg;
        }

        self.reg = 0;
        self.bits_left_in_reg = REG_BIT_SIZE;
    }

    /// Returns the byte at `index`, or 0 past the end of the buffer.
    fn byte_at(&self, index: usize) -> u8 {
        self.data.get(index).copied().unwrap_or(0)
    }

    /// Stores `byte` at `index` if the buffer has room for it.
    fn set_byte(&mut self, index: usize, byte: u8) {
        if let Some(slot) = self.data.get_mut(index) {
            *slot = byte;
        }
    }

    /// Appends the low `num_bits` bits of `val`, most significant bit first.
    /// `val` is interpreted in the host endianness.
    ///
    /// # Panics
    ///
    /// Panics if `num_bits` is more than 64. The C++ `CHECK` is the same.
    pub fn append_bits(&mut self, num_bits: usize, val: u64) {
        self.append_u64(num_bits, val);
    }

    /// Appends one bit for a `bool`. `num_bits` must be 1 (`DCHECK`).
    pub fn append_bits_bool(&mut self, num_bits: usize, val: bool) {
        debug_assert_eq!(num_bits, 1);
        self.append_bool(val);
    }

    /// Appends a one-bit bool/flag value to the stream.
    pub fn append_bool(&mut self, val: bool) {
        if self.bits_left_in_reg == 0 {
            self.flush_reg();
        }

        self.reg <<= 1;
        self.reg |= u64::from(val);
        self.bits_left_in_reg -= 1;
    }

    /// Appends a signed value in Exp-Golomb code.
    pub fn append_se(&mut self, val: i32) {
        if val > 0 {
            self.append_ue((val as u32).wrapping_mul(2).wrapping_sub(1));
        } else {
            self.append_ue(0u32.wrapping_sub(val as u32).wrapping_mul(2));
        }
    }

    /// Appends an unsigned value in Exp-Golomb code.
    pub fn append_ue(&mut self, val: u32) {
        let mut num_zeros = 0usize;
        let mut v = val.wrapping_add(1);

        while v > 1 {
            v >>= 1;
            num_zeros += 1;
        }

        self.append_bits(num_zeros, 0);
        self.append_bits(num_zeros + 1, u64::from(val.wrapping_add(1)));
    }

    /// Appends `num_bits` bits from the 64-bit value `val`.
    ///
    /// # Panics
    ///
    /// Panics if `num_bits` is more than 64.
    fn append_u64(&mut self, mut num_bits: usize, val: u64) {
        assert!(num_bits <= REG_BIT_SIZE);

        while num_bits > 0 {
            if self.bits_left_in_reg == 0 {
                self.flush_reg();
            }

            let bits_to_write = num_bits.min(self.bits_left_in_reg);
            // `num_bits - bits_to_write` is at most 63 here.
            let mut val_to_write = val
                .checked_shr((num_bits - bits_to_write) as u32)
                .unwrap_or(0);
            if bits_to_write < 64 {
                val_to_write &= (1u64 << bits_to_write) - 1;
                self.reg <<= bits_to_write as u32;
                self.reg |= val_to_write;
            } else {
                self.reg = val_to_write;
            }
            num_bits -= bits_to_write;
            self.bits_left_in_reg -= bits_to_write;
        }
    }

    /// Starts a new H.264 NALU of type `nalu_type` with `nal_ref_idc`.
    /// Until `finish_nalu` is called, some bits may not be flushed into the
    /// buffer.
    ///
    /// # Panics
    ///
    /// Panics if `nalu_type` is 0. The C++ `CHECK` is the same.
    pub fn begin_nalu_h264(&mut self, nalu_type: u8, nal_ref_idc: i32) {
        debug_assert!(!self.in_nalu);
        self.debug_assert_finished();

        debug_assert!(nalu_type <= nal_unit_type::EOSTREAM || nalu_type == nal_unit_type::PREFIX);
        debug_assert!((0..=3).contains(&nal_ref_idc));

        self.append_bits(32, 0x0000_0001);
        self.flush();
        self.in_nalu = true;
        self.append_bits(1, 0); // forbidden_zero_bit
        self.append_bits(2, nal_ref_idc as u64);
        assert_ne!(nalu_type, 0);
        self.append_bits(5, u64::from(nalu_type));
    }

    /// Starts a new H.265 NALU of type `nalu_type`.
    pub fn begin_nalu_h265(&mut self, nalu_type: i32) {
        debug_assert!(!self.in_nalu);
        self.debug_assert_finished();

        debug_assert!(nalu_type <= H265Nalu::SUFFIX_SEI_NUT);

        self.append_bits(32, 0x0000_0001);
        self.flush();
        self.in_nalu = true;
        self.append_bits(1, 0); // forbidden_zero_bit
        self.append_bits(6, nalu_type as u64); // nal_unit_type
        self.append_bits(6, 0); // nuh_layer_id
        self.append_bits(3, 1); // nuh_temporal_id_plus_1
    }

    /// Finishes the current NALU. This flushes any cached bits and aligns the
    /// buffer with RBSP trailing bits. It must be called before `data` is
    /// read for the stream to be correct.
    pub fn finish_nalu(&mut self) {
        // RBSP stop one bit.
        self.append_bits(1, 1);

        // Byte-alignment zero bits.
        self.append_bits(self.bits_left_in_reg % 8, 0);

        self.flush();
        self.in_nalu = false;
    }

    /// Finishes the bit stream without RBSP trailing bits. This flushes the
    /// cached bits, for example for a packed slice header.
    pub fn flush(&mut self) {
        if self.bits_left_in_reg != REG_BIT_SIZE {
            self.flush_reg();
        }
    }

    /// Returns the number of full bytes in the stream. `finish_nalu` must be
    /// called to flush cached bits, or they are not counted.
    pub fn bytes_in_buffer(&self) -> usize {
        self.debug_assert_finished();
        self.pos
    }

    /// Returns the number of bits in the stream. `finish_nalu` or `flush` must
    /// be called to flush cached bits, or they are not counted.
    pub fn bits_in_buffer(&self) -> usize {
        self.bits_in_buffer
    }

    /// Returns the stream. `finish_nalu` must be called before this, otherwise
    /// some bits may still be cached and not in the buffer.
    pub fn data(&self) -> &[u8] {
        self.debug_assert_finished();
        self.data.get(..self.pos).unwrap_or_default()
    }

    /// The C++ `DCHECK_FINISHED`: no bits may be pending.
    fn debug_assert_finished(&self) {
        debug_assert_eq!(
            self.bits_left_in_reg, REG_BIT_SIZE,
            "Pending bits not yet written to the buffer, call finish_nalu() first."
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_PATTERN: u64 = 0xfedc_ba09_8765_4321;

    /// Reads `num_bits` bits from `ptr` as a big-endian value.
    fn get_data_from_buffer(mut ptr: &[u8], mut num_bits: u64) -> u64 {
        let mut got = 0u64;
        while num_bits > 8 {
            got |= u64::from(ptr[0]);
            num_bits -= 8;
            got <<= if num_bits > 8 { 8 } else { num_bits };
            ptr = &ptr[1..];
        }
        if num_bits > 0 {
            let temp = u64::from(ptr[0]) >> (8 - num_bits);
            got |= temp;
        }
        got
    }

    #[test]
    fn append_and_verify_bits() {
        for num_bits in 1u64..=64 {
            let mut b = H26xAnnexBBitstreamBuilder::new(false);
            let num_bytes = num_bits.div_ceil(8) as usize;

            b.append_bits(num_bits as usize, TEST_PATTERN);
            b.flush_reg();

            assert_eq!(b.bytes_in_buffer(), num_bytes, "num_bits={num_bits}");

            let got = get_data_from_buffer(b.data(), num_bits);
            let mut expected = TEST_PATTERN;
            if num_bits < 64 {
                expected &= (1u64 << num_bits) - 1;
            }
            assert_eq!(got, expected, "num_bits={num_bits}");
        }
    }

    #[test]
    fn verify_flush_and_bits_in_buffer() {
        let mut b = H26xAnnexBBitstreamBuilder::new(false);
        let num_bits = 20u64;
        let num_bytes = num_bits.div_ceil(8) as usize;

        b.append_bits(num_bits as usize, TEST_PATTERN);
        b.flush();

        assert_eq!(b.bytes_in_buffer(), num_bytes);
        assert_eq!(b.bits_in_buffer(), num_bits as usize);

        let got = get_data_from_buffer(b.data(), num_bits);
        let expected = TEST_PATTERN & ((1u64 << num_bits) - 1);
        assert_eq!(got, expected);
    }
}
