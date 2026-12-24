// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Exclusion and warning reasons reported by the cookie line parser.
//!
//! This is the subset of net/cookies/cookie_inclusion_status.h that
//! ParsedCookie can produce.

/// Why a cookie line was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionReason {
    /// Both the name and the value are empty.
    NoCookieContent,
    /// The name and value together are longer than
    /// `ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE` bytes.
    NameValuePairExceedsMaxSize,
    /// The name, value or an attribute contains a control character, a
    /// character that is not allowed in that position, or the line contains
    /// a NUL, CR or LF byte.
    DisallowedCharacter,
}

/// A non-fatal problem found while parsing a cookie line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningReason {
    /// An attribute value was longer than
    /// `ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE` bytes. The attribute
    /// is dropped and the rest of the cookie is kept.
    AttributeValueExceedsMaxSize,
}

/// The result of parsing a cookie line.
///
/// A cookie is included when there is no exclusion reason. Warnings do not
/// exclude a cookie.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseStatus {
    exclusion: Option<ExclusionReason>,
    warnings: Vec<WarningReason>,
}

impl ParseStatus {
    /// Returns true if no exclusion reason was recorded.
    pub fn is_include(&self) -> bool {
        self.exclusion.is_none()
    }

    /// Returns the exclusion reason, if the cookie line was rejected.
    pub fn exclusion_reason(&self) -> Option<ExclusionReason> {
        self.exclusion
    }

    /// Returns true if `reason` was recorded as a warning.
    pub fn has_warning(&self, reason: WarningReason) -> bool {
        self.warnings.contains(&reason)
    }

    pub(crate) fn set_exclusion(&mut self, reason: ExclusionReason) {
        self.exclusion = Some(reason);
    }

    pub(crate) fn add_warning(&mut self, reason: WarningReason) {
        if !self.has_warning(reason) {
            self.warnings.push(reason);
        }
    }
}
