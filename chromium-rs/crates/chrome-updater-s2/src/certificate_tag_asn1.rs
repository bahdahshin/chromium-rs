// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The subset of DER that `certificate_tag.cc` uses. It takes the place of the
//! BoringSSL `CBS` parse cursor and the `CBB` builder, which no crate has.
//!
//! [`Cbs`] reads one element at a time, as `CBS_get_asn1` does. The functions
//! [`element`] and [`encode_tag`] build elements, as `CBB_add_asn1` followed by
//! `CBB_add_bytes` does. Lengths are written in the minimal form, as BoringSSL
//! writes them. The reader accepts only the minimal form too, and it rejects
//! indefinite lengths.
//!
//! A [`Tag`] is a `u32`. The class and constructed bits of the first byte are
//! in the top byte, and the tag number is in the low bits. This is the layout
//! of the `CBS_ASN1_*` constants of BoringSSL.

/// An ASN.1 tag, with the class and constructed bits in the top byte.
pub type Tag = u32;

/// `CBS_ASN1_CONSTRUCTED`.
pub const CONSTRUCTED: Tag = 0x20 << 24;

/// `CBS_ASN1_CONTEXT_SPECIFIC`.
pub const CONTEXT_SPECIFIC: Tag = 0x80 << 24;

/// `CBS_ASN1_BOOLEAN`.
pub const BOOLEAN: Tag = 1;

/// `CBS_ASN1_INTEGER`.
pub const INTEGER: Tag = 2;

/// `CBS_ASN1_BITSTRING`.
pub const BIT_STRING: Tag = 3;

/// `CBS_ASN1_OCTETSTRING`.
pub const OCTET_STRING: Tag = 4;

/// `CBS_ASN1_NULL`.
pub const NULL: Tag = 5;

/// `CBS_ASN1_OBJECT`.
pub const OBJECT: Tag = 6;

/// `CBS_ASN1_UTF8STRING`.
pub const UTF8_STRING: Tag = 12;

/// `CBS_ASN1_UTCTIME`.
pub const UTC_TIME: Tag = 23;

/// `CBS_ASN1_SEQUENCE`.
pub const SEQUENCE: Tag = CONSTRUCTED | 16;

/// `CBS_ASN1_SET`.
pub const SET: Tag = CONSTRUCTED | 17;

/// `CBS_ASN1_CONSTRUCTED | CBS_ASN1_CONTEXT_SPECIFIC | number`, the explicit
/// context tags.
pub const fn context_constructed(number: Tag) -> Tag {
    CONSTRUCTED | CONTEXT_SPECIFIC | number
}

/// `CBS_ASN1_CONTEXT_SPECIFIC | number`, the implicit primitive context tags.
pub const fn context_primitive(number: Tag) -> Tag {
    CONTEXT_SPECIFIC | number
}

/// The largest tag number that the high-number form may hold here. It keeps
/// the number below the top byte, which holds the class bits.
const MAX_HIGH_TAG_NUMBER: Tag = (1 << 17) - 1;

/// Reads the tag at the start of `data`. Returns the tag and the number of
/// bytes that it takes. Only the tag is read, not the length.
fn parse_tag(data: &[u8]) -> Option<(Tag, usize)> {
    let first = *data.first()?;
    let flags = Tag::from(first & 0xe0) << 24;
    if first & 0x1f != 0x1f {
        return Some((flags | Tag::from(first & 0x1f), 1));
    }
    // High tag number form: base 128 digits, most significant first, with the
    // high bit set on every digit but the last.
    let mut number: Tag = 0;
    let mut pos = 1;
    loop {
        let byte = *data.get(pos)?;
        // A first digit of zero means the number is not minimal.
        if pos == 1 && byte == 0x80 {
            return None;
        }
        if number > MAX_HIGH_TAG_NUMBER {
            return None;
        }
        number = (number << 7) | Tag::from(byte & 0x7f);
        pos += 1;
        if byte & 0x80 == 0 {
            break;
        }
    }
    // Numbers below 31 must use the short form.
    if number < 0x1f {
        return None;
    }
    Some((flags | number, pos))
}

/// The result of [`split_element`]: the tag, the whole element, the contents
/// and the rest.
type SplitElement<'a> = (Tag, &'a [u8], &'a [u8], &'a [u8]);

