// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/constants.h`.

/// `gpu::CommandBufferOffset`: an offset into a command buffer, in entries.
pub type CommandBufferOffset = i32;

/// `gpu::kInvalidCommandBufferOffset`.
pub const INVALID_COMMAND_BUFFER_OFFSET: CommandBufferOffset = -1;

/// `gpu::kInvalidSharedMemoryId`.
pub const INVALID_SHARED_MEMORY_ID: i32 = -1;

/// `gpu::kCommandBufferSharedMemoryId`.
pub const COMMAND_BUFFER_SHARED_MEMORY_ID: i32 = 4;

/// `gpu::CommandBufferNamespace`. The C++ enum is the same as the one that the
/// Mojo types of `gpu/ipc/common` use, so the type comes from there.
pub use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

/// `gpu::NUM_COMMAND_BUFFER_NAMESPACES`: the number of namespaces, which is the
/// value after the last one in the C++ enum.
pub const NUM_COMMAND_BUFFER_NAMESPACES: usize = 6;

/// `gpu::TransferBufferAllocationOption`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TransferBufferAllocationOption {
    /// Losing the context when the allocation fails out of memory.
    #[default]
    LoseContextOnOOM,
    /// Returning no buffer when the allocation fails out of memory.
    ReturnNullOnOOM,
}

/// `gpu::error`.
pub mod error {
    /// `gpu::error::Error`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Error {
        #[default]
        NoError,
        InvalidSize,
        OutOfBounds,
        UnknownCommand,
        InvalidArguments,
        LostContext,
        GenericError,
        DeferCommandUntilLater,
        DeferLaterCommands,
    }

    /// `gpu::error::kErrorLast`.
    pub const ERROR_LAST: Error = Error::DeferLaterCommands;

    /// `gpu::error::IsError`: true for the errors, and not for the two codes
    /// that defer a command.
    pub fn is_error(error: Error) -> bool {
        error != Error::NoError
            && error != Error::DeferCommandUntilLater
            && error != Error::DeferLaterCommands
    }

    /// `gpu::error::ContextLostReason`: why the context was lost.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum ContextLostReason {
        /// This context definitely provoked the loss of context.
        Guilty,
        /// This context definitely did not provoke the loss of context.
        Innocent,
        /// It is unknown whether this context provoked the loss of context.
        Unknown,
        /// GL_OUT_OF_MEMORY caused this context to be lost.
        OutOfMemory,
        /// A failure to make the context current caused it to be lost.
        MakeCurrentFailed,
        /// The GPU channel was lost. This error is set client-side.
        GpuChannelLost,
        /// The GPU process sent an invalid message or reply. This error is set
        /// client-side.
        InvalidGpuMessage,
    }

    /// `gpu::error::kContextLostReasonLast`.
    pub const CONTEXT_LOST_REASON_LAST: ContextLostReason = ContextLostReason::InvalidGpuMessage;
}

#[cfg(test)]
mod tests {
    use super::error::{is_error, Error};

    #[test]
    fn deferrals_are_not_errors() {
        assert!(!is_error(Error::NoError));
        assert!(!is_error(Error::DeferCommandUntilLater));
        assert!(!is_error(Error::DeferLaterCommands));
        assert!(is_error(Error::GenericError));
        assert!(is_error(Error::LostContext));
    }
}
