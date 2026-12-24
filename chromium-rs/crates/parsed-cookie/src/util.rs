// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Byte classification helpers. These mirror net/http/http_util.{h,cc}.

/// Returns true for C0 control bytes (0x00-0x1F) and DEL (0x7F).
///
/// Bytes 0x80-0xFF are not control characters.
pub(crate) fn is_control_char(c: u8) -> bool {
    c <= 0x1F || c == 0x7F
}

/// Returns true if `c` is a token character as defined in RFC 7230 section
/// 3.2.6. Bytes 0x7F-0xFF are never token characters.
pub(crate) fn is_token_char(c: u8) -> bool {
    if c <= 0x20 || c >= 0x7F {
        return false;
    }
    !matches!(
        c,
        b'(' | b')'
            | b'<'
            | b'>'
            | b'@'
            | b','
            | b';'
            | b':'
            | b'\\'
            | b'"'
            | b'/'
            | b'['
            | b']'
            | b'?'
            | b'='
            | b'{'
            | b'}'
    )
}

/// Returns true if `s` is a non-empty token.
pub(crate) fn is_token(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|&c| is_token_char(c))
}
