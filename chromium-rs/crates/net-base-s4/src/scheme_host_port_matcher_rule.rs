// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheme_host_port_matcher_rule.h`.
//!
//! The header declares the rule interface and four rule classes. Their
//! implementation, `net/base/scheme_host_port_matcher_rule.cc`, is in no slice,
//! so the four classes and their parsing are not ported here. The matcher works
//! with any rule that implements [`SchemeHostPortMatcherRule`].

use url_s2::gurl::GURL;

use crate::scheme_host_port_matcher_result::SchemeHostPortMatcherResult;

/// One rule of a [`SchemeHostPortMatcher`](crate::scheme_host_port_matcher::SchemeHostPortMatcher).
pub trait SchemeHostPortMatcherRule {
    /// Evaluates the rule against `url`.
    fn evaluate(&self, url: &GURL) -> SchemeHostPortMatcherResult;

    /// Returns a string representation of this rule. For rules created by
    /// parsing, passing the string to the parser creates an equivalent rule.
    fn to_string(&self) -> String;
}
