// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/configs/substitution_builder.h`
//! and `substitution_builder.cc`.
//!
//! Functions that build the protocol buffers of string substitutions, values
//! and conditions. The C++ overloads of `StringArg`, `Always` and `Just` are
//! separate functions or a trait here, as Rust has no overloads. The C++
//! `RangeExprArg`, `IndexExprArg` and `MediaFieldArg` take the same arguments.
//!
//! Differences from the C++:
//! - `If` is named [`if_`] and `Else` is not a function here, since `if` is a
//!   keyword. The chained form is in `string_substitution_builder`.
//! - `Just(StringSubstitution)` is [`just`], and `Just(StringArg)` is
//!   [`just_arg`].
//! - `EnumCase` takes the enum value as an `i32`, as the proto enums are
//!   numbers in Rust.

use chromium_proto::components::optimization_guide::proto::descriptors::{
    ProtoDescriptor, ProtoField, Value, Value_TypeOneof,
};
use chromium_proto::components::optimization_guide::proto::substitution::{
    Condition, ConditionEvaluationType, ConditionList, ControlToken, IndexExpr, MediaField,
    OperatorType, RangeExpr, StringArg, StringArg_ArgOneof, StringSubstitution, SubstitutedString,
};

/// `ProtoField(std::initializer_list<int32_t> tags)`: one descriptor per tag.
pub fn proto_field(tags: &[i32]) -> ProtoField {
    ProtoField {
        proto_descriptors: tags
            .iter()
            .map(|&tag| ProtoDescriptor {
                tag_number: tag,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// `StrProto`: a string value.
pub fn str_proto(value: &str) -> Value {
    Value {
        r#type: Some(Value_TypeOneof::StringValue(value.to_string())),
        ..Default::default()
    }
}

/// `Int32Proto`: a 32-bit integer value.
pub fn int32_proto(value: i32) -> Value {
    Value {
        r#type: Some(Value_TypeOneof::Int32Value(value)),
        ..Default::default()
    }
}

/// `Int64Proto`: a 64-bit integer value.
pub fn int64_proto(value: i64) -> Value {
    Value {
        r#type: Some(Value_TypeOneof::Int64Value(value)),
        ..Default::default()
    }
}

/// `BoolProto`: a boolean value.
pub fn bool_proto(value: bool) -> Value {
    Value {
        r#type: Some(Value_TypeOneof::BooleanValue(value)),
        ..Default::default()
    }
}

fn condition(field: ProtoField, operator_type: OperatorType, value: Value) -> Condition {
    Condition {
        proto_field: Some(field),
        operator_type,
        value: Some(value),
        ..Default::default()
    }
}

/// `Eq`: the field is equal to the value.
pub fn eq(field: ProtoField, value: Value) -> Condition {
    condition(field, OperatorType::OPERATOR_TYPE_EQUAL_TO, value)
}

/// `Neq`: the field is not equal to the value.
pub fn neq(field: ProtoField, value: Value) -> Condition {
    condition(field, OperatorType::OPERATOR_TYPE_NOT_EQUAL_TO, value)
}

/// `All`: every condition holds.
pub fn all(conditions: impl IntoIterator<Item = Condition>) -> ConditionList {
    ConditionList {
        condition_evaluation_type: ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND,
        conditions: conditions.into_iter().collect(),
        ..Default::default()
    }
}

/// `Any`: one of the conditions holds.
pub fn any(conditions: impl IntoIterator<Item = Condition>) -> ConditionList {
    ConditionList {
        condition_evaluation_type: ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR,
        conditions: conditions.into_iter().collect(),
        ..Default::default()
    }
}

/// The values that `StringArg` takes in C++: a raw string, a proto field or a
/// control token.
pub trait IntoStringArg {
    /// Makes the argument.
    fn into_string_arg(self) -> StringArg;
}

fn arg(value: StringArg_ArgOneof) -> StringArg {
    StringArg {
        arg: Some(value),
        ..Default::default()
    }
}

impl IntoStringArg for &str {
    fn into_string_arg(self) -> StringArg {
        arg(StringArg_ArgOneof::RawString(self.to_string()))
    }
}

impl IntoStringArg for String {
    fn into_string_arg(self) -> StringArg {
        arg(StringArg_ArgOneof::RawString(self))
    }
}

impl IntoStringArg for ProtoField {
    fn into_string_arg(self) -> StringArg {
        arg(StringArg_ArgOneof::ProtoField(self))
    }
}

impl IntoStringArg for ControlToken {
    fn into_string_arg(self) -> StringArg {
        arg(StringArg_ArgOneof::ControlToken(self))
    }
}

/// `StringArg(...)`: a raw string, a proto field or a control token.
pub fn string_arg(value: impl IntoStringArg) -> StringArg {
    value.into_string_arg()
}

/// `RangeExprArg`: each element of `repeated_field`, formatted with `expr`.
pub fn range_expr_arg(repeated_field: ProtoField, expr: SubstitutedString) -> StringArg {
    arg(StringArg_ArgOneof::RangeExpr(Box::new(RangeExpr {
        proto_field: Some(repeated_field),
        expr: Some(Box::new(expr)),
        ..Default::default()
    })))
}

/// `IndexExprArg`: the index of the current element.
pub fn index_expr_arg(one_based: bool) -> StringArg {
    arg(StringArg_ArgOneof::IndexExpr(IndexExpr {
        one_based,
        ..Default::default()
    }))
}

/// `MediaFieldArg`: a media field at the given tags.
pub fn media_field_arg(tags: &[i32]) -> StringArg {
    arg(StringArg_ArgOneof::MediaField(MediaField {
        proto_field: Some(proto_field(tags)),
        ..Default::default()
    }))
}

/// `If(conditions, arg)`: the argument, used only if `conditions` hold. It
/// replaces any conditions that the argument had.
pub fn if_(conditions: ConditionList, mut value: StringArg) -> StringArg {
    value.conditions = Some(conditions);
    value
}

/// `EnumCase`: the argument, used only if the field has the enum `value`.
pub fn enum_case(field: ProtoField, value: i32, value_arg: StringArg) -> StringArg {
    if_(all([eq(field, int32_proto(value))]), value_arg)
}

/// `Always`: one candidate, used unconditionally.
pub fn always(value: StringArg) -> StringSubstitution {
    StringSubstitution {
        candidates: vec![value],
        ..Default::default()
    }
}

/// `Just(StringSubstitution)`: the substitution, with `%s` as the template.
pub fn just(sub: StringSubstitution) -> SubstitutedString {
    SubstitutedString {
        string_template: "%s".to_string(),
        substitutions: vec![sub],
        ..Default::default()
    }
}

/// `Just(StringArg)`: the argument, with `%s` as the template.
pub fn just_arg(value: StringArg) -> SubstitutedString {
    just(always(value))
}

/// `Candidates`: the candidates of a substitution, in order.
pub fn candidates(candidates: impl IntoIterator<Item = StringArg>) -> StringSubstitution {
    StringSubstitution {
        candidates: candidates.into_iter().collect(),
        ..Default::default()
    }
}

/// `Concatenated`: the substitutions one after another, with `%s` for each.
pub fn concatenated(
    substitutions: impl IntoIterator<Item = StringSubstitution>,
) -> SubstitutedString {
    let mut result = SubstitutedString::default();
    let mut tmpl = String::new();
    for sub in substitutions {
        tmpl.push_str("%s");
        result.substitutions.push(sub);
    }
    result.string_template = tmpl;
    result
}

/// `FieldSubstitution`: the template with the value of `field` in it.
pub fn field_substitution(tmpl: &str, field: ProtoField) -> SubstitutedString {
    SubstitutedString {
        string_template: tmpl.to_string(),
        substitutions: vec![StringSubstitution {
            candidates: vec![arg(StringArg_ArgOneof::ProtoField(field))],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `ForEachSubstitution`: `expr` for each element of `repeated_field`.
pub fn for_each_substitution(
    repeated_field: ProtoField,
    expr: SubstitutedString,
) -> SubstitutedString {
    SubstitutedString {
        string_template: "%s".to_string(),
        substitutions: vec![StringSubstitution {
            candidates: vec![range_expr_arg(repeated_field, expr)],
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_and_any_set_the_evaluation_type() {
        let c = eq(proto_field(&[1]), int32_proto(2));
        assert_eq!(
            all([c.clone()]).condition_evaluation_type,
            ConditionEvaluationType::CONDITION_EVALUATION_TYPE_AND
        );
        assert_eq!(
            any([c]).condition_evaluation_type,
            ConditionEvaluationType::CONDITION_EVALUATION_TYPE_OR
        );
    }

    #[test]
    fn concatenated_uses_one_placeholder_per_part() {
        let result = concatenated([always(string_arg("a")), always(string_arg("b"))]);
        assert_eq!(result.string_template, "%s%s");
        assert_eq!(result.substitutions.len(), 2);
    }

    #[test]
    fn proto_field_keeps_the_tags_in_order() {
        let field = proto_field(&[3, 1]);
        let tags: Vec<i32> = field
            .proto_descriptors
            .iter()
            .map(|d| d.tag_number)
            .collect();
        assert_eq!(tags, vec![3, 1]);
    }
}
