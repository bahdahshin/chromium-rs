// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/global_request_id.h` and `.cc`: the ID of a request
//! across processes.

use chromium_mojom::services::network::public::mojom::originating_process_id::{
    BrowserProcessId, OriginatingProcessId,
};
use std::sync::atomic::{AtomicI32, Ordering};

/// The next request ID that [`GlobalRequestID::make_browser_initiated`] gives.
/// It counts down from -2, so that browser-initiated IDs are negative.
static NEXT_BROWSER_INITIATED_REQUEST_ID: AtomicI32 = AtomicI32::new(-2);

/// `content::GlobalRequestID`: a request ID with the process that made it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GlobalRequestID {
    /// The process that made the request.
    pub child_id: OriginatingProcessId,
    /// The request ID. -1 is the default, as in C++.
    pub request_id: i32,
}

impl Default for GlobalRequestID {
    /// `GlobalRequestID() = default`: a browser process and request ID -1.
    fn default() -> Self {
        Self {
            child_id: OriginatingProcessId::BrowserProcessId(BrowserProcessId {}),
            request_id: -1,
        }
    }
}

impl GlobalRequestID {
    /// `GlobalRequestID(child_id, request_id)`.
    pub fn new(child_id: OriginatingProcessId, request_id: i32) -> Self {
        Self {
            child_id,
            request_id,
        }
    }

    /// `GlobalRequestID::MakeBrowserInitiated()`: the next browser-initiated
    /// ID, which is negative. `WriteIntoTrace` is not ported.
    ///
    /// # Panics
    ///
    /// Panics if the counter runs out of negative values, as the C++
    /// `CHECK_LT` does.
    pub fn make_browser_initiated() -> Self {
        let request_id = NEXT_BROWSER_INITIATED_REQUEST_ID.fetch_sub(1, Ordering::Relaxed);
        assert!(request_id < 0, "browser-initiated request IDs ran out");
        Self::new(
            OriginatingProcessId::BrowserProcessId(BrowserProcessId {}),
            request_id,
        )
    }
}
