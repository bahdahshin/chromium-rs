// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `net/third_party/uri_template/uri_template.h` that the DNS
//! code calls. That library is not ported, so the caller supplies it.

use std::collections::{BTreeMap, BTreeSet};

/// `uri_template::Expand`: expands the RFC 6570 template `template` with the
/// values in `params`.
///
/// The C++ function takes an output string and a set of variable names that
/// were found in the template, and returns whether the template is valid.
/// This trait returns all three, in that order: `(valid, expanded, vars_found)`.
/// `vars_found` holds the names of the variables that the template uses.
pub trait UriTemplateExpander {
    fn expand(
        &self,
        template: &str,
        params: &BTreeMap<String, String>,
    ) -> (bool, String, BTreeSet<String>);
}

/// A stand-in for the URI template library, for tests only.
#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::{BTreeMap, BTreeSet};

    use super::UriTemplateExpander;

    /// Expands only the templates that the DNS tests use: literal text without
    /// spaces, and the form-style variable `{?dns}`. Any other expression, an
    /// unclosed or stray brace, or a space makes the template invalid. This is
    /// not RFC 6570. Tests that use it check the crate's own logic on these
    /// templates, and they do not check the library's expansion rules.
    pub(crate) struct SubsetExpander;

    impl UriTemplateExpander for SubsetExpander {
        fn expand(
            &self,
            template: &str,
            params: &BTreeMap<String, String>,
        ) -> (bool, String, BTreeSet<String>) {
            let invalid = (false, String::new(), BTreeSet::new());
            if template.contains(' ') {
                return invalid;
            }
            let mut out = String::new();
            let mut vars = BTreeSet::new();
            let mut chars = template.chars();
            while let Some(c) = chars.next() {
                match c {
                    '}' => return invalid,
                    '{' => {
                        let mut expr = String::new();
                        let mut closed = false;
                        for e in chars.by_ref() {
                            if e == '}' {
                                closed = true;
                                break;
                            }
                            expr.push(e);
                        }
                        if !closed || expr != "?dns" {
                            return invalid;
                        }
                        vars.insert("dns".to_string());
                        if let Some(value) = params.get("dns") {
                            out.push_str("?dns=");
                            out.push_str(value);
                        }
                    }
                    _ => out.push(c),
                }
            }
            (true, out, vars)
        }
    }
}
