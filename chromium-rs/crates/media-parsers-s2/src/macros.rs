// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers over the bit reader macros of `media-parsers-s1`, for the `int`
//! fields of the C++ structures.
//!
//! The macros of `media-parsers-s1` write an unsigned exp-Golomb value through
//! a `u32` place. The C++ code writes it into an `int`, where a value above
//! `i32::MAX` wraps. [`read_ue_i32`] does the same conversion.

/// `READ_UE_OR_RETURN` into an `i32` place.
macro_rules! read_ue_i32 {
    ($br:expr, $out:expr) => {{
        let mut ue_value: u32;
        media_parsers_s1::read_ue_or_return!($br, ue_value);
        $out = ue_value as i32;
    }};
}

/// `IN_RANGE_OR_RETURN`: returns an error unless `min <= val <= max`. The
/// range test uses `contains`, which is what the `media-parsers-s1` macro of
/// the same name spells out by hand.
macro_rules! in_range_or_return {
    ($val:expr, $min:expr, $max:expr) => {{
        if !($min..=$max).contains(&$val) {
            return media_parsers_s1::h265_nalu_parser::H265NaluResult::InvalidStream;
        }
    }};
}

/// `IN_RANGE_IF_OR_RETURN`: like `in_range_or_return!`, when `condition` holds.
macro_rules! in_range_if_or_return {
    ($val:expr, $min:expr, $max:expr, $condition:expr) => {{
        if $condition {
            in_range_or_return!($val, $min, $max);
        }
    }};
}
