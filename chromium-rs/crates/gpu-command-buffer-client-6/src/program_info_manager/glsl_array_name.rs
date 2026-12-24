// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parses `name[index]` uniform names.
//!
//! This is `GLSLArrayName` from `gpu/command_buffer/common/gles2_cmd_utils.cc`.
//! That file is outside this slice. Its logic is short, so it is copied here,
//! and it is only used by the uniform lookups in `program.rs`.

/// A name that may end in an array index, such as `"bull[3]"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlslArrayName {
    base_name: Vec<u8>,
    /// -1 when the name is not an array element reference.
    element_index: i32,
}

impl GlslArrayName {
    pub fn new(name: &[u8]) -> Self {
        let mut parsed = Self {
            base_name: Vec::new(),
            element_index: -1,
        };
        if name.len() < 4 {
            return parsed;
        }
        if name.last() != Some(&b']') {
            return parsed;
        }
        // `find_last_of('[')` gives npos when there is no '['. npos is never
        // below `size - 2`, so that case returns here as well.
        let Some(open_pos) = name.iter().rposition(|&c| c == b'[') else {
            return parsed;
        };
        if open_pos >= name.len() - 2 {
            return parsed;
        }
        let last = name.len() - 1;
        let Some(digits) = name.get(open_pos + 1..last) else {
            return parsed;
        };
        // Each character must be an ASCII digit. The C++ computes
        // `name[pos] - '0'` as a signed 8-bit value and checks 0..=9; only the
        // ASCII digits pass that check, so `is_ascii_digit` is the same test.
        let mut index: i32 = 0;
        for &c in digits {
            if !c.is_ascii_digit() {
                return parsed;
            }
            let digit = i32::from(c - b'0');
            // CheckedNumeric<int>: any overflow makes the whole name a
            // non-array name.
            let Some(next) = index.checked_mul(10).and_then(|v| v.checked_add(digit)) else {
                return parsed;
            };
            index = next;
        }
        let Some(base) = name.get(..open_pos) else {
            return parsed;
        };
        parsed.element_index = index;
        parsed.base_name = base.to_vec();
        parsed
    }

    /// True when the name references an array element.
    pub fn is_array_name(&self) -> bool {
        self.element_index >= 0
    }

    /// The name without its trailing `[index]`. Only meaningful when
    /// `is_array_name()` is true.
    pub fn base_name(&self) -> &[u8] {
        &self.base_name
    }

    /// The element index. Only meaningful when `is_array_name()` is true.
    pub fn element_index(&self) -> i32 {
        self.element_index
    }
}
