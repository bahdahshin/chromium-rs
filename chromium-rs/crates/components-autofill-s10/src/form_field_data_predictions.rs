// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/form_field_data_predictions.h` and
//! `.cc`: the predictions that Autofill made for one form field.
//!
//! The C++ class has defaulted copy and move operations and destructor, which
//! Rust has by itself. The C++ declares `operator==` as a friend, but no
//! definition is in the source tree, so `PartialEq` compares every field in
//! declaration order.

/// `FormFieldDataPredictions`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormFieldDataPredictions {
    pub host_form_signature: String,
    pub host_form_structural_signature: String,
    pub signature: String,
    pub heuristic_type: String,
    pub pwm_ml_type: String,
    /// `None` if the server response has not arrived yet.
    pub server_type: Option<String>,
    pub html_type: String,
    pub overall_type: String,
    pub attribute_types: String,
    pub format_string: String,
    pub parseable_name: String,
    pub section: String,
    pub rank: usize,
    pub rank_in_signature_group: usize,
    pub rank_in_host_form: usize,
    pub rank_in_host_form_signature_group: usize,
    pub did_trigger_javascript_autofill: bool,
}
