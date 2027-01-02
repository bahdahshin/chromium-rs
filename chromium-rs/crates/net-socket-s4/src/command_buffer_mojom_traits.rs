// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/command_buffer_mojom_traits.h` and `.cc`.
//!
//! These are the `StructTraits` of `gpu::CommandBuffer::State` as the
//! `gpu.mojom.CommandBufferState` message. The getters of the C++ traits are
//! the functions here, and `read` copies a message into a state.
//!
//! In the C++, `Read` fails when an enum has a value the mojom does not know.
//! The Rust mojom types are enums, and the generated decoder rejects such a
//! value before it gets here, so `read` does not fail.

use chromium_mojom::gpu::ipc::common::constants as mojom;
use chromium_mojom::gpu::ipc::common::gpu_channel::CommandBufferState;
use gpu_command_buffer_s1::command_buffer::State;
use gpu_command_buffer_s1::constants::error::{ContextLostReason, Error};

/// `EnumTraits<gpu::mojom::Error, gpu::error::Error>`: the wire value of an
/// error, as the mojom enum.
pub fn error_to_mojom(error: Error) -> mojom::Error {
    match error {
        Error::NoError => mojom::Error::kNoError,
        Error::InvalidSize => mojom::Error::kInvalidSize,
        Error::OutOfBounds => mojom::Error::kOutOfBounds,
        Error::UnknownCommand => mojom::Error::kUnknownCommand,
        Error::InvalidArguments => mojom::Error::kInvalidArguments,
        Error::LostContext => mojom::Error::kLostContext,
        Error::GenericError => mojom::Error::kGenericError,
        Error::DeferCommandUntilLater => mojom::Error::kDeferCommandUntilLater,
        Error::DeferLaterCommands => mojom::Error::kDeferLaterCommands,
    }
}

/// `EnumTraits<gpu::mojom::Error, gpu::error::Error>::FromMojom`.
pub fn error_from_mojom(error: mojom::Error) -> Error {
    match error {
        mojom::Error::kNoError => Error::NoError,
        mojom::Error::kInvalidSize => Error::InvalidSize,
        mojom::Error::kOutOfBounds => Error::OutOfBounds,
        mojom::Error::kUnknownCommand => Error::UnknownCommand,
        mojom::Error::kInvalidArguments => Error::InvalidArguments,
        mojom::Error::kLostContext => Error::LostContext,
        mojom::Error::kGenericError => Error::GenericError,
        mojom::Error::kDeferCommandUntilLater => Error::DeferCommandUntilLater,
        mojom::Error::kDeferLaterCommands => Error::DeferLaterCommands,
    }
}

/// `EnumTraits<gpu::mojom::ContextLostReason, gpu::error::ContextLostReason>`:
/// the wire value of a reason.
pub fn context_lost_reason_to_mojom(reason: ContextLostReason) -> mojom::ContextLostReason {
    match reason {
        ContextLostReason::Guilty => mojom::ContextLostReason::kGuilty,
        ContextLostReason::Innocent => mojom::ContextLostReason::kInnocent,
        ContextLostReason::Unknown => mojom::ContextLostReason::kUnknown,
        ContextLostReason::OutOfMemory => mojom::ContextLostReason::kOutOfMemory,
        ContextLostReason::MakeCurrentFailed => mojom::ContextLostReason::kMakeCurrentFailed,
        ContextLostReason::GpuChannelLost => mojom::ContextLostReason::kGpuChannelLost,
        ContextLostReason::InvalidGpuMessage => mojom::ContextLostReason::kInvalidGpuMessage,
    }
}

/// `EnumTraits<gpu::mojom::ContextLostReason, gpu::error::ContextLostReason>::FromMojom`.
pub fn context_lost_reason_from_mojom(reason: mojom::ContextLostReason) -> ContextLostReason {
    match reason {
        mojom::ContextLostReason::kGuilty => ContextLostReason::Guilty,
        mojom::ContextLostReason::kInnocent => ContextLostReason::Innocent,
        mojom::ContextLostReason::kUnknown => ContextLostReason::Unknown,
        mojom::ContextLostReason::kOutOfMemory => ContextLostReason::OutOfMemory,
        mojom::ContextLostReason::kMakeCurrentFailed => ContextLostReason::MakeCurrentFailed,
        mojom::ContextLostReason::kGpuChannelLost => ContextLostReason::GpuChannelLost,
        mojom::ContextLostReason::kInvalidGpuMessage => ContextLostReason::InvalidGpuMessage,
    }
}

/// `get_offset(state)`.
pub fn get_offset(state: &State) -> i32 {
    state.get_offset
}

/// `token(state)`.
pub fn token(state: &State) -> i32 {
    state.token
}

/// `release_count(state)`.
pub fn release_count(state: &State) -> u64 {
    state.release_count
}

/// `error(state)`.
pub fn error(state: &State) -> Error {
    state.error
}

/// `context_lost_reason(state)`.
pub fn context_lost_reason(state: &State) -> ContextLostReason {
    state.context_lost_reason
}

/// `generation(state)`.
pub fn generation(state: &State) -> u32 {
    state.generation
}

/// `set_get_buffer_count(state)`.
pub fn set_get_buffer_count(state: &State) -> u32 {
    state.set_get_buffer_count
}

/// `StructTraits<CommandBufferStateDataView, State>::Read`. It sets the error,
/// the reason, the offset, the token, the generation and the count of buffers.
/// The release count is not in the message, so `out` keeps its value for it, as
/// the C++ does.
pub fn read(data: &CommandBufferState, out: &mut State) {
    out.error = error_from_mojom(data.error);
    out.context_lost_reason = context_lost_reason_from_mojom(data.context_lost_reason);
    out.get_offset = data.get_offset;
    out.token = data.token;
    out.generation = data.generation;
    out.set_get_buffer_count = data.set_get_buffer_count;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_copies_the_message_and_keeps_release_count() {
        let data = CommandBufferState {
            get_offset: 7,
            token: 3,
            release_count: 99,
            error: mojom::Error::kLostContext,
            context_lost_reason: mojom::ContextLostReason::kGuilty,
            generation: 5,
            set_get_buffer_count: 2,
        };
        let mut out = State {
            release_count: 42,
            ..State::default()
        };
        read(&data, &mut out);
        assert_eq!(out.get_offset, 7);
        assert_eq!(out.token, 3);
        assert_eq!(out.error, Error::LostContext);
        assert_eq!(out.context_lost_reason, ContextLostReason::Guilty);
        assert_eq!(out.generation, 5);
        assert_eq!(out.set_get_buffer_count, 2);
        assert_eq!(out.release_count, 42);
    }

    #[test]
    fn error_round_trips() {
        for error in [
            Error::NoError,
            Error::InvalidSize,
            Error::OutOfBounds,
            Error::UnknownCommand,
            Error::InvalidArguments,
            Error::LostContext,
            Error::GenericError,
            Error::DeferCommandUntilLater,
            Error::DeferLaterCommands,
        ] {
            assert_eq!(error_from_mojom(error_to_mojom(error)), error);
        }
    }

    #[test]
    fn context_lost_reason_round_trips() {
        for reason in [
            ContextLostReason::Guilty,
            ContextLostReason::Innocent,
            ContextLostReason::Unknown,
            ContextLostReason::OutOfMemory,
            ContextLostReason::MakeCurrentFailed,
            ContextLostReason::GpuChannelLost,
            ContextLostReason::InvalidGpuMessage,
        ] {
            assert_eq!(
                context_lost_reason_from_mojom(context_lost_reason_to_mojom(reason)),
                reason
            );
        }
    }
}
