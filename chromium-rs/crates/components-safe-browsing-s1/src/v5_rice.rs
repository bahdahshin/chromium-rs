// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Golomb-Rice decoding of Safe Browsing V5 hash prefixes.
//!
//! Port of `components/safe_browsing/core/browser/db/v5_rice.h` and `.cc`.
//! The C++ namespace `v5_rice_utils` is flattened into this module.

use std::fmt;
use std::ops::{Add, AddAssign, BitOr, BitOrAssign, Shl, ShlAssign, Shr, ShrAssign};

/// A 256-bit unsigned integer made of two 128-bit halves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uint256 {
    /// The least significant 128 bits.
    pub low: u128,
    /// The most significant 128 bits.
    pub high: u128,
}

impl Uint256 {
    /// Makes a value from its high and low 128-bit halves.
    pub const fn new(high: u128, low: u128) -> Self {
        Self { low, high }
    }
}

impl From<u64> for Uint256 {
    /// Corresponds to the explicit `Uint256(uint64_t v)` constructor.
    fn from(value: u64) -> Self {
        Self {
            low: u128::from(value),
            high: 0,
        }
    }
}

impl fmt::Display for Uint256 {
    /// Corresponds to `operator<<(std::ostream&, const Uint256&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.high, self.low)
    }
}

impl AddAssign for Uint256 {
    /// Wrapping addition, as in C++ `operator+=`.
    fn add_assign(&mut self, other: Self) {
        let old_low = self.low;
        self.low = self.low.wrapping_add(other.low);
        self.high = self.high.wrapping_add(other.high);
        if self.low < old_low {
            self.high = self.high.wrapping_add(1);
        }
    }
}

impl Add for Uint256 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        let mut result = self;
        result += other;
        result
    }
}

impl ShlAssign<i32> for Uint256 {
    /// # Panics
    ///
    /// Panics if `shift` is negative, like the `CHECK_GE` in C++.
    fn shl_assign(&mut self, shift: i32) {
        assert!(shift >= 0, "shift must not be negative");
        let shift = shift as u32;
        if shift == 0 {
            return;
        }
        if shift >= 256 {
            self.high = 0;
            self.low = 0;
        } else if shift >= 128 {
            self.high = self.low << (shift - 128);
            self.low = 0;
        } else {
            self.high = (self.high << shift) | (self.low >> (128 - shift));
            self.low <<= shift;
        }
    }
}

impl Shl<i32> for Uint256 {
    type Output = Self;
    fn shl(self, shift: i32) -> Self {
        let mut result = self;
        result <<= shift;
        result
    }
}

impl ShrAssign<i32> for Uint256 {
    /// # Panics
    ///
    /// Panics if `shift` is negative, like the `CHECK_GE` in C++.
    fn shr_assign(&mut self, shift: i32) {
        assert!(shift >= 0, "shift must not be negative");
        let shift = shift as u32;
        if shift == 0 {
            return;
        }
        if shift >= 256 {
            self.high = 0;
            self.low = 0;
        } else if shift >= 128 {
            self.low = self.high >> (shift - 128);
            self.high = 0;
        } else {
            self.low = (self.low >> shift) | (self.high << (128 - shift));
            self.high >>= shift;
        }
    }
}

impl Shr<i32> for Uint256 {
    type Output = Self;
    fn shr(self, shift: i32) -> Self {
        let mut result = self;
        result >>= shift;
        result
    }
}

impl BitOrAssign for Uint256 {
    fn bitor_assign(&mut self, other: Self) {
        self.high |= other.high;
        self.low |= other.low;
    }
}

impl BitOr for Uint256 {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        let mut result = self;
        result |= other;
        result
    }
}

/// Integer types that Rice decoding supports: `u32`, `u64`, `u128` and
/// [`Uint256`].
///
/// Replaces the C++ `V5TypeTraits<T>` specialisations, and the operations that
/// the C++ code applies to `T`.
pub trait V5Integer:
    Copy + Default + PartialEq + fmt::Debug + BitOr<Output = Self> + BitOrAssign
{
    /// The total number of bits in the representation of the type.
    const BIT_WIDTH: u32;
    /// The smallest Rice parameter that is valid for this type.
    const MIN_RICE_PARAMETER: i32;
    /// The largest Rice parameter that is valid for this type.
    const MAX_RICE_PARAMETER: i32;

    /// Makes a value from a `u32`, like `static_cast<T>(uint32_t)`.
    fn from_u32(value: u32) -> Self;

    /// Adds `other` with wrap-around. Returns the sum and whether it overflowed.
    fn overflowing_add_value(self, other: Self) -> (Self, bool);

    /// Shifts left by `shift` bits. A shift of `BIT_WIDTH` or more gives zero.
    fn shl_or_zero(self, shift: u32) -> Self;

    /// Appends the value in big-endian byte order (network byte order).
    fn push_big_endian_bytes(self, out: &mut Vec<u8>);
}

macro_rules! impl_v5_integer_primitive {
    ($t:ty, $width:expr, $min:expr, $max:expr) => {
        impl V5Integer for $t {
            const BIT_WIDTH: u32 = $width;
            const MIN_RICE_PARAMETER: i32 = $min;
            const MAX_RICE_PARAMETER: i32 = $max;

            fn from_u32(value: u32) -> Self {
                value as $t
            }

            fn overflowing_add_value(self, other: Self) -> (Self, bool) {
                self.overflowing_add(other)
            }

            fn shl_or_zero(self, shift: u32) -> Self {
                self.checked_shl(shift).unwrap_or(0)
            }

            fn push_big_endian_bytes(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_be_bytes());
            }
        }
    };
}

impl_v5_integer_primitive!(u32, 32, 3, 30);
impl_v5_integer_primitive!(u64, 64, 35, 62);
impl_v5_integer_primitive!(u128, 128, 99, 126);

impl V5Integer for Uint256 {
    const BIT_WIDTH: u32 = 256;
    const MIN_RICE_PARAMETER: i32 = 227;
    const MAX_RICE_PARAMETER: i32 = 254;

    fn from_u32(value: u32) -> Self {
        Self::from(u64::from(value))
    }

    fn overflowing_add_value(self, other: Self) -> (Self, bool) {
        // Mirrors the `TryAdd(Uint256, Uint256, Uint256*)` overload.
        let (low, carry) = self.low.overflowing_add(other.low);
        let mut high = self.high.wrapping_add(other.high);
        let mut overflow = high < self.high;
        if carry {
            high = high.wrapping_add(1);
            if high == 0 {
                overflow = true;
            }
        }
        (Self::new(high, low), overflow)
    }

