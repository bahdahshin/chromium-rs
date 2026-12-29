// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Validation of policy values in the payload protos.
//!
//! Ports `components/policy/core/common/cloud/policy_value_validator.h`.

/// Whether a payload is validated before it is stored or after it is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationAction {
    Store,
    Load,
}

/// How serious a validation issue is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Severity {
    #[default]
    Warning,
    Error,
}

/// An issue found while validating a policy value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValueValidationIssue {
    pub policy_name: String,
    pub severity: Severity,
    pub message: String,
}

/// Validates the values of a policy payload proto.
pub trait PolicyValueValidator<PayloadProto> {
    /// Returns false if the value validation failed with errors. The issues
    /// found are appended to `out_validation_issues`.
    fn validate_values(
        &self,
        policy_payload: &PayloadProto,
        out_validation_issues: &mut Vec<ValueValidationIssue>,
    ) -> bool;
}
