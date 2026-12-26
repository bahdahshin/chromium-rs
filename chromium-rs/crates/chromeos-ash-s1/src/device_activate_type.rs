// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/audio/device_activate_type.h`.

/// `ash::DeviceActivateType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DeviceActivateType {
    ActivateByPriority = 0,
    ActivateByUser = 1,
    ActivateByRestorePreviousState = 2,
    ActivateByCamera = 3,
}

/// `DeviceActivateType::kMaxValue`.
pub const DEVICE_ACTIVATE_TYPE_MAX_VALUE: DeviceActivateType = DeviceActivateType::ActivateByCamera;
