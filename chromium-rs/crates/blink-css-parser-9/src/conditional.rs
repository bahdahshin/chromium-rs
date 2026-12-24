// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The boundary between the feature parsers and the condition grammar.
//!
//! In C++, `ConditionalParser` (conditional_parser.cc) reads `not`, `and`,
//! `or` and general-enclosed conditions, and calls a virtual `ConsumeLeaf`
//! for each feature. That file is not in this slice. The feature parsers
//! here are the leaves. The caller provides the grammar through
//! [`ConditionalGrammar`]. The grammar calls the `leaf` closure where the
//! C++ code calls `ConsumeLeaf`. `ConsumeFunction` is not ported. Both
//! subclasses return no result from it, so the grammar can treat it as
//! absent.

use crate::token::TokenStream;

/// The `ParseMode` of `ConditionalParser::ConsumeCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseMode {
    /// `<media-condition>`, which may use `or`.
    Normal,
    /// `<media-condition-without-or>`, which may not.
    WithoutOr,
}

/// The condition grammar, supplied by the caller.
///
/// `L` is the type of a feature leaf. `Node` is the type of a whole condition.
pub trait ConditionalGrammar<S: TokenStream, L> {
    /// The result of parsing one condition.
    type Node;

    /// Parses a condition. Returns `None` on failure. The grammar calls
    /// `leaf` for each feature it finds, and it must leave the stream
    /// unchanged when it returns `None`.
    fn consume_condition(
        &mut self,
        stream: &mut S,
        mode: ParseMode,
        leaf: &mut dyn FnMut(&mut S) -> Option<L>,
    ) -> Option<Self::Node>;
}
