// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browsing_data/content/conditional_cache_counting_helper.{h,cc}`.
//!
//! `StoragePartition` is not ported. The caller passes the network context that
//! the C++ code gets from `storage_partition->GetNetworkContext()`.

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;

/// `net::ERR_FAILED`, the error that the default invocation reports.
const ERR_FAILED: i32 = -2;

/// `CacheCountCallback`: called with whether the value is an upper estimate and
/// the number of bytes in the selected range.
pub type CacheCountCallback = Box<dyn FnOnce(bool, i64)>;

/// Calls the callback with the default values if the wrapped callback is dropped
/// without being run, as `mojo::WrapCallbackWithDefaultInvokeIfNotRun` does.
struct DefaultInvokeGuard {
    slot: std::rc::Rc<std::cell::RefCell<Option<CacheCountCallback>>>,
}

impl Drop for DefaultInvokeGuard {
    fn drop(&mut self) {
        let callback = self.slot.borrow_mut().take();
        if let Some(callback) = callback {
            // `is_upper_limit = false`, `result_or_error = ERR_FAILED`.
            callback(false, i64::from(ERR_FAILED));
        }
    }
}

/// `ConditionalCacheCountingHelper::Count`. Must be called on the UI thread.
pub fn count(
    network_context: &dyn NetworkContext,
    begin_time: Time,
    end_time: Time,
    result_callback: CacheCountCallback,
) {
    let guard = DefaultInvokeGuard {
        slot: std::rc::Rc::new(std::cell::RefCell::new(Some(result_callback))),
    };
    network_context.compute_http_cache_size(
        begin_time,
        end_time,
        Box::new(move |upper_limit, size| {
            let callback = guard.slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(upper_limit, size);
            }
        }),
    );
}
