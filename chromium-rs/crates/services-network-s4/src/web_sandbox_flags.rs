// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/web_sandbox_flags.{h,cc}`.
//!
//! The C++ type `mojom::WebSandboxFlags` is a flag set: its values are
//! combined with `|`, `&` and `~`. The Rust mojom enum has no such
//! combinations, so the flag set is `WebSandboxFlagSet`, a wrapper of the bits.

use chromium_mojom::services::network::public::mojom::web_sandbox_flags::WebSandboxFlags;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Not};

/// A set of sandbox flags: the bit pattern of C++ `mojom::WebSandboxFlags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WebSandboxFlagSet(pub i32);

impl WebSandboxFlagSet {
    pub const kNone: Self = Self(0);
    pub const kAll: Self = Self(-1);
    pub const kDownloads: Self = Self(32768);
    pub const kForms: Self = Self(8);
    pub const kModals: Self = Self(4096);
    pub const kOrientationLock: Self = Self(1024);
    pub const kPointerLock: Self = Self(256);
    pub const kPopups: Self = Self(64);
    pub const kTopNavigationToCustomProtocols: Self = Self(131072);
    pub const kPropagatesToAuxiliaryBrowsingContexts: Self = Self(2048);
    pub const kPresentationController: Self = Self(8192);
    pub const kOrigin: Self = Self(4);
    pub const kAutomaticFeatures: Self = Self(128);
    pub const kScripts: Self = Self(16);
    pub const kStorageAccessByUserActivation: Self = Self(65536);
    pub const kTopNavigation: Self = Self(32);
    pub const kTopNavigationByUserActivation: Self = Self(16384);
    pub const kAllowSameSiteNoneCookies: Self = Self(262144);

    /// The flags of a mojom value.
    pub fn from_mojom(flags: WebSandboxFlags) -> Self {
        Self(flags as i32)
    }

    /// The mojom value for these bits, or `None` if the bits are not one
    /// listed value.
    pub fn to_mojom(self) -> Option<WebSandboxFlags> {
        WebSandboxFlags::from_i32(self.0)
    }
}

impl BitAnd for WebSandboxFlagSet {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitOr for WebSandboxFlagSet {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAndAssign for WebSandboxFlagSet {
    fn bitand_assign(&mut self, rhs: Self) {
        *self = *self & rhs;
    }
}

impl BitOrAssign for WebSandboxFlagSet {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

impl Not for WebSandboxFlagSet {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0)
    }
}

/// C++ `WebSandboxFlagsParsingResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSandboxFlagsParsingResult {
    /// The parsed policy.
    pub flags: WebSandboxFlagSet,
    /// The console error message for invalid input. Empty when there are no
    /// errors.
    pub error_message: String,
}

/// HTML whitespace: " \n\t\r\f".
fn is_html_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\t' | '\r' | '\u{000C}')
}

/// C++ `ParseWebSandboxToken` (in the anonymous namespace).
fn ParseWebSandboxToken(token: &str) -> WebSandboxFlagSet {
    let lowered = token.to_ascii_lowercase();
    match lowered.as_str() {
        "allow-downloads" => WebSandboxFlagSet::kDownloads,
        "allow-forms" => WebSandboxFlagSet::kForms,
        "allow-modals" => WebSandboxFlagSet::kModals,
        "allow-orientation-lock" => WebSandboxFlagSet::kOrientationLock,
        "allow-pointer-lock" => WebSandboxFlagSet::kPointerLock,
        "allow-popups" => {
            WebSandboxFlagSet::kPopups | WebSandboxFlagSet::kTopNavigationToCustomProtocols
        }
        "allow-popups-to-escape-sandbox" => {
            WebSandboxFlagSet::kPropagatesToAuxiliaryBrowsingContexts
        }
        "allow-presentation" => WebSandboxFlagSet::kPresentationController,
        "allow-same-origin" => WebSandboxFlagSet::kOrigin,
        "allow-scripts" => WebSandboxFlagSet::kAutomaticFeatures | WebSandboxFlagSet::kScripts,
        "allow-storage-access-by-user-activation" => {
            WebSandboxFlagSet::kStorageAccessByUserActivation
        }
        "allow-top-navigation" => {
            WebSandboxFlagSet::kTopNavigation | WebSandboxFlagSet::kTopNavigationToCustomProtocols
        }
        "allow-top-navigation-by-user-activation" => {
            WebSandboxFlagSet::kTopNavigationByUserActivation
        }
        "allow-top-navigation-to-custom-protocols" => {
            WebSandboxFlagSet::kTopNavigationToCustomProtocols
        }
        "allow-same-site-none-cookies" => WebSandboxFlagSet::kAllowSameSiteNoneCookies,
        _ => WebSandboxFlagSet::kNone,
    }
}

