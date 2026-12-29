// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/io_utils.h` and `io_utils.cc`.
//!
//! The C++ code is built on `std::ostream` and `std::istream` manipulators.
//! Here `LimitedOutputStream` wraps a `std::io::Write`, `as_hex` returns a
//! `String`, `PrefixSep` returns the separator text, and `TextInput` is a
//! cursor over bytes that keeps the C++ fail state.

use std::io::{self, Write};

/// `LimitedOutputStream`: passes at most `limit` lines of output to the wrapped
/// writer, and then writes a notice that further output is suppressed.
///
/// Text is collected until `end_line` (the `std::endl` of the C++ code), which
/// flushes it. If the limit is reached, later text is discarded.
pub struct LimitedOutputStream<W: Write> {
    out: W,
    limit: i32,
    counter: i32,
    pending: Vec<u8>,
}

impl<W: Write> LimitedOutputStream<W> {
    /// `LimitedOutputStream(std::ostream& os, int limit)`.
    pub fn new(out: W, limit: i32) -> Self {
        LimitedOutputStream {
            out,
            limit,
            counter: 0,
            pending: Vec::new(),
        }
    }

    /// The wrapped writer, to read what has been written.
    pub fn writer(&self) -> &W {
        &self.out
    }

    /// `full()`: whether the limit has been reached. Callers skip the work of
    /// building a message when this is true.
    pub fn full(&self) -> bool {
        self.counter >= self.limit
    }

    /// `operator<<`: adds text to the pending output.
    pub fn write_text(&mut self, text: &str) {
        self.pending.extend_from_slice(text.as_bytes());
    }

    /// `std::endl`: adds a newline and flushes the pending output.
    pub fn end_line(&mut self) -> io::Result<()> {
        self.pending.push(b'\n');
        self.sync()
    }

    /// `StreamBuf::sync`: writes the pending output, and counts the line.
    /// Once the limit is reached, the pending output is discarded instead.
    pub fn sync(&mut self) -> io::Result<()> {
        if self.full() {
            self.pending.clear();
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        self.out.write_all(&pending)?;
        self.counter += 1;
        if self.counter >= self.limit {
            self.out.write_all(b"(Additional output suppressed)\n")?;
        }
        self.out.flush()
    }
}

impl<W: Write> Drop for LimitedOutputStream<W> {
    fn drop(&mut self) {
        // Warns in case the output was not flushed with `end_line`.
        if !self.pending.is_empty() {
            eprintln!(
                "Warning: LimitedOutputStream has {} bytes of unflushed output.",
                self.pending.len()
            );
        }
    }
}

/// `AsHex<N, T>` for an unsigned `T`: renders the low `digits` hex digits of
/// `value`, in uppercase and with leading zeros. If `value` has more digits
/// than that, the output starts with "...".
pub fn as_hex_u64(value: u64, digits: usize) -> String {
    let mut shifted = value;
    let mut buf = vec![b'0'; digits];
    for slot in buf.iter_mut().rev() {
        *slot = HEX_DIGITS[(shifted & 0x0F) as usize];
        shifted >>= 4;
    }
    let mut out = String::new();
    if shifted != 0 {
        out.push_str("..."); // To indicate data truncation.
    }
    out.push_str(&String::from_utf8_lossy(&buf));
    out
}

/// `AsHex<N, T>` for a signed `T`. The value is shifted arithmetically, so a
/// negative value always has "..." before its digits.
pub fn as_hex_i64(value: i64, digits: usize) -> String {
    let mut shifted = value;
    let mut buf = vec![b'0'; digits];
    for slot in buf.iter_mut().rev() {
        *slot = HEX_DIGITS[(shifted & 0x0F) as usize];
        shifted >>= 4;
    }
    let mut out = String::new();
    if shifted != 0 {
        out.push_str("..."); // To indicate data truncation, or negative values.
    }
    out.push_str(&String::from_utf8_lossy(&buf));
    out
}

const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

/// `PrefixSep`: gives the separator before every item but the first.
///
/// ```text
/// let mut sep = PrefixSep::new(",");
/// for i in [3, 1, 4] { out += sep.next_prefix(); out += &i.to_string(); }
/// // out is "3,1,4"
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixSep {
    sep: String,
    first: bool,
}

impl PrefixSep {
    /// `PrefixSep(const std::string& sep_str)`.
    pub fn new(sep: &str) -> Self {
        PrefixSep {
            sep: sep.to_string(),
            first: true,
        }
    }

