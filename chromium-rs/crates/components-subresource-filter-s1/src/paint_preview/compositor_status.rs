// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/player/compositor_status.h`.

/// `CompositorStatus`. Its numbers are in the order of the C++ enum, so the
/// `enums.xml` entry for the failure reason is the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CompositorStatus {
    Ok,
    UrlMismatch,
    CompositorServiceDisconnect,
    CompositorClientDisconnect,
    ProtobufDeserializationError,
    CompositorDeserializationError,
    InvalidRootFrameSkp,
    InvalidRequest,
    OldVersion,
    UnexpectedVersion,
    CaptureExpired,
    NoCapture,
    TimedOut,
    StoppedDueToMemoryPressure,
    SkippedDueToMemoryPressure,
    /// Used by long screenshots code only when the call to requestBitmap fails.
    RequestBitmapFailure,
}

impl CompositorStatus {
    /// `CompositorStatus::COUNT`: the number of values.
    pub const COUNT: usize = 16;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_order_of_the_enum() {
        assert_eq!(0, CompositorStatus::Ok as i32);
        assert_eq!(15, CompositorStatus::RequestBitmapFailure as i32);
        assert_eq!(
            CompositorStatus::COUNT as i32,
            CompositorStatus::RequestBitmapFailure as i32 + 1
        );
    }
}
