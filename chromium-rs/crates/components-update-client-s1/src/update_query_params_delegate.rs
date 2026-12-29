// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/update_query_params_delegate.h` and `.cc`.

/// `UpdateQueryParamsDelegate`.
///
/// `get_extra_params` takes `&self`: C++ calls it through a non-const pointer,
/// and the delegate is shared, so it keeps its state behind its own
/// interior mutability if it needs any.
pub trait UpdateQueryParamsDelegate {
    /// Returns additional parameters, if any. If there are any, the string
    /// begins with `&`.
    fn get_extra_params(&self) -> String;
}
