// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Keys and values of the policy WebUI.
//!
//! Ports `components/policy/core/browser/webui/policy_webui_constants.h` and
//! `.cc`.

/// Key of the list of policy IDs in the presentation order.
pub const POLICY_IDS_KEY: &str = "policyIdsPresentationOrder";

/// Key of the policy values, grouped.
pub const POLICY_VALUES_KEY: &str = "policyGroups";

pub const HAS_CUSTOM_COMMAND_LINE_ARGUMENTS: &str = "hasCustomCommandLineArguments";

pub const CUSTOM_COMMAND_LINE_ARGUMENTS: &str = "customCommandLineArguments";
