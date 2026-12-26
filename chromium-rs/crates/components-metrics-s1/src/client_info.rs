// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/client_info.h`.

/// The client identifiers and dates that metrics reporting keeps for one
/// install.
///
/// The C++ constructor sets both dates to 0 and leaves `client_id` empty,
/// which is what [`Default`] does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientInfo {
    /// The metrics ID of this client: represented as a GUID string.
    pub client_id: String,
    /// The installation date: represented as an epoch time in seconds.
    pub installation_date: i64,
    /// The date on which metrics reporting was enabled: represented as an
    /// epoch time in seconds.
    pub reporting_enabled_date: i64,
}