/// C++ `ParseWebSandboxPolicy`.
///
/// `input` is UTF-8: it comes from a sandbox attribute or header, which the
/// Rust side receives as a string.
pub fn ParseWebSandboxPolicy(
    input: &str,
    ignored_flags: WebSandboxFlagSet,
) -> WebSandboxFlagsParsingResult {
    let mut out = WebSandboxFlagsParsingResult {
        flags: WebSandboxFlagSet::kAll,
        error_message: String::new(),
    };

    // Tokens in order, with duplicates. The error tokens keep the order of
    // their first appearance.
    let mut error_tokens: Vec<&str> = Vec::new();
    for token in input
        .split(is_html_whitespace)
        .filter(|token| !token.is_empty())
    {
        let mut flags = !ParseWebSandboxToken(token);
        flags |= ignored_flags;
        out.flags &= flags;
        if flags == WebSandboxFlagSet::kAll {
            error_tokens.push(token);
        }
    }

    if !error_tokens.is_empty() {
        // Removes duplicates, keeping the first appearance.
        let mut unique: Vec<&str> = Vec::new();
        for token in error_tokens {
            if !unique.contains(&token) {
                unique.push(token);
            }
        }
        let suffix = if unique.len() > 1 {
            "' are invalid sandbox flags."
        } else {
            "' is an invalid sandbox flag."
        };
        out.error_message = format!("'{}{}", unique.join("', '"), suffix);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(flags: WebSandboxFlagSet, error: &str) -> WebSandboxFlagsParsingResult {
        WebSandboxFlagsParsingResult {
            flags,
            error_message: error.to_string(),
        }
    }

    fn not(flags: WebSandboxFlagSet) -> WebSandboxFlagSet {
        !flags
    }

    fn parse(input: &str) -> WebSandboxFlagsParsingResult {
        ParseWebSandboxPolicy(input, WebSandboxFlagSet::kNone)
    }

    #[test]
    fn all() {
        let k = WebSandboxFlagSet::kAll;
        let d = WebSandboxFlagSet::kDownloads;
        let f = WebSandboxFlagSet::kForms;
        let cases: Vec<(&str, WebSandboxFlagsParsingResult)> = vec![
            ("", r(k, "")),
            ("allow-downloads", r(not(d), "")),
            ("allow-forms", r(not(f), "")),
            ("allow-modals", r(not(WebSandboxFlagSet::kModals), "")),
            (
                "allow-orientation-lock",
                r(not(WebSandboxFlagSet::kOrientationLock), ""),
            ),
            (
                "allow-pointer-lock",
                r(not(WebSandboxFlagSet::kPointerLock), ""),
            ),
            (
                "allow-popups",
                r(
                    not(WebSandboxFlagSet::kPopups)
                        & not(WebSandboxFlagSet::kTopNavigationToCustomProtocols),
                    "",
                ),
            ),
            (
                "allow-popups-to-escape-sandbox",
                r(
                    not(WebSandboxFlagSet::kPropagatesToAuxiliaryBrowsingContexts),
                    "",
                ),
            ),
            (
                "allow-presentation",
                r(not(WebSandboxFlagSet::kPresentationController), ""),
            ),
            ("allow-same-origin", r(not(WebSandboxFlagSet::kOrigin), "")),
            (
                "allow-scripts",
                r(
                    not(WebSandboxFlagSet::kAutomaticFeatures) & not(WebSandboxFlagSet::kScripts),
                    "",
                ),
            ),
            (
                "allow-storage-access-by-user-activation",
                r(not(WebSandboxFlagSet::kStorageAccessByUserActivation), ""),
            ),
            (
                "allow-top-navigation",
                r(
                    not(WebSandboxFlagSet::kTopNavigation)
                        & not(WebSandboxFlagSet::kTopNavigationToCustomProtocols),
                    "",
                ),
            ),
            (
                "allow-top-navigation-by-user-activation",
                r(not(WebSandboxFlagSet::kTopNavigationByUserActivation), ""),
            ),
            (
                "allow-top-navigation-to-custom-protocols",
                r(not(WebSandboxFlagSet::kTopNavigationToCustomProtocols), ""),
            ),
            (
                "allow-same-site-none-cookies",
                r(not(WebSandboxFlagSet::kAllowSameSiteNoneCookies), ""),
            ),
            ("allow-downloads allow-forms", r(not(d) & not(f), "")),
            ("allow-downloads\nallow-forms", r(not(d) & not(f), "")),
            ("allow-downloads\tallow-forms", r(not(d) & not(f), "")),
            ("allow-downloads\rallow-forms", r(not(d) & not(f), "")),
            (
                "allow-downloads\u{000B}allow-forms",
                r(
                    k,
                    "'allow-downloads\u{000B}allow-forms' is an invalid sandbox flag.",
                ),
            ),
            ("ALLOW-DOWNLOADS", r(not(d), "")),
            ("AlLoW-DoWnLoAdS", r(not(d), "")),
            (" allow-downloads", r(not(d), "")),
            ("allow-downloads ", r(not(d), "")),
            (" allow-downloads ", r(not(d), "")),
            ("allow-downloads  allow-forms", r(not(d) & not(f), "")),
            (
                "-allow-downloads",
                r(k, "'-allow-downloads' is an invalid sandbox flag."),
            ),
            (
                "+allow-downloads",
                r(k, "'+allow-downloads' is an invalid sandbox flag."),
            ),
            ("allow-downloads allow-downloads", r(not(d), "")),
            ("b a b a", r(k, "'b', 'a' are invalid sandbox flags.")),
            ("a b a b", r(k, "'a', 'b' are invalid sandbox flags.")),
            (
                "allow-downloads invalid",
                r(not(d), "'invalid' is an invalid sandbox flag."),
            ),
            (
                "invalid allow-downloads",
                r(not(d), "'invalid' is an invalid sandbox flag."),
            ),
            (
                "a allow-downloads b",
                r(not(d), "'a', 'b' are invalid sandbox flags."),
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(parse(input), expected, "input = {input:?}");
        }
    }

    #[test]
    fn ignored_flags_are_kept_as_allowed() {
        let ignored = WebSandboxFlagSet::kDownloads;
        let result = ParseWebSandboxPolicy("allow-forms", ignored);
        // The ignored flag stays set (it is not cleared by the token).
        assert_eq!(result.flags, not(WebSandboxFlagSet::kForms) | ignored);
        assert_eq!(result.error_message, "");
    }

    #[test]
    fn mojom_round_trip() {
        let set = WebSandboxFlagSet::from_mojom(WebSandboxFlags::kForms);
        assert_eq!(set.to_mojom(), Some(WebSandboxFlags::kForms));
        assert_eq!(
            (WebSandboxFlagSet::kForms | WebSandboxFlagSet::kModals).to_mojom(),
            None
        );
    }
}
