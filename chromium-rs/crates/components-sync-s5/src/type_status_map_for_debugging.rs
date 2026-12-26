// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/type_status_map_for_debugging.h`. It only has
//! types: it is used to fill chrome://sync-internals' detailed type status table.

use std::collections::BTreeMap;

use components_sync_base_2::data_type::DataType;

/// `TypeStatusForDebugging::Severity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Transitioning,
    /// The default, as in the C++ struct.
    #[default]
    Ok,
}

/// `TypeStatusForDebugging`: the severity, state and message of one type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeStatusForDebugging {
    /// Defaults to [`Severity::Ok`].
    pub severity: Severity,
    pub state: String,
    pub message: String,
}

/// `TypeStatusMapForDebugging`: the status of each data type, in the order of
/// the data types.
pub type TypeStatusMapForDebugging = BTreeMap<DataType, TypeStatusForDebugging>;
