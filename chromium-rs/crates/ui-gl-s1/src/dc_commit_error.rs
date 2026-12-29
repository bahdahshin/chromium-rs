// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/dc_commit_error.h`: the source and the HRESULT of a DirectComposition
//! commit error.

/// `HRESULT` of the Windows API. It is `LONG`, which is 32 bits.
pub type HResult = i32;

/// A commit error. `Reason` says where the error came from, and `hr` is the
/// Windows error code, when a Windows API caused it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommitError {
    pub reason: CommitErrorReason,
    /// Set when the error was caused by a Windows API. Not set when the error
    /// was not caused by a Windows API, or the failing HRESULT was not copied
    /// out for the reason.
    pub hr: Option<HResult>,
}

/// The source of a commit error. Each value should correspond with exactly one
/// place in code to make identifying the cause of errors easier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CommitErrorReason {
    #[default]
    Unknown,
    IDCompositionDeviceCommit,
    SolidColorSurfacePoolCreateSurface,
    SolidColorSurfaceBeginDraw,
    SolidColorSurfaceEndDraw,
    SolidColorSurfaceCreateRenderTargetView,
    SolidColorTexturePoolCreateD3D12Resource,
    SolidColorTexturePoolCreateSharedTextureMemory,
    SolidColorTexturePoolCreateDawnSharedTexture,
    SolidColorTexturePoolBeginAccess,
    IDCompositionDevice6PresentCompositionTextures,
    InitializeVideoProcessorD3D11DeviceAsVideoDevice,
    InitializeVideoProcessorCreateVideoProcessorEnumerator,
    InitializeVideoProcessorCreateVideoProcessor,
    PresentToSwapChainCreateSurfaceFromHandle,
    PresentToSwapChainCreateVideoProcessorInputView,
    PresentToSwapChainCreateVideoProcessorOutputView,
    PresentToSwapChainVideoProcessorBlt,
    PresentToSwapChainCreateSwapChainForCompositionSurfaceHandle,
    PresentToSwapChainFirstPresent,
    PresentToSwapChainPresentBuffer,
    PresentToSwapChainPresent,
    PresentToSwapChainSdrRevertMissingVideoProcessor,
    PresentToSwapChainSdrRevertCreateVideoProcessorOutputView,
    UploadVideoImageInvalidPixmapData,
    UploadVideoImageInvalidPixmapSize,
    UploadVideoImageInvalidPixmapStride,
    UploadVideoImageCreateStagingTexture,
    UploadVideoImageMapStagingTexture,
    UploadVideoImageCreateCopyTexture,
}

impl CommitErrorReason {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: CommitErrorReason = CommitErrorReason::UploadVideoImageCreateCopyTexture;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_error_is_unknown_without_hresult() {
        let error = CommitError::default();
        assert_eq!(error.reason, CommitErrorReason::Unknown);
        assert_eq!(error.hr, None);
        assert_eq!(
            CommitErrorReason::MAX_VALUE,
            CommitErrorReason::UploadVideoImageCreateCopyTexture
        );
    }
}
