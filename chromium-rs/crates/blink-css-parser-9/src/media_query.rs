// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Plain-data media query types. These are the results of the media query
//! parser. The C++ classes (media_query.h, media_query_exp.h) are garbage
//! collected objects. Here the value type `V` and the condition type `N` are
//! supplied by the caller.

/// `MediaQuery::RestrictorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestrictorType {
    Only,
    Not,
    Absent,
}

/// `MediaQueryOperator`. `Absent` is used for `<mf-plain>` and
/// `<mf-boolean>`, and for a missing side of a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Absent,
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Operator {
    /// The position of the operator in the C++ enum. The C++ code takes the
    /// difference of two positions when it checks a style range, so the order
    /// must match: `kNone, kEq, kLt, kLe, kGt, kGe`.
    pub fn cpp_rank(self) -> i32 {
        match self {
            Operator::Absent => 0,
            Operator::Eq => 1,
            Operator::Lt => 2,
            Operator::Le => 3,
            Operator::Gt => 4,
            Operator::Ge => 5,
        }
    }
}

/// `MediaQueryExpComparison`: one side of a range. The value is empty for a
/// missing side.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison<V> {
    pub value: Option<V>,
    pub op: Operator,
}

impl<V> Default for Comparison<V> {
    fn default() -> Self {
        Comparison {
            value: None,
            op: Operator::Absent,
        }
    }
}

impl<V> Comparison<V> {
    /// A side with a value and an operator.
    pub fn new(value: V, op: Operator) -> Self {
        Comparison {
            value: Some(value),
            op,
        }
    }
}

/// `MediaQueryExpBounds`: the left and right sides of a range.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds<V> {
    pub left: Comparison<V>,
    pub right: Comparison<V>,
}

impl<V> Default for Bounds<V> {
    fn default() -> Self {
        Bounds {
            left: Comparison::default(),
            right: Comparison::default(),
        }
    }
}

/// `MediaQueryExp`. A feature test, or a `<style-range>` test.
#[derive(Clone, Debug, PartialEq)]
pub enum MediaQueryExp<V> {
    /// A named feature. `bounds` is `None` for a custom media name used as a
    /// boolean, which is the `MediaQueryExp::Create(name)` form.
    Feature {
        name: String,
        bounds: Option<Bounds<V>>,
    },
    /// A style range, `<unparsed> <op> <unparsed> ...`. `value` is the
    /// reference value in the middle, and `bounds` holds the sides.
    Reference { value: V, bounds: Bounds<V> },
}

/// `MediaQuery`: one query in a query list.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaQuery<N> {
    pub restrictor: RestrictorType,
    pub media_type: String,
    pub condition: Option<N>,
}

impl<N> MediaQuery<N> {
    /// `MediaQuery::CreateNotAll`, the query used for a query that failed to
    /// parse.
    pub fn create_not_all() -> Self {
        MediaQuery {
            restrictor: RestrictorType::Not,
            media_type: "all".to_string(),
            condition: None,
        }
    }
}

/// `MediaQuerySet`: a comma-separated list of queries.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaQuerySet<N> {
    pub queries: Vec<MediaQuery<N>>,
}
