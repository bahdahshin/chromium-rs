// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/scoped_protobuf_http_request.h` and
//! `remoting/base/scoped_protobuf_http_request.cc`.

/// `ScopedProtobufHttpRequest`: runs the request invalidator when it is dropped,
/// which cancels the pending request.
pub struct ScopedProtobufHttpRequest {
    /// `request_invalidator_`. Run once, on drop.
    request_invalidator: Option<Box<dyn FnOnce()>>,
}

impl ScopedProtobufHttpRequest {
    /// Creates the guard. The C++ constructor has a `DCHECK` that the invalidator is
    /// set; here it is a required argument.
    pub fn new(request_invalidator: Box<dyn FnOnce()>) -> Self {
        Self {
            request_invalidator: Some(request_invalidator),
        }
    }
}

impl Drop for ScopedProtobufHttpRequest {
    fn drop(&mut self) {
        if let Some(invalidate) = self.request_invalidator.take() {
            invalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn invalidator_runs_on_drop() {
        let ran = Rc::new(Cell::new(false));
        let flag = Rc::clone(&ran);
        {
            let _request = ScopedProtobufHttpRequest::new(Box::new(move || flag.set(true)));
            assert!(!ran.get());
        }
        assert!(ran.get());
    }
}
