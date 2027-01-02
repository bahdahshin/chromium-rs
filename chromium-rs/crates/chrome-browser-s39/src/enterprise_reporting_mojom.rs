// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `chrome/browser/ui/webui/ash/enterprise_reporting/enterprise_reporting.mojom`.
//!
//! The generated C++ header is not in any crate, so these plain structs stand
//! in for it. `mojo::StructPtr` is not needed: each struct is owned by its
//! parent, and the fields are the mojom fields.

/// `enterprise_reporting::mojom::ErpHistoryData`: a chunk of ERP history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErpHistoryData {
    /// `array<ErpHistoryEvent> events`.
    pub events: Vec<ErpHistoryEvent>,
}

/// `enterprise_reporting::mojom::ErpHistoryEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErpHistoryEvent {
    /// The name of the call.
    pub call: String,
    /// The parameters passed to the call.
    pub parameters: Vec<ErpHistoryEventParameter>,
    /// The status that the call returned.
    pub status: String,
    /// When the call was made.
    pub time: i64,
}

/// `enterprise_reporting::mojom::ErpHistoryEventParameter`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErpHistoryEventParameter {
    /// The name of the parameter.
    pub name: String,
    /// The value given for the parameter.
    pub value: String,
}

impl ErpHistoryEventParameter {
    /// `ErpHistoryEventParameter::New(name, value)`.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// `enterprise_reporting::mojom::Page`, the remote that the page handler calls.
pub trait Page {
    /// `SetErpHistoryData`: provides the page with new history.
    fn set_erp_history_data(&self, history_data: ErpHistoryData);
}

/// `enterprise_reporting::mojom::PageHandler`: the calls that the page makes.
/// The dispatch of the receiver calls these.
pub trait PageHandler {
    /// `RecordDebugState`.
    fn record_debug_state(&self, state: bool);

    /// `GetDebugState`: the answer is given to `cb`.
    fn get_debug_state(&self, cb: impl FnOnce(bool) + 'static);

    /// `GetErpHistoryData`: the answer is given to `cb`.
    fn get_erp_history_data(&self, cb: impl FnOnce(ErpHistoryData) + 'static);
}
