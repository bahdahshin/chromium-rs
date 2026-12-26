// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_activation_response.h` and `.cc`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;

/// `DataTypeActivationResponse`: what a data type gets when it is activated.
///
/// `P` is the processor type, usually `dyn DataTypeProcessor<...>` with the
/// types of the commit and update lists filled in.
pub struct DataTypeActivationResponse<P: ?Sized> {
    /// Initial DataTypeState at the moment of activation.
    pub data_type_state: DataTypeState,
    /// The DataTypeProcessor for the worker. It is owned, because it is
    /// generally a proxy object to the real processor.
    pub type_processor: Option<Box<P>>,
    /// Special flag used in advanced cases where there is actually no need to
    /// activate or connect a data type.
    pub skip_engine_connection: bool,
}

impl<P: ?Sized> Default for DataTypeActivationResponse<P> {
    fn default() -> Self {
        DataTypeActivationResponse {
            data_type_state: DataTypeState::default(),
            type_processor: None,
            skip_engine_connection: false,
        }
    }
}
