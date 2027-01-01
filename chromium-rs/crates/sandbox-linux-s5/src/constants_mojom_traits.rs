// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/constants_mojom_traits.{h,cc}`: the enum traits of
//! the mojom enums `Error`, `ContextLostReason` and `CommandBufferNamespace`.
//!
//! Each C++ `EnumTraits` has a `ToMojom` and a `FromMojom`, which are here as
//! two functions. The C++ switches have no default case, and a value that the
//! switch does not cover ends in `NOTREACHED()`. The Rust matches are
//! exhaustive, so that case cannot be reached.

use chromium_mojom::gpu::ipc::common::constants as mojom;
use gpu_command_buffer_s1::constants::error;
use gpu_command_buffer_s1::constants::CommandBufferNamespace;

/// `EnumTraits<gpu::mojom::Error, gpu::error::Error>::ToMojom`.
pub fn error_to_mojom(error: error::Error) -> mojom::Error {
    match error {
        error::Error::NoError => mojom::Error::kNoError,
        error::Error::InvalidSize => mojom::Error::kInvalidSize,
        error::Error::OutOfBounds => mojom::Error::kOutOfBounds,
        error::Error::UnknownCommand => mojom::Error::kUnknownCommand,
        error::Error::InvalidArguments => mojom::Error::kInvalidArguments,
        error::Error::LostContext => mojom::Error::kLostContext,
        error::Error::GenericError => mojom::Error::kGenericError,
        error::Error::DeferCommandUntilLater => mojom::Error::kDeferCommandUntilLater,
        error::Error::DeferLaterCommands => mojom::Error::kDeferLaterCommands,
    }
}

/// `EnumTraits<gpu::mojom::Error, gpu::error::Error>::FromMojom`.
pub fn error_from_mojom(input: mojom::Error) -> error::Error {
    match input {
        mojom::Error::kNoError => error::Error::NoError,
        mojom::Error::kInvalidSize => error::Error::InvalidSize,
        mojom::Error::kOutOfBounds => error::Error::OutOfBounds,
        mojom::Error::kUnknownCommand => error::Error::UnknownCommand,
        mojom::Error::kInvalidArguments => error::Error::InvalidArguments,
        mojom::Error::kLostContext => error::Error::LostContext,
        mojom::Error::kGenericError => error::Error::GenericError,
        mojom::Error::kDeferCommandUntilLater => error::Error::DeferCommandUntilLater,
        mojom::Error::kDeferLaterCommands => error::Error::DeferLaterCommands,
    }
}

/// `EnumTraits<gpu::mojom::ContextLostReason, gpu::error::ContextLostReason>::
/// ToMojom`.
pub fn context_lost_reason_to_mojom(reason: error::ContextLostReason) -> mojom::ContextLostReason {
    match reason {
        error::ContextLostReason::Guilty => mojom::ContextLostReason::kGuilty,
        error::ContextLostReason::Innocent => mojom::ContextLostReason::kInnocent,
        error::ContextLostReason::Unknown => mojom::ContextLostReason::kUnknown,
        error::ContextLostReason::OutOfMemory => mojom::ContextLostReason::kOutOfMemory,
        error::ContextLostReason::MakeCurrentFailed => mojom::ContextLostReason::kMakeCurrentFailed,
        error::ContextLostReason::GpuChannelLost => mojom::ContextLostReason::kGpuChannelLost,
        error::ContextLostReason::InvalidGpuMessage => mojom::ContextLostReason::kInvalidGpuMessage,
    }
}

/// `EnumTraits<gpu::mojom::ContextLostReason, gpu::error::ContextLostReason>::
/// FromMojom`.
pub fn context_lost_reason_from_mojom(input: mojom::ContextLostReason) -> error::ContextLostReason {
    match input {
        mojom::ContextLostReason::kGuilty => error::ContextLostReason::Guilty,
        mojom::ContextLostReason::kInnocent => error::ContextLostReason::Innocent,
        mojom::ContextLostReason::kUnknown => error::ContextLostReason::Unknown,
        mojom::ContextLostReason::kOutOfMemory => error::ContextLostReason::OutOfMemory,
        mojom::ContextLostReason::kMakeCurrentFailed => error::ContextLostReason::MakeCurrentFailed,
        mojom::ContextLostReason::kGpuChannelLost => error::ContextLostReason::GpuChannelLost,
        mojom::ContextLostReason::kInvalidGpuMessage => error::ContextLostReason::InvalidGpuMessage,
    }
}

