// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheme_host_port_matcher_result.h`.

/// The result of matching a URL against a scheme-host-port matcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SchemeHostPortMatcherResult {
    /// No match.
    NoMatch,
    /// The URL should be included.
    Include,
    /// The URL should be excluded.
    Exclude,
}
