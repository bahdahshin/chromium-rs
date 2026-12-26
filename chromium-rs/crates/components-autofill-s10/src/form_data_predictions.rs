// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/form_data_predictions.h` and `.cc`:
//! a form with the predictions that Autofill made for its fields.
//!
//! The C++ copy and move operations and destructor are defaulted, which Rust
//! has by itself.

use components_autofill_s8::form_data::FormData;

use crate::form_field_data_predictions::FormFieldDataPredictions;

/// `FormDataPredictions`.
#[derive(Clone, Debug, Default)]
pub struct FormDataPredictions {
    pub data: FormData,
    pub signature: String,
    pub alternative_signature: String,
    pub structural_form_signature: String,
    pub fields: Vec<FormFieldDataPredictions>,
}
