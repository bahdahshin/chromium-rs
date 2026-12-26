// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/connection_status.h`.

/// The state of the connection to the sync server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnectionStatus {
    /// `CONNECTION_NOT_ATTEMPTED`.
    NotAttempted,
    /// `CONNECTION_OK`.
    Ok,
    /// `CONNECTION_AUTH_ERROR`.
    AuthError,
    /// `CONNECTION_SERVER_ERROR`.
    ServerError,
}
