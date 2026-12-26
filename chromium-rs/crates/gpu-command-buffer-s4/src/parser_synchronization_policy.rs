// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/renderer/core/html/parser/parser_synchronization_policy.h`:
//! whether the HTML parser may defer its work.

/// `ParserSynchronizationPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParserSynchronizationPolicy {
    /// `kAllowDeferredParsing`.
    AllowDeferredParsing,
    /// `kForceSynchronousParsing`.
    ForceSynchronousParsing,
}
