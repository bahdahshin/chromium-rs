// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/service_manager/public/cpp/bind_source_info.{h,cc}.

use crate::identity::Identity;
use crate::interface_provider_spec::CapabilitySet;

/// Who asked for an interface to be bound, and with which capabilities.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BindSourceInfo {
    pub identity: Identity,
    pub required_capabilities: CapabilitySet,
}

impl BindSourceInfo {
    pub fn new(identity: Identity, required_capabilities: CapabilitySet) -> Self {
        Self {
            identity,
            required_capabilities,
        }
    }
}

/// The older name of BindSourceInfo.
pub type ConnectSourceInfo = BindSourceInfo;
