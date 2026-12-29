// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/mojom/ep_device_info_mojom_traits.h`.
//!
//! `StructTraits<webnn::mojom::EpDeviceInfoDataView, webnn::EpDeviceInfo>`.

use chromium_mojom::services::webnn::public::mojom::ep_device_info::EpDeviceInfo as MojomEpDeviceInfo;
use services_webnn_s1::ep_device_info::{is_valid_ep_target_architecture, EpDeviceInfo};

/// `StructTraits<mojom::EpDeviceInfoDataView, EpDeviceInfo>`.
pub struct EpDeviceInfoTraits;

impl EpDeviceInfoTraits {
    /// The getters of the C++ traits, as one conversion.
    pub fn to_mojom(device: &EpDeviceInfo) -> MojomEpDeviceInfo {
        MojomEpDeviceInfo {
            ep_name: device.ep_name.clone(),
            device_type: device.device_type,
            device_id: device.device_id,
            vendor_id: device.vendor_id,
            target_architecture: device.target_architecture.clone(),
        }
    }

    /// `StructTraits::Read`. Returns `None` when the target architecture is
    /// not empty and not valid, which makes the C++ reject the message.
    pub fn from_mojom(data: &MojomEpDeviceInfo) -> Option<EpDeviceInfo> {
        if !data.target_architecture.is_empty()
            && !is_valid_ep_target_architecture(&data.target_architecture)
        {
            return None;
        }
        Some(EpDeviceInfo {
            ep_name: data.ep_name.clone(),
            device_type: data.device_type,
            device_id: data.device_id,
            vendor_id: data.vendor_id,
            target_architecture: data.target_architecture.clone(),
        })
    }
}