    fn shl_or_zero(self, shift: u32) -> Self {
        if shift >= Self::BIT_WIDTH {
            return Self::default();
        }
        // `shift` is below 256, so it fits in an i32.
        self << (shift as i32)
    }

    fn push_big_endian_bytes(self, out: &mut Vec<u8>) {
        // Four 64-bit words in network order: high.high, high.low, low.high,
        // low.low.
        out.extend_from_slice(&self.high.to_be_bytes());
        out.extend_from_slice(&self.low.to_be_bytes());
    }
}

/// Safe addition with overflow detection.
///
/// Returns the sum and `true` if it did not overflow. The sum is always
/// written, as in the C++ `TryAdd`, so callers may ignore the flag.
pub fn try_add<T: V5Integer>(a: T, b: T) -> (T, bool) {
    let (sum, overflow) = a.overflowing_add_value(b);
    (sum, !overflow)
}

/// Reads bits from a byte stream, least significant bit first within each byte.
pub struct V5BitReader<'a> {
    data: &'a [u8],
    /// The index of the next byte to read from `data`.
    byte_index: usize,
    /// Holds up to 32 bits read from the stream.
    buffer: BitBuffer,
}

impl<'a> V5BitReader<'a> {
    /// Makes a reader over `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_index: 0,
            buffer: BitBuffer::default(),
        }
    }

    /// Returns true if there is any more data to read.
    pub fn has_more(&self) -> bool {
        self.buffer.has_bits() || self.stream_has_more()
    }

    /// Reads one bit. Returns `None` if the input has run out of bits.
    /// The C++ version writes the bit through an output parameter.
    pub fn read_single_bit(&mut self) -> Option<bool> {
        // Refill the buffer from the stream if it is empty.
        if !self.buffer.has_bits() && !self.fill_buffer() {
            return None;
        }
        Some(self.buffer.consume_bits(1) != 0)
    }

    /// Reads `num_bits` bits, least significant bit first. Returns `None` if
    /// the input runs out of bits. Returns zero for a count that is not
    /// positive, as the C++ loop does.
    pub fn read_multiple_bits<T: V5Integer>(&mut self, num_bits: i32) -> Option<T> {
        let mut result = T::default();
        let mut bits_read: i32 = 0;
        while bits_read < num_bits {
            // Refill the buffer from the stream if it is empty.
            if !self.buffer.has_bits() && !self.fill_buffer() {
                return None;
            }
            // Take as many bits as possible, up to the bits still wanted.
            let remaining = num_bits - bits_read;
            let bits_to_take = remaining.min(self.buffer.num_bits() as i32);
            let chunk = self.buffer.consume_bits(bits_to_take as u32);
            result |= T::from_u32(chunk).shl_or_zero(bits_read as u32);
            bits_read += bits_to_take;
        }
        Some(result)
    }

    /// Loads bytes into the buffer while there is room for a whole byte.
    /// Returns true if it loaded any bits.
    fn fill_buffer(&mut self) -> bool {
        let mut filled = false;
        while self.buffer.has_room_for_one_byte() && self.stream_has_more() {
            self.buffer.append_byte(self.data[self.byte_index]);
            self.byte_index += 1;
            filled = true;
        }
        filled
    }

    /// Returns true if the stream has bytes left.
    fn stream_has_more(&self) -> bool {
        self.byte_index < self.data.len()
    }
}

/// A temporary buffer of up to 32 bits.
#[derive(Debug, Default)]
struct BitBuffer {
    /// The accumulated bits loaded from the stream.
    stored_bits: u32,
    /// The number of valid bits in the buffer.
    num_bits: u32,
}

impl BitBuffer {
    fn has_bits(&self) -> bool {
        self.num_bits > 0
    }

    fn num_bits(&self) -> u32 {
        self.num_bits
    }

    /// Returns true if another byte fits without passing the 32-bit limit.
    fn has_room_for_one_byte(&self) -> bool {
        self.num_bits <= 24
    }

    /// Adds `byte` at the next free higher-order bit position.
    fn append_byte(&mut self, byte: u8) {
        self.stored_bits |= u32::from(byte).checked_shl(self.num_bits).unwrap_or(0);
        self.num_bits += 8;
    }

    /// Consumes the lowest `count` bits and returns them. A count of 32 takes
    /// everything. A count of zero returns zero.
    fn consume_bits(&mut self, count: u32) -> u32 {
        let mask = if count >= 32 {
            u32::MAX
        } else {
            u32::MAX.checked_shr(32 - count).unwrap_or(0)
        };
        let result = self.stored_bits & mask;
        self.stored_bits = self.stored_bits.checked_shr(count).unwrap_or(0);
        self.num_bits = self.num_bits.saturating_sub(count);
        result
    }
}

/// Serializes decoded values, in host byte order, to big-endian bytes.
///
/// Hash prefixes are compared as big-endian byte sequences. Delta additions
/// happen in host order, so this runs after decoding.
pub fn serialize_to_big_endian_bytes<T: V5Integer>(decoded: Vec<T>) -> Vec<u8> {
    let mut out = Vec::with_capacity(decoded.len() * (T::BIT_WIDTH as usize / 8));
    for value in decoded {
        value.push_big_endian_bytes(&mut out);
    }
    out
}

/// Results of validating Rice-encoded inputs. The values are persisted to
/// logs. Do not renumber them, and never reuse a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5InputValidationResult {
    /// The input is valid.
    Success = 0,
    /// The number of entries is negative.
    NegativeNumEntries = 1,
    /// The Rice parameter is too small for the type.
    RiceParameterTooSmall = 2,
    /// The Rice parameter is too large for the type.
    RiceParameterTooLarge = 3,
}

impl V5InputValidationResult {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::RiceParameterTooLarge;
}

/// Validates Rice-encoded inputs before they are decoded.
pub struct V5RiceInputValidator;

impl V5RiceInputValidator {
    /// Returns `Success` if the inputs are safe to decode, or the reason they
    /// are not.
    pub fn validate<T: V5Integer>(
        rice_parameter: i32,
        num_entries: i32,
    ) -> V5InputValidationResult {
        if num_entries < 0 {
            return V5InputValidationResult::NegativeNumEntries;
        }
        if num_entries != 0 {
            if rice_parameter < T::MIN_RICE_PARAMETER {
                return V5InputValidationResult::RiceParameterTooSmall;
            }
            if rice_parameter > T::MAX_RICE_PARAMETER {
                return V5InputValidationResult::RiceParameterTooLarge;
            }
        }
        V5InputValidationResult::Success
    }
}

