// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/backend.h`.

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    DeviceInfo, DevicePerformanceInfo, LoadModelResult,
};
use chromium_mojom::services::on_device_model::public::mojom::on_device_model_service::LoadModelParams;
use services_webnn_s1::on_device_model_capabilities::Capabilities;

use crate::backend_model::BackendModel;
use crate::model_assets::ModelFile;
use crate::service_client::ServiceDisconnectReason;

/// `Backend`: creates models on one kind of device. It is shared through `Rc`
/// or `Arc`, so its methods take `&self`.
pub trait Backend {
    /// Whether this backend is able to create a model.
    fn can_create(&self) -> Result<(), ServiceDisconnectReason>;

    /// Returns the capabilities for the corresponding `model_file`.
    fn get_capabilities(&self, model_file: ModelFile) -> Capabilities;

    /// Creates a new model given `params`. Calls `on_complete` when any async
    /// processing of the model has finished. On failure returns the load
    /// result.
    fn create_with_result(
        &self,
        params: LoadModelParams,
        on_complete: Box<dyn FnOnce()>,
    ) -> Result<Box<dyn BackendModel>, LoadModelResult>;

    /// Gets the device and performance information for this device.
    fn get_device_and_performance_info(&self) -> (DevicePerformanceInfo, DeviceInfo);
}