    /// `operator<<(std::ostream&, PrefixSep&)`: the text to write before the
    /// next item. Empty for the first item.
    pub fn next_prefix(&mut self) -> &str {
        if self.first {
            self.first = false;
            ""
        } else {
            &self.sep
        }
    }
}

/// `EatChar`: the input must have this character next. If it does not, the
/// input is marked as failed. The character is consumed either way, as in the
/// C++ `istr.get()`.
pub fn eat_char(input: &mut TextInput<'_>, ch: u8) {
    if !input.failed && input.get() != Some(ch) {
        input.failed = true;
    }
}

/// `StrictUInt<T>`: reads an unsigned decimal integer with no leading white
/// space or sign. If there is no digit next, or the value does not fit in `T`,
/// the input is marked as failed. The value is not returned in that case.
pub fn strict_uint<T: StrictDigits>(input: &mut TextInput<'_>) -> Option<T> {
    if input.failed || !input.peek().is_some_and(|byte| byte.is_ascii_digit()) {
        input.failed = true;
        return None;
    }
    let mut value = T::default();
    while let Some(byte) = input.peek() {
        if !byte.is_ascii_digit() {
            break;
        }
        input.get();
        match value.checked_push(byte - b'0') {
            Some(next) => value = next,
            None => {
                input.failed = true;
                return None;
            }
        }
    }
    Some(value)
}

/// An unsigned integer type that `strict_uint` can read.
pub trait StrictDigits: Copy + Default {
    /// Returns `self * 10 + digit`, or `None` if that does not fit.
    fn checked_push(self, digit: u8) -> Option<Self>;
}

macro_rules! impl_strict_digits {
    ($($t:ty),* $(,)?) => {
        $(
            impl StrictDigits for $t {
                fn checked_push(self, digit: u8) -> Option<Self> {
                    self.checked_mul(10)?.checked_add(<$t>::from(digit))
                }
            }
        )*
    };
}

impl_strict_digits!(u16, u32, u64);

/// A cursor over bytes with the fail state of a C++ `std::istream`: once it
/// has failed, reads do nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextInput<'a> {
    data: &'a [u8],
    pos: usize,
    failed: bool,
}