/// `EnumTraits<gpu::mojom::CommandBufferNamespace, gpu::CommandBufferNamespace>::
/// ToMojom`.
///
/// The Rust `CommandBufferNamespace` is the mojom enum itself, so the two sides
/// are the same type and the conversion is the identity. The C++ enum also has
/// the count `NUM_COMMAND_BUFFER_NAMESPACES`, which the C++ switch maps to
/// `INVALID`. That count is not a value of the Rust enum, so there is no case
/// for it here.
pub fn command_buffer_namespace_to_mojom(
    namespace_id: CommandBufferNamespace,
) -> mojom::CommandBufferNamespace {
    namespace_id
}

/// `EnumTraits<gpu::mojom::CommandBufferNamespace, gpu::CommandBufferNamespace>::
/// FromMojom`. The identity, as for [`command_buffer_namespace_to_mojom`].
pub fn command_buffer_namespace_from_mojom(
    input: mojom::CommandBufferNamespace,
) -> CommandBufferNamespace {
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_values_map_one_to_one() {
        let pairs = [
            (error::Error::NoError, mojom::Error::kNoError),
            (error::Error::InvalidSize, mojom::Error::kInvalidSize),
            (error::Error::OutOfBounds, mojom::Error::kOutOfBounds),
            (error::Error::UnknownCommand, mojom::Error::kUnknownCommand),
            (
                error::Error::InvalidArguments,
                mojom::Error::kInvalidArguments,
            ),
            (error::Error::LostContext, mojom::Error::kLostContext),
            (error::Error::GenericError, mojom::Error::kGenericError),
            (
                error::Error::DeferCommandUntilLater,
                mojom::Error::kDeferCommandUntilLater,
            ),
            (
                error::Error::DeferLaterCommands,
                mojom::Error::kDeferLaterCommands,
            ),
        ];
        for (native, mojom_value) in pairs {
            assert_eq!(error_to_mojom(native), mojom_value);
            assert_eq!(error_from_mojom(mojom_value), native);
        }
        assert_eq!(mojom::Error::ALL.len(), pairs.len());
    }

    #[test]
    fn context_lost_reason_values_map_one_to_one() {
        let pairs = [
            (
                error::ContextLostReason::Guilty,
                mojom::ContextLostReason::kGuilty,
            ),
            (
                error::ContextLostReason::Innocent,
                mojom::ContextLostReason::kInnocent,
            ),
            (
                error::ContextLostReason::Unknown,
                mojom::ContextLostReason::kUnknown,
            ),
            (
                error::ContextLostReason::OutOfMemory,
                mojom::ContextLostReason::kOutOfMemory,
            ),
            (
                error::ContextLostReason::MakeCurrentFailed,
                mojom::ContextLostReason::kMakeCurrentFailed,
            ),
            (
                error::ContextLostReason::GpuChannelLost,
                mojom::ContextLostReason::kGpuChannelLost,
            ),
            (
                error::ContextLostReason::InvalidGpuMessage,
                mojom::ContextLostReason::kInvalidGpuMessage,
            ),
        ];
        for (native, mojom_value) in pairs {
            assert_eq!(context_lost_reason_to_mojom(native), mojom_value);
            assert_eq!(context_lost_reason_from_mojom(mojom_value), native);
        }
        assert_eq!(mojom::ContextLostReason::ALL.len(), pairs.len());
    }

    #[test]
    fn command_buffer_namespace_round_trips() {
        for namespace in CommandBufferNamespace::ALL {
            let mojom_value = command_buffer_namespace_to_mojom(*namespace);
            assert_eq!(command_buffer_namespace_from_mojom(mojom_value), *namespace);
        }
        assert_eq!(
            command_buffer_namespace_to_mojom(CommandBufferNamespace::WEBNN_CONTEXT_INTERFACE),
            mojom::CommandBufferNamespace::WEBNN_CONTEXT_INTERFACE
        );
    }
}
