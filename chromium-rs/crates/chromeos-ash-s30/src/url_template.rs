// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::ReplaceStringPlaceholders` for the URL templates of the session API.
//!
//! The templates use `$1`, `$2`, ... The replacement is done in one pass, so a
//! value that contains `$2` is not replaced again, as in C++.

/// `base::ReplaceStringPlaceholders(format_string, subst, nullptr)` for the
/// placeholders `$1` to `$9`. A placeholder whose number is larger than the
/// number of values is left out, as `ReplaceStringPlaceholders` does for a
/// missing value.
pub fn replace_string_placeholders(template: &str, subst: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('$') => {
                out.push('$');
                while chars.next_if_eq(&'$').is_some() {
                    out.push('$');
                }
            }
            Some(digit @ '1'..='9') => {
                let index = digit as usize - '1' as usize;
                if let Some(value) = subst.get(index) {
                    out.push_str(value);
                }
            }
            // Any other character after `$`, and a `$` at the end, give nothing.
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_in_one_pass() {
        assert_eq!(
            replace_string_placeholders("v1/$1/sessions/$2", &["$2", "s"]),
            "v1/$2/sessions/s"
        );
    }

    #[test]
    fn drops_invalid_placeholders_and_shortens_runs() {
        assert_eq!(replace_string_placeholders("a$b$0c$", &["x"]), "ac");
        assert_eq!(replace_string_placeholders("$$1$$$", &["x"]), "$1$$");
        assert_eq!(replace_string_placeholders("a$2b", &["x"]), "ab");
    }
}
