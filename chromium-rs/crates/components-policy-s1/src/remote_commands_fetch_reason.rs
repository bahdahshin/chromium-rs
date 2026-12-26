// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The reasons for fetching remote commands.
//!
//! Ports `components/policy/core/common/remote_commands/remote_commands_fetch_reason.h`.

/// Why the remote commands are fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RemoteCommandsFetchReason {
    Test,
    Startup,
    UploadExecutionResults,
    UserRequest,
    Invalidation,
    /// Fetch after the policy key changed while a secure remote command was
    /// waiting for it because its signature did not verify.
    PolicyKeyChanged,
}
