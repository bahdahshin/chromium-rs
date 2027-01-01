// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feedback/redaction_tool/url_canon_stdstring.h` and `.cc`.
//!
//! `redaction_internal::StdStringCanonOutput` writes into a `std::string`
//! directly. Its `buffer_` is the whole string, and `cur_len_` is the length
//! that has been written. `Resize` changes the length of the string at once,
//! and `Complete` sets the length to the written length. The base class
//! `CanonOutput` of the redaction tool is not in a crate, so its state, the
//! buffer and `cur_len_`, is kept here.

/// `redaction_internal::StdStringCanonOutput`: a canonicalization output that
/// writes into a byte string.
pub struct StdStringCanonOutput<'a> {
    /// `str_`: the string that the output writes into.
    str: &'a mut Vec<u8>,
    /// `cur_len_` of the base class: the number of bytes written.
    cur_len: usize,
}

impl<'a> StdStringCanonOutput<'a> {
    /// `StdStringCanonOutput(std::string* str)`: the output appends to the
    /// existing data, so the written length starts at its length.
    pub fn new(str: &'a mut Vec<u8>) -> Self {
        let cur_len = str.len();
        Self { str, cur_len }
    }

    /// `Complete()`: sets the length of the string to the written length.
    pub fn complete(&mut self) {
        self.str.resize(self.cur_len, 0);
    }

    /// `Resize(size_t sz)`: sets the length of the string to `sz` now. The
    /// written length is not changed.
    pub fn resize(&mut self, sz: usize) {
        self.str.resize(sz, 0);
    }

    /// `buffer_`: the bytes of the string, which the canonicalization writes.
    pub fn buffer(&mut self) -> &mut [u8] {
        self.str.as_mut_slice()
    }

    /// `cur_len_`: the number of bytes written so far.
    pub fn cur_len(&self) -> usize {
        self.cur_len
    }

    /// Sets `cur_len_`, as the canonicalization does while it writes.
    pub fn set_cur_len(&mut self, cur_len: usize) {
        self.cur_len = cur_len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_the_written_length_at_the_existing_length() {
        let mut out = b"abc".to_vec();
        let canon = StdStringCanonOutput::new(&mut out);
        assert_eq!(canon.cur_len(), 3);
    }

    #[test]
    fn complete_keeps_the_written_length() {
        let mut out = b"abc".to_vec();
        {
            let mut canon = StdStringCanonOutput::new(&mut out);
            canon.resize(5);
            canon.set_cur_len(2);
            canon.complete();
        }
        assert_eq!(out, b"ab");
    }

    #[test]
    fn resize_sets_the_length_now() {
        let mut out = b"abc".to_vec();
        {
            let mut canon = StdStringCanonOutput::new(&mut out);
            canon.resize(6);
            assert_eq!(canon.buffer().len(), 6);
            assert_eq!(canon.cur_len(), 3);
        }
        assert_eq!(out.len(), 6);
    }
}
