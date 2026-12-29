// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/json_request.h` and `.cc`.

use chromium_base::value::Value;

/// `device::JSONRequest`: a JSON value that is held in a box, so that the
/// value keeps its address. The C++ class is ref-counted; callers hold it in
/// an `Arc`.
#[derive(Debug)]
pub struct JsonRequest {
    /// `value`: the JSON value.
    pub value: Box<Value>,
}

impl JsonRequest {
    /// `JSONRequest(json)`: moves `json` into the request.
    pub fn new(json: Value) -> Self {
        Self {
            value: Box::new(json),
        }
    }
}
