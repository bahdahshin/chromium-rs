// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Heuristic scan for the end of a declaration block.
//!
//! The C++ code in find_length_of_declaration_list-inl.h uses SIMD to find
//! the `}` that ends a block, so that the block can be skipped without
//! tokenizing it. The SIMD code is not ported as such. This module computes
//! the same result with a byte loop that follows the same lanes.
//!
//! The SIMD code processes `lanes` bytes at a time. It only starts a block
//! when `lanes + 1` bytes remain, because the last byte of a block needs the
//! byte after it. A stop is found when a byte in the block is one of the
//! following, and the first such byte decides the result:
//!
//! - a backslash, an `@`, a `[` or `{`, a `/` followed by `*`;
//! - a `'` inside `"` or a `"` inside `'`;
//! - a newline (`\n`, `\r` or `\f`) inside a string;
//! - a parenthesis depth below zero or at 128 or more.
//!
//! The result is the index of that byte if it is an unquoted `}` at paren
//! depth zero. In every other case the result is 0, which tells the caller to
//! parse the block the slow way. A block that runs out of input before a stop
//! gives 0 as well.

/// A code unit that the scanner can read. Units of 256 or more are treated as
/// a byte that matches nothing, as the SIMD code does by collapsing them.
pub trait ScanChar: Copy {
    /// The unit as a byte. Units that do not fit in a byte become `0xFF`.
    fn collapse(self) -> u8;
}

impl ScanChar for u8 {
    fn collapse(self) -> u8 {
        self
    }
}

impl ScanChar for u16 {
    fn collapse(self) -> u8 {
        u8::try_from(self).unwrap_or(0xFF)
    }
}

/// Lane width of the SSE2 code path.
pub const SSE2_LANES: usize = 16;
/// Lane width of the AVX2 code path.
pub const AVX2_LANES: usize = 32;

/// `FindLengthOfDeclarationList` on the SSE2 path. Returns the number of code
/// units before the closing `}`, or 0 if the scan gives up.
pub fn find_length_of_declaration_list<C: ScanChar>(chars: &[C]) -> usize {
    scan(chars, SSE2_LANES)
}

/// `FindLengthOfDeclarationListAVX2`. Same result as the SSE2 path, except
/// that the scan reads 32 units at a time, so the end of the input is
/// reached sooner.
pub fn find_length_of_declaration_list_avx2<C: ScanChar>(chars: &[C]) -> usize {
    scan(chars, AVX2_LANES)
}

/// Quote state after a byte: `0` outside strings, `0x22` inside `"`, `0x27`
/// inside `'`, and `0x05` when the two quote kinds overlap.
const QUOTE_DOUBLE: u8 = 0x22;
const QUOTE_SINGLE: u8 = 0x27;
const QUOTE_MIXED: u8 = QUOTE_DOUBLE ^ QUOTE_SINGLE;

