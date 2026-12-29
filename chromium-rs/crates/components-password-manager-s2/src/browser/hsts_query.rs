// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/hsts_query.h` and `.cc`:
//! asks the network service whether a host has HSTS.

use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use net_http_s4::external::SequencedTaskRunner;
use url_s3::origin::Origin;

/// `HSTSResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HstsResult {
    /// The host does not have HSTS.
    No,
    /// The host has HSTS.
    Yes,
    /// The query could not be answered: no network context, or the network
    /// service went away before it replied.
    Error,
}

/// `HSTSCallback`: receives the result of the query, once.
pub type HstsCallback = Box<dyn FnOnce(HstsResult)>;

/// The reply to one `IsHSTSActiveForHost` call.
///
/// It runs the user callback with the answer. If it is dropped without an
/// answer, for example because the network service disconnected, it runs the
/// callback with [`HstsResult::Error`]. This is the drop handler that
/// `mojo::WrapCallbackWithDropHandler` gives in C++.
struct HstsReply {
    user_callback: Option<HstsCallback>,
}

impl HstsReply {
    /// `ReportResult(result)`.
    fn report_result(mut self, result: bool) {
        let result = if result {
            HstsResult::Yes
        } else {
            HstsResult::No
        };
        if let Some(callback) = self.user_callback.take() {
            callback(result);
        }
    }
}

impl Drop for HstsReply {
    /// `ReportError()`, when no answer was given.
    fn drop(&mut self) {
        if let Some(callback) = self.user_callback.take() {
            callback(HstsResult::Error);
        }
    }
}

/// `PostHSTSQueryForHostAndNetworkContext(origin, network_context, callback)`.
///
/// The callback runs later, on `task_runner`, for an opaque origin (with
/// `HstsResult::No`) and when there is no network context (with
/// `HstsResult::Error`). Otherwise it runs when the network context answers.
pub fn post_hsts_query_for_host_and_network_context(
    task_runner: &dyn SequencedTaskRunner,
    origin: &Origin,
    network_context: Option<&dyn NetworkContext>,
    callback: HstsCallback,
) {
    if origin.opaque() {
        task_runner.post_task(Box::new(move || callback(HstsResult::No)));
        return;
    }
    let Some(network_context) = network_context else {
        task_runner.post_task(Box::new(move || callback(HstsResult::Error)));
        return;
    };
    let reply = HstsReply {
        user_callback: Some(callback),
    };
    // A host name that is not UTF-8 cannot be sent as a Mojo string. The C++
    // Mojo binding then closes the pipe, which the drop handler reports as an
    // error.
    let Ok(host) = std::str::from_utf8(origin.host()) else {
        drop(reply);
        return;
    };
    // HSTS only allows for upgrades for top-level navigations in order to
    // prevent privacy leaks. Since our use is internal to the browser we don't
    // need to worry about leaking state, so `is_top_level_nav` is true.
    network_context.is_hsts_active_for_host(
        host.to_string(),
        /*is_top_level_nav=*/ true,
        Box::new(move |is_hsts| reply.report_result(is_hsts)),
    );
}

#[cfg(test)]
mod tests;
