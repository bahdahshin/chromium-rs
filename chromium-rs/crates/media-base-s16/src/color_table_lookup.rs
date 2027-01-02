// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/fonts/opentype/
//! color_table_lookup.h` and `.cc`.
//!
//! The check for a font that has a color glyph table: `sbix`, `COLR` with
//! `CPAL`, or `CBDT` with `CBLC`.
//!
//! The C++ `TypefaceHasAnySupportedColorTable` reads the table tags of an
//! `SkTypeface`. No Skia typeface is in this tree, so the check is
//! [`has_any_supported_color_table`], which takes the table tags. The
//! typeface wrapper is not ported.

/// `SkSetFourByteTag`: the four characters as a big-endian `u32`.
const fn four_byte_tag(a: u8, b: u8, c: u8, d: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((c as u32) << 8) | (d as u32)
}

const CPAL_TAG: u32 = four_byte_tag(b'C', b'P', b'A', b'L');
const COLR_TAG: u32 = four_byte_tag(b'C', b'O', b'L', b'R');
const SBIX_TAG: u32 = four_byte_tag(b's', b'b', b'i', b'x');
const CBDT_TAG: u32 = four_byte_tag(b'C', b'B', b'D', b'T');
const CBLC_TAG: u32 = four_byte_tag(b'C', b'B', b'L', b'C');

/// Whether a font with the table tags `tags` has a color glyph table that
/// Chromium supports. Tags are in the order the font lists them. `sbix` is
/// enough by itself. `COLR` needs `CPAL`, and `CBDT` needs `CBLC`, in either
/// order.
pub fn has_any_supported_color_table(tags: &[u32]) -> bool {
    let mut has_cpal = false;
    let mut has_colr = false;
    let mut has_cbdt = false;
    let mut has_cblc = false;
    for &tag in tags {
        if tag == SBIX_TAG {
            return true;
        }
        if tag == CPAL_TAG {
            if has_colr {
                return true;
            }
            has_cpal = true;
        } else if tag == COLR_TAG {
            if has_cpal {
                return true;
            }
            has_colr = true;
        } else if tag == CBDT_TAG {
            if has_cblc {
                return true;
            }
            has_cbdt = true;
        } else if tag == CBLC_TAG {
            if has_cbdt {
                return true;
            }
            has_cblc = true;
        }
    }
    false
}

/// The table tags of a typeface: `SkTypeface::readTableTags`. The C++ reads
/// `countTables()` tags, and `readTableTags` returns the ones it could read.
pub trait TypefaceTables {
    /// The tags of the tables of the typeface, in the order the font lists them.
    fn read_table_tags(&self) -> Vec<u32>;
}

/// `ColorTableLookup::TypefaceHasAnySupportedColorTable`. A missing typeface has
/// no color table.
pub fn typeface_has_any_supported_color_table<T: TypefaceTables + ?Sized>(
    typeface: Option<&T>,
) -> bool {
    match typeface {
        None => false,
        Some(typeface) => has_any_supported_color_table(&typeface.read_table_tags()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_tags_has_no_color_table() {
        assert!(!has_any_supported_color_table(&[]));
    }

    #[test]
    fn font_without_color_tables_is_not_color() {
        // The tags of a plain monospace font.
        let tags = [
            four_byte_tag(b'h', b'e', b'a', b'd'),
            four_byte_tag(b'c', b'm', b'a', b'p'),
            four_byte_tag(b'g', b'l', b'y', b'f'),
        ];
        assert!(!has_any_supported_color_table(&tags));
    }

    #[test]
    fn sbix_is_enough_by_itself() {
        assert!(has_any_supported_color_table(&[SBIX_TAG]));
    }

    #[test]
    fn colr_needs_cpal_in_either_order() {
        assert!(!has_any_supported_color_table(&[COLR_TAG]));
        assert!(!has_any_supported_color_table(&[CPAL_TAG]));
        assert!(has_any_supported_color_table(&[COLR_TAG, CPAL_TAG]));
        assert!(has_any_supported_color_table(&[CPAL_TAG, COLR_TAG]));
    }

    #[test]
    fn cbdt_needs_cblc_in_either_order() {
        assert!(!has_any_supported_color_table(&[CBDT_TAG]));
        assert!(!has_any_supported_color_table(&[CBLC_TAG]));
        assert!(has_any_supported_color_table(&[CBDT_TAG, CBLC_TAG]));
        assert!(has_any_supported_color_table(&[CBLC_TAG, CBDT_TAG]));
    }

    #[test]
    fn colr_alone_with_cbdt_is_not_enough() {
        assert!(!has_any_supported_color_table(&[COLR_TAG, CBDT_TAG]));
    }

    #[test]
    fn tags_of_a_font_with_color_glyphs_are_found_anywhere_in_the_list() {
        let tags = [
            four_byte_tag(b'h', b'e', b'a', b'd'),
            CBLC_TAG,
            four_byte_tag(b'g', b'l', b'y', b'f'),
            CBDT_TAG,
        ];
        assert!(has_any_supported_color_table(&tags));
    }

    #[test]
    fn four_byte_tag_is_big_endian() {
        assert_eq!(four_byte_tag(b'C', b'P', b'A', b'L'), 0x4350_414C);
    }

    struct FakeTypeface(Vec<u32>);

    impl TypefaceTables for FakeTypeface {
        fn read_table_tags(&self) -> Vec<u32> {
            self.0.clone()
        }
    }

    #[test]
    fn missing_typeface_has_no_color_table() {
        assert!(!typeface_has_any_supported_color_table::<FakeTypeface>(
            None
        ));
    }

    #[test]
    fn typeface_tags_decide_like_the_tag_list() {
        let color = FakeTypeface(vec![four_byte_tag(b'h', b'e', b'a', b'd'), SBIX_TAG]);
        assert!(typeface_has_any_supported_color_table(Some(&color)));
        let plain = FakeTypeface(vec![four_byte_tag(b'c', b'm', b'a', b'p')]);
        assert!(!typeface_has_any_supported_color_table(Some(&plain)));
        let none = FakeTypeface(Vec::new());
        assert!(!typeface_has_any_supported_color_table(Some(&none)));
    }
}
