// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/ensure_user.h`, with the implementation
//! of `ensure_user_no_op.cc`. That file is the one for Linux: the other two
//! implementations are for macOS and Windows, which check the logged-in user.

use remoting_base_s2::protocol::file_transfer_helpers::FileTransferResult;

/// `EnsureUserContext()`. The thread is always a normal user here, so the check
/// always succeeds.
pub fn ensure_user_context() -> FileTransferResult<()> {
    FileTransferResult::from_success(())
}

/// `DisableUserContextCheckForTesting()`. There is no check to disable, since
/// `ensure_user_context()` always succeeds.
pub fn disable_user_context_check_for_testing() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_user_context_succeeds() {
        assert!(ensure_user_context().is_success());
        disable_user_context_check_for_testing();
        assert!(ensure_user_context().is_success());
    }
}
