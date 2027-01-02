// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/color/color_provider_utils_internal.h`.
//!
//! The C++ builds a table of CSS custom property names at compile time, with
//! `static_assert`s for its rules. Here the table is built when it is made,
//! and the rules are checked with `assert!`.

use ui_color_s1::color_id::ColorId;

/// `ui::color_internal::ColorIdEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorIdEntry {
    pub id: ColorId,
    pub name: &'static str,
}

/// `CssColorIdTable`: the CSS names of a contiguous range of color IDs. The
/// names are packed into one buffer, and `offsets` gives where each starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssColorIdTable {
    start_id: ColorId,
    count: usize,
    data: Vec<u8>,
    offsets: Vec<u16>,
}

impl CssColorIdTable {
    /// `CssColorIdTable::Lookup`: the CSS name of `color_id`, or the empty
    /// string if the ID is not in the table.
    pub fn lookup(&self, color_id: ColorId) -> &str {
        let Ok(index) = usize::try_from(color_id.wrapping_sub(self.start_id)) else {
            return "";
        };
        if color_id < self.start_id || index >= self.count {
            return "";
        }
        let (Some(&begin), Some(&end)) = (self.offsets.get(index), self.offsets.get(index + 1))
        else {
            return "";
        };
        self.data
            .get(usize::from(begin)..usize::from(end))
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or("")
    }
}

/// `AreColorIdsContiguous`: each ID is one more than the one before.
pub fn are_color_ids_contiguous(entries: &[ColorIdEntry]) -> bool {
    let Some(first) = entries.first() else {
        return true;
    };
    entries
        .iter()
        .enumerate()
        .all(|(i, entry)| i64::from(entry.id) == i64::from(first.id) + i as i64)
}

/// `DoColorIdNamesStartWithKColor`.
pub fn do_color_id_names_start_with_k_color(entries: &[ColorIdEntry]) -> bool {
    entries.iter().all(|entry| entry.name.starts_with("kColor"))
}

/// `ComputeTotalCssChars`: the length of the packed names. Each `k` becomes
/// `-`, and each upper-case letter takes two characters.
pub fn compute_total_css_chars(entries: &[ColorIdEntry]) -> usize {
    let mut total = 0;
    for entry in entries {
        // The leading `k` is replaced by `-`.
        total += 1;
        for byte in entry.name.as_bytes().iter().skip(1) {
            total += if byte.is_ascii_uppercase() { 2 } else { 1 };
        }
    }
    total
}

/// `BuildCssColorIdTable`: packs the names, with each upper-case letter
/// replaced by `-` and its lower-case letter, and the leading `k` replaced by
/// `-`. The result is `--color-...`.
pub fn build_css_color_id_table(entries: &[ColorIdEntry]) -> CssColorIdTable {
    let start_id = entries.first().map_or(0, |entry| entry.id);
    let mut data = Vec::new();
    let mut offsets = Vec::with_capacity(entries.len() + 1);
    for entry in entries {
        offsets.push(u16::try_from(data.len()).unwrap_or(u16::MAX));
        data.push(b'-');
        for &byte in entry.name.as_bytes().iter().skip(1) {
            if byte.is_ascii_uppercase() {
                data.push(b'-');
                data.push(byte.to_ascii_lowercase());
            } else {
                data.push(byte);
            }
        }
    }
    offsets.push(u16::try_from(data.len()).unwrap_or(u16::MAX));
    CssColorIdTable {
        start_id,
        count: entries.len(),
        data,
        offsets,
    }
}

/// `MakeCssColorIdTable`: builds the table after the rules of the C++
/// `static_assert`s are checked.
///
/// # Panics
///
/// Panics if the entries are empty, are not contiguous, do not start with
/// `kColor`, or pack to more than `u16::MAX` characters.
pub fn make_css_color_id_table(entries: &[ColorIdEntry]) -> CssColorIdTable {
    assert!(!entries.is_empty(), "ColorId table must not be empty.");
    assert!(
        are_color_ids_contiguous(entries),
        "ColorId entries must form a contiguous enum range."
    );
    assert!(
        do_color_id_names_start_with_k_color(entries),
        "ColorId names must start with \"kColor\"."
    );
    assert!(
        compute_total_css_chars(entries) <= usize::from(u16::MAX),
        "Total CSS color chars must fit in uint16_t offsets."
    );
    build_css_color_id_table(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRIES: [ColorIdEntry; 3] = [
        ColorIdEntry {
            id: 10,
            name: "kColorFoo",
        },
        ColorIdEntry {
            id: 11,
            name: "kColorBarBaz",
        },
        ColorIdEntry {
            id: 12,
            name: "kColorQ",
        },
    ];

    #[test]
    fn names_are_converted_to_css() {
        let table = make_css_color_id_table(&ENTRIES);
        assert_eq!(table.lookup(10), "--color-foo");
        assert_eq!(table.lookup(11), "--color-bar-baz");
        assert_eq!(table.lookup(12), "--color-q");
        assert_eq!(table.lookup(9), "");
        assert_eq!(table.lookup(13), "");
        assert_eq!(table.lookup(-1), "");
    }

    #[test]
    fn total_chars_match_the_table() {
        // "--color-foo" (11) + "--color-bar-baz" (15) + "--color-q" (9).
        assert_eq!(compute_total_css_chars(&ENTRIES), 11 + 15 + 9);
        assert_eq!(build_css_color_id_table(&ENTRIES).data.len(), 35);
    }

    #[test]
    fn checks_of_the_table() {
        assert!(are_color_ids_contiguous(&[]));
        assert!(!are_color_ids_contiguous(&[
            ColorIdEntry {
                id: 1,
                name: "kColorA"
            },
            ColorIdEntry {
                id: 3,
                name: "kColorB"
            },
        ]));
        assert!(!do_color_id_names_start_with_k_color(&[ColorIdEntry {
            id: 1,
            name: "Color"
        }]));
    }
}
