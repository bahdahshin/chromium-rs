// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/configs/string_substitution_builder.h`
//! and `string_substitution_builder.cc`.
//!
//! Differences from the C++:
//! - The C++ methods return a reference, so that they can be chained. Here
//!   `if_` and `else_` take the builder by value and return it, which allows
//!   the same chains on a temporary.
//! - The C++ overloads of `If` and `Else` are the traits [`IfBranch`] and
//!   [`ElseBranch`].
//! - `Build() const&` is [`StringSubstitutionBuilder::build_ref`], and
//!   `Build() &&` is [`StringSubstitutionBuilder::build`].

use crate::substitution_builder::{all, if_, string_arg};
use chromium_proto::components::optimization_guide::proto::substitution::{
    Condition, ConditionEvaluationType, StringArg, StringSubstitution,
};

/// What `If` takes as the value of a candidate: a [`StringArg`], a string, or
/// another builder or substitution, whose candidates all get the condition.
pub trait IfBranch {
    /// The candidates to append, with `condition` in front of each.
    fn into_if_candidates(self, condition: Condition) -> Vec<StringArg>;
}

/// What `Else` takes: a [`StringArg`], a string, or the candidates of another
/// builder or substitution.
pub trait ElseBranch {
    /// The candidates to append.
    fn into_else_candidates(self) -> Vec<StringArg>;
}

fn conditioned(condition: Condition, value: StringArg) -> StringArg {
    if_(all([condition]), value)
}

impl IfBranch for StringArg {
    fn into_if_candidates(self, condition: Condition) -> Vec<StringArg> {
        vec![conditioned(condition, self)]
    }
}

impl IfBranch for &str {
    fn into_if_candidates(self, condition: Condition) -> Vec<StringArg> {
        vec![conditioned(condition, string_arg(self))]
    }
}

impl IfBranch for String {
    fn into_if_candidates(self, condition: Condition) -> Vec<StringArg> {
        vec![conditioned(condition, string_arg(self))]
    }
}

impl IfBranch for StringSubstitutionBuilder {
    fn into_if_candidates(mut self, condition: Condition) -> Vec<StringArg> {
        self.prepend_condition(condition);
        self.substitution.candidates
    }
}

impl IfBranch for StringSubstitution {
    fn into_if_candidates(self, condition: Condition) -> Vec<StringArg> {
        StringSubstitutionBuilder::from(self).into_if_candidates(condition)
    }
}

impl ElseBranch for StringArg {
    fn into_else_candidates(self) -> Vec<StringArg> {
        vec![self]
    }
}

impl ElseBranch for &str {
    fn into_else_candidates(self) -> Vec<StringArg> {
        vec![string_arg(self)]
    }
}

impl ElseBranch for String {
    fn into_else_candidates(self) -> Vec<StringArg> {
        vec![string_arg(self)]
    }
}

impl ElseBranch for &StringSubstitution {
    fn into_else_candidates(self) -> Vec<StringArg> {
        self.candidates.clone()
    }
}

impl ElseBranch for &StringSubstitutionBuilder {
    fn into_else_candidates(self) -> Vec<StringArg> {
        self.substitution.candidates.clone()
    }
}

/// `StringSubstitutionBuilder`: builds a `StringSubstitution` from candidates
/// that each have optional conditions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StringSubstitutionBuilder {
    substitution: StringSubstitution,
}

impl StringSubstitutionBuilder {
    /// The default constructor: no candidates.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there are no candidates yet.
    pub fn empty(&self) -> bool {
        self.substitution.candidates.is_empty()
    }

    /// Appends the value as candidates, each only if `condition` holds.
    ///
    /// `value` may be a builder or substitution. Its candidates all get
    /// `condition` in front of their own conditions.
    ///
    /// # Panics
    ///
    /// Panics if `value` is a builder with a candidate whose conditions are
    /// not AND-evaluated, as `CHECK_EQ` does in C++.
    pub fn if_<T: IfBranch>(mut self, condition: Condition, value: T) -> Self {
        self.substitution
            .candidates
            .extend(value.into_if_candidates(condition));
        self
    }

