// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/bit_reader.h` and `bit_reader.cc`.
//!
//! [`BitReader`] reads bits from a byte slice, most significant bit first.
//! It keeps two 64-bit registers: `reg` holds the bits that are read next,
//! and `reg_next` holds the bytes after them. A read that runs past the end of
//! the data fails, and every later read fails too, unless it reads zero bits.

/// The number of bits in a byte.
const BITS_PER_BYTE: usize = 8;

/// The number of bits in a register.
const REG_WIDTH_IN_BITS: usize = 64;

/// The unsigned integer types that [`BitReader::read_bits`] can fill. The C++
/// template takes `base::bits::UnsignedInteger`. Values are truncated to the
/// width of the type, as `static_cast` does in C++.
pub trait BitInt: Copy {
    /// Converts `value` to this type, keeping the low bits.
    fn from_bits(value: u64) -> Self;
}

macro_rules! impl_bit_int {
    ($($t:ty),*) => {
        $(
            impl BitInt for $t {
                #[inline]
                fn from_bits(value: u64) -> Self {
                    value as $t
                }
            }
        )*
    };
}

impl_bit_int!(u8, u16, u32, u64, usize);

/// Reads bits from a byte slice. The C++ `media::BitReader`.
#[derive(Debug)]
pub struct BitReader<'a> {
    /// Total number of bytes that was initially passed to the reader.
    initial_size: usize,
    /// The next unread bytes of the stream.
    data: &'a [u8],
    /// Number of bits read so far.
    bits_read: usize,
    /// Number of bits in `reg` that have not been consumed yet. Bits are
    /// consumed from the MSB to the LSB.
    nbits: usize,
    reg: u64,
    /// Number of bits in `reg_next` that have not been consumed yet.
    nbits_next: usize,
    reg_next: u64,
}

impl<'a> BitReader<'a> {
    /// Creates a reader over `data`.
    pub fn new(data: &'a [u8]) -> Self {
        BitReader {
            initial_size: data.len(),
            data,
            bits_read: 0,
            nbits: 0,
            reg: 0,
            nbits_next: 0,
            reg_next: 0,
        }
    }

    /// Reads `num_bits` next bits from the stream into `out`. The first bit
    /// read is at position `num_bits` in `out`; the higher bits of `out` are
    /// set to zero. Returns false if there are not enough bits in the stream.
    /// After a false return, later reads fail, unless they read zero bits.
    ///
    /// `num_bits` must not be larger than the width of `T`. The C++ `DCHECK`
    /// is a `debug_assert` here. A `num_bits` above 64 returns false in every
    /// build, where C++ has undefined behaviour.
    #[must_use]
    pub fn read_bits<T: BitInt>(&mut self, num_bits: usize, out: &mut T) -> bool {
        debug_assert!(num_bits <= std::mem::size_of::<T>() * 8);
        let mut temp = 0u64;
        let ret = self.read_bits_internal(num_bits, &mut temp);
        if ret {
            *out = T::from_bits(temp);
        }
        ret
    }

    /// Reads one bit into `out`. This is the C++ `ReadBits(1, bool*)`
    /// overload. `num_bits` must be 1.
    #[must_use]
    pub fn read_bits_to_bool(&mut self, num_bits: usize, out: &mut bool) -> bool {
        debug_assert_eq!(num_bits, 1);
        self.read_flag(out)
    }

    /// Reads one bit from the stream into `flag`. Returns false if there are no
    /// bits left.
    #[must_use]
    pub fn read_flag(&mut self, flag: &mut bool) -> bool {
        if self.nbits == 0 && !self.refill(1) {
            return false;
        }
        *flag = (self.reg & (1u64 << (REG_WIDTH_IN_BITS - 1))) != 0;
        self.reg <<= 1;
        self.nbits -= 1;
        self.bits_read += 1;
        true
    }

    /// Reads `num_bits` of binary data into `out`. `num_bits` must be a
    /// multiple of 8. Reads one byte at a time, so `out` never holds more
    /// bytes than the stream gave. If false is returned, `out` may not be
    /// valid.
    #[must_use]
    pub fn read_string(&mut self, num_bits: usize, out: &mut Vec<u8>) -> bool {
        debug_assert_eq!(num_bits % BITS_PER_BYTE, 0);
        let num_bytes = num_bits / BITS_PER_BYTE;
        out.clear();
        for _ in 0..num_bytes {
            let mut byte = 0u8;
            if !self.read_bits(BITS_PER_BYTE, &mut byte) {
                return false;
            }
            out.push(byte);
        }
        true
    }

    /// Reads binary data into `out`, one byte at a time. If false is
    /// returned, `out` may not be valid.
    #[must_use]
    pub fn read_span(&mut self, out: &mut [u8]) -> bool {
        for byte in out.iter_mut() {
            if !self.read_bits(BITS_PER_BYTE, byte) {
                return false;
            }
        }
        true
    }

