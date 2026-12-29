// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/printer_query_result.h`.

/// `printing::PrinterQueryResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrinterQueryResult {
    /// Catchall error.
    UnknownFailure = 0,
    /// Successful.
    Success = 1,
    /// Failed to reach the host.
    Unreachable = 2,
    /// Unable to resolve IP address from hostname.
    HostnameResolution = 3,
}

impl PrinterQueryResult {
    /// `kMaxValue`: the last value.
    pub const MAX_VALUE: Self = Self::HostnameResolution;
}
