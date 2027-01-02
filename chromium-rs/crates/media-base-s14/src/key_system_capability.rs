// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/key_system_capability.{h,cc}`.

use media_base_s12::cdm_capability::{CdmCapabilityOrStatus, CdmCapabilityQueryStatus};

/// The capabilities of a key system, for software and for hardware CDMs.
#[derive(Debug, Clone, PartialEq)]
pub struct KeySystemCapability {
    pub sw_cdm_capability_or_status: CdmCapabilityOrStatus,
    pub hw_cdm_capability_or_status: CdmCapabilityOrStatus,
}

impl Default for KeySystemCapability {
    fn default() -> Self {
        Self {
            sw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
        }
    }
}

impl KeySystemCapability {
    /// Creates a capability with the given software and hardware results.
    pub fn new(
        sw_cdm_capability_or_status: CdmCapabilityOrStatus,
        hw_cdm_capability_or_status: CdmCapabilityOrStatus,
    ) -> Self {
        Self {
            sw_cdm_capability_or_status,
            hw_cdm_capability_or_status,
        }
    }

    /// Returns true if either query is still pending.
    pub fn is_pending(&self) -> bool {
        let pending = Err(CdmCapabilityQueryStatus::Pending);
        self.sw_cdm_capability_or_status == pending || self.hw_cdm_capability_or_status == pending
    }
}
