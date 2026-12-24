// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Splits `name=value&...` strings. Port of `query_string` in `tag.cc`.

use chromium_base::strings::trim_ascii_whitespace;

use crate::url_unescape::unescape_url_component;

/// An attribute in a metainstaller tag or app installer data args string.
/// The first value is the name and the second is the value.
pub type Attribute = (String, String);

/// Splits `query` on `&`. Pieces are trimmed, and empty pieces are dropped.
/// Names and values are trimmed too. Values are unescaped if `unescape_value`
/// is true, and not otherwise.
///
/// A piece with no `=` gives a name with an empty value. A value may contain
/// more `=` characters, which are kept.
pub fn split(query: &str, unescape_value: bool) -> Vec<Attribute> {
    let mut attributes = Vec::new();
    for piece in query.split('&') {
        let piece = trim_ascii_whitespace(piece);
        if piece.is_empty() {
            continue;
        }
        match piece.split_once('=') {
            None => {
                attributes.push((trim_ascii_whitespace(piece).to_string(), String::new()));
            }
            Some((name, value)) => {
                let name = trim_ascii_whitespace(name);
                let value = trim_ascii_whitespace(value);
                let value = if unescape_value {
                    // Tag values can hold invalid UTF-8 after unescaping.
                    String::from_utf8_lossy(&unescape_url_component(value)).into_owned()
                } else {
                    value.to_string()
                };
                attributes.push((name.to_string(), value));
            }
        }
    }
    attributes
}
