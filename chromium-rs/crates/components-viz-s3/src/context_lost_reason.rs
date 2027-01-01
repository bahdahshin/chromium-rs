// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/gpu/context_lost_reason.{h,cc}`.

use gpu_command_buffer_s1::constants::error::{ContextLostReason as GpuReason, Error};

/// `viz::ContextLostReason`. The numbers are persisted to logs, so they are
/// kept; new values are added at the end only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ContextLostReason {
    ContextInitFailed = 0,
    ContextLostGpuChannelError = 1,
    ContextParseErrorInvalidSize = 2,
    ContextParseErrorOutOfBounds = 3,
    ContextParseErrorUnknownCommand = 4,
    ContextParseErrorInvalidArgs = 5,
    ContextParseErrorGenericError = 6,
    ContextLostGuilty = 7,
    ContextLostInnocent = 8,
    ContextLostUnknown = 9,
    ContextLostOutOfMemory = 10,
    ContextLostMakecurrentFailed = 11,
    ContextLostInvalidGpuMessage = 12,
    /// SkiaRenderer marked context as lost because of failed Reshape call.
    ContextLostReshapeFailed = 13,
    /// Deprecated in the C++ enum; the value is kept so that the numbers match.
    ContextLostSetDrawRectangleFailed = 14,
    ContextLostDirectCompositionOverlayFailed = 15,
    ContextLostSwapFailed = 16,
    ContextLostBeginPaintFailed = 17,
    ContextLostAllocateFrameBuffersFailed = 18,
}

/// `viz::ContextLostReason::kMaxValue`.
pub const CONTEXT_LOST_REASON_MAX_VALUE: ContextLostReason =
    ContextLostReason::ContextLostAllocateFrameBuffersFailed;

/// `viz::GetContextLostReason`.
///
/// # Panics
///
/// Panics where the C++ hits NOTREACHED: for `Error::NoError`,
/// `Error::LostContext` (when the reason is not known), `DeferCommandUntilLater`
/// and `DeferLaterCommands`.
pub fn get_context_lost_reason(error: Error, reason: GpuReason) -> ContextLostReason {
    if error == Error::LostContext {
        return match reason {
            GpuReason::Guilty => ContextLostReason::ContextLostGuilty,
            GpuReason::Innocent => ContextLostReason::ContextLostInnocent,
            GpuReason::Unknown => ContextLostReason::ContextLostUnknown,
            GpuReason::OutOfMemory => ContextLostReason::ContextLostOutOfMemory,
            GpuReason::MakeCurrentFailed => ContextLostReason::ContextLostMakecurrentFailed,
            GpuReason::GpuChannelLost => ContextLostReason::ContextLostGpuChannelError,
            GpuReason::InvalidGpuMessage => ContextLostReason::ContextLostInvalidGpuMessage,
        };
    }
    match error {
        Error::InvalidSize => ContextLostReason::ContextParseErrorInvalidSize,
        Error::OutOfBounds => ContextLostReason::ContextParseErrorOutOfBounds,
        Error::UnknownCommand => ContextLostReason::ContextParseErrorUnknownCommand,
        Error::InvalidArguments => ContextLostReason::ContextParseErrorInvalidArgs,
        Error::GenericError => ContextLostReason::ContextParseErrorGenericError,
        Error::DeferCommandUntilLater
        | Error::DeferLaterCommands
        | Error::NoError
        | Error::LostContext => unreachable!("GetContextLostReason: NOTREACHED"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_context_reasons_map_to_lost_values() {
        assert_eq!(
            get_context_lost_reason(Error::LostContext, GpuReason::Guilty),
            ContextLostReason::ContextLostGuilty
        );
        assert_eq!(
            get_context_lost_reason(Error::LostContext, GpuReason::GpuChannelLost),
            ContextLostReason::ContextLostGpuChannelError
        );
        assert_eq!(
            get_context_lost_reason(Error::LostContext, GpuReason::InvalidGpuMessage),
            ContextLostReason::ContextLostInvalidGpuMessage
        );
    }

    #[test]
    fn parse_errors_map_to_parse_values() {
        assert_eq!(
            get_context_lost_reason(Error::InvalidSize, GpuReason::Unknown),
            ContextLostReason::ContextParseErrorInvalidSize
        );
        assert_eq!(
            get_context_lost_reason(Error::GenericError, GpuReason::Unknown),
            ContextLostReason::ContextParseErrorGenericError
        );
    }

    #[test]
    fn numbers_match_the_logged_values() {
        assert_eq!(ContextLostReason::ContextInitFailed as i32, 0);
        assert_eq!(ContextLostReason::ContextLostGuilty as i32, 7);
        assert_eq!(CONTEXT_LOST_REASON_MAX_VALUE as i32, 18);
    }
}
