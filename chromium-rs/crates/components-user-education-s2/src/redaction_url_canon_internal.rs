// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feedback/redaction_tool/url_canon_internal.h` and `.cc`.
//! The character table is the C++ table, written out with a script from the
//! `.cc` file.

/// `redaction_internal::SharedCharTypes`: the bits of the character table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SharedCharTypes {
    CharQuery = 1,
    CharUserinfo = 2,
    CharIpv4 = 4,
    CharHex = 8,
    CharDec = 16,
    CharOct = 32,
    CharComponent = 64,
}

const CHAR_QUERY: u8 = SharedCharTypes::CharQuery as u8;
const CHAR_USERINFO: u8 = SharedCharTypes::CharUserinfo as u8;
const CHAR_IPV4: u8 = SharedCharTypes::CharIpv4 as u8;
const CHAR_HEX: u8 = SharedCharTypes::CharHex as u8;
const CHAR_DEC: u8 = SharedCharTypes::CharDec as u8;
const CHAR_OCT: u8 = SharedCharTypes::CharOct as u8;
const CHAR_COMPONENT: u8 = SharedCharTypes::CharComponent as u8;

/// `redaction_internal::kSharedCharTypeTable`: the types of the 256 characters.
pub const K_SHARED_CHAR_TYPE_TABLE: [u8; 256] = [
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    0,
    0,
    CHAR_QUERY | CHAR_USERINFO,
    CHAR_QUERY | CHAR_USERINFO,
    CHAR_QUERY | CHAR_USERINFO,
    0,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO,
    CHAR_QUERY | CHAR_USERINFO,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_COMPONENT,
    CHAR_QUERY,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_OCT | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_DEC | CHAR_COMPONENT,
    CHAR_QUERY,
    CHAR_QUERY,
    0,
    CHAR_QUERY,
    0,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_HEX | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_IPV4 | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY,
    CHAR_QUERY | CHAR_USERINFO | CHAR_COMPONENT,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

/// `IsCharOfType()`.
pub fn is_char_of_type(c: u8, char_type: SharedCharTypes) -> bool {
    K_SHARED_CHAR_TYPE_TABLE[usize::from(c)] & (char_type as u8) != 0
}

/// `IsQueryChar()`.
pub fn is_query_char(c: u8) -> bool {
    is_char_of_type(c, SharedCharTypes::CharQuery)
}

/// `IsIPv4Char()`.
pub fn is_ipv4_char(c: u8) -> bool {
    is_char_of_type(c, SharedCharTypes::CharIpv4)
}

/// `IsHexChar()`.
pub fn is_hex_char(c: u8) -> bool {
    is_char_of_type(c, SharedCharTypes::CharHex)
}

/// `IsComponentChar()`.
pub fn is_component_char(c: u8) -> bool {
    is_char_of_type(c, SharedCharTypes::CharComponent)
}

/// `EINVAL` on Linux.
const EINVAL: i32 = 22;

/// `redaction_internal::_itoa_s()`: writes `value` in decimal (radix 10) or in
/// lowercase hexadecimal of its 32-bit pattern (radix 16) into `buffer`, with a
/// terminating NUL when there is room. Returns 0, or `EINVAL` if the radix is
/// not 10 or 16, or if the text does not fit with its NUL.
pub fn itoa_s(value: i32, buffer: &mut [u8], radix: i32) -> i32 {
    let text = match radix {
        10 => value.to_string(),
        16 => format!("{:x}", value as u32),
        _ => return EINVAL,
    };
    let bytes = text.as_bytes();
    // `snprintf` writes as much as fits, and then a NUL if there is room.
    let copied = bytes.len().min(buffer.len().saturating_sub(1));
    for (slot, byte) in buffer.iter_mut().zip(bytes.iter().take(copied)) {
        *slot = *byte;
    }
    if let Some(nul) = buffer.get_mut(copied) {
        *nul = 0;
    }
    if bytes.len() >= buffer.len() {
        EINVAL
    } else {
        0
    }
}

/// `redaction_internal::_strtoui64()`: `strtoull` of the text, with the base
/// `base` (0, or 2 to 36). Returns the value and the number of bytes used, as
/// `endptr` tells in C. On overflow the value is `u64::MAX`. A text with no
/// digits gives zero and zero bytes used.
pub fn strtoui64(nptr: &str, base: i32) -> (u64, usize) {
    let bytes = nptr.as_bytes();
    let mut pos = 0;
    while pos < bytes.len()
        && matches!(bytes[pos], b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
    {
        pos += 1;
    }
    let mut negative = false;
    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
        negative = bytes[pos] == b'-';
        pos += 1;
    }
    let is_hex_prefix = |at: usize| {
        bytes.get(at) == Some(&b'0')
            && matches!(bytes.get(at + 1), Some(b'x' | b'X'))
            && bytes.get(at + 2).is_some_and(|b| b.is_ascii_hexdigit())
    };
    let mut radix = base as u32;
    if base == 0 {
        if is_hex_prefix(pos) {
            radix = 16;
        } else if bytes.get(pos) == Some(&b'0') {
            radix = 8;
        } else {
            radix = 10;
        }
    }
    if !(2..=36).contains(&radix) {
        return (0, 0);
    }
    if radix == 16 && is_hex_prefix(pos) {
        pos += 2;
    }
    let digits_start = pos;
    let mut value: u64 = 0;
    let mut overflow = false;
    while pos < bytes.len() {
        let Some(digit) = char::from(bytes[pos]).to_digit(36) else {
            break;
        };
        if digit >= radix {
            break;
        }
        match value
            .checked_mul(u64::from(radix))
            .and_then(|v| v.checked_add(u64::from(digit)))
        {
            Some(next) => value = next,
            None => overflow = true,
        }
        pos += 1;
    }
    if pos == digits_start {
        return (0, 0);
    }
    if overflow {
        return (u64::MAX, pos);
    }
    let result = if negative {
        0u64.wrapping_sub(value)
    } else {
        value
    };
    (result, pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_the_c_entries() {
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE.len(), 256);
        // The first and the last entries are zero.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0], 0);
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x1f], 0);
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0xff], 0);
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x7f], 0);
        // `!` is query, userinfo and component.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x21], 1 | 2 | 64);
        // `'` is not allowed anywhere.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x27], 0);
        // `0` is in every class except the query-only ones.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x30], 1 | 2 | 4 | 8 | 16 | 32 | 64);
        // `8` is not octal.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x38], 1 | 2 | 4 | 8 | 16 | 64);
        // `X` is IPv4 but not hex.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x58], 1 | 2 | 4 | 64);
        // `a` is hex, `g` is not.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x61], 1 | 2 | 4 | 8 | 64);
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x67], 1 | 2 | 64);
        // `~` is a component character.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x7e], 1 | 2 | 64);
        // The `{` is query only.
        assert_eq!(K_SHARED_CHAR_TYPE_TABLE[0x7b], 1);
    }

    #[test]
    fn char_predicates_use_the_table() {
        assert!(is_query_char(b'?'));
        assert!(!is_query_char(b'#'));
        assert!(is_ipv4_char(b'.'));
        assert!(!is_ipv4_char(b'g'));
        assert!(is_hex_char(b'F'));
        assert!(!is_hex_char(b'G'));
        assert!(is_component_char(b'-'));
        assert!(!is_component_char(b'/'));
        assert!(is_char_of_type(b'$', SharedCharTypes::CharUserinfo));
    }

    #[test]
    fn itoa_writes_decimal_and_hex() {
        let mut buffer = [0u8; 16];
        assert_eq!(itoa_s(-42, &mut buffer, 10), 0);
        assert_eq!(&buffer[..4], b"-42\0");
        assert_eq!(itoa_s(255, &mut buffer, 16), 0);
        assert_eq!(&buffer[..3], b"ff\0");
        assert_eq!(itoa_s(-1, &mut buffer, 16), 0);
        assert_eq!(&buffer[..9], b"ffffffff\0");
    }

    #[test]
    fn itoa_rejects_other_radixes_and_short_buffers() {
        let mut buffer = [0u8; 16];
        assert_eq!(itoa_s(1, &mut buffer, 8), EINVAL);
        let mut short = [0u8; 3];
        assert_eq!(itoa_s(12345, &mut short, 10), EINVAL);
        // The text is cut, and the NUL is written at the end.
        assert_eq!(&short, b"12\0");
    }

    #[test]
    fn strtoui64_parses_like_strtoull() {
        assert_eq!(strtoui64("123abc", 10), (123, 3));
        assert_eq!(strtoui64("  +7", 10), (7, 4));
        assert_eq!(strtoui64("-1", 10), (u64::MAX, 2));
        assert_eq!(strtoui64("0x1F", 0), (31, 4));
        assert_eq!(strtoui64("0x1F", 16), (31, 4));
        assert_eq!(strtoui64("017", 0), (15, 3));
        assert_eq!(strtoui64("0xg", 0), (0, 1));
        assert_eq!(strtoui64("zz", 36), (1295, 2));
        assert_eq!(strtoui64("abc", 10), (0, 0));
        assert_eq!(strtoui64("", 10), (0, 0));
        assert_eq!(strtoui64("1", 1), (0, 0));
    }

    #[test]
    fn strtoui64_saturates_on_overflow() {
        assert_eq!(strtoui64("18446744073709551616", 10), (u64::MAX, 20));
        assert_eq!(strtoui64("18446744073709551615", 10), (u64::MAX, 20));
    }
}
