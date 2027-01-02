// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/safe_url_pattern.h`.
//!
//! The C++ parts are `liburlpattern::Part`, a third-party library that is not
//! in the source tree of this port. The type is therefore a parameter `P` of
//! [`SafeUrlPattern`], and the caller chooses the part type.

/// `blink::SafeUrlPatternOptions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SafeUrlPatternOptions {
    pub ignore_case: bool,
}

/// `blink::SafeUrlPattern`: a URL pattern split into the parts of its
/// components. `P` stands for `liburlpattern::Part`.
#[derive(Clone, Debug, PartialEq)]
pub struct SafeUrlPattern<P> {
    pub protocol: Vec<P>,
    pub username: Vec<P>,
    pub password: Vec<P>,
    pub hostname: Vec<P>,
    pub port: Vec<P>,
    pub pathname: Vec<P>,
    pub search: Vec<P>,
    pub hash: Vec<P>,
    pub options: SafeUrlPatternOptions,
}

impl<P> Default for SafeUrlPattern<P> {
    /// `SafeUrlPattern()`: every component is empty.
    fn default() -> Self {
        Self {
            protocol: Vec::new(),
            username: Vec::new(),
            password: Vec::new(),
            hostname: Vec::new(),
            port: Vec::new(),
            pathname: Vec::new(),
            search: Vec::new(),
            hash: Vec::new(),
            options: SafeUrlPatternOptions::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pattern_has_no_parts_and_no_ignore_case() {
        let pattern: SafeUrlPattern<u8> = SafeUrlPattern::default();
        assert!(pattern.protocol.is_empty());
        assert!(pattern.hash.is_empty());
        assert!(!pattern.options.ignore_case);
    }

    #[test]
    fn equality_compares_every_component_and_the_options() {
        let mut left: SafeUrlPattern<u8> = SafeUrlPattern::default();
        let right: SafeUrlPattern<u8> = SafeUrlPattern::default();
        assert_eq!(left, right);
        left.pathname.push(7);
        assert_ne!(left, right);
        let mut ignoring: SafeUrlPattern<u8> = SafeUrlPattern::default();
        ignoring.options.ignore_case = true;
        assert_ne!(ignoring, right);
    }
}