fn scan<C: ScanChar>(chars: &[C], lanes: usize) -> usize {
    let len = chars.len();
    let mut quote_state: u8 = 0;
    let mut depth: i32 = 0;
    let mut block = 0usize;
    while block + lanes < len {
        for i in block..block + lanes {
            let (Some(raw), Some(next_raw)) = (chars.get(i), chars.get(i + 1)) else {
                return 0;
            };
            let c = raw.collapse();
            let next = next_raw.collapse();

            // The quote state is the XOR of all quote bytes so far, so a
            // quote byte toggles it. Inside a string the byte is masked out.
            let quote_byte = match c {
                b'"' => QUOTE_DOUBLE,
                b'\'' => QUOTE_SINGLE,
                _ => 0,
            };
            quote_state ^= quote_byte;
            let quoted = quote_state != 0;
            let mixed = quote_state == QUOTE_MIXED;
            let quoted_newline = quoted && matches!(c, b'\n' | b'\r' | 0x0C);
            let backslash = c == b'\\';

            let m = if quoted { 0 } else { c };
            match m {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            // The SIMD code tests the top bit of the depth byte, which marks
            // a negative depth or one of 128 or more.
            let depth_overflow = !(0..128).contains(&depth);
            let at_rule = m == b'@';
            let opening_block = (m | 0x20) == b'{';
            let right_brace = m == b'}';
            let comment_start = m == b'/' && next == b'*';

            if backslash
                || mixed
                || quoted_newline
                || at_rule
                || opening_block
                || right_brace
                || comment_start
                || depth_overflow
            {
                // A `}` at depth zero ends the block. Any other stop ends the
                // scan with no result.
                return if right_brace && depth == 0 { i } else { 0 };
            }
        }
        block += lanes;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The padding that the C++ test adds after the block. The SIMD code needs
    /// room after the end of the block.
    const JUNK: &str = r#"}abcdefghi jkl!{}\"\#/*[]"#;

    /// Runs `chars` through the scanner for one lane width.
    fn length_of<C: ScanChar>(chars: &[C], avx2: bool) -> usize {
        if avx2 {
            find_length_of_declaration_list_avx2(chars)
        } else {
            find_length_of_declaration_list(chars)
        }
    }

    /// `BlockAccepted` from the C++ test. Closes the block after `text`, adds
    /// junk and padding, and checks that the block ends at the end of `text`.
    fn block_accepted(text: &str, avx2: bool) -> bool {
        let mut s = text.to_string();
        s.push_str(JUNK);
        s.push_str(&" ".repeat(33));
        length_of(s.as_bytes(), avx2) == text.len()
    }

    /// `BlockAccepted` for a UTF-16 string.
    fn block_accepted_utf16(text: &str, avx2: bool) -> bool {
        let mut s = text.to_string();
        s.push_str(JUNK);
        s.push_str(&" ".repeat(33));
        let units: Vec<u16> = s.encode_utf16().collect();
        length_of(&units, avx2) == text.encode_utf16().count()
    }

    /// Runs `check` with the SSE2 and the AVX2 lane widths.
    fn for_each_lane_width(check: impl Fn(bool)) {
        check(false);
        check(true);
    }

    #[test]
    fn basic() {
        for_each_lane_width(|avx2| assert!(block_accepted("color: red;", avx2)));
    }

    #[test]
    fn variable() {
        for_each_lane_width(|avx2| {
            assert!(block_accepted("color: var(--color);", avx2));
            assert!(block_accepted(
                "color: var(--variable-name-that-spans-blocks);",
                avx2
            ));
        });
    }

    #[test]
    fn unbalanced_variable() {
        for_each_lane_width(|avx2| {
            // The closing brace is ignored as an unbalanced block end, so the
            // junk after it must stop the scan.
            assert!(!block_accepted("color: var(", avx2));

            // An underflow.
            assert!(!block_accepted("color: var()) red green blue", avx2));

            // 200 left parens and 200 right parens: the depth overflows.
            let overflow = format!("color: var{}{}", "(".repeat(200), ")".repeat(200));
            assert!(!block_accepted(&overflow, avx2));

            // 256 left parens with no right parens. Without overflow detection
            // this would look acceptable.
            let deep = format!("color: var{}", "(".repeat(256));
            assert!(!block_accepted(&deep, avx2));
        });

        // Parens after the end must not be counted.
        assert_eq!(
            find_length_of_declaration_list(b"a:(()})paddingpaddingpadding"),
            0
        );
    }

    #[test]
    fn no_sub_blocks_accepted() {
        for_each_lane_width(|avx2| {
            assert!(!block_accepted(".a { --nested-rule: nope; }", avx2));
            assert!(!block_accepted("--foo: []", avx2));
            assert!(!block_accepted("--foo: {}", avx2));
            assert!(!block_accepted("@apply --m1;", avx2));
            assert!(!block_accepted("@apply --m1 { color: green; }", avx2));
            // An unquoted @ (for example in a URL) makes the scan give up.
            assert!(!block_accepted("background: url(foo@2x.png)", avx2));
        });
    }

    #[test]
    fn no_comments_accepted() {
        for_each_lane_width(|avx2| {
            assert!(!block_accepted("color: black /* any color */", avx2));
            assert!(!block_accepted("color: black /* } */", avx2));
            // A / and a * on their own are fine.
            assert!(block_accepted("z-index: calc(2 * 3 / 4)", avx2));
        });
    }

    #[test]
    fn string() {
        for_each_lane_width(|avx2| {
            assert!(block_accepted("--foo: \"some string\"", avx2));
            assert!(block_accepted("--foo: \"(\"", avx2));
            assert!(block_accepted("--foo: \"}\"", avx2));
            assert!(block_accepted("--foo: \"[]\"", avx2));
            assert!(block_accepted("--foo: \"/* comment */\"", avx2));

            assert!(block_accepted("--foo: 'some string'", avx2));
            assert!(block_accepted("--foo: '('", avx2));
            assert!(block_accepted("--foo: '}'", avx2));
            assert!(block_accepted("--foo: '[]'", avx2));
            assert!(block_accepted("--foo: '/* comment */'", avx2));
            assert!(block_accepted("--foo: \"@apply --m1;\"", avx2));
            assert!(block_accepted("--foo: '@apply --m1;'", avx2));

            assert!(block_accepted(
                "--foo: \"this is fine\" 'it really is'",
                avx2
            ));
            assert!(!block_accepted("--foo: \"don't\" } \"accept'this!\"", avx2));

            // Escapes are not supported.
            assert!(!block_accepted("--foo: \"\\n\"", avx2));
            assert!(!block_accepted("--foo: \"\\\"", avx2));

            // Nested quotes are not supported.
            assert!(!block_accepted("--foo: \"it's OK\"", avx2));
            assert!(!block_accepted("--foo: '1\" = 2.54cm'", avx2));
        });
    }

    #[test]
    fn ignoring_dangerous_after_block() {
        assert_eq!(
            find_length_of_declaration_list(
                b"a:b[selector containing difficult stuff]}paddingpaddingpadding"
            ),
            0
        );
        assert_eq!(
            find_length_of_declaration_list(
                b"a:b}[selector containing difficult stuff]paddingpaddingpadding"
            ),
            3
        );
    }

    #[test]
    fn non_ascii() {
        // Non-ASCII long after the block does not matter.
        let text = "--foo: bar}                   \u{2764}\u{FE0F}";
        let units: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(find_length_of_declaration_list(&units), 10);

        // These characters are allowed inside the block.
        for_each_lane_width(|avx2| {
            assert!(block_accepted_utf16("--foo: \"\u{2764}\u{FE0F}\"", avx2));
            assert!(block_accepted_utf16("font-family: \u{1F60A}", avx2));
            // U+017B and U+7B01 have a low byte of 0x7B, which is `{`. They must
            // not match, because a unit above 0xFF is not a `{`.
            assert!(block_accepted_utf16("--foo\u{017B}\u{7B01}: value", avx2));
        });
    }

    #[test]
    fn newline_in_string() {
        for_each_lane_width(|avx2| {
            assert!(!block_accepted("--foo: \"\n\"", avx2));
            assert!(!block_accepted("--foo: '\n'", avx2));
            assert!(!block_accepted("--foo: \"\r\"", avx2));
            assert!(!block_accepted("--foo: '\r'", avx2));
            assert!(!block_accepted("--foo: \"\u{0C}\"", avx2));
            assert!(!block_accepted("--foo: '\u{0C}'", avx2));
            assert!(!block_accepted("--longer-than-16: \"\n\"", avx2));

            // Newlines outside strings are allowed.
            assert!(block_accepted("--foo: 'bar'\n--bar: 'foo'\n", avx2));
        });
    }

    #[test]
    fn no_block_end_within_the_lookahead_gives_zero() {
        // The scan needs one lane and one byte after it. A block end in the
        // last bytes of the input is not seen.
        assert_eq!(find_length_of_declaration_list(b"a:b}"), 0);
        assert_eq!(find_length_of_declaration_list::<u8>(&[]), 0);
    }
}
