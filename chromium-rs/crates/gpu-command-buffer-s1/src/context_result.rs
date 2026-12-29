// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/context_result.h` and `.cc`.

/// `gpu::ContextResult`: the result of creating a context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextResult {
    /// The context was created and initialized successfully.
    Success,
    /// A failure occurred that prevented the context from being initialized,
    /// but it can be retried, and it may make progress.
    TransientFailure,
    /// An error occurred that will recur in future attempts too with the same
    /// inputs, so retrying would not be productive.
    FatalFailure,
    /// An error occurred using the `gpu::SurfaceHandle`. Only retry with a new
    /// SurfaceHandle; otherwise treat it as `FatalFailure`.
    SurfaceFailure,
}

/// `gpu::kLastContextResult`.
pub const LAST_CONTEXT_RESULT: ContextResult = ContextResult::SurfaceFailure;

/// `gpu::ContextResult::kMaxValue`: the value for the two-argument UMA
/// histogram macro, which is the same as the last result.
pub const CONTEXT_RESULT_MAX_VALUE: ContextResult = ContextResult::SurfaceFailure;

/// `gpu::IsFatalOrSurfaceFailure`.
pub fn is_fatal_or_surface_failure(result: ContextResult) -> bool {
    result == ContextResult::FatalFailure || result == ContextResult::SurfaceFailure
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fatal_or_surface_failure() {
        assert!(is_fatal_or_surface_failure(ContextResult::FatalFailure));
        assert!(is_fatal_or_surface_failure(ContextResult::SurfaceFailure));
        assert!(!is_fatal_or_surface_failure(
            ContextResult::TransientFailure
        ));
        assert!(!is_fatal_or_surface_failure(ContextResult::Success));
        assert_eq!(LAST_CONTEXT_RESULT, CONTEXT_RESULT_MAX_VALUE);
    }
}
