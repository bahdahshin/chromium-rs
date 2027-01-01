// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/declarative_content/content_predicate.{h,cc}`.
//!
//! The C++ classes are interfaces. The Rust traits keep their calls. The
//! evaluator type is an associated type, so that the predicates of one
//! evaluator are only used with that evaluator.

use chromium_base::value::Value;

/// `ContentPredicate`: a predicate of a declarative rule condition.
pub trait ContentPredicate {
    /// The evaluator that creates and evaluates this predicate.
    type Evaluator: ?Sized;

    /// `IsIgnored()`. By default, predicates are not ignored.
    fn is_ignored(&self) -> bool {
        false
    }

    /// `GetEvaluator()`.
    fn evaluator(&self) -> &Self::Evaluator;
}

/// `ContentPredicateFactory`: creates predicates from the JSON value of a
/// rule condition.
pub trait ContentPredicateFactory {
    /// The predicate that this factory creates.
    type Predicate: ?Sized;
    /// The `Extension` of the C++ API.
    type Extension: ?Sized;

    /// `CreatePredicate(extension, value, error)`. Returns `None` and sets
    /// `error` when creation fails.
    fn create_predicate(
        &self,
        extension: &Self::Extension,
        value: &Value,
        error: &mut String,
    ) -> Option<Box<Self::Predicate>>;
}