impl<'a> TextInput<'a> {
    /// Starts reading at the beginning of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        TextInput {
            data,
            pos: 0,
            failed: false,
        }
    }

    /// `fail()`: whether a read has failed.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// `peek()`: the next byte, without consuming it.
    pub fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    /// `get()`: the next byte, consuming it. `None` at the end.
    pub fn get(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.pos += 1;
        }
        byte
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limited_output_stream() {
        let mut los = LimitedOutputStream::new(Vec::new(), 3);
        assert!(!los.full());
        assert_eq!(b"", los.writer().as_slice());
        // Line 1.
        los.write_text("a");
        los.write_text("1");
        los.write_text("b");
        los.write_text("2");
        los.write_text("c");
        los.write_text("3");
        assert!(los.end_line().is_ok());
        assert!(!los.full());
        assert_eq!(b"a1b2c3\n", los.writer().as_slice());
        // Line 2. Manual new lines don't count.
        los.write_text("\r\r\n\n");
        assert!(los.end_line().is_ok());
        assert!(!los.full());
        assert_eq!(b"a1b2c3\n\r\r\n\n\n", los.writer().as_slice());
        // Line 3.
        los.write_text("blah");
        los.write_text("137");
        assert!(!los.full());
        assert!(los.end_line().is_ok());
        assert!(los.full());
        assert_eq!(
            b"a1b2c3\n\r\r\n\n\nblah137\n(Additional output suppressed)\n",
            los.writer().as_slice()
        );
        // Not testing adding more lines: the behavior is undefined since we rely
        // on the caller suppressing output if `full()` is true.
    }

    #[test]
    fn as_hex() {
        assert_eq!("00000000", as_hex_u64(0, 8));
        assert_eq!("12345678", as_hex_u64(0x1234_5678, 8));
        assert_eq!("9ABCDEF0", as_hex_u64(0x9ABC_DEF0, 8));
        assert_eq!("(00000064)", format!("({})", as_hex_u64(100, 8)));
        assert_eq!("00FFFF", as_hex_u64(0xFFFF, 6));
        assert_eq!("FFFF", as_hex_u64(0xFFFF, 4));
        assert_eq!("...FF", as_hex_u64(0xFFFF, 2));
        assert_eq!("...00", as_hex_u64(0x100, 2));
        assert_eq!("FF", as_hex_u64(0xFF, 2));
        assert_eq!("132457689BACDEF0", as_hex_u64(0x1324_5768_9BAC_DEF0, 16));
        assert_eq!("000000000001", as_hex_u64(1, 12));
        assert_eq!("00000089", as_hex_u64(137, 8));
        assert_eq!("...FFFFFFFF", as_hex_i64(-1, 8));
        assert_eq!("7FFF", as_hex_i64(0x7FFF, 4));
        assert_eq!("...8000", as_hex_i64(-0x8000, 4));
        assert_eq!("8000", as_hex_u64(0x8000, 4));
    }

    #[test]
    fn prefix_sep() {
        let mut sep = PrefixSep::new(",");
        let mut out = String::new();
        out.push_str(sep.next_prefix());
        out.push('3');
        assert_eq!("3", out);
        out.push_str(sep.next_prefix());
        out.push('1');
        assert_eq!("3,1", out);
        for item in ["4", "1", "59"] {
            out.push_str(sep.next_prefix());
            out.push_str(item);
        }
        assert_eq!("3,1,4,1,59", out);
    }

    #[test]
    fn prefix_sep_alt() {
        let mut sep = PrefixSep::new("  ");
        let mut out = String::new();
        out.push_str(sep.next_prefix());
        out.push('3');
        assert_eq!("3", out);
        out.push_str(sep.next_prefix());
        out.push('1');
        assert_eq!("3  1", out);
        for item in ["4", "1", "59"] {
            out.push_str(sep.next_prefix());
            out.push_str(item);
        }
        assert_eq!("3  1  4  1  59", out);
    }

    #[test]
    fn eat_char_cases() {
        let mut input = TextInput::new(b"a,1");
        eat_char(&mut input, b'a');
        eat_char(&mut input, b',');
        eat_char(&mut input, b'1');
        assert!(!input.failed());

        let mut input = TextInput::new(b"a,a");
        eat_char(&mut input, b'a');
        eat_char(&mut input, b',');
        eat_char(&mut input, b'1');
        assert!(input.failed());

        let mut input = TextInput::new(b"a");
        eat_char(&mut input, b'a');
        eat_char(&mut input, b',');
        eat_char(&mut input, b'1');
        assert!(input.failed());

        let mut input = TextInput::new(b"x");
        eat_char(&mut input, b'X');
        assert!(input.failed());

        let mut input = TextInput::new(b"_\n");
        eat_char(&mut input, b'_');
        eat_char(&mut input, b'\n');
        assert!(!input.failed());
    }

    #[test]
    fn strict_uint_cases() {
        let mut input = TextInput::new(b"1234");
        assert_eq!(Some(1234_u32), strict_uint(&mut input));
        assert!(!input.failed());

        let mut input = TextInput::new(b"001234");
        assert_eq!(Some(1234_u32), strict_uint(&mut input));
        assert!(!input.failed());

        let mut input = TextInput::new(b"blahblah");
        assert_eq!(None, strict_uint::<u32>(&mut input));
        assert!(input.failed());

        let mut input = TextInput::new(b"137suffix");
        assert_eq!(Some(137_u32), strict_uint(&mut input));
        assert!(!input.failed());

        let mut input = TextInput::new(b" 1234");
        assert_eq!(None, strict_uint::<u32>(&mut input));
        assert!(input.failed());

        let mut input = TextInput::new(b"-1234");
        assert_eq!(None, strict_uint::<u32>(&mut input));
        assert!(input.failed());

        let mut input = TextInput::new(b"65535");
        assert_eq!(Some(65535_u16), strict_uint(&mut input));
        assert!(!input.failed());

        let mut input = TextInput::new(b"65536");
        assert_eq!(None, strict_uint::<u16>(&mut input)); // Overflow.
        assert!(input.failed());

        let mut input = TextInput::new(b"1000000000001");
        assert_eq!(Some(1_000_000_000_001_u64), strict_uint(&mut input));
        assert!(!input.failed());
    }

    #[test]
    fn parse_simple_equations() {
        let mut input = TextInput::new(b"123+456=579,4-3=1");
        let a: Option<u32> = strict_uint(&mut input);
        eat_char(&mut input, b'+');
        let b: Option<u32> = strict_uint(&mut input);
        eat_char(&mut input, b'=');
        let c: Option<u32> = strict_uint(&mut input);
        assert_eq!((Some(123), Some(456), Some(579)), (a, b, c));
        assert!(!input.failed());
        eat_char(&mut input, b',');
        assert!(!input.failed());
        let a: Option<u32> = strict_uint(&mut input);
        eat_char(&mut input, b'-');
        let b: Option<u32> = strict_uint(&mut input);
        eat_char(&mut input, b'=');
        let c: Option<u32> = strict_uint(&mut input);
        assert_eq!((Some(4), Some(3), Some(1)), (a, b, c));
        assert!(!input.failed());
    }
}
