// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Extension install decisions in the device management protos.
//!
//! Ports `components/policy/core/common/cloud/cloud_policy_client_proto_types.h`
//! and `.cc`.

use chromium_proto::components::policy::proto::device_management_backend::{
    ExtensionInstallPolicy_Action, ExtensionInstallPolicy_Reason,
};
use std::collections::BTreeSet;

/// The decision on an extension install, with the reasons for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionInstallDecision {
    pub action: ExtensionInstallPolicy_Action,
    pub reasons: BTreeSet<ExtensionInstallPolicy_Reason>,
}

impl ExtensionInstallDecision {
    pub fn new(
        action: ExtensionInstallPolicy_Action,
        reasons: BTreeSet<ExtensionInstallPolicy_Reason>,
    ) -> Self {
        Self { action, reasons }
    }
}

impl Default for ExtensionInstallDecision {
    fn default() -> Self {
        Self {
            action: ExtensionInstallPolicy_Action::ACTION_ALLOW,
            reasons: BTreeSet::new(),
        }
    }
}
