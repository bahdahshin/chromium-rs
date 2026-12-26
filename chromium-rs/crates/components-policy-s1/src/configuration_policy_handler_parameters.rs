// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parameters passed to the policy handlers.
//!
//! Ports `components/policy/core/browser/configuration_policy_handler_parameters.h`.

/// The parameters passed to the policy handlers. The structure can be extended
/// with more fields, if more parameters are needed by the policy handlers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PolicyHandlerParameters {
    pub user_id_hash: String,
}
