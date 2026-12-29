// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/resolve_host_client_base.h` and `.cc`.
//!
//! C++ has a base class that implements the two optional result callbacks of
//! `mojom::ResolveHostClient`. Rust has no base classes. The methods are here
//! as associated functions, which a client calls from its own
//! `ResolveHostClient` implementation for the results it does not expect.

use chromium_mojom::services::network::public::mojom::network_param::HostPortPair;

/// `network::ResolveHostClientBase`.
pub struct ResolveHostClientBase;

impl ResolveHostClientBase {
    /// `ResolveHostClientBase::OnTextResults`. The C++ method is a `NOTREACHED`
    /// default, so a client that expects text results overrides it. Here the
    /// call is a debug assertion, and it does nothing in release builds.
    pub fn on_text_results(text_results: &[String]) {
        debug_assert!(
            false,
            "OnTextResults() should be overridden if text results are expected: {text_results:?}"
        );
    }

    /// `ResolveHostClientBase::OnHostnameResults`. As for
    /// [`Self::on_text_results`], the default is a `NOTREACHED` here, a debug
    /// assertion.
    pub fn on_hostname_results(hosts: &[HostPortPair]) {
        debug_assert!(
            false,
            "OnHostnameResults() should be overridden if hostname results are expected: {} hosts",
            hosts.len()
        );
    }
}
