// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_activation_request.h` and `.cc`.

use std::rc::Rc;

use chromium_base::time::Time;
use components_sync_s1::base::sync_mode::SyncMode;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::attachment_uploader::AttachmentUploader;
use super::model_error::ModelErrorHandler;

/// `DataTypeActivationRequest`: the state that a `DataTypeController` passes to
/// the delegate when a data type is activated.
#[derive(Clone)]
pub struct DataTypeActivationRequest {
    pub error_handler: ModelErrorHandler,
    pub authenticated_gaia_id: GaiaId,
    pub cache_guid: String,
    pub sync_mode: SyncMode,
    /// The start time of the configuration that this activation is part of.
    pub configuration_start_time: Time,
    /// The uploader that coordinates the blob attachment uploads, if any.
    pub attachment_uploader: Option<Rc<dyn AttachmentUploader>>,
}

impl Default for DataTypeActivationRequest {
    fn default() -> Self {
        Self {
            error_handler: None,
            authenticated_gaia_id: GaiaId::default(),
            cache_guid: String::new(),
            sync_mode: SyncMode::Full,
            configuration_start_time: Time::default(),
            attachment_uploader: None,
        }
    }
}

impl DataTypeActivationRequest {
    /// Whether the request has an error handler.
    pub fn is_valid(&self) -> bool {
        self.error_handler.is_some()
    }
}
