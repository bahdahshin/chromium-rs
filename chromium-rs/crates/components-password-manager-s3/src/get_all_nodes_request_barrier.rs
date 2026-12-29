// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/get_all_nodes_request_barrier.{h,cc}`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::value::{Dict, List, Value};
use components_sync_base_2::{
    data_type_set_to_debug_string, data_type_to_debug_string, DataType, DataTypeSet,
};

/// `syncer::GetAllNodesRequestBarrier`. Runs its callback once a node list has
/// been received for each requested type. The callback runs on the thread that
/// delivers the last list, as the C++ class is sequence-checked.
pub struct GetAllNodesRequestBarrier {
    state: RefCell<State>,
}

struct State {
    awaiting_types: DataTypeSet,
    result_accumulator: List,
    /// `None` after the callback has run.
    callback: Option<Box<dyn FnOnce(List)>>,
}

impl GetAllNodesRequestBarrier {
    /// Once `on_received_nodes_for_type` has been called for each type in
    /// `requested_types`, `callback` will be run. `requested_types` must not be
    /// empty.
    ///
    /// # Panics
    ///
    /// Panics if `requested_types` is empty, as the C++ `CHECK` does.
    pub fn new(requested_types: DataTypeSet, callback: Box<dyn FnOnce(List)>) -> Rc<Self> {
        assert!(!requested_types.empty());
        Rc::new(Self {
            state: RefCell::new(State {
                awaiting_types: requested_types,
                result_accumulator: List::new(),
                callback: Some(callback),
            }),
        })
    }

    /// `OnReceivedNodesForType`. The callback runs after the internal borrow
    /// is released, so it may call back into this object.
    ///
    /// # Panics
    ///
    /// Panics if it is called again after the callback has run, as the C++
    /// null callback `Run` does.
    pub fn on_received_nodes_for_type(&self, data_type: DataType, node_list: List) {
        let finished = {
            let mut state = self.state.borrow_mut();
            // Add these results to our list.
            let mut type_dict = Dict::new();
            type_dict.insert(
                "type".to_owned(),
                Value::String(data_type_to_debug_string(data_type).to_owned()),
            );
            type_dict.insert("nodes".to_owned(), Value::List(node_list));
            state.result_accumulator.push(Value::Dict(type_dict));

            // Remember that this part of the request is satisfied.
            state.awaiting_types.remove(data_type);
            if state.awaiting_types.empty() {
                // The C++ `Run` of a null callback is a CHECK failure.
                let callback = state.callback.take();
                assert!(callback.is_some(), "the callback has already run");
                let result = std::mem::take(&mut state.result_accumulator);
                callback.map(|callback| (callback, result))
            } else {
                None
            }
        };
        if let Some((callback, result)) = finished {
            callback(result);
        }
    }
}

impl Drop for GetAllNodesRequestBarrier {
    /// `~GetAllNodesRequestBarrier`: a `DLOG(WARNING)` when the request is
    /// deleted before every type has its nodes. A `DLOG` prints only in builds
    /// with debug assertions, as in the C++.
    fn drop(&mut self) {
        let awaiting_types = self.state.borrow().awaiting_types;
        if cfg!(debug_assertions) && !awaiting_types.empty() {
            eprintln!(
                "GetAllNodesRequest deleted before request was fulfilled.  Missing types are: {}",
                data_type_set_to_debug_string(awaiting_types)
            );
        }
    }
}
