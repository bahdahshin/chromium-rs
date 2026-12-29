// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/password_form_generation_data.h`.
//!
//! The C++ struct has a `form_renderer_id` field only when it is built for iOS,
//! which is not ported.

use components_autofill_s3::unique_ids::FieldRendererId;

/// `PasswordFormGenerationData`: the two password fields of a form where a
/// password is generated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PasswordFormGenerationData {
    /// `new_password_renderer_id`.
    pub new_password_renderer_id: FieldRendererId,
    /// `confirmation_password_renderer_id`.
    pub confirmation_password_renderer_id: FieldRendererId,
}
