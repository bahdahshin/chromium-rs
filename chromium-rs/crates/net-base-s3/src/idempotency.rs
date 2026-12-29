// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/idempotency.h`.

/// `net::Idempotency`: whether a request is idempotent, which decides whether
/// it may use 0-RTT. The values are the C++ values.
///
/// By default, 0-RTT is only enabled for the safe HTTP methods. A request
/// that is not idempotent may be replayed by a network observer, so 0-RTT is
/// only safe when the request is known to be idempotent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Idempotency {
    /// `DEFAULT_IDEMPOTENCY`: decided by the request method.
    #[default]
    Default = 0,
    /// `IDEMPOTENT`: the request is known to be idempotent.
    Idempotent = 1,
    /// `NOT_IDEMPOTENT`: the request may have side effects.
    NotIdempotent = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(0, Idempotency::Default as i32);
        assert_eq!(1, Idempotency::Idempotent as i32);
        assert_eq!(2, Idempotency::NotIdempotent as i32);
        assert_eq!(Idempotency::Default, Idempotency::default());
    }
}
