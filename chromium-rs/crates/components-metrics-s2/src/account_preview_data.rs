// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_data.{h,cc}`.

use std::collections::HashMap;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_OsType,
};
use components_sync_base_2::data_type::{DataType, DataTypeSet};

/// `signin::DevicePreview`: a device where the account is signed in.
#[derive(Clone, Debug, PartialEq)]
pub struct DevicePreview {
    pub cache_guid: String,
    pub last_updated: Time,
    pub os_type: SyncEnums_OsType,
    pub form_factor: SyncEnums_DeviceFormFactor,
    pub interested_data_types: DataTypeSet,
}

impl Default for DevicePreview {
    fn default() -> Self {
        Self {
            cache_guid: String::new(),
            last_updated: Time::default(),
            os_type: SyncEnums_OsType::OS_TYPE_UNSPECIFIED,
            form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
            interested_data_types: DataTypeSet::new(),
        }
    }
}

/// `signin::AccountPreviewData`: the non-identity preview data and statistics
/// of a signed-in account, as fetched from the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountPreviewData {
    /// The number of items for each data type. The C++ `absl::flat_hash_map`
    /// has no order, and neither does this map.
    pub counts: HashMap<DataType, usize>,
    pub devices: Vec<DevicePreview>,
}