    /// Skips `num_bits` next bits. Returns false if there are not enough bits
    /// in the stream. After a false return, later reads fail, unless they
    /// read zero bits.
    pub fn skip_bits(&mut self, num_bits: usize) -> bool {
        let mut num_bits = num_bits;
        let remaining_bits = self.nbits + self.nbits_next;
        if remaining_bits >= num_bits {
            return self.skip_bits_small(num_bits);
        }

        // Skip first the remaining available bits.
        num_bits -= remaining_bits;
        self.bits_read += remaining_bits;
        self.nbits = 0;
        self.reg = 0;
        self.nbits_next = 0;
        self.reg_next = 0;

        // Next, skip an integer number of bytes.
        if num_bits > 0 {
            let nbytes = num_bits / BITS_PER_BYTE;
            let window_len = self.get_bytes(nbytes).len();
            if window_len < nbytes {
                // Some bytes were consumed.
                self.bits_read += BITS_PER_BYTE * window_len;
                return false;
            }
            num_bits -= BITS_PER_BYTE * nbytes;
            self.bits_read += BITS_PER_BYTE * nbytes;
        }

        // Skip the remaining bits.
        self.skip_bits_small(num_bits)
    }

    /// The number of bits that can still be read.
    pub fn bits_available(&self) -> usize {
        self.initial_size * BITS_PER_BYTE - self.bits_read()
    }

    /// The number of bits read so far.
    pub fn bits_read(&self) -> usize {
        self.bits_read
    }

    /// Skips bits in steps of at most one register. Returns false if there are
    /// not enough bits.
    fn skip_bits_small(&mut self, num_bits: usize) -> bool {
        let mut num_bits = num_bits;
        let mut dummy = 0u64;
        while num_bits >= REG_WIDTH_IN_BITS {
            if !self.read_bits_internal(REG_WIDTH_IN_BITS, &mut dummy) {
                return false;
            }
            num_bits -= REG_WIDTH_IN_BITS;
        }
        self.read_bits_internal(num_bits, &mut dummy)
    }

    /// Reads `num_bits` bits into `out`, with the value in the low bits.
    fn read_bits_internal(&mut self, num_bits: usize, out: &mut u64) -> bool {
        if num_bits == 0 {
            *out = 0;
            return true;
        }
        if num_bits > REG_WIDTH_IN_BITS {
            // The C++ code reads past the register here, which is undefined.
            debug_assert!(false, "num_bits is larger than 64");
            *out = 0;
            return false;
        }
        if num_bits > self.nbits && !self.refill(num_bits) {
            // Any later read must fail, so empty the current register.
            self.nbits = 0;
            self.reg = 0;
            *out = 0;
            return false;
        }

        self.bits_read += num_bits;
        if num_bits == REG_WIDTH_IN_BITS {
            // Shifting a 64-bit value by 64 is not defined, so take it here.
            *out = self.reg;
            self.reg = 0;
            self.nbits = 0;
            return true;
        }
        *out = self.reg >> (REG_WIDTH_IN_BITS - num_bits);
        self.reg <<= num_bits;
        self.nbits -= num_bits;
        true
    }

    /// Refills the registers so that at least `min_nbits` bits are available.
    /// Returns true if that many bits are available after the refill.
    fn refill(&mut self, min_nbits: usize) -> bool {
        debug_assert!(min_nbits <= REG_WIDTH_IN_BITS);

        // Move bits from the next register to the current one.
        self.refill_current_register();
        if min_nbits <= self.nbits {
            return true;
        }

        debug_assert_eq!(self.nbits_next, 0);
        debug_assert_eq!(self.reg_next, 0);

        // Load up to 8 bytes into the next register.
        let window = self.get_bytes(std::mem::size_of::<u64>());
        if window.is_empty() {
            return false;
        }
        // Pad the window to 8 big-endian bytes. The register is read from
        // the MSB, so the bytes go at the front.
        let mut bytes = [0u8; 8];
        bytes[..window.len()].copy_from_slice(window);
        self.reg_next = u64::from_be_bytes(bytes);
        self.nbits_next = window.len() * BITS_PER_BYTE;

        // Move bits from the next register to the current one.
        self.refill_current_register();
        self.nbits >= min_nbits
    }

    /// Moves as many bits as fit from the next register to the current one.
    fn refill_current_register(&mut self) {
        // Nothing to do if the destination is full or the source is empty.
        if self.nbits == REG_WIDTH_IN_BITS || self.nbits_next == 0 {
            return;
        }

        self.reg |= self.reg_next >> self.nbits;
        let free_nbits = REG_WIDTH_IN_BITS - self.nbits;
        if free_nbits >= self.nbits_next {
            self.nbits += self.nbits_next;
            self.reg_next = 0;
            self.nbits_next = 0;
            return;
        }

        self.nbits += free_nbits;
        self.reg_next <<= free_nbits;
        self.nbits_next -= free_nbits;
    }

    /// Takes up to `max_nbytes` bytes from the front of the data.
    fn get_bytes(&mut self, max_nbytes: usize) -> &'a [u8] {
        let n = max_nbytes.min(self.data.len());
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        head
    }
}
