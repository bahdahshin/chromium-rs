// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/encoder_status.h` and `encoder_status.cc`.
//!
//! `EncoderStatus` is a `TypedStatus` with the codes of an encoder. The numeric
//! values are persisted to logs, so they are not renumbered.

use media_base_s4::status::{
    StatusCodeType, StatusCodes, StatusGroupType, TypedStatus, TypedStatusTraits,
};

/// The codes of `EncoderStatus`. The C++ `EncoderStatusTraits::Codes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum EncoderStatusCodes {
    /// No failure happens.
    Ok = 0,
    /// The encoder initialization has never completed successfully.
    EncoderInitializeNeverCompleted = 1,
    /// The encoder has been initialized more than once.
    EncoderInitializeTwice = 2,
    /// Failure in encoding process.
    EncoderFailedEncode = 3,
    /// The given codec profile is not supported by the encoder.
    EncoderUnsupportedProfile = 4,
    /// The given codec is not supported by the encoder.
    EncoderUnsupportedCodec = 5,
    /// The given encoder configuration is not supported by the encoder.
    EncoderUnsupportedConfig = 6,
    /// Failure in the encoder initialization.
    EncoderInitializationError = 7,
    /// Failure in flushing process.
    EncoderFailedFlush = 8,
    /// Failure in mojo connection.
    EncoderMojoConnectionError = 9,
    /// The format of the given frame is not supported by the encoder.
    UnsupportedFrameFormat = 10,
    /// Failure in scaling the given frame.
    ScalingError = 11,
    /// Failure in converting the format of the given frame.
    FormatConversionError = 12,
    /// Failure due to a hardware driver.
    EncoderHardwareDriverError = 13,
    /// The encoder is in the illegal state.
    EncoderIllegalState = 14,
    /// The system API (e.g. Linux system call) fails.
    SystemAPICallError = 15,
    /// The given frame is invalid, e.g., storage type and visible rectangle.
    InvalidInputFrame = 16,
    /// The given output buffer or its id is invalid.
    InvalidOutputBuffer = 17,
    /// Failure in converting H264/HEVC AnnexB to H264/HEVC bitstream.
    BitstreamConversionError = 18,
    /// Failure in allocating a buffer.
    OutOfMemoryError = 19,
    /// No hardware encoder is available.
    EncoderAccelerationSupportMissing = 20,
    /// The system ran out of platform encoders.
    OutOfPlatformEncoders = 21,
    /// The client provided a non-existing reference buffer.
    BadReferenceBuffer = 22,
    /// Provided GPU command buffer is null.
    GPUCommandBufferNotAvailable = 23,
    /// Failed to get the EGL display.
    MissingGLDisplay = 24,
    /// Failed to initialize the GL surface.
    GLSurfaceInitializationFailed = 25,
    /// Failed to create the GL context.
    GLContextCreationFailed = 26,
    /// Failed to make the GL context current.
    GLMakeCurrentFailed = 27,
    /// Required GL features or extensions are missing.
    UnsupportedGLFeature = 28,
    /// A GL error occurred during initialization.
    GLInitializationError = 29,
    /// Failure in calling ID3D12CommandAllocator::Reset().
    D3D12CommandAllocatorResetFailed = 30,
    /// Failure in calling ID3D12VideoEncodeCommandList::Reset().
    D3D12CommandListResetFailed = 31,
    /// Failure in calling ID3D12VideoEncodeCommandList::Close().
    D3D12CommandListCloseFailed = 32,
    /// Failure in waiting for a D3D12 fence.
    D3D12FenceWaitFailed = 33,
    /// Failure in calling ID3D12Resource::Map().
    D3D12ResourceMapFailed = 34,
    /// Failure in calling ID3D12Device::CreateCommittedResource().
    D3D12CreateCommittedResourceFailed = 35,
    /// Failure in calling ID3D12Device::OpenSharedHandle().
    D3D12OpenSharedHandleFailed = 36,
    /// Failure in validating D3D12 video encoder metadata.
    D3D12InvalidVideoEncoderMetadata = 37,
    /// Failure in calling ID3D12VideoDevice::CheckFeatureSupport().
    D3D12CheckFeatureSupportFailed = 38,
    /// Failure in calling ID3D12VideoProcessCommandList::ProcessFrames().
    D3D12VideoProcessorProcessFramesFailed = 39,
    /// Failure in calling ID3D12Device::CreateFence().
    D3D12CreateFenceFailed = 40,
    /// Failure in creating D3D12CopyCommandQueueWrapper.
    D3D12CreateCopyQueueFailed = 41,
    /// Failure in resolving a SharedImage.
    SharedImageResolveFailed = 42,
    /// Failure in recording or executing a copy on the copy command queue.
    D3D12CopyQueueExecuteFailed = 43,
}

