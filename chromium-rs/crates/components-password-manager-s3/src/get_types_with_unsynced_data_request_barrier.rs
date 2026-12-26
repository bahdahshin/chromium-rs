// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/get_types_with_unsynced_data_request_barrier.{h,cc}`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use components_sync_base_2::{data_type_set_to_debug_string, DataType, DataTypeSet};

/// `syncer::GetTypesWithUnsyncedDataRequestBarrier`. Runs its callback once a
/// count has been received for each requested type. The callback runs on the
/// thread that delivers the last count, as the C++ class is sequence-checked.
pub struct GetTypesWithUnsyncedDataRequestBarrier {
    state: RefCell<State>,
}

/// The callback that receives the counts of the types with unsynced data.
type CountsCallback = Box<dyn FnOnce(HashMap<DataType, usize>)>;

struct State {
    awaiting_types: DataTypeSet,
    unsynced_data_counts: HashMap<DataType, usize>,
    /// `None` after the callback has run.
    callback: Option<CountsCallback>,
}

impl GetTypesWithUnsyncedDataRequestBarrier {
    /// Once `on_received_result_for_type` has been called for each type in
    /// `requested_types`, `callback` will be run. `requested_types` must not be
    /// empty.
    ///
    /// # Panics
    ///
    /// Panics if `requested_types` is empty, as the C++ `CHECK` does.
    pub fn new(requested_types: DataTypeSet, callback: CountsCallback) -> Rc<Self> {
        assert!(!requested_types.empty());
        Rc::new(Self {
            state: RefCell::new(State {
                awaiting_types: requested_types,
                unsynced_data_counts: HashMap::new(),
                callback: Some(callback),
            }),
        })
    }

    /// `OnReceivedResultForType`. A count of 0 is not stored. The callback runs
    /// after the internal borrow is released.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not awaited, which includes a second call for
    /// the same type, as the C++ `CHECK` does.
    pub fn on_received_result_for_type(&self, data_type: DataType, unsynced_data_count: usize) {
        let finished = {
            let mut state = self.state.borrow_mut();
            if unsynced_data_count > 0 {
                state
                    .unsynced_data_counts
                    .insert(data_type, unsynced_data_count);
            }

            // Remember that this part of the request is satisfied.
            assert!(state.awaiting_types.has(data_type));
            state.awaiting_types.remove(data_type);
            if state.awaiting_types.empty() {
                let callback = state.callback.take();
                let counts = std::mem::take(&mut state.unsynced_data_counts);
                callback.map(|callback| (callback, counts))
            } else {
                None
            }
        };
        if let Some((callback, counts)) = finished {
            callback(counts);
        }
    }
}

impl Drop for GetTypesWithUnsyncedDataRequestBarrier {
    /// `~GetTypesWithUnsyncedDataRequestBarrier`: a `DLOG(WARNING)` when the
    /// request is deleted before every type has its count. A `DLOG` prints only
    /// in builds with debug assertions, as in the C++.
    fn drop(&mut self) {
        let awaiting_types = self.state.borrow().awaiting_types;
        if cfg!(debug_assertions) && !awaiting_types.empty() {
            eprintln!(
                "GetTypesWithUnsyncedDataRequestHelper deleted before request was fulfilled. \
                 Missing types are: {}",
                data_type_set_to_debug_string(awaiting_types)
            );
        }
    }
}