/// Results of decoding Rice-encoded data. The values are persisted to logs.
/// Do not renumber them, and never reuse a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5DecodeResult {
    /// Decoding was successful.
    Success = 0,
    /// Adding the deltas made an accumulated prefix overflow.
    PrefixAccumulationOverflow = 1,
    /// The bitstream ran out of bits before decoding completed.
    RanOutOfBits = 2,
    /// The decoded quotient is too large. Shifting it by the Rice parameter
    /// would lose bits.
    QuotientTooLarge = 3,
}

impl V5DecodeResult {
    /// The largest value of the enum.
    pub const MAX_VALUE: Self = Self::QuotientTooLarge;
}

/// Decoder for Golomb-Rice encoded Safe Browsing V5 database updates.
///
/// Callers validate their inputs with [`V5RiceInputValidator`] first.
pub struct V5RiceDecoder;

impl V5RiceDecoder {
    /// Decodes `encoded_data` as hash prefixes and writes them to `out` as
    /// raw big-endian bytes. `first_value` is in host byte order. On failure
    /// `out` is left unchanged.
    ///
    /// # Panics
    ///
    /// Panics on the same inputs as [`Self::decode_integers`].
    pub fn decode_prefixes<T: V5Integer>(
        first_value: T,
        rice_parameter: i32,
        num_entries: i32,
        encoded_data: &[u8],
        out: &mut Vec<u8>,
    ) -> V5DecodeResult {
        let mut decoded_values = Vec::new();
        let result = Self::decode_integers(
            first_value,
            rice_parameter,
            num_entries,
            encoded_data,
            &mut decoded_values,
        );
        if result != V5DecodeResult::Success {
            return result;
        }
        *out = serialize_to_big_endian_bytes(decoded_values);
        V5DecodeResult::Success
    }

    /// Decodes `encoded_data` and appends the values to `out`, which must be
    /// empty. The first output value is `first_value`.
    ///
    /// # Panics
    ///
    /// Panics if `out` is not empty, if `num_entries` is negative, or if
    /// `rice_parameter` is out of range for `T` when `num_entries` is positive.
    /// These are the C++ `CHECK`s.
    pub fn decode_integers<T: V5Integer>(
        first_value: T,
        rice_parameter: i32,
        num_entries: i32,
        encoded_data: &[u8],
        out: &mut Vec<T>,
    ) -> V5DecodeResult {
        assert!(out.is_empty(), "output must be empty");
        assert!(num_entries >= 0, "num_entries must not be negative");
        if num_entries > 0 {
            assert!(
                rice_parameter >= T::MIN_RICE_PARAMETER,
                "rice_parameter is too small"
            );
            assert!(
                rice_parameter <= T::MAX_RICE_PARAMETER,
                "rice_parameter is too large"
            );
        }

        // Reserve room only for entries the input can hold. Each entry takes
        // at least `rice_parameter + 1` bits, so this does not depend on the
        // caller's count alone.
        let reserve = if num_entries > 0 {
            let bits = encoded_data.len() * 8;
            (num_entries as usize).min(bits / (rice_parameter as usize + 1))
        } else {
            0
        };
        out.reserve(reserve + 1);
        out.push(first_value);

        let mut reader = V5BitReader::new(encoded_data);
        let mut last_value = first_value;
        for _ in 0..num_entries {
            let offset = match Self::decode_next_value::<T>(&mut reader, rice_parameter) {
                Ok(offset) => offset,
                Err(result) => return result,
            };
            let (next_value, no_overflow) = try_add(last_value, offset);
            if !no_overflow {
                return V5DecodeResult::PrefixAccumulationOverflow;
            }
            out.push(next_value);
            last_value = next_value;
        }

        V5DecodeResult::Success
    }