/// Every code, in the order of the numeric values.
const ALL_ENCODER_STATUS_CODES: [EncoderStatusCodes; 44] = [
    EncoderStatusCodes::Ok,
    EncoderStatusCodes::EncoderInitializeNeverCompleted,
    EncoderStatusCodes::EncoderInitializeTwice,
    EncoderStatusCodes::EncoderFailedEncode,
    EncoderStatusCodes::EncoderUnsupportedProfile,
    EncoderStatusCodes::EncoderUnsupportedCodec,
    EncoderStatusCodes::EncoderUnsupportedConfig,
    EncoderStatusCodes::EncoderInitializationError,
    EncoderStatusCodes::EncoderFailedFlush,
    EncoderStatusCodes::EncoderMojoConnectionError,
    EncoderStatusCodes::UnsupportedFrameFormat,
    EncoderStatusCodes::ScalingError,
    EncoderStatusCodes::FormatConversionError,
    EncoderStatusCodes::EncoderHardwareDriverError,
    EncoderStatusCodes::EncoderIllegalState,
    EncoderStatusCodes::SystemAPICallError,
    EncoderStatusCodes::InvalidInputFrame,
    EncoderStatusCodes::InvalidOutputBuffer,
    EncoderStatusCodes::BitstreamConversionError,
    EncoderStatusCodes::OutOfMemoryError,
    EncoderStatusCodes::EncoderAccelerationSupportMissing,
    EncoderStatusCodes::OutOfPlatformEncoders,
    EncoderStatusCodes::BadReferenceBuffer,
    EncoderStatusCodes::GPUCommandBufferNotAvailable,
    EncoderStatusCodes::MissingGLDisplay,
    EncoderStatusCodes::GLSurfaceInitializationFailed,
    EncoderStatusCodes::GLContextCreationFailed,
    EncoderStatusCodes::GLMakeCurrentFailed,
    EncoderStatusCodes::UnsupportedGLFeature,
    EncoderStatusCodes::GLInitializationError,
    EncoderStatusCodes::D3D12CommandAllocatorResetFailed,
    EncoderStatusCodes::D3D12CommandListResetFailed,
    EncoderStatusCodes::D3D12CommandListCloseFailed,
    EncoderStatusCodes::D3D12FenceWaitFailed,
    EncoderStatusCodes::D3D12ResourceMapFailed,
    EncoderStatusCodes::D3D12CreateCommittedResourceFailed,
    EncoderStatusCodes::D3D12OpenSharedHandleFailed,
    EncoderStatusCodes::D3D12InvalidVideoEncoderMetadata,
    EncoderStatusCodes::D3D12CheckFeatureSupportFailed,
    EncoderStatusCodes::D3D12VideoProcessorProcessFramesFailed,
    EncoderStatusCodes::D3D12CreateFenceFailed,
    EncoderStatusCodes::D3D12CreateCopyQueueFailed,
    EncoderStatusCodes::SharedImageResolveFailed,
    EncoderStatusCodes::D3D12CopyQueueExecuteFailed,
];

/// `EncoderStatusCodes::kMaxValue`.
pub const ENCODER_STATUS_MAX_VALUE: EncoderStatusCodes =
    EncoderStatusCodes::D3D12CopyQueueExecuteFailed;

impl StatusCodes for EncoderStatusCodes {
    fn to_status_code(self) -> StatusCodeType {
        self as u16
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        ALL_ENCODER_STATUS_CODES
            .iter()
            .copied()
            .find(|code| code.to_status_code() == value)
    }
}

/// The traits of `EncoderStatus`. The C++ `EncoderStatusTraits`.
pub struct EncoderStatusTraits;

impl TypedStatusTraits for EncoderStatusTraits {
    type Codes = EncoderStatusCodes;

    fn group() -> StatusGroupType {
        "EncoderStatus"
    }

    fn ok_enum_value() -> Option<Self::Codes> {
        Some(EncoderStatusCodes::Ok)
    }

