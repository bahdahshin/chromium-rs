// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/parsers/bit_reader_macros.h`: bit reader macros shared by the
//! H.26x parsers.
//!
//! The C++ macros use the reader `br_` and the enclosing function's return
//! value implicitly. Here the reader is passed as the first argument, and each
//! macro returns `H265NaluResult::InvalidStream` from the enclosing function,
//! which is the error that the H.265 NALU parser returns. The C++ `DVLOG`
//! messages are not ported.
//!
//! Output parameters are assigned as places: `read_bits_or_return!(br, 1, bit)`
//! sets `bit`. The C++ `*out = value` assigns with `static_cast` to the output
//! type, and the macros use `as _` for that.
//!
//! The C++ `do { ... } while (0)` blocks become Rust blocks, and the C++
//! `break` in `READ_UE_WITH_BITS_READ_OR_RETURN` becomes a labeled block.

/// `RETURN_IF_NUM_BITS_REMAIN_NEGATIVE`.
#[macro_export]
macro_rules! return_if_num_bits_remain_negative {
    ($num_bits_remain:expr) => {
        if $num_bits_remain < 0 {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    };
}

/// `READ_BITS_OR_RETURN`: reads `num_bits` bits into the place `out`.
#[macro_export]
macro_rules! read_bits_or_return {
    ($br:expr, $num_bits:expr, $out:expr) => {{
        let Some(bits) = $br.read_bits(($num_bits) as usize) else {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        };
        $out = bits as _;
    }};
}

/// `READ_BITS_AND_MINUS_BITS_READ_OR_RETURN`: reads `num_bits` bits into `out`
/// and subtracts them from `num_bits_remain`.
#[macro_export]
macro_rules! read_bits_and_minus_bits_read_or_return {
    ($br:expr, $num_bits:expr, $out:expr, $num_bits_remain:expr) => {{
        let Some(bits) = $br.read_bits(($num_bits) as usize) else {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        };
        $num_bits_remain -= ($num_bits) as i32;
        $out = bits as _;
    }};
}

/// `SKIP_BITS_OR_RETURN`: skips `num_bits` bits, 16 at a time.
#[macro_export]
macro_rules! skip_bits_or_return {
    ($br:expr, $num_bits:expr) => {{
        let mut bits_left: i64 = ($num_bits) as i64;
        while bits_left > 0 {
            let count = if bits_left > 16 { 16 } else { bits_left };
            if $br.read_bits(count as usize).is_none() {
                return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
            }
            bits_left -= 16;
        }
    }};
}

/// `READ_BOOL_OR_RETURN`: reads one bit into `out` as a bool.
#[macro_export]
macro_rules! read_bool_or_return {
    ($br:expr, $out:expr) => {{
        let Some(bits) = $br.read_bits(1) else {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        };
        $out = bits != 0;
    }};
}

/// `READ_BOOL_AND_MINUS_BITS_READ_OR_RETURN`: reads one bit into `out` as a
/// bool, and subtracts one from `num_bits_remain`.
#[macro_export]
macro_rules! read_bool_and_minus_bits_read_or_return {
    ($br:expr, $out:expr, $num_bits_remain:expr) => {{
        let Some(bits) = $br.read_bits(1) else {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        };
        $num_bits_remain -= 1;
        $out = bits != 0;
    }};
}

/// `READ_UE_WITH_BITS_READ_OR_RETURN`: reads one unsigned exp-Golomb code into
/// `out`, and the number of bits it took into `bits_read`.
#[macro_export]
macro_rules! read_ue_with_bits_read_or_return {
    ($br:expr, $out:expr, $bits_read:expr) => {{
        let mut bit: u32 = 0;
        let mut num_bits_processed: i32 = -1;
        loop {
            $crate::read_bits_or_return!($br, 1, bit);
            num_bits_processed += 1;
            if bit != 0 {
                break;
            }
        }
        if num_bits_processed > 31 {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
        $out = (1u32 << num_bits_processed) - 1;
        $bits_read = (1 + num_bits_processed * 2) as _;
        let mut rest: u32 = 0;
        if num_bits_processed == 31 {
            $crate::read_bits_or_return!($br, num_bits_processed, rest);
            if rest != 0 {
                return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
            }
        } else if num_bits_processed > 0 {
            $crate::read_bits_or_return!($br, num_bits_processed, rest);
            $out += rest;
        }
    }};
}

/// `READ_UE_OR_RETURN`: reads one unsigned exp-Golomb code into `out`.
#[macro_export]
macro_rules! read_ue_or_return {
    ($br:expr, $out:expr) => {{
        let mut bits_read: u32 = 0;
        $crate::read_ue_with_bits_read_or_return!($br, $out, bits_read);
    }};
}

/// `READ_UE_AND_MINUS_BITS_READ_OR_RETURN`: reads one unsigned exp-Golomb code
/// into `out`, and subtracts its size from `num_bits_remain`.
#[macro_export]
macro_rules! read_ue_and_minus_bits_read_or_return {
    ($br:expr, $out:expr, $num_bits_remain:expr) => {{
        let mut num_bits_read: u32 = 0;
        $crate::read_ue_with_bits_read_or_return!($br, $out, num_bits_read);
        $num_bits_remain -= num_bits_read as i32;
    }};
}

/// `READ_SE_OR_RETURN`: reads one signed exp-Golomb code into `out`.
#[macro_export]
macro_rules! read_se_or_return {
    ($br:expr, $out:expr) => {{
        let mut bits_read: u32 = 0;
        let mut ue: u32 = 0;
        $crate::read_ue_with_bits_read_or_return!($br, ue, bits_read);
        $out = if ue % 2 == 0 {
            -((ue / 2) as i32)
        } else {
            (ue / 2) as i32 + 1
        };
    }};
}

/// `IN_RANGE_OR_RETURN`: returns an error unless `min <= val <= max`.
#[macro_export]
macro_rules! in_range_or_return {
    ($val:expr, $min:expr, $max:expr) => {{
        if ($val) < ($min) || ($val) > ($max) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `IN_RANGE_IF_OR_RETURN`: like `in_range_or_return!`, when `condition` holds.
#[macro_export]
macro_rules! in_range_if_or_return {
    ($val:expr, $min:expr, $max:expr, $condition:expr) => {{
        if $condition {
            $crate::in_range_or_return!($val, $min, $max);
        }
    }};
}

/// `TRUE_OR_RETURN`: returns an error unless `a` holds.
#[macro_export]
macro_rules! true_or_return {
    ($a:expr) => {{
        if !($a) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `EQ_OR_RETURN`: returns an error unless `shdr1.field == shdr2.field`.
#[macro_export]
macro_rules! eq_or_return {
    ($shdr1:expr, $shdr2:expr, $field:ident) => {{
        if ($shdr1.$field) != ($shdr2.$field) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `GT_OR_RETURN`: returns an error unless `val1 > val2`.
#[macro_export]
macro_rules! gt_or_return {
    ($val1:expr, $val2:expr) => {{
        if ($val1) <= ($val2) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `LE_OR_RETURN`: returns an error unless `val1 <= val2`.
#[macro_export]
macro_rules! le_or_return {
    ($val1:expr, $val2:expr) => {{
        if ($val1) > ($val2) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `GE_OR_RETURN`: returns an error unless `val1 >= val2`.
#[macro_export]
macro_rules! ge_or_return {
    ($val1:expr, $val2:expr) => {{
        if ($val1) < ($val2) {
            return $crate::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `BYTE_ALIGNMENT`: skips the bits up to the next byte boundary of `br`.
#[macro_export]
macro_rules! byte_alignment {
    ($br:expr) => {{
        let bits_left_to_align = $br.num_bits_left() % 8;
        if bits_left_to_align != 0 {
            $crate::skip_bits_or_return!($br, bits_left_to_align);
        }
    }};
}
