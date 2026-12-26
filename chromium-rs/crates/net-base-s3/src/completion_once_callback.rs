// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/completion_once_callback.h`.

/// `net::CompletionOnceCallback`: a `base::OnceCallback` that takes one `int`,
/// such as a byte count or a network error. It is deprecated in C++, and kept
/// for the callers that still use it.
pub type CompletionOnceCallback = Box<dyn FnOnce(i32)>;

/// `net::Int64CompletionOnceCallback`: the 64-bit version, which takes an
/// `int64_t`, such as a file offset, a size or a network error.
pub type Int64CompletionOnceCallback = Box<dyn FnOnce(i64)>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn callbacks_receive_their_argument() {
        let seen = Rc::new(Cell::new(0_i64));
        let inner = Rc::clone(&seen);
        let int_callback: CompletionOnceCallback = Box::new(move |value| {
            inner.set(i64::from(value));
        });
        int_callback(-3);
        assert_eq!(-3, seen.get());

        let inner = Rc::clone(&seen);
        let wide_callback: Int64CompletionOnceCallback = Box::new(move |value| {
            inner.set(value);
        });
        wide_callback(1 << 40);
        assert_eq!(1 << 40, seen.get());
    }
}