    /// `EncoderStatusTraits::ReadableCodeName`. The C++ `NOTREACHED` for `kOk`
    /// is `None` here: an OK status has no name.
    fn readable_code_name(code: Self::Codes) -> Option<&'static str> {
        let name = match code {
            EncoderStatusCodes::EncoderInitializeNeverCompleted => {
                "The encoder initialization has never completed successfully."
            }
            EncoderStatusCodes::EncoderInitializeTwice => {
                "The encoder has been initialized more than once."
            }
            EncoderStatusCodes::EncoderFailedEncode => "Encoding failed.",
            EncoderStatusCodes::EncoderUnsupportedProfile => {
                "The given codec profile is not supported by the encoder."
            }
            EncoderStatusCodes::EncoderUnsupportedCodec => {
                "The given codec is not supported by the encoder."
            }
            EncoderStatusCodes::EncoderUnsupportedConfig => {
                "The given encoder configuration is not supported by the encoder."
            }
            EncoderStatusCodes::EncoderInitializationError => "Encoder initialization failed.",
            EncoderStatusCodes::EncoderFailedFlush => "Flushing for encoded data failed.",
            EncoderStatusCodes::EncoderMojoConnectionError => "Internal Error.",
            EncoderStatusCodes::UnsupportedFrameFormat => {
                "The format of the given frame is not supported by the encoder."
            }
            EncoderStatusCodes::ScalingError => "Scaling the given frame failed.",
            EncoderStatusCodes::FormatConversionError => {
                "Converting the format of the given frame failed."
            }
            EncoderStatusCodes::EncoderHardwareDriverError => "Hardware driver failed.",
            EncoderStatusCodes::EncoderIllegalState => "The encoder is in an illegal state.",
            EncoderStatusCodes::SystemAPICallError => "The system API call failed.",
            EncoderStatusCodes::InvalidInputFrame => "Invalid input frame.",
            EncoderStatusCodes::InvalidOutputBuffer => "Internal memory error.",
            EncoderStatusCodes::BitstreamConversionError => {
                "Failure in converting H264/HEVC AnnexB to H264/HEVC bit stream."
            }
            EncoderStatusCodes::OutOfMemoryError => "Allocating a buffer failed.",
            EncoderStatusCodes::EncoderAccelerationSupportMissing => {
                "No hardware encoder is available."
            }
            EncoderStatusCodes::OutOfPlatformEncoders => "The system ran out of platform encoders.",
            EncoderStatusCodes::BadReferenceBuffer => {
                "Invalid reference buffer index is specified."
            }
            EncoderStatusCodes::GPUCommandBufferNotAvailable => {
                "Provided GPU command buffer is null."
            }
            EncoderStatusCodes::MissingGLDisplay => "Failed to get the EGL display.",
            EncoderStatusCodes::GLSurfaceInitializationFailed => {
                "Failed to initialize the GL surface."
            }
            EncoderStatusCodes::GLContextCreationFailed => "Failed to create the GL context.",
            EncoderStatusCodes::GLMakeCurrentFailed => "Failed to make the GL context current.",
            EncoderStatusCodes::UnsupportedGLFeature => {
                "Required GL features or extensions are missing."
            }
            EncoderStatusCodes::GLInitializationError => {
                "A GL error occurred during initialization."
            }
            EncoderStatusCodes::D3D12CommandAllocatorResetFailed => {
                "D3D12: Failed to reset command allocator."
            }
            EncoderStatusCodes::D3D12CommandListResetFailed => {
                "D3D12: Failed to reset command list."
            }
            EncoderStatusCodes::D3D12CommandListCloseFailed => {
                "D3D12: Failed to close command list."
            }
            EncoderStatusCodes::D3D12FenceWaitFailed => "D3D12: Failed to wait for fence.",
            EncoderStatusCodes::D3D12ResourceMapFailed => "D3D12: Failed to map resource.",
            EncoderStatusCodes::D3D12CreateCommittedResourceFailed => {
                "D3D12: Failed to create committed resource."
            }
            EncoderStatusCodes::D3D12OpenSharedHandleFailed => {
                "D3D12: Failed to open shared handle."
            }
            EncoderStatusCodes::D3D12InvalidVideoEncoderMetadata => {
                "D3D12: Invalid video encoder metadata."
            }
            EncoderStatusCodes::D3D12CheckFeatureSupportFailed => {
                "D3D12: Failed to check feature support."
            }
            EncoderStatusCodes::D3D12VideoProcessorProcessFramesFailed => {
                "D3D12: Video processor process frames failed."
            }
            EncoderStatusCodes::D3D12CreateFenceFailed => "D3D12: Failed to create fence.",
            EncoderStatusCodes::D3D12CreateCopyQueueFailed => "D3D12: Failed to create copy queue.",
            EncoderStatusCodes::SharedImageResolveFailed => "Failed to resolve SharedImage.",
            EncoderStatusCodes::D3D12CopyQueueExecuteFailed => {
                "D3D12: Failed to execute copy queue."
            }
            EncoderStatusCodes::Ok => return None,
        };
        Some(name)
    }
}

/// `EncoderStatus`: a `TypedStatus` with the codes of [`EncoderStatusTraits`].
pub type EncoderStatus = TypedStatus<EncoderStatusTraits>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_and_ok_code() {
        assert_eq!(EncoderStatusTraits::group(), "EncoderStatus");
        assert_eq!(
            EncoderStatusTraits::ok_enum_value(),
            Some(EncoderStatusCodes::Ok)
        );
    }

    #[test]
    fn readable_names() {
        assert_eq!(
            EncoderStatusTraits::readable_code_name(EncoderStatusCodes::EncoderFailedEncode),
            Some("Encoding failed.")
        );
        assert_eq!(
            EncoderStatusTraits::readable_code_name(
                EncoderStatusCodes::D3D12CopyQueueExecuteFailed
            ),
            Some("D3D12: Failed to execute copy queue.")
        );
        assert_eq!(
            EncoderStatusTraits::readable_code_name(EncoderStatusCodes::Ok),
            None
        );
    }

    #[test]
    fn numeric_values_round_trip() {
        for (index, code) in ALL_ENCODER_STATUS_CODES.iter().enumerate() {
            assert_eq!(usize::from(code.to_status_code()), index);
            assert_eq!(
                EncoderStatusCodes::from_status_code(index as u16),
                Some(*code)
            );
        }
        assert_eq!(EncoderStatusCodes::from_status_code(44), None);
        assert_eq!(ENCODER_STATUS_MAX_VALUE.to_status_code(), 43);
    }
}
