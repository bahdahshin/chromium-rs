// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/fwupd_properties.h`.
//!
//! This file is an interface only. It mirrors the properties of a fwupd D-Bus
//! object. The implementation is not in this crate.

/// `ash::FwupdProperties`.
pub trait FwupdProperties {
    fn set_percentage(&mut self, new_percentage: u32);

    fn set_status(&mut self, new_status: u32);

    fn get_percentage(&mut self) -> u32;

    fn get_status(&mut self) -> u32;

    fn is_percentage_valid(&mut self) -> bool;

    fn is_status_valid(&mut self) -> bool;
}
