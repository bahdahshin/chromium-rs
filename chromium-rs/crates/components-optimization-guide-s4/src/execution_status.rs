// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/execution_status.h` and `.cc`.

/// `optimization_guide::ExecutionStatus`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ExecutionStatus {
    /// Status is unknown.
    Unknown = 0,
    /// Execution finished successfully.
    Success = 1,
    /// Execution is still pending.
    Pending = 2,
    /// Execution failed because the model file is not available.
    ErrorModelFileNotAvailable = 3,
    /// Execution failed because the model file could not be loaded into TFLite.
    ErrorModelFileNotValid = 4,
    /// Execution failed because the input was empty or otherwise invalid.
    ErrorEmptyOrInvalidInput = 5,
    /// Execution failed because of an unknown error.
    ErrorUnknown = 6,
    /// Execution was cancelled. This can happen if the execution took too long
    /// to finish and it was automatically cancelled after an
    /// experiment-controlled timeout.
    ErrorCancelled = 7,
}

impl ExecutionStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ErrorCancelled;
}

/// `ExecutionStatusToString`.
pub fn execution_status_to_string(status: ExecutionStatus) -> &'static str {
    match status {
        ExecutionStatus::Unknown => "Unknown",
        ExecutionStatus::Success => "Success",
        ExecutionStatus::Pending => "Pending",
        ExecutionStatus::ErrorModelFileNotAvailable => "ErrorModelFileNotAvailable",
        ExecutionStatus::ErrorModelFileNotValid => "ErrorModelFileNotValid",
        ExecutionStatus::ErrorEmptyOrInvalidInput => "ErrorEmptyOrInvalidInput",
        ExecutionStatus::ErrorUnknown => "ErrorUnknown",
        ExecutionStatus::ErrorCancelled => "ErrorCancelled",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_numbers() {
        assert_eq!(
            execution_status_to_string(ExecutionStatus::Unknown),
            "Unknown"
        );
        assert_eq!(
            execution_status_to_string(ExecutionStatus::ErrorCancelled),
            "ErrorCancelled"
        );
        assert_eq!(
            ExecutionStatus::ErrorCancelled as i32,
            ExecutionStatus::MAX_VALUE as i32
        );
        assert_eq!(ExecutionStatus::Pending as i32, 2);
    }
}