    /// Appends the value as an unconditional candidate, or as the candidates
    /// of another builder or substitution.
    pub fn else_<T: ElseBranch>(mut self, value: T) -> Self {
        self.substitution
            .candidates
            .extend(value.into_else_candidates());
        self
    }

    /// Prepends `condition`, as an AND clause, to the conditions of every
    /// candidate.
    ///
    /// # Panics
    ///
    /// Panics if a candidate that already has conditions is not AND-evaluated,
    /// as `CHECK_EQ` does in C++.
    pub fn prepend_condition(&mut self, condition: Condition) {
        for candidate in &mut self.substitution.candidates {
            let mut new_conditions = crate::substitution_builder::all([condition.clone()]);
            let existing: Vec<Condition> = match candidate.conditions.as_ref() {
                Some(list) if !list.conditions.is_empty() => {
                    assert_eq!(
                        list.condition_evaluation_type,
                        ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND,
                        "candidate conditions must be AND-evaluated"
                    );
                    list.conditions.clone()
                }
                _ => Vec::new(),
            };
            new_conditions.conditions.extend(existing);
            candidate.conditions = Some(new_conditions);
        }
    }

    /// Returns the built substitution, consuming the builder.
    pub fn build(self) -> StringSubstitution {
        self.substitution
    }

    /// Returns a copy of the built substitution.
    pub fn build_ref(&self) -> StringSubstitution {
        self.substitution.clone()
    }
}

impl From<StringArg> for StringSubstitutionBuilder {
    /// The constructor from a [`StringArg`]: one unconditional candidate.
    fn from(value: StringArg) -> Self {
        Self::new().else_(value)
    }
}

impl From<&str> for StringSubstitutionBuilder {
    /// The constructor from a raw string: one unconditional candidate.
    fn from(value: &str) -> Self {
        Self::new().else_(value)
    }
}

impl From<String> for StringSubstitutionBuilder {
    /// The constructor from a raw string: one unconditional candidate.
    fn from(value: String) -> Self {
        Self::new().else_(value)
    }
}

impl From<StringSubstitution> for StringSubstitutionBuilder {
    /// The constructor from a substitution, which keeps its candidates.
    fn from(substitution: StringSubstitution) -> Self {
        Self { substitution }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::substitution_builder::{eq, int32_proto, proto_field};
    use chromium_proto::components::optimization_guide::proto::substitution::ConditionEvaluationType;

    fn cond(tag: i32) -> Condition {
        eq(proto_field(&[tag]), int32_proto(1))
    }

    #[test]
    fn if_and_else_append_candidates_in_order() {
        let built = StringSubstitutionBuilder::new()
            .if_(cond(1), "a")
            .else_("b")
            .build();
        assert_eq!(built.candidates.len(), 2);
        assert!(built.candidates[0].conditions.is_some());
        assert!(built.candidates[1].conditions.is_none());
    }

    #[test]
    fn nested_builder_gets_the_condition_in_front() {
        let inner = StringSubstitutionBuilder::new().if_(cond(2), "x");
        let built = StringSubstitutionBuilder::new().if_(cond(1), inner).build();
        let conditions = built.candidates[0]
            .conditions
            .as_ref()
            .map(|c| c.conditions.len());
        assert_eq!(conditions, Some(2));
    }

    #[test]
    fn prepend_keeps_the_and_evaluation_type() {
        let mut builder = StringSubstitutionBuilder::new().else_("a");
        builder.prepend_condition(cond(1));
        let list = builder.build().candidates[0].conditions.clone();
        assert_eq!(
            list.map(|l| l.condition_evaluation_type),
            Some(ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND)
        );
    }

    #[test]
    fn empty_and_build_ref_agree_with_build() {
        let builder = StringSubstitutionBuilder::new();
        assert!(builder.empty());
        let copy = StringSubstitutionBuilder::from("q").build_ref();
        assert_eq!(copy, StringSubstitutionBuilder::from("q").build());
    }
}