/// Splits the element at the start of `data` into its tag, its whole encoding,
/// its contents and the bytes after it. Nothing is consumed here.
fn split_element(data: &[u8]) -> Option<SplitElement<'_>> {
    let (tag, tag_len) = parse_tag(data)?;
    let first_len = *data.get(tag_len)?;
    let (len, header_len) = if first_len < 0x80 {
        (usize::from(first_len), tag_len + 1)
    } else {
        // 0x80 is the indefinite length, which DER does not allow.
        if first_len == 0x80 {
            return None;
        }
        let digits_len = usize::from(first_len & 0x7f);
        if digits_len > 4 {
            return None;
        }
        let digits = data.get(tag_len + 1..tag_len + 1 + digits_len)?;
        // A leading zero digit, or a value below 0x80, is not minimal.
        if digits.first() == Some(&0) {
            return None;
        }
        let len = digits
            .iter()
            .fold(0usize, |acc, &digit| (acc << 8) | usize::from(digit));
        if len < 0x80 {
            return None;
        }
        (len, tag_len + 1 + digits_len)
    };
    let end = header_len.checked_add(len)?;
    let element = data.get(..end)?;
    let contents = data.get(header_len..end)?;
    let rest = data.get(end..)?;
    Some((tag, element, contents, rest))
}

/// A parse cursor over DER data, like the `CBS` of BoringSSL.
#[derive(Clone, Copy, Debug)]
pub struct Cbs<'a> {
    data: &'a [u8],
}

impl<'a> Cbs<'a> {
    /// `CBS_init`.
    pub fn new(data: &'a [u8]) -> Self {
        Cbs { data }
    }

    /// `CBS_len`: the number of bytes that are left.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Whether no bytes are left.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `SpanFromCBS`: the bytes that are left. Nothing is consumed.
    pub fn as_span(&self) -> &'a [u8] {
        self.data
    }

    /// `CBS_get_any_asn1_element`: consumes the next element, whatever its tag.
    /// Returns its tag, the whole element with its header, and its contents.
    pub fn get_any_asn1_element(&mut self) -> Option<(Tag, &'a [u8], &'a [u8])> {
        let (tag, element, contents, rest) = split_element(self.data)?;
        self.data = rest;
        Some((tag, element, contents))
    }

    /// `CBS_get_asn1`: consumes the next element, which must have `tag`.
    /// Returns its contents, without the header.
    pub fn get_asn1(&mut self, tag: Tag) -> Option<&'a [u8]> {
        let (found, _, contents, rest) = split_element(self.data)?;
        if found != tag {
            return None;
        }
        self.data = rest;
        Some(contents)
    }

    /// `CBS_get_asn1_element`: consumes the next element, which must have
    /// `tag`. Returns the whole element, with its header.
    pub fn get_asn1_element(&mut self, tag: Tag) -> Option<&'a [u8]> {
        let (found, element, _, rest) = split_element(self.data)?;
        if found != tag {
            return None;
        }
        self.data = rest;
        Some(element)
    }

    /// `CBS_get_optional_asn1`. Returns `None` on a parse error. Returns
    /// `Some(None)` if the next element does not have `tag`, and then consumes
    /// nothing. Otherwise returns `Some(Some(contents))`.
    pub fn get_optional_asn1(&mut self, tag: Tag) -> Option<Option<&'a [u8]>> {
        if self.peek_asn1_tag(tag) {
            self.get_asn1(tag).map(Some)
        } else {
            Some(None)
        }
    }

    /// `CBS_peek_asn1_tag`: whether the next element has `tag`. Only the tag
    /// is read.
    pub fn peek_asn1_tag(&self, tag: Tag) -> bool {
        matches!(parse_tag(self.data), Some((found, _)) if found == tag)
    }

    /// `CBS_skip`.
    pub fn skip(&mut self, n: usize) -> Option<()> {
        self.data = self.data.get(n..)?;
        Some(())
    }

    /// `CBS_get_bytes`.
    pub fn get_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let head = self.data.get(..n)?;
        self.data = self.data.get(n..)?;
        Some(head)
    }

    /// Reads the next `N` bytes as an array, without interpreting them.
    pub fn get_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.data.split_first_chunk::<N>()?;
        self.data = rest;
        Some(*head)
    }

    /// `CBS_get_u8`.
    pub fn get_u8(&mut self) -> Option<u8> {
        self.get_array::<1>().map(|bytes| bytes[0])
    }

    /// `CBS_get_u16le`.
    pub fn get_u16le(&mut self) -> Option<u16> {
        self.get_array::<2>().map(u16::from_le_bytes)
    }

    /// `CBS_get_u32le`.
    pub fn get_u32le(&mut self) -> Option<u32> {
        self.get_array::<4>().map(u32::from_le_bytes)
    }
}

