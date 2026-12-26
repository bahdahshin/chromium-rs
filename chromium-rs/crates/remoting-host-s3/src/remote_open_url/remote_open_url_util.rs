// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_open_url/remote_open_url_util.h` and `.cc`.
//!
//! Only the Linux branch is ported. The Windows branch reads the registry to
//! see whether the URL forwarder is registered, and it is not ported.

/// Whether remote open URL is supported on this host. On Linux it always is.
pub fn is_remote_open_url_supported() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_on_linux() {
        assert!(is_remote_open_url_supported());
    }
}
