// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ai/ai_utils.{h,cc}`.
//!
//! `VLOG(1)` calls are left out. They only log which constraint is empty or
//! not set.

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::ResponseConstraint as MojomResponseConstraint;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    ResponseConstraint, ResponseConstraint_FormatOneof,
};

/// `ai::ToMojomResponseConstraint`.
///
/// A regex or JSON schema that is empty is still sent: the model then writes
/// no output, as in C++. A constraint with no format gives `None`.
pub fn to_mojom_response_constraint(
    constraint: &ResponseConstraint,
) -> Option<MojomResponseConstraint> {
    match &constraint.format {
        Some(ResponseConstraint_FormatOneof::Regex(regex)) => {
            Some(MojomResponseConstraint::Regex(regex.clone()))
        }
        Some(ResponseConstraint_FormatOneof::JsonSchema(json_schema)) => {
            Some(MojomResponseConstraint::JsonSchema(json_schema.clone()))
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_regex() {
        let constraint_proto = ResponseConstraint {
            format: Some(ResponseConstraint_FormatOneof::Regex(
                "^Result: .*".to_string(),
            )),
            ..ResponseConstraint::default()
        };
        let mojom_constraint = to_mojom_response_constraint(&constraint_proto);
        assert_eq!(
            mojom_constraint,
            Some(MojomResponseConstraint::Regex("^Result: .*".to_string()))
        );
    }

    #[test]
    fn valid_json_schema() {
        let constraint_proto = ResponseConstraint {
            format: Some(ResponseConstraint_FormatOneof::JsonSchema("{}".to_string())),
            ..ResponseConstraint::default()
        };
        let mojom_constraint = to_mojom_response_constraint(&constraint_proto);
        assert_eq!(
            mojom_constraint,
            Some(MojomResponseConstraint::JsonSchema("{}".to_string()))
        );
    }

    #[test]
    fn no_constraint() {
        let constraint_proto = ResponseConstraint::default();
        assert_eq!(to_mojom_response_constraint(&constraint_proto), None);
    }
}
