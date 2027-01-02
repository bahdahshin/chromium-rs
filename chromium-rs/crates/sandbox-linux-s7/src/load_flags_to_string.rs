// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/load_flags_to_string.h` and `load_flags_to_string.cc`:
//! the text of a set of load flags, such as `LOAD_PREFETCH | LOAD_DISABLE_CACHE`.
//!
//! The C++ table `kInfo` is built from `net/base/load_flags_list.h`. Here it
//! is [`LOAD_FLAG_LIST`], which is ported in `net-base-s2`.

use net_base_s2::load_flags::LOAD_FLAG_LIST;

// The first entry of the table is `LOAD_NORMAL`, with the value 0.
const _: () = assert!(LOAD_FLAG_LIST[0].1 == 0);

/// Adds the `LOAD_` prefix to `suffix` (`AddLoadPrefix`).
fn add_load_prefix(suffix: &str) -> String {
    format!("LOAD_{suffix}")
}

/// Returns the names of the flags in `load_flags` as a string, such as
/// `LOAD_BYPASS_CACHE | LOAD_PREFETCH` (`LoadFlagsToString`).
///
/// The names are joined in the order of the list, and `LOAD_NORMAL` is
/// returned for 0.
///
/// # Panics
///
/// Panics if `load_flags` has a bit that is not in the list, where the C++
/// `CHECK_EQ` fails.
pub fn load_flags_to_string(load_flags: i32) -> String {
    if load_flags == 0 {
        return add_load_prefix(LOAD_FLAG_LIST[0].0);
    }
    // The number of bits that are set. It is the number of names expected.
    let expected_size = (load_flags as u32).count_ones() as usize;
    assert!(expected_size > 0);
    assert!(expected_size <= 33);

    // Skip the first entry: `LOAD_NORMAL` is not part of the output.
    let flag_names: Vec<&str> = LOAD_FLAG_LIST
        .iter()
        .skip(1)
        .filter(|(_, value)| load_flags & value != 0)
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(expected_size, flag_names.len());
    add_load_prefix(&flag_names.join(" | LOAD_"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::load_flags::{
        LOAD_BYPASS_CACHE, LOAD_CAN_USE_SHARED_DICTIONARY, LOAD_DISABLE_CACHE,
        LOAD_DO_NOT_SAVE_COOKIES, LOAD_NORMAL, LOAD_PREFETCH, LOAD_SHOULD_BYPASS_HSTS,
    };

    #[test]
    fn normal() {
        assert_eq!(load_flags_to_string(LOAD_NORMAL), "LOAD_NORMAL");
    }

    #[test]
    fn one_flag() {
        assert_eq!(
            load_flags_to_string(LOAD_DISABLE_CACHE),
            "LOAD_DISABLE_CACHE"
        );
    }

    #[test]
    fn two_flags() {
        assert_eq!(
            load_flags_to_string(LOAD_DO_NOT_SAVE_COOKIES | LOAD_PREFETCH),
            "LOAD_DO_NOT_SAVE_COOKIES | LOAD_PREFETCH"
        );
    }

    #[test]
    fn three_flags() {
        assert_eq!(
            load_flags_to_string(
                LOAD_BYPASS_CACHE | LOAD_CAN_USE_SHARED_DICTIONARY | LOAD_SHOULD_BYPASS_HSTS
            ),
            "LOAD_BYPASS_CACHE | LOAD_CAN_USE_SHARED_DICTIONARY | LOAD_SHOULD_BYPASS_HSTS"
        );
    }

    #[test]
    #[should_panic]
    fn unknown_bit_panics_like_the_check() {
        load_flags_to_string(1 << 30);
    }
}
