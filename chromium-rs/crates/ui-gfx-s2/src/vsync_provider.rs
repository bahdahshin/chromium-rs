// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/vsync_provider.cc`. The `FixedVSyncProvider` methods are in
//! `ui-gfx-s1`, and these functions are the C++ method names over them.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::vsync_provider::{FixedVSyncProvider, UpdateVSyncCallback, VSyncProvider};

/// `FixedVSyncProvider::GetVSyncParameters`.
pub fn get_vsync_parameters(provider: &FixedVSyncProvider, callback: UpdateVSyncCallback) {
    provider.get_vsync_parameters(callback);
}

/// `FixedVSyncProvider::GetVSyncParametersIfAvailable`.
pub fn get_vsync_parameters_if_available(
    provider: &FixedVSyncProvider,
    timebase: &mut TimeTicks,
    interval: &mut TimeDelta,
) -> bool {
    provider.get_vsync_parameters_if_available(timebase, interval)
}

/// `FixedVSyncProvider::SupportGetVSyncParametersIfAvailable`.
pub fn support_get_vsync_parameters_if_available(provider: &FixedVSyncProvider) -> bool {
    provider.support_get_vsync_parameters_if_available()
}

/// `FixedVSyncProvider::IsHWClock`.
pub fn is_hw_clock(provider: &FixedVSyncProvider) -> bool {
    provider.is_hw_clock()
}