/// Appends the encoding of `tag` to `out`.
pub fn encode_tag(tag: Tag, out: &mut Vec<u8>) {
    let flags = (tag >> 24) as u8;
    let number = tag & 0x00ff_ffff;
    if number < 0x1f {
        out.push(flags | number as u8);
        return;
    }
    out.push(flags | 0x1f);
    // The digits come out least significant first, so reverse them.
    let mut digits = Vec::new();
    let mut rest = number;
    loop {
        digits.push((rest & 0x7f) as u8);
        rest >>= 7;
        if rest == 0 {
            break;
        }
    }
    let last = digits.len() - 1;
    for (i, digit) in digits.iter().rev().enumerate() {
        out.push(if i < last { digit | 0x80 } else { *digit });
    }
}

/// Appends the minimal DER encoding of a length to `out`.
fn encode_length(len: usize, out: &mut Vec<u8>) {
    if len < 0x80 {
        out.push(len as u8);
        return;
    }
    let bytes = len.to_be_bytes();
    let leading_zeros = bytes.iter().take_while(|&&byte| byte == 0).count();
    out.push(0x80 | (bytes.len() - leading_zeros) as u8);
    out.extend(bytes.iter().skip(leading_zeros));
}

/// Returns one element with `tag` and `contents`, as `CBB_add_asn1` followed
/// by `CBB_add_bytes` writes it.
pub fn element(tag: Tag, contents: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(contents.len() + 8);
    encode_tag(tag, &mut out);
    encode_length(contents.len(), &mut out);
    out.extend_from_slice(contents);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_uses_minimal_lengths() {
        assert_eq!(element(INTEGER, &[2]), vec![0x02, 0x01, 0x02]);
        assert_eq!(element(NULL, &[]), vec![0x05, 0x00]);
        let long = vec![0u8; 0x80];
        let encoded = element(OCTET_STRING, &long);
        assert_eq!(&encoded[..3], &[0x04, 0x81, 0x80]);
        let longer = vec![0u8; 0x100];
        let encoded = element(OCTET_STRING, &longer);
        assert_eq!(&encoded[..4], &[0x04, 0x82, 0x01, 0x00]);
    }

    #[test]
    fn get_asn1_round_trips_element() {
        let mut encoded = element(SEQUENCE, &element(INTEGER, &[1]));
        encoded.extend(element(NULL, &[]));
        let mut cbs = Cbs::new(&encoded);
        let body = cbs.get_asn1(SEQUENCE);
        assert_eq!(body, Some(&[0x02, 0x01, 0x01][..]));
        assert!(cbs.peek_asn1_tag(NULL));
        assert_eq!(cbs.get_asn1(INTEGER), None);
        assert_eq!(cbs.get_asn1(NULL), Some(&[][..]));
        assert!(cbs.is_empty());
    }

    #[test]
    fn rejects_non_minimal_and_indefinite_lengths() {
        assert!(Cbs::new(&[0x02, 0x80]).get_asn1(INTEGER).is_none());
        assert!(Cbs::new(&[0x02, 0x81, 0x05, 0x01])
            .get_asn1(INTEGER)
            .is_none());
        assert!(Cbs::new(&[0x02, 0x82, 0x00, 0x90, 0x00])
            .get_asn1(INTEGER)
            .is_none());
    }

    #[test]
    fn optional_absent_consumes_nothing() {
        let encoded = element(INTEGER, &[1]);
        let mut cbs = Cbs::new(&encoded);
        assert_eq!(cbs.get_optional_asn1(SEQUENCE), Some(None));
        assert_eq!(cbs.len(), encoded.len());
    }
}
