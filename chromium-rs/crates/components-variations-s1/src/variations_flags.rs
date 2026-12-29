// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/net/variations_flags.{h,cc}`.

/// A command line switch to append variation headers to localhost requests.
/// This can be used in unittests.
pub const APPEND_VARIATIONS_HEADERS_TO_LOCALHOST_FOR_TESTING: &str =
    "append-variations-headers-to-localhost-for-testing";
