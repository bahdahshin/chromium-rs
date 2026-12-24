// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command line switches of the memory instrumentation service. Port of
//! `switches.{h,cc}`.

/// Turns off the tracing service graph computation while the trace is written.
/// C++ `switches::kDisableChromeTracingComputation`.
pub const DISABLE_CHROME_TRACING_COMPUTATION: &str = "disable-chrome-tracing-computation";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_name() {
        assert_eq!(
            DISABLE_CHROME_TRACING_COMPUTATION,
            "disable-chrome-tracing-computation"
        );
    }
}