    /// Decodes one value: a unary quotient `q`, then `rice_parameter` bits
    /// for the remainder `r`. Returns `(q << rice_parameter) + r`.
    ///
    /// # Panics
    ///
    /// Panics if `rice_parameter` is out of range for `T`, which the callers
    /// check first.
    fn decode_next_value<T: V5Integer>(
        reader: &mut V5BitReader<'_>,
        rice_parameter: i32,
    ) -> Result<T, V5DecodeResult> {
        // The quotient may be at most 2^(BIT_WIDTH - rice) - 1.
        let shift = T::BIT_WIDTH
            .checked_sub(rice_parameter as u32)
            .unwrap_or(T::BIT_WIDTH);
        let max_valid_q = 1u32.checked_shl(shift).unwrap_or(0).wrapping_sub(1);

        let mut q: u32 = 0;
        loop {
            let Some(bit) = reader.read_single_bit() else {
                return Err(V5DecodeResult::RanOutOfBits);
            };
            if !bit {
                break;
            }
            q += 1;
            if q > max_valid_q {
                return Err(V5DecodeResult::QuotientTooLarge);
            }
        }

        let Some(r) = reader.read_multiple_bits::<T>(rice_parameter) else {
            return Err(V5DecodeResult::RanOutOfBits);
        };

        // `q` is at most 2^(BIT_WIDTH - rice) - 1, so the shift cannot
        // overflow `T`, and the addition cannot overflow either.
        let q_shifted = T::from_u32(q).shl_or_zero(rice_parameter as u32);
        let (value, no_overflow) = try_add(q_shifted, r);
        assert!(no_overflow, "decoded value must not overflow");
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::{Add, Shl, Shr};

    /// Operations that the tests need on top of [`V5Integer`]. They replace the
    /// helpers of the C++ test file (`GetBit`, `GetMaxVal`, `SubtractDelta`,
    /// `ConvertTo`, `ToUint32`).
    trait TestInt:
        V5Integer + Add<Output = Self> + Shl<i32, Output = Self> + Shr<i32, Output = Self>
    {
        fn from_u64(value: u64) -> Self;
        fn max_value() -> Self;
        /// `self - delta`, for the inputs where the C++ subtraction does not wrap.
        fn minus(self, delta: Self) -> Self;
        fn bit(self, index: i32) -> bool;
        fn low_u32(self) -> u32;
    }

    macro_rules! impl_test_int_primitive {
        ($t:ty) => {
            impl TestInt for $t {
                fn from_u64(value: u64) -> Self {
                    value as $t
                }
                fn max_value() -> Self {
                    <$t>::MAX
                }
                fn minus(self, delta: Self) -> Self {
                    self - delta
                }
                fn bit(self, index: i32) -> bool {
                    ((self >> index) & 1) != 0
                }
                fn low_u32(self) -> u32 {
                    self as u32
                }
            }
        };
    }

    impl_test_int_primitive!(u32);
    impl_test_int_primitive!(u64);
    impl_test_int_primitive!(u128);

    impl TestInt for Uint256 {
        fn from_u64(value: u64) -> Self {
            Uint256::from(value)
        }
        fn max_value() -> Self {
            Uint256::new(u128::MAX, u128::MAX)
        }
        fn minus(self, delta: Self) -> Self {
            let low = self.low.wrapping_sub(delta.low);
            let mut high = self.high.wrapping_sub(delta.high);
            if self.low < delta.low {
                high = high.wrapping_sub(1);
            }
            Uint256::new(high, low)
        }
        fn bit(self, index: i32) -> bool {
            ((self >> index).low & 1) != 0
        }
        fn low_u32(self) -> u32 {
            self.low as u32
        }
    }

    /// Runs `$f` for every integer type of the C++ typed tests.
    macro_rules! for_all_types {
        ($f:ident) => {
            $f::<u32>();
            $f::<u64>();
            $f::<u128>();
            $f::<Uint256>();
        };
    }

    /// Builds a `u128` from its high and low 64-bit halves, like `absl::MakeUint128`.
    fn make128(high: u64, low: u64) -> u128 {
        (u128::from(high) << 64) | u128::from(low)
    }

    /// Appends one bit to `stream`, least significant bit first.
    fn write_bit(bit: bool, stream: &mut Vec<u8>, bit_index: &mut usize) {
        let byte_idx = *bit_index / 8;
        let bit_offset = *bit_index % 8;
        if byte_idx >= stream.len() {
            stream.resize(byte_idx + 1, 0);
        }
        if bit {
            stream[byte_idx] |= 1 << bit_offset;
        }
        *bit_index += 1;
    }

    /// Encodes one delta with Rice-Golomb coding.
    fn encode_rice_delta<T: TestInt>(
        delta: T,
        rice_parameter: i32,
        stream: &mut Vec<u8>,
        bit_index: &mut usize,
    ) {
        let q = (delta >> rice_parameter).low_u32();
        for _ in 0..q {
            write_bit(true, stream, bit_index);
        }
        write_bit(false, stream, bit_index);
        for i in 0..rice_parameter {
            write_bit(delta.bit(i), stream, bit_index);
        }
    }

    fn verify_decode<T: TestInt>(
        first_value: T,
        rice_parameter: i32,
        num_entries: i32,
        stream: &[u8],
        expected_result: V5DecodeResult,
        expected_values: &[T],
    ) {
        let mut decoded = Vec::new();
        let result = V5RiceDecoder::decode_integers(
            first_value,
            rice_parameter,
            num_entries,
            stream,
            &mut decoded,
        );
        assert_eq!(result, expected_result);
        if expected_result == V5DecodeResult::Success {
            assert_eq!(decoded.as_slice(), expected_values);
        }
    }

    fn verify_decode_prefixes<T: TestInt>(
        first_value: T,
        rice_parameter: i32,
        num_entries: i32,
        stream: &[u8],
        expected_result: V5DecodeResult,
        expected_bytes: &[u8],
    ) {
        let mut buffer = Vec::new();
        let result = V5RiceDecoder::decode_prefixes(
            first_value,
            rice_parameter,
            num_entries,
            stream,
            &mut buffer,
        );
        assert_eq!(result, expected_result);
        if expected_result == V5DecodeResult::Success {
            assert_eq!(buffer.as_slice(), expected_bytes);
        }
    }

    #[test]
    fn uint256_constructors_and_equality() {
        let a1 = Uint256::new(make128(1, 2), make128(3, 4));
        assert_eq!(a1.high, make128(1, 2));
        assert_eq!(a1.low, make128(3, 4));

        let a2 = Uint256::new(make128(1, 2), make128(3, 4));
        assert_eq!(a1, a2);

        let b = Uint256::new(make128(1, 2), make128(3, 5));
        assert!(a1 != b);
        assert!(!(a1 == b));

        let a3 = a1;
        assert_eq!(a1, a3);

        let c = Uint256::default();
        assert_eq!(c.high, 0);
        assert_eq!(c.low, 0);
    }

    #[test]
    fn uint256_addition_operators() {
        let a = Uint256::new(1, 2);
        let b = Uint256::new(3, 4);

        let mut c = a + b;
        assert_eq!(c.high, 4);
        assert_eq!(c.low, 6);

        c += b;
        assert_eq!(c.high, 7);
        assert_eq!(c.low, 10);
    }

    #[test]
    fn uint256_addition_carry_logic() {
        let max_u128 = u128::MAX;
        let a = Uint256::new(0, max_u128);
        let one = Uint256::new(0, 1);
        let b = a + one;
        assert_eq!(b.high, 1);
        assert_eq!(b.low, 0);

        let c = Uint256::new(5, max_u128);
        let d = c + one;
        assert_eq!(d.high, 6);
        assert_eq!(d.low, 0);

        let max_u256 = Uint256::max_value();
        let e = max_u256 + one;
        assert_eq!(e.high, 0);
        assert_eq!(e.low, 0);
    }

    #[test]
    fn uint256_bitwise_or() {
        let a = Uint256::new(make128(0xF0F0, 0), make128(0, 0xF0F0));
        let b = Uint256::new(make128(0x0F0F, 0x0F0F), make128(0x0F0F, 0));
        let c1 = a | b;
        assert_eq!(c1.high, make128(0xFFFF, 0x0F0F));
        assert_eq!(c1.low, make128(0x0F0F, 0xF0F0));

        let mut c2 = a;
        c2 |= b;
        assert_eq!(c2, c1);
    }

    #[test]
    fn uint256_left_shift() {
        let p1: u64 = 0x9988776655443322;
        let p2: u64 = 0xAABBCCDDEEFF0011;
        let p3: u64 = 0x1234567890ABCDEF;
        let p4: u64 = 0x1122334455667788;

        let a = Uint256::new(make128(p1, p2), make128(p3, p4));

        assert_eq!(a << 0, a);

        let b = a << 8;
        assert_eq!(
            b.high,
            make128((p1 << 8) | (p2 >> 56), (p2 << 8) | (p3 >> 56))
        );
        assert_eq!(b.low, make128((p3 << 8) | (p4 >> 56), p4 << 8));

        let c = a << 64;
        assert_eq!(c.high, make128(p2, p3));
        assert_eq!(c.low, make128(p4, 0));

        let d = a << 128;
        assert_eq!(d.high, make128(p3, p4));
        assert_eq!(d.low, 0);

        let e = a << 192;
        assert_eq!(e.high, make128(p4, 0));
        assert_eq!(e.low, 0);

        let f = a << 256;
        assert_eq!(f.high, 0);
        assert_eq!(f.low, 0);

        assert_eq!(a << 300, Uint256::new(0, 0));
    }

    #[test]
    fn uint256_right_shift() {
        let p1: u64 = 0x1234567890ABCDEF;
        let p2: u64 = 0x1122334455667788;
        let p3: u64 = 0x9988776655443322;
        let p4: u64 = 0xAABBCCDDEEFF0011;

        let a = Uint256::new(make128(p1, p2), make128(p3, p4));

        assert_eq!(a >> 0, a);

        let b = a >> 8;
        assert_eq!(b.high, make128(p1 >> 8, (p1 << 56) | (p2 >> 8)));
        assert_eq!(
            b.low,
            make128((p2 << 56) | (p3 >> 8), (p3 << 56) | (p4 >> 8))
        );

        let c = a >> 64;
        assert_eq!(c.high, make128(0, p1));
        assert_eq!(c.low, make128(p2, p3));

        let d = a >> 128;
        assert_eq!(d.high, 0);
        assert_eq!(d.low, make128(p1, p2));

        let e = a >> 192;
        assert_eq!(e.high, 0);
        assert_eq!(e.low, make128(0, p1));

        let f = a >> 256;
        assert_eq!(f.high, 0);
        assert_eq!(f.low, 0);

        assert_eq!(a >> 300, Uint256::new(0, 0));
    }

    #[test]
    fn try_add_reports_overflow() {
        let (result, ok) = try_add(10u32, 20u32);
        assert!(ok);
        assert_eq!(result, 30);
        assert!(!try_add(0xFFFF_FFFFu32, 1u32).1);

        let (result, ok) = try_add(10u64, 20u64);
        assert!(ok);
        assert_eq!(result, 30);
        assert!(!try_add(u64::MAX, 1u64).1);

        let (result, ok) = try_add(10u128, 20u128);
        assert!(ok);
        assert_eq!(result, 30);
        assert!(!try_add(u128::MAX, 1u128).1);

        let max_u256 = Uint256::max_value();
        let (result, ok) = try_add(Uint256::new(0, 10), Uint256::new(0, 20));
        assert!(ok);
        assert_eq!(result, Uint256::new(0, 30));
        assert!(!try_add(max_u256, Uint256::new(0, 1)).1);

        // A carry that does not overflow the 256 bits.
        let (result, ok) = try_add(Uint256::new(0, u128::MAX), Uint256::new(0, 1));
        assert!(ok);
        assert_eq!(result, Uint256::new(1, 0));
    }

    #[test]
    fn bit_reader_read_bits() {
        let data = [0xACu8, 0x0F];
        let mut reader = V5BitReader::new(&data);

        assert!(reader.has_more());

        // 0xAC = 10101100 -> LSB first: 0, 0, 1, 1, 0, 1, 0, 1
        // 0x0F = 00001111 -> LSB first: 1, 1, 1, 1, 0, 0, 0, 0
        let expected_bits = [0, 0, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0];
        for (i, expected) in expected_bits.iter().enumerate() {
            assert_eq!(
                reader.read_single_bit(),
                Some(*expected != 0),
                "mismatch at bit index {i}"
            );
        }

        assert!(!reader.has_more());
        assert_eq!(reader.read_single_bit(), None);
    }

    #[test]
    fn bit_reader_read_multiple_bits() {
        let data = [0xACu8, 0x0F];
        let mut reader = V5BitReader::new(&data);

        assert_eq!(reader.read_multiple_bits::<u32>(4), Some(12));
        assert_eq!(reader.read_multiple_bits::<u32>(6), Some(58));

        // Only 6 bits are left.
        assert_eq!(reader.read_multiple_bits::<u32>(7), None);
    }

    #[test]
    fn bit_reader_empty() {
        let mut reader = V5BitReader::new(&[]);
        assert!(!reader.has_more());
        assert_eq!(reader.read_single_bit(), None);
        assert_eq!(reader.read_multiple_bits::<u32>(1), None);
    }

    #[test]
    fn bit_reader_has_more_with_refill() {
        let data = [0xFFu8; 5];
        let mut reader = V5BitReader::new(&data);

        for _ in 0..10 {
            assert!(reader.has_more());
            assert!(reader.read_single_bit().is_some());
        }

        assert!(reader.has_more());
        assert_eq!(reader.read_multiple_bits::<u32>(20), Some(0xFFFFF));

        for _ in 0..10 {
            assert!(reader.has_more());
            assert!(reader.read_single_bit().is_some());
        }

        assert!(!reader.has_more());
        assert_eq!(reader.read_single_bit(), None);
        assert_eq!(reader.read_multiple_bits::<u32>(1), None);
    }

    #[test]
    fn bit_reader_read_multiple_bits_cross_boundary() {
        let data: [u8; 16] = [
            0xFF, 0xFF, 0xFF, 0xFF, // All ones.
            0xFF, 0xFF, 0xFF, 0xAF, // 60 ones, then 0101 (MSBs of byte 7).
            0xF6, 0xFF, 0xFF, 0xFF, // 0110 (LSBs of byte 8), then all ones.
            0xFF, 0xFF, 0xFF, 0xFF, // All ones.
        ];
        let mut reader = V5BitReader::new(&data);

        assert!(reader.read_multiple_bits::<u64>(60).is_some());

        // 0101 from the first block, then 0110 and ones: 0xF6A.
        assert_eq!(reader.read_multiple_bits::<u32>(12), Some(0xF6A));
    }

    #[test]
    fn bit_reader_read_multiple_bits_uint256() {
        let data = [0xFFu8; 32];
        let mut reader = V5BitReader::new(&data);

        let val = reader.read_multiple_bits::<Uint256>(250);
        assert_eq!(val, Some(Uint256::max_value() >> 6));
    }

    #[test]
    fn bit_reader_truncated_stream_uint256() {
        let data = [0xFFu8; 4];
        let mut reader = V5BitReader::new(&data);
        assert_eq!(reader.read_multiple_bits::<Uint256>(250), None);
    }

    #[test]
    fn bit_reader_truncated_stream_first_read() {
        let data = [0xFFu8, 0x00];
        let mut reader = V5BitReader::new(&data);
        assert_eq!(reader.read_multiple_bits::<u32>(20), None);
    }

    #[test]
    fn bit_reader_truncated_stream_empty_refill() {
        let data = [0xFFu8, 0x00];
        let mut reader = V5BitReader::new(&data);
        assert_eq!(reader.read_multiple_bits::<u32>(10), Some(0xFF));
        assert_eq!(reader.read_multiple_bits::<u32>(10), None);
    }

    #[test]
    fn bit_reader_truncated_stream_partial_refill() {
        let data = [0xFFu8; 5];
        let mut reader = V5BitReader::new(&data);
        assert_eq!(reader.read_multiple_bits::<u32>(20), Some(0xFFFFF));
        assert_eq!(reader.read_multiple_bits::<u32>(22), None);
    }

    #[test]
    fn bit_reader_mixed_reads() {
        let data = [0xACu8, 0x0F];
        let mut reader = V5BitReader::new(&data);

        assert_eq!(reader.read_single_bit(), Some(false));
        assert_eq!(reader.read_single_bit(), Some(false));
        assert_eq!(reader.read_multiple_bits::<u32>(4), Some(11));
        assert_eq!(reader.read_single_bit(), Some(false));
        assert_eq!(reader.read_single_bit(), Some(true));
        assert_eq!(reader.read_multiple_bits::<u32>(4), Some(15));
        assert_eq!(reader.read_multiple_bits::<u32>(4), Some(0));

        assert!(!reader.has_more());
    }

    #[test]
    fn serialize_to_big_endian_bytes_layouts() {
        let vec32 = vec![0x12345678u32, 0x9ABCDEF0];
        assert_eq!(
            serialize_to_big_endian_bytes(vec32),
            [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0]
        );

        let vec64 = vec![0x1234567890ABCDEFu64];
        assert_eq!(
            serialize_to_big_endian_bytes(vec64),
            [0x12, 0x34, 0x56, 0x78, 0x90, 0xAB, 0xCD, 0xEF]
        );

        let vec128 = vec![make128(0x0102030405060708, 0x090A0B0C0D0E0F10)];
        assert_eq!(
            serialize_to_big_endian_bytes(vec128),
            [
                0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
                0x0F, 0x10
            ]
        );

        let decoded256 = vec![Uint256::new(
            make128(0x0102030405060708, 0x090A0B0C0D0E0F10),
            make128(0x1112131415161718, 0x191A1B1C1D1E1F20),
        )];
        assert_eq!(
            serialize_to_big_endian_bytes(decoded256),
            [
                0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
                0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C,
                0x1D, 0x1E, 0x1F, 0x20
            ]
        );
    }

    #[test]
    fn decode_uint256_serialization_layout() {
        // Both halves of the Uint256 are non-zero, so a swap of the halves
        // during serialization would show.
        let mut expected = vec![0u8; 96];
        expected[15] = 0x01;
        expected[31] = 0x02;
        expected[47] = 0x01;
        expected[63] = 0x03;
        expected[79] = 0x01;
        expected[95] = 0x05;

        let first_value = Uint256::new(1, 2);

        // Offsets [1, 2] with Rice parameter 227. Each one takes 228 bits.
        let mut encoded_data = vec![0u8; 57];
        encoded_data[0] = 0x02;
        encoded_data[28] = 0x40;

        verify_decode_prefixes::<Uint256>(
            first_value,
            227,
            2,
            &encoded_data,
            V5DecodeResult::Success,
            &expected,
        );
    }

    #[test]
    fn decode_interesting_values() {
        type Uint32Case<'a> = (u32, i32, i32, &'a [u8], &'a [u8]);
        let uint32_cases: [Uint32Case; 6] = [
            (
                489866504,
                30,
                2,
                &[0x74, 0x00, 0xD2, 0x97, 0x1B, 0xED, 0x49, 0x74, 0x00],
                &[
                    0x1D, 0x32, 0xC5, 0x08, 0x29, 0x1B, 0xC5, 0x42, 0xF7, 0xA5, 0x02, 0xE5,
                ],
            ),
            (
                0x1d7d1d75,
                30,
                2,
                &[0xF1, 0x4E, 0x08, 0x33, 0xEB, 0x16, 0xA6, 0x41, 0x00],
                &[
                    0x1D, 0x7D, 0x1D, 0x75, 0x6A, 0x3F, 0x31, 0x31, 0xF2, 0x73, 0xF4, 0x0E,
                ],
            ),
            (
                0x30303030,
                3,
                2,
                &[0x22],
                &[
                    0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x30, 0x30, 0x30, 0x32,
                ],
            ),
            (
                0x30303030,
                7,
                2,
                &[0x02, 0x02],
                &[
                    0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x30, 0x30, 0x30, 0x32,
                ],
            ),
            (
                0x30303030,
                8,
                2,
                &[0x02, 0x04, 0x00],
                &[
                    0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x30, 0x30, 0x30, 0x32,
                ],
            ),
            (
                0,
                26,
                1,
                &[0xCF, 0x7D, 0x00, 0x00],
                &[0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x03, 0xEE],
            ),
        ];
        for (first_value, rice_parameter, num_entries, stream, expected) in uint32_cases {
            verify_decode_prefixes::<u32>(
                first_value,
                rice_parameter,
                num_entries,
                stream,
                V5DecodeResult::Success,
                expected,
            );
        }

        verify_decode_prefixes::<u64>(
            2103960615330909784,
            62,
            2,
            &[
                0xEA, 0x8D, 0xCD, 0xA9, 0x73, 0x00, 0xD2, 0x97, 0xCB, 0x63, 0x71, 0x7B, 0x1A, 0xED,
                0x49, 0x74, 0x00,
            ],
            V5DecodeResult::Success,
            &[
                0x1D, 0x32, 0xC5, 0x08, 0x4A, 0x36, 0x0E, 0x58, 0x29, 0x1B, 0xC5, 0x42, 0x1F, 0x1C,
                0xD5, 0x4D, 0xF7, 0xA5, 0x02, 0xE5, 0x6E, 0x8B, 0x01, 0xC6,
            ],
        );

        verify_decode_prefixes::<u128>(
            make128(2103960615330909784, 17417795843993004048),
            126,
            2,
            &[
                0x52, 0xF5, 0xD8, 0xDB, 0x98, 0xB6, 0xEE, 0x4F, 0xE9, 0x8D, 0xCD, 0xA9, 0x73, 0x00,
                0xD2, 0x97, 0x83, 0x08, 0xFD, 0x05, 0xFA, 0xF6, 0xA2, 0x13, 0xCA, 0x63, 0x71, 0x7B,
                0x1A, 0xED, 0x49, 0x74, 0x00,
            ],
            V5DecodeResult::Success,
            &[
                0x1D, 0x32, 0xC5, 0x08, 0x4A, 0x36, 0x0E, 0x58, 0xF1, 0xB8, 0x71, 0x09, 0x63, 0x7A,
                0x68, 0x10, 0x29, 0x1B, 0xC5, 0x42, 0x1F, 0x1C, 0xD5, 0x4D, 0x99, 0xAF, 0xCC, 0x55,
                0xD1, 0x66, 0xE2, 0xB9, 0xF7, 0xA5, 0x02, 0xE5, 0x6E, 0x8B, 0x01, 0xC6, 0xDC, 0x24,
                0x2B, 0x35, 0x12, 0x26, 0x83, 0xC9,
            ],
        );

        verify_decode_prefixes::<Uint256>(
            Uint256::new(
                make128(2103960615330909784, 17417795843993004048),
                make128(12442768094943213214, 10311063094514325004),
            ),
            254,
            2,
            &[
                0xA0, 0xE3, 0xF7, 0x06, 0xC0, 0xB3, 0x77, 0x1D, 0xA4, 0xCA, 0xC3, 0x87, 0x8F, 0x59,
                0x29, 0xA3, 0x52, 0xF5, 0xD8, 0xDB, 0x98, 0xB6, 0xEE, 0x4F, 0xE9, 0x8D, 0xCD, 0xA9,
                0x73, 0x00, 0xD2, 0x97, 0x3B, 0x39, 0x66, 0x74, 0x97, 0x9E, 0xB7, 0xB0, 0x3D, 0x8D,
                0x4E, 0xCE, 0x57, 0x1C, 0xD6, 0xA0, 0x7E, 0x08, 0xFD, 0x05, 0xFA, 0xF6, 0xA2, 0x13,
                0xCA, 0x63, 0x71, 0x7B, 0x1A, 0xED, 0x49, 0x74, 0x00,
            ],
            V5DecodeResult::Success,
            &[
                0x1D, 0x32, 0xC5, 0x08, 0x4A, 0x36, 0x0E, 0x58, 0xF1, 0xB8, 0x71, 0x09, 0x63, 0x7A,
                0x68, 0x10, 0xAC, 0xAD, 0x97, 0xA8, 0x61, 0xA7, 0x76, 0x9E, 0x8F, 0x18, 0x41, 0x41,
                0x0D, 0x2A, 0x96, 0x0C, 0x29, 0x1B, 0xC5, 0x42, 0x1F, 0x1C, 0xD5, 0x4D, 0x99, 0xAF,
                0xCC, 0x55, 0xD1, 0x66, 0xE2, 0xB9, 0xFE, 0x42, 0x44, 0x70, 0x25, 0x89, 0x5B, 0xF0,
                0x9D, 0xD4, 0x1B, 0x21, 0x10, 0xA6, 0x87, 0xDC, 0xF7, 0xA5, 0x02, 0xE5, 0x6E, 0x8B,
                0x01, 0xC6, 0xDC, 0x24, 0x2B, 0x35, 0x12, 0x26, 0x83, 0xC9, 0xD2, 0x5D, 0x07, 0xFB,
                0x1F, 0x53, 0x2D, 0x98, 0x53, 0xEB, 0x0E, 0xF3, 0xFF, 0x33, 0x4F, 0x03,
            ],
        );
    }

    fn check_num_entries_zero<T: TestInt>() {
        let first_value = T::from_u64(100);
        verify_decode(
            first_value,
            T::MIN_RICE_PARAMETER,
            0,
            &[],
            V5DecodeResult::Success,
            &[first_value],
        );
    }

    #[test]
    fn decoder_num_entries_zero() {
        for_all_types!(check_num_entries_zero);
    }

    fn check_num_entries_zero_and_rice_parameter_zero<T: TestInt>() {
        let first_value = T::from_u64(100);
        verify_decode(
            first_value,
            0,
            0,
            &[],
            V5DecodeResult::Success,
            &[first_value],
        );
    }

    #[test]
    fn decoder_num_entries_zero_and_rice_parameter_zero() {
        for_all_types!(check_num_entries_zero_and_rice_parameter_zero);
    }

    fn check_num_entries_one<T: TestInt>() {
        let first_value = T::from_u64(100);
        let delta = T::from_u64(50);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, T::MIN_RICE_PARAMETER, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            T::MIN_RICE_PARAMETER,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, T::from_u64(150)],
        );
    }

    #[test]
    fn decoder_num_entries_one() {
        for_all_types!(check_num_entries_one);
    }

    fn check_first_value_zero<T: TestInt>() {
        let first_value = T::from_u64(0);
        let delta = T::from_u64(10);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, T::MIN_RICE_PARAMETER, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            T::MIN_RICE_PARAMETER,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, T::from_u64(10)],
        );
    }

    #[test]
    fn decoder_first_value_zero() {
        for_all_types!(check_first_value_zero);
    }

    fn check_stream_empty<T: TestInt>() {
        verify_decode(
            T::from_u64(100),
            T::MIN_RICE_PARAMETER,
            1,
            &[],
            V5DecodeResult::RanOutOfBits,
            &[],
        );
    }

    #[test]
    fn decoder_stream_empty() {
        for_all_types!(check_stream_empty);
    }

    fn check_stream_ends_during_quotient_decoding<T: TestInt>() {
        // All ones: the unary quotient never reaches its terminating zero.
        verify_decode(
            T::from_u64(100),
            T::MIN_RICE_PARAMETER,
            1,
            &[0xFF],
            V5DecodeResult::RanOutOfBits,
            &[],
        );
    }

    #[test]
    fn decoder_stream_ends_during_quotient_decoding() {
        for_all_types!(check_stream_ends_during_quotient_decoding);
    }

    fn check_stream_too_short_for_r<T: TestInt>() {
        let rice_parameter = std::cmp::max(T::MIN_RICE_PARAMETER, 10);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        write_bit(false, &mut stream, &mut bit_index);
        write_bit(true, &mut stream, &mut bit_index);
        verify_decode(
            T::from_u64(100),
            rice_parameter,
            1,
            &stream,
            V5DecodeResult::RanOutOfBits,
            &[],
        );
    }

    #[test]
    fn decoder_stream_too_short_for_r() {
        for_all_types!(check_stream_too_short_for_r);
    }

    fn check_q_zero<T: TestInt>() {
        let rice_parameter = T::MIN_RICE_PARAMETER;
        let first_value = T::from_u64(100);
        let delta = T::from_u64(1) << (rice_parameter - 1);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, rice_parameter, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            rice_parameter,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, first_value + delta],
        );
    }

    #[test]
    fn decoder_q_zero() {
        for_all_types!(check_q_zero);
    }

    fn check_q_one<T: TestInt>() {
        let rice_parameter = T::MIN_RICE_PARAMETER;
        let first_value = T::from_u64(100);
        let delta = (T::from_u64(1) << rice_parameter) + T::from_u64(5);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, rice_parameter, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            rice_parameter,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, first_value + delta],
        );
    }

    #[test]
    fn decoder_q_one() {
        for_all_types!(check_q_one);
    }

    fn check_q_max_valid<T: TestInt>() {
        let rice_parameter = T::MAX_RICE_PARAMETER;
        let max_valid_q: u32 = (1u32 << (T::BIT_WIDTH as i32 - rice_parameter)) - 1;
        let first_value = T::from_u64(0);
        let delta = T::from_u64(u64::from(max_valid_q)) << rice_parameter;
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, rice_parameter, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            rice_parameter,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, first_value + delta],
        );
    }

    #[test]
    fn decoder_q_max_valid() {
        for_all_types!(check_q_max_valid);
    }

    fn check_q_too_high<T: TestInt>() {
        let rice_parameter = T::MAX_RICE_PARAMETER;
        let max_valid_q: u32 = (1u32 << (T::BIT_WIDTH as i32 - rice_parameter)) - 1;
        let invalid_q = max_valid_q + 1;
        let mut stream = Vec::new();
        let mut bit_index = 0;
        for _ in 0..invalid_q {
            write_bit(true, &mut stream, &mut bit_index);
        }
        write_bit(false, &mut stream, &mut bit_index);
        for _ in 0..rice_parameter {
            write_bit(false, &mut stream, &mut bit_index);
        }
        verify_decode(
            T::from_u64(0),
            rice_parameter,
            1,
            &stream,
            V5DecodeResult::QuotientTooLarge,
            &[],
        );
    }

    #[test]
    fn decoder_q_too_high() {
        for_all_types!(check_q_too_high);
    }

    fn check_too_many_ones_for_valid_quotient<T: TestInt>() {
        verify_decode(
            T::from_u64(0),
            T::MAX_RICE_PARAMETER,
            1,
            &[0xFF],
            V5DecodeResult::QuotientTooLarge,
            &[],
        );
    }

    #[test]
    fn decoder_too_many_ones_for_valid_quotient() {
        for_all_types!(check_too_many_ones_for_valid_quotient);
    }

    fn check_last_value_exactly_max<T: TestInt>() {
        let max_t = T::max_value();
        let delta = T::from_u64(10);
        let first_value = max_t.minus(delta);
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, T::MIN_RICE_PARAMETER, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            T::MIN_RICE_PARAMETER,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, max_t],
        );
    }

    #[test]
    fn decoder_last_value_exactly_max() {
        for_all_types!(check_last_value_exactly_max);
    }

    fn check_last_value_overflows_by_one<T: TestInt>() {
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(
            T::from_u64(1),
            T::MIN_RICE_PARAMETER,
            &mut stream,
            &mut bit_index,
        );
        verify_decode(
            T::max_value(),
            T::MIN_RICE_PARAMETER,
            1,
            &stream,
            V5DecodeResult::PrefixAccumulationOverflow,
            &[],
        );
    }

    #[test]
    fn decoder_last_value_overflows_by_one() {
        for_all_types!(check_last_value_overflows_by_one);
    }

    fn check_delta_max_valid<T: TestInt>() {
        let first_value = T::from_u64(0);
        let delta = T::max_value();
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(delta, T::MAX_RICE_PARAMETER, &mut stream, &mut bit_index);
        verify_decode(
            first_value,
            T::MAX_RICE_PARAMETER,
            1,
            &stream,
            V5DecodeResult::Success,
            &[first_value, delta],
        );
    }

    #[test]
    fn decoder_delta_max_valid() {
        for_all_types!(check_delta_max_valid);
    }

    fn check_num_entries_zero_with_data<T: TestInt>() {
        let rice_parameter = T::MIN_RICE_PARAMETER;
        let mut stream = Vec::new();
        let mut bit_index = 0;
        encode_rice_delta(T::from_u64(50), rice_parameter, &mut stream, &mut bit_index);
        let first_value = T::from_u64(100);
        // The count decides the output, not the encoded data.
        verify_decode(
            first_value,
            rice_parameter,
            0,
            &stream,
            V5DecodeResult::Success,
            &[first_value],
        );
    }

    #[test]
    fn decoder_num_entries_zero_with_data() {
        for_all_types!(check_num_entries_zero_with_data);
    }

    fn check_basic_multiple_entries<T: TestInt>() {
        let first_value = T::from_u64(12345);
        let rice_parameter = T::MIN_RICE_PARAMETER + 5;
        let delta1 = T::from_u64(1) << (rice_parameter - 1);
        let delta2 = (T::from_u64(1) << rice_parameter) + T::from_u64(5);
        let delta3 = (T::from_u64(2) << rice_parameter) + T::from_u64(10);
        let deltas = [delta1, delta2, delta3];

        let mut stream = Vec::new();
        let mut bit_index = 0;
        for delta in deltas {
            encode_rice_delta(delta, rice_parameter, &mut stream, &mut bit_index);
        }

        let expected = [
            first_value,
            first_value + deltas[0],
            first_value + deltas[0] + deltas[1],
            first_value + deltas[0] + deltas[1] + deltas[2],
        ];
        verify_decode(
            first_value,
            rice_parameter,
            3,
            &stream,
            V5DecodeResult::Success,
            &expected,
        );
    }

    #[test]
    fn decoder_basic_multiple_entries() {
        for_all_types!(check_basic_multiple_entries);
    }

    fn check_decode_prefixes_failure<T: TestInt>() {
        verify_decode_prefixes(
            T::from_u64(100),
            T::MIN_RICE_PARAMETER,
            1,
            &[],
            V5DecodeResult::RanOutOfBits,
            &[],
        );
    }

    #[test]
    fn decoder_decode_prefixes_failure() {
        for_all_types!(check_decode_prefixes_failure);
    }

    fn check_input_validator<T: TestInt>() {
        assert_eq!(
            V5RiceInputValidator::validate::<T>(T::MIN_RICE_PARAMETER, 2),
            V5InputValidationResult::Success
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(T::MAX_RICE_PARAMETER, 2),
            V5InputValidationResult::Success
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(T::MIN_RICE_PARAMETER, -1),
            V5InputValidationResult::NegativeNumEntries
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(T::MIN_RICE_PARAMETER - 1, 2),
            V5InputValidationResult::RiceParameterTooSmall
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(T::MAX_RICE_PARAMETER + 1, 2),
            V5InputValidationResult::RiceParameterTooLarge
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(0, 0),
            V5InputValidationResult::Success
        );
        assert_eq!(
            V5RiceInputValidator::validate::<T>(-1, 0),
            V5InputValidationResult::Success
        );
    }

    #[test]
    fn input_validator_validate() {
        for_all_types!(check_input_validator);
    }
}
