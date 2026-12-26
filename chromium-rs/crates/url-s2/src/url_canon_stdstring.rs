// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/url_canon_stdstring.h` and `url/url_canon_stdstring.cc`: a canonicalizer
//! output that appends to a byte string.
//!
//! The C++ class writes straight into the buffer of a `std::string`. Here the
//! output is a [`CanonOutput`] that starts with the bytes of the string. Call
//! [`StdStringCanonOutput::complete`] to copy the result back into the string.

use std::ops::Deref;
use std::ops::DerefMut;

use url_s1::url_canon::CanonOutput;

/// Writes into a byte string given to [`StdStringCanonOutput::new`].
///
/// The given string is appended to; any existing data is kept. The result is
/// only in the string after [`StdStringCanonOutput::complete`] is called. This
/// object derefs to the [`CanonOutput`], so it can be passed wherever one is
/// expected.
#[derive(Debug)]
pub struct StdStringCanonOutput<'a> {
    str: &'a mut Vec<u8>,
    output: CanonOutput,
}

impl<'a> StdStringCanonOutput<'a> {
    /// Starts writing after the existing bytes of `str`.
    pub fn new(str: &'a mut Vec<u8>) -> Self {
        let mut output = CanonOutput::new();
        // The existing data is already written, so it is appended first.
        output.append(str.as_slice());
        Self { str, output }
    }

    /// Copies everything written into the string. Must be called after writing
    /// has completed and before the string is used.
    pub fn complete(&mut self) {
        self.str.clear();
        self.str.extend_from_slice(self.output.view());
    }

    /// Changes the capacity of the output. The string itself is only changed by
    /// [`StdStringCanonOutput::complete`].
    pub fn resize(&mut self, sz: usize) {
        self.output.resize(sz);
    }
}

impl Deref for StdStringCanonOutput<'_> {
    type Target = CanonOutput;

    fn deref(&self) -> &CanonOutput {
        &self.output
    }
}

impl DerefMut for StdStringCanonOutput<'_> {
    fn deref_mut(&mut self) -> &mut CanonOutput {
        &mut self.output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_to_existing_data_and_completes() {
        let mut text = b"ab".to_vec();
        {
            let mut out = StdStringCanonOutput::new(&mut text);
            out.push_back(b'c');
            out.append(b"de");
            out.complete();
        }
        assert_eq!(text, b"abcde");
    }

    #[test]
    fn complete_without_writing_keeps_the_string() {
        let mut text = b"xyz".to_vec();
        {
            let mut out = StdStringCanonOutput::new(&mut text);
            out.complete();
        }
        assert_eq!(text, b"xyz");
    }

    #[test]
    fn empty_string_starts_empty() {
        let mut text = Vec::new();
        {
            let mut out = StdStringCanonOutput::new(&mut text);
            assert_eq!(out.length(), 0);
            out.append(b"q");
            out.complete();
        }
        assert_eq!(text, b"q");
    }
}
