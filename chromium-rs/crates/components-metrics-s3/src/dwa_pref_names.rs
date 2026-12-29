// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/dwa/dwa_pref_names.{h,cc}`: preference names of the DWA
//! recorder. The C++ `k` constants are named without the `k`, in upper case.

/// Preference which stores serialized DWA logs to be uploaded.
pub const UNSENT_LOG_STORE_NAME: &str = "dwa.persistent_logs";

/// Client ID which changes daily. Note that this is a local state pref which is
/// shared between profiles.
pub const DWA_CLIENT_ID: &str = "dwa.client_id";

/// Date when [`DWA_CLIENT_ID`] was last updated.
pub const DWA_CLIENT_ID_LAST_UPDATED: &str = "dwa.client_id_last_updated";
