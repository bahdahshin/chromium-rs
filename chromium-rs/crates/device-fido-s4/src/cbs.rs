// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A reader for DER data, with the calls of BoringSSL's `CBS` that
//! `attestation_statement_formats.cc` uses: `CBS_get_asn1`,
//! `CBS_get_asn1_element`, `CBS_get_any_asn1`, `CBS_get_optional_asn1`,
//! `CBS_get_u8` and `CBS_skip`.
//!
//! The reader does not decode any value. It returns slices of the input, and
//! every read that does not fit the input or the syntax returns `None` (or
//! `false`).
//!
//! Only single-byte tags are read. A high-tag-number element makes the read
//! fail. Lengths are definite and are checked to be minimal and to take at
//! most four length bytes, as BoringSSL does for the length forms it accepts.

/// `CBS_ASN1_INTEGER`.
pub(crate) const ASN1_INTEGER: u8 = 0x02;
/// `CBS_ASN1_OBJECT`.
pub(crate) const ASN1_OBJECT: u8 = 0x06;
/// `CBS_ASN1_UTF8STRING`.
pub(crate) const ASN1_UTF8STRING: u8 = 0x0c;
/// `CBS_ASN1_PRINTABLESTRING`.
pub(crate) const ASN1_PRINTABLESTRING: u8 = 0x13;
/// `CBS_ASN1_IA5STRING`.
pub(crate) const ASN1_IA5STRING: u8 = 0x16;
/// `CBS_ASN1_SET`.
pub(crate) const ASN1_SET: u8 = 0x31;
/// `CBS_ASN1_SEQUENCE`, which is constructed.
pub(crate) const ASN1_SEQUENCE: u8 = 0x30;
/// `CBS_ASN1_CONSTRUCTED | CBS_ASN1_CONTEXT_SPECIFIC`.
pub(crate) const ASN1_CONSTRUCTED_CONTEXT_SPECIFIC: u8 = 0xa0;

/// The longest length field that is accepted, in bytes.
const MAX_LENGTH_BYTES: usize = 4;

/// A cursor over DER data, like `CBS`.
pub(crate) struct Cbs<'a> {
    data: &'a [u8],
}

impl<'a> Cbs<'a> {
    /// `CBS_init`.
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// Whether no bytes are left. This is `CBS_len(cbs) == 0`.
    pub(crate) fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The bytes that are left.
    pub(crate) fn remaining(&self) -> &'a [u8] {
        self.data
    }

    /// `CBS_skip`. Leaves the cursor where it is if fewer than `count` bytes
    /// are left.
    pub(crate) fn skip(&mut self, count: usize) -> bool {
        match self.data.get(count..) {
            Some(rest) => {
                self.data = rest;
                true
            }
            None => false,
        }
    }

    /// `CBS_get_u8`.
    pub(crate) fn get_u8(&mut self) -> Option<u8> {
        let (&first, rest) = self.data.split_first()?;
        self.data = rest;
        Some(first)
    }

    /// `CBS_get_any_asn1_element`: reads one element of any tag. Returns its
    /// tag, the whole element including its header, and its content.
    fn get_any_element(&mut self) -> Option<(u8, &'a [u8], &'a [u8])> {
        let data = self.data;
        let tag = *data.first()?;
        // High-tag-number form is not read, see the module documentation.
        if tag & 0x1f == 0x1f {
            return None;
        }
        let length_byte = *data.get(1)?;
        let (header_length, length) = if length_byte & 0x80 == 0 {
            (2, usize::from(length_byte))
        } else {
            let length_bytes = usize::from(length_byte & 0x7f);
            if length_bytes == 0 || length_bytes > MAX_LENGTH_BYTES {
                // Indefinite lengths are not DER, and very long ones are not
                // read.
                return None;
            }
            let bytes = data.get(2..2 + length_bytes)?;
            // A leading zero byte is not a minimal length.
            if bytes.first() == Some(&0) {
                return None;
            }
            let length = bytes
                .iter()
                .fold(0usize, |acc, &byte| (acc << 8) | usize::from(byte));
            // A length that fits in the short form must use it.
            if length < 0x80 {
                return None;
            }
            (2 + length_bytes, length)
        };
        let end = header_length.checked_add(length)?;
        let element = data.get(..end)?;
        let content = data.get(header_length..end)?;
        self.data = data.get(end..)?;
        Some((tag, element, content))
    }

    /// `CBS_get_asn1`: reads one element with `tag`, and returns its content.
    /// If the next element has another tag, nothing is read.
    pub(crate) fn get_asn1(&mut self, tag: u8) -> Option<&'a [u8]> {
        if self.data.first() != Some(&tag) {
            return None;
        }
        let (_, _, content) = self.get_any_element()?;
        Some(content)
    }

    /// `CBS_get_asn1_element`: reads one element with `tag`, and returns the
    /// whole element including its header. If the next element has another
    /// tag, nothing is read.
    pub(crate) fn get_asn1_element(&mut self, tag: u8) -> Option<&'a [u8]> {
        if self.data.first() != Some(&tag) {
            return None;
        }
        let (_, element, _) = self.get_any_element()?;
        Some(element)
    }

    /// `CBS_get_any_asn1`: reads one element of any tag, and returns its tag
    /// and content.
    pub(crate) fn get_any_asn1(&mut self) -> Option<(u8, &'a [u8])> {
        let (tag, _, content) = self.get_any_element()?;
        Some((tag, content))
    }

    /// `CBS_get_optional_asn1` with no output: if the next element has `tag`,
    /// reads it, and returns whether that worked. Otherwise nothing is read and
    /// the result is `true`.
    pub(crate) fn get_optional_asn1(&mut self, tag: u8) -> bool {
        if self.data.first() == Some(&tag) {
            self.get_asn1(tag).is_some()
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_short_and_long_form_lengths() {
        let mut cbs = Cbs::new(&[0x04, 0x02, 0xAA, 0xBB, 0x30, 0x81, 0x80]);
        assert_eq!(cbs.get_asn1(0x04), Some(&[0xAA, 0xBB][..]));
        // The long form for 0x80 bytes is minimal, but the content is missing.
        assert_eq!(cbs.get_asn1(0x30), None);
    }

    #[test]
    fn rejects_non_minimal_and_indefinite_lengths() {
        assert_eq!(Cbs::new(&[0x04, 0x81, 0x05]).get_any_asn1(), None);
        assert_eq!(Cbs::new(&[0x04, 0x82, 0x00, 0x05]).get_any_asn1(), None);
        assert_eq!(Cbs::new(&[0x04, 0x80]).get_any_asn1(), None);
    }

    #[test]
    fn wrong_tag_is_not_read_as_content() {
        let mut cbs = Cbs::new(&[0x04, 0x00]);
        assert_eq!(cbs.get_asn1(0x02), None);
        assert_eq!(cbs.get_asn1_element(0x02), None);
        // A mismatched tag does not move the cursor, as in BoringSSL.
        assert_eq!(cbs.remaining(), &[0x04, 0x00][..]);
        assert_eq!(cbs.get_asn1(0x04), Some(&[][..]));
    }

    #[test]
    fn optional_element_is_skipped_when_absent() {
        let mut cbs = Cbs::new(&[0x02, 0x00]);
        assert!(cbs.get_optional_asn1(ASN1_CONSTRUCTED_CONTEXT_SPECIFIC));
        assert_eq!(cbs.remaining().len(), 2);
    }
}
