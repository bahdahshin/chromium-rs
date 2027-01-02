// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video_capture_types.{h,cc}`.

use std::fmt;

use chromium_base::token::UnguessableToken;
use media_base_s1::limits::{MAX_CANVAS, MAX_DIMENSION, MAX_FRAMES_PER_SECOND};
use media_base_s4::video_types::{
    video_pixel_format_to_string, VideoPixelFormat, VIDEO_PIXEL_FORMAT_MAX,
};
use ui_gfx_s1::geometry::size::Size;

/// `VideoCaptureSessionId`: the same as `base::UnguessableToken`.
pub type VideoCaptureSessionId = UnguessableToken;

/// `ResolutionChangePolicy`: policies for capture devices whose source content
/// varies in size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolutionChangePolicy {
    /// `FIXED_RESOLUTION`: the capture device outputs a fixed resolution. The
    /// resolution of the first frame is the resolution of all frames.
    #[default]
    FixedResolution = 0,
    /// `FIXED_ASPECT_RATIO`: frames may vary in size, but the aspect ratio
    /// matches the maximum dimensions as closely as possible.
    FixedAspectRatio = 1,
    /// `ANY_WITHIN_LIMIT`: frames may vary in size up to the maximum dimensions.
    AnyWithinLimit = 2,
}

impl ResolutionChangePolicy {
    /// `LAST`: equal to the largest entry of the enum.
    pub const LAST: Self = Self::AnyWithinLimit;
}

/// `PowerLineFrequency`: the values of the googPowerLineFrequency constraint.
/// The numeric values give the frequency in hertz.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PowerLineFrequency {
    /// `kDefault`.
    #[default]
    Default = 0,
    /// `k50Hz`.
    Hz50 = 50,
    /// `k60Hz`.
    Hz60 = 60,
}

/// `VideoCaptureBufferType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoCaptureBufferType {
    /// `kSharedMemory`.
    #[default]
    SharedMemory,
    /// `kGpuMemoryBuffer`.
    GpuMemoryBuffer,
    /// `kSharedImage`.
    SharedImage,
}

/// `VideoCaptureError`. Values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VideoCaptureError {
    None = 0,
    VideoCaptureControllerInvalidOrUnsupportedVideoCaptureParametersRequested = 1,
    VideoCaptureControllerIsAlreadyInErrorState = 2,
    VideoCaptureManagerDeviceConnectionLost = 3,
    FrameSinkVideoCaptureDeviceAlreadyEndedOnFatalError = 4,
    FrameSinkVideoCaptureDeviceEncounteredFatalError = 5,
    V4L2FailedToOpenV4L2DeviceDriverFile = 6,
    V4L2ThisIsNotAV4L2VideoCaptureDevice = 7,
    V4L2FailedToFindASupportedCameraFormat = 8,
    V4L2FailedToSetVideoCaptureFormat = 9,
    V4L2UnsupportedPixelFormat = 10,
    V4L2FailedToSetCameraFramerate = 11,
    V4L2ErrorRequestingMmapBuffers = 12,
    V4L2AllocateBufferFailed = 13,
    V4L2VidiocStreamonFailed = 14,
    V4L2VidiocStreamoffFailed = 15,
    V4L2FailedToVidiocReqbufsWithCount0 = 16,
    V4L2PollFailed = 17,
    V4L2MultipleContinuousTimeoutsWhileReadPolling = 18,
    V4L2FailedToDequeueCaptureBuffer = 19,
    V4L2FailedToEnqueueCaptureBuffer = 20,
    SingleClientVideoCaptureHostLostConnectionToDevice = 21,
    SingleClientVideoCaptureDeviceLaunchAborted = 22,
    DesktopCaptureDeviceWebrtcDesktopCapturerHasFailed = 23,
    FileVideoCaptureDeviceCouldNotOpenVideoFile = 24,
    DeviceCaptureLinuxFailedToCreateVideoCaptureDelegate = 25,
    ErrorFakeDeviceIntentionallyEmittingErrorEvent = 26,
    DeviceClientTooManyFramesDroppedY16 = 28,
    DeviceMediaToMojoAdapterEncounteredUnsupportedBufferType = 29,
    VideoCaptureManagerProcessDeviceStartQueueDeviceInfoNotFound = 30,
    InProcessDeviceLauncherFailedToCreateDeviceInstance = 31,
    ServiceDeviceLauncherLostConnectionToDeviceFactoryDuringDeviceStart = 32,
    ServiceDeviceLauncherServiceRespondedWithDeviceNotFound = 33,
    ServiceDeviceLauncherConnectionLostWhileWaitingForCallback = 34,
    IntentionalErrorRaisedByUnitTest = 35,
    CrosHalV3FailedToStartDeviceThread = 36,
    CrosHalV3DeviceDelegateMojoConnectionError = 37,
    CrosHalV3DeviceDelegateFailedToGetCameraInfo = 38,
    CrosHalV3DeviceDelegateMissingSensorOrientationInfo = 39,
    CrosHalV3DeviceDelegateFailedToOpenCameraDevice = 40,
    CrosHalV3DeviceDelegateFailedToInitializeCameraDevice = 41,
    CrosHalV3DeviceDelegateFailedToConfigureStreams = 42,
    CrosHalV3DeviceDelegateWrongNumberOfStreamsConfigured = 43,
    CrosHalV3DeviceDelegateFailedToGetDefaultRequestSettings = 44,
    CrosHalV3BufferManagerHalRequestedTooManyBuffers = 45,
    CrosHalV3BufferManagerFailedToCreateMappableSI = 46,
    CrosHalV3BufferManagerFailedToMapGpuMemoryBuffer = 47,
    CrosHalV3BufferManagerUnsupportedVideoPixelFormat = 48,
    CrosHalV3BufferManagerFailedToDupFd = 49,
    CrosHalV3BufferManagerFailedToRegisterBuffer = 51,
    CrosHalV3BufferManagerProcessCaptureRequestFailed = 52,
    CrosHalV3BufferManagerInvalidPendingResultId = 53,
    CrosHalV3BufferManagerReceivedDuplicatedPartialMetadata = 54,
    CrosHalV3BufferManagerIncorrectNumberOfOutputBuffersReceived = 55,
    CrosHalV3BufferManagerInvalidTypeOfOutputBuffersReceived = 56,
    CrosHalV3BufferManagerReceivedMultipleResultBuffersForFrame = 57,
    CrosHalV3BufferManagerUnknownStreamInCamera3NotifyMsg = 58,
    CrosHalV3BufferManagerReceivedInvalidShutterTime = 59,
    CrosHalV3BufferManagerFatalDeviceError = 60,
    CrosHalV3BufferManagerReceivedFrameIsOutOfOrder = 61,
    CrosHalV3BufferManagerSyncWaitOnReleaseFenceTimedOut = 63,
    CrosHalV3BufferManagerInvalidJpegBlob = 64,
    AndroidFailedToAllocate = 65,
    AndroidFailedToStartCapture = 66,
    AndroidFailedToStopCapture = 67,
    AndroidApi1CameraErrorCallbackReceived = 68,
    AndroidApi2CameraDeviceErrorReceived = 69,
    AndroidApi2CaptureSessionConfigureFailed = 70,
    AndroidApi2ImageReaderUnexpectedImageFormat = 71,
    AndroidApi2ImageReaderSizeDidNotMatchImageSize = 72,
    AndroidApi2ErrorRestartingPreview = 73,
    AndroidScreenCaptureUnsupportedFormat = 74,
    AndroidScreenCaptureFailedToStartCaptureMachine = 75,
    AndroidScreenCaptureTheUserDeniedScreenCapture = 76,
    AndroidScreenCaptureFailedToStartScreenCapture = 77,
    WinDirectShowCantGetCaptureFormatSettings = 78,
    WinDirectShowFailedToGetNumberOfCapabilities = 79,
    WinDirectShowFailedToGetCaptureDeviceCapabilities = 80,
    WinDirectShowFailedToSetCaptureDeviceOutputFormat = 81,
    WinDirectShowFailedToConnectTheCaptureGraph = 82,
    WinDirectShowFailedToPauseTheCaptureDevice = 83,
    WinDirectShowFailedToStartTheCaptureDevice = 84,
    WinDirectShowFailedToStopTheCaptureGraph = 85,
    WinMediaFoundationEngineIsNull = 86,
    WinMediaFoundationEngineGetSourceFailed = 87,
    WinMediaFoundationFillPhotoCapabilitiesFailed = 88,
    WinMediaFoundationFillVideoCapabilitiesFailed = 89,
    WinMediaFoundationNoVideoCapabilityFound = 90,
    WinMediaFoundationGetAvailableDeviceMediaTypeFailed = 91,
    WinMediaFoundationSetCurrentDeviceMediaTypeFailed = 92,
    WinMediaFoundationEngineGetSinkFailed = 93,
    WinMediaFoundationSinkQueryCapturePreviewInterfaceFailed = 94,
    WinMediaFoundationSinkRemoveAllStreamsFailed = 95,
    WinMediaFoundationCreateSinkVideoMediaTypeFailed = 96,
    WinMediaFoundationConvertToVideoSinkMediaTypeFailed = 97,
    WinMediaFoundationSinkAddStreamFailed = 98,
    WinMediaFoundationSinkSetSampleCallbackFailed = 99,
    WinMediaFoundationEngineStartPreviewFailed = 100,
    WinMediaFoundationGetMediaEventStatusFailed = 101,
    MacSetCaptureDeviceFailed = 102,
    MacCouldNotStartCaptureDevice = 103,
    MacReceivedFrameWithUnexpectedResolution = 104,
    MacUpdateCaptureResolutionFailed = 105,
    MacDeckLinkDeviceIdNotFoundInTheSystem = 106,
    MacDeckLinkErrorQueryingInputInterface = 107,
    MacDeckLinkErrorCreatingDisplayModeIterator = 108,
    MacDeckLinkCouldNotFindADisplayMode = 109,
    MacDeckLinkCouldNotSelectTheVideoFormatWeLike = 110,
    MacDeckLinkCouldNotStartCapturing = 111,
    MacDeckLinkUnsupportedPixelFormat = 112,
    MacAvFoundationReceivedAVCaptureSessionRuntimeErrorNotification = 113,
    AndroidApi2ErrorConfiguringCamera = 114,
    CrosHalV3DeviceDelegateFailedToFlush = 115,
    FuchsiaCameraDeviceDisconnected = 116,
    FuchsiaCameraStreamDisconnected = 117,
    FuchsiaSysmemDidNotSetImageFormat = 118,
    FuchsiaSysmemInvalidBufferIndex = 119,
    FuchsiaSysmemInvalidBufferSize = 120,
    FuchsiaUnsupportedPixelFormat = 121,
    FuchsiaFailedToMapSysmemBuffer = 122,
    CrosHalV3DeviceContextDuplicatedClient = 123,
    DesktopCaptureDeviceMacFailedStreamCreate = 124,
    DesktopCaptureDeviceMacFailedStreamStart = 125,
    CrosHalV3BufferManagerFailedToReserveBuffers = 126,
    WinMediaFoundationSystemPermissionDenied = 127,
    VideoCaptureImplTimedOutOnStart = 128,
    LacrosVideoCaptureDeviceProxyAlreadyEndedOnFatalError = 129,
    LacrosVideoCaptureDeviceProxyEncounteredFatalError = 130,
    ScreenCaptureKitFailedGetShareableContent = 131,
    ScreenCaptureKitFailedAddStreamOutput = 132,
    ScreenCaptureKitFailedStartCapture = 133,
    ScreenCaptureKitFailedStopCapture = 134,
    ScreenCaptureKitStreamError = 135,
    ScreenCaptureKitFailedToFindSCDisplay = 136,
    VideoCaptureControllerUnsupportedPixelFormat = 137,
    VideoCaptureControllerInvalid = 138,
    VideoCaptureDeviceFactoryChromeOSCreateDeviceFailed = 139,
    VideoCaptureDeviceAlreadyReleased = 140,
    VideoCaptureSystemDeviceIdNotFound = 141,
    VideoCaptureDeviceFactoryWinUnknownError = 142,
    WinMediaFoundationDeviceInitializationFailed = 143,
    WinMediaFoundationSourceCreationFailed = 144,
    WinDirectShowDeviceFilterCreationFailed = 145,
    WinDirectShowDeviceInitializationFailed = 146,
    VideoCaptureDeviceFactorySecondCreateDenied = 147,
    ScreenCaptureKitResetStreamError = 148,
    WinMediaFoundationCameraBusy = 149,
    WebRtcStartCaptureFailed = 150,
    DesktopCaptureDeviceGpuAdapterChanged = 151,
    VideoCaptureHostDuplicateDeviceId = 152,
    WebRtcCaptureStopped = 153,
}

impl VideoCaptureError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::WebRtcCaptureStopped;
}

/// `VideoCaptureFrameDropReason`. Values are used for UMA logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VideoCaptureFrameDropReason {
    None = 0,
    DeviceClientFrameHasInvalidFormat = 1,
    DeviceClientLibyuvConvertToI420Failed = 3,
    V4L2BufferErrorFlagWasSet = 4,
    V4L2InvalidNumberOfBytesInBuffer = 5,
    AndroidThrottling = 6,
    AndroidGetByteArrayElementsFailed = 7,
    AndroidApi1UnexpectedDataLength = 8,
    AndroidApi2AcquiredImageIsNull = 9,
    WinDirectShowUnexpectedSampleLength = 10,
    WinDirectShowFailedToGetMemoryPointerFromMediaSample = 11,
    WinMediaFoundationReceivedSampleIsNull = 12,
    WinMediaFoundationLockingBufferDelieveredNullptr = 13,
    WinMediaFoundationGetBufferByIndexReturnedNull = 14,
    BufferPoolMaxBufferCountExceeded = 15,
    BufferPoolBufferAllocationFailed = 16,
    VideoCaptureImplNotInStartedState = 17,
    VideoCaptureImplFailedToWrapDataAsMediaVideoFrame = 18,
    VideoTrackAdapterHasNoResolutionAdapters = 19,
    ResolutionAdapterFrameIsNotValid = 20,
    ResolutionAdapterWrappingFrameForCroppingFailed = 21,
    ResolutionAdapterFrameRateIsHigherThanRequested = 23,
    ResolutionAdapterHasNoCallbacks = 24,
    VideoTrackFrameDelivererNotEnabledReplacingWithBlackFrame = 25,
    RendererSinkFrameDelivererIsNotStarted = 26,
    CropVersionNotCurrentDeprecated = 27,
    GpuMemoryBufferMapFailed = 28,
    SubCaptureTargetVersionNotCurrentDeprecated = 29,
    PostProcessingFailed = 30,
    ResolutionAdapterFrameIsNotMappable = 31,
    ResolutionAdapterCannotCreateConvertFrame = 32,
    ResolutionAdapterConvertAndScaleFailed = 33,
    OldCaptureVersion = 34,
}

impl VideoCaptureFrameDropReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OldCaptureVersion;
}

/// `kFrameRatePrecision`: some drivers use a rational time per frame instead
/// of a float frame rate. This constant k converts between both: A fps ->
/// [k/k*A] seconds/frame.
pub const FRAME_RATE_PRECISION: i32 = 10000;

/// `VideoCaptureFormat`: the format of every frame captured and returned to a
/// client, or a format that a device supports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoCaptureFormat {
    /// The frame size.
    pub frame_size: Size,
    /// The frame rate in frames per second.
    pub frame_rate: f32,
    /// The pixel format.
    pub pixel_format: VideoPixelFormat,
}

impl Default for VideoCaptureFormat {
    /// `VideoCaptureFormat()`: frame rate 0 and pixel format unknown.
    fn default() -> Self {
        Self {
            frame_size: Size::default(),
            frame_rate: 0.0,
            pixel_format: VideoPixelFormat::Unknown,
        }
    }
}

/// `VideoCaptureFormats`.
pub type VideoCaptureFormats = Vec<VideoCaptureFormat>;

/// The pixel formats that capture supports, ordered by precedence of use.
const SUPPORTED_CAPTURE_PIXEL_FORMATS: [VideoPixelFormat; 9] = [
    VideoPixelFormat::I420,
    VideoPixelFormat::Yv12,
    VideoPixelFormat::Nv12,
    VideoPixelFormat::Nv21,
    VideoPixelFormat::Uyvy,
    VideoPixelFormat::Yuy2,
    VideoPixelFormat::Rgb24,
    VideoPixelFormat::Argb,
    VideoPixelFormat::Mjpeg,
];

/// `CaptureSourceRequestType`: the type of request that created a capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaptureSourceRequestType {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kGetUserMedia`.
    GetUserMedia = 1,
    /// `kGetDisplayMedia`.
    GetDisplayMedia = 2,
}

impl VideoCaptureFormat {
    /// `VideoCaptureFormat(frame_size, frame_rate, pixel_format)`.
    pub fn new(frame_size: Size, frame_rate: f32, pixel_format: VideoPixelFormat) -> Self {
        Self {
            frame_size,
            frame_rate,
            pixel_format,
        }
    }

    /// `VideoCaptureFormat::ToString`. The text is parsed by the page
    /// `manager.js:parseVideoCaptureFormat_`, so keep its form.
    pub fn to_string(format: &Self) -> String {
        format!(
            "({})@{:.3}fps, pixel format: {}",
            format.frame_size,
            format.frame_rate,
            video_pixel_format_to_string(format.pixel_format)
        )
    }

    /// `VideoCaptureFormat::ComparePixelFormatPreference`: true if `lhs` is
    /// the preferred pixel format in comparison with `rhs`. A format that is
    /// not supported sorts after all supported formats.
    pub fn compare_pixel_format_preference(lhs: VideoPixelFormat, rhs: VideoPixelFormat) -> bool {
        let position = |format: VideoPixelFormat| {
            SUPPORTED_CAPTURE_PIXEL_FORMATS
                .iter()
                .position(|&supported| supported == format)
                .unwrap_or(SUPPORTED_CAPTURE_PIXEL_FORMATS.len())
        };
        position(lhs) < position(rhs)
    }

    /// `VideoCaptureFormat::IsValid`: all values are in the expected range.
    pub fn is_valid(&self) -> bool {
        self.frame_size.width() <= MAX_DIMENSION
            && self.frame_size.height() <= MAX_DIMENSION
            && self
                .frame_size
                .get_area()
                .is_some_and(|area| (0..=MAX_CANVAS).contains(&area))
            && self.frame_rate >= 0.0
            && self.frame_rate <= MAX_FRAMES_PER_SECOND as f32
            && (self.pixel_format as i32) >= (VideoPixelFormat::Unknown as i32)
            && (self.pixel_format as i32) <= VIDEO_PIXEL_FORMAT_MAX.as_i32()
    }
}

/// `VideoCaptureParams`: the format in which the client wants captured frames.
#[derive(Clone, Copy, Debug)]
pub struct VideoCaptureParams {
    /// The requested resolution and format.
    pub requested_format: VideoCaptureFormat,
    /// The buffer type.
    pub buffer_type: VideoCaptureBufferType,
    /// Policy for resolution change.
    pub resolution_change_policy: ResolutionChangePolicy,
    /// User-specified power line frequency.
    pub power_line_frequency: PowerLineFrequency,
    /// Whether face detection should be enabled.
    pub enable_face_detection: bool,
    /// Whether HiDPI mode should be enabled for tab capture sessions.
    pub is_high_dpi_enabled: bool,
    /// Starts at 0 when the capture starts, and is incremented whenever the
    /// target of the capture is dynamically changed.
    pub capture_version_source: u32,
    /// The request type of the capture source.
    pub request_type: CaptureSourceRequestType,
    /// Whether this video capture is secure.
    pub is_secure: bool,
}

impl Default for VideoCaptureParams {
    /// `VideoCaptureParams()`.
    fn default() -> Self {
        Self {
            requested_format: VideoCaptureFormat::default(),
            buffer_type: VideoCaptureBufferType::SharedMemory,
            resolution_change_policy: ResolutionChangePolicy::FixedResolution,
            power_line_frequency: PowerLineFrequency::Default,
            enable_face_detection: false,
            is_high_dpi_enabled: true,
            capture_version_source: 0,
            request_type: CaptureSourceRequestType::Unknown,
            is_secure: false,
        }
    }
}

/// `VideoCaptureParams::operator==`. Only the requested format, the policy,
/// the frequency, the HiDPI flag and the capture version take part.
impl PartialEq for VideoCaptureParams {
    fn eq(&self, other: &Self) -> bool {
        self.requested_format == other.requested_format
            && self.resolution_change_policy == other.resolution_change_policy
            && self.power_line_frequency == other.power_line_frequency
            && self.is_high_dpi_enabled == other.is_high_dpi_enabled
            && self.capture_version_source == other.capture_version_source
    }
}

/// `VideoCaptureParams::SuggestedConstraints`: the result of
/// [`VideoCaptureParams::suggest_constraints`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SuggestedConstraints {
    /// The minimum frame size.
    pub min_frame_size: Size,
    /// The maximum frame size.
    pub max_frame_size: Size,
    /// Whether a fixed aspect ratio is required.
    pub fixed_aspect_ratio: bool,
}

/// `SuggestedConstraints::ToString`. `operator<<` writes the same text.
impl fmt::Display for SuggestedConstraints {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "min = {}, max = {}, fixed_aspect_ratio = {}",
            self.min_frame_size, self.max_frame_size, self.fixed_aspect_ratio
        )
    }
}

impl VideoCaptureParams {
    /// `VideoCaptureParams::IsValid`: the requested format is valid and all
    /// other values are in their expected ranges.
    pub fn is_valid(&self) -> bool {
        self.requested_format.is_valid()
            && (self.resolution_change_policy as i32)
                >= (ResolutionChangePolicy::FixedResolution as i32)
            && (self.resolution_change_policy as i32) <= (ResolutionChangePolicy::LAST as i32)
            && (self.power_line_frequency as i32) >= (PowerLineFrequency::Default as i32)
            && (self.power_line_frequency as i32) <= (PowerLineFrequency::Hz60 as i32)
    }

    /// `VideoCaptureParams::SuggestConstraints`: the minimum and maximum frame
    /// size, and whether a fixed aspect ratio is required, for the requested
    /// format and resolution change policy.
    pub fn suggest_constraints(&self) -> SuggestedConstraints {
        // The requested frame size is always the maximum frame size. Ensure
        // that it rounds to even numbers (to match I420 chroma sample sizes).
        let mut max_frame_size = self.requested_format.frame_size;
        if max_frame_size.width() % 2 != 0 {
            max_frame_size.set_width(max_frame_size.width() - 1);
        }
        if max_frame_size.height() % 2 != 0 {
            max_frame_size.set_height(max_frame_size.height() - 1);
        }

        // Compute the minimum frame size as a function of the maximum frame
        // size and policy.
        let mut min_frame_size = Size::default();
        match self.resolution_change_policy {
            ResolutionChangePolicy::FixedResolution => {
                min_frame_size = max_frame_size;
            }
            ResolutionChangePolicy::FixedAspectRatio => {
                const MIN_LINES: i32 = 180;
                if max_frame_size.height() <= MIN_LINES {
                    min_frame_size = max_frame_size;
                } else {
                    let ideal_width = f64::from(MIN_LINES) * f64::from(max_frame_size.width())
                        / f64::from(max_frame_size.height());
                    // Round `ideal_width` to the nearest even whole number.
                    let even_width = ((ideal_width / 2.0 + 0.5) as i32) * 2;
                    min_frame_size = Size::new(even_width, MIN_LINES);
                    if min_frame_size.width() <= 0
                        || min_frame_size.width() > max_frame_size.width()
                    {
                        min_frame_size = max_frame_size;
                    }
                }
            }
            ResolutionChangePolicy::AnyWithinLimit => {
                if !max_frame_size.is_empty() {
                    min_frame_size = Size::new(2, 2);
                }
            }
        }

        debug_assert!(min_frame_size.width() % 2 == 0);
        debug_assert!(min_frame_size.height() % 2 == 0);
        SuggestedConstraints {
            min_frame_size,
            max_frame_size,
            fixed_aspect_ratio: self.resolution_change_policy
                == ResolutionChangePolicy::FixedAspectRatio,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expect_equal_constraints(a: &SuggestedConstraints, b: &SuggestedConstraints) {
        assert_eq!(a.min_frame_size, b.min_frame_size);
        assert_eq!(a.max_frame_size, b.max_frame_size);
        assert_eq!(a.fixed_aspect_ratio, b.fixed_aspect_ratio);
    }

    #[test]
    fn suggests_constraints() {
        let mut params = VideoCaptureParams::default();

        // For empty/invalid VideoCaptureParams, results will be empty sizes.
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::default(),
                max_frame_size: Size::default(),
                fixed_aspect_ratio: false,
            },
            &params.suggest_constraints(),
        );

        // Set an impractically small frame size, and confirm the same
        // suggestion as if the params were empty.
        params.requested_format.frame_size = Size::new(1, 1);
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::default(),
                max_frame_size: Size::default(),
                fixed_aspect_ratio: false,
            },
            &params.suggest_constraints(),
        );

        // Test: Fixed 1080p resolution.
        params.requested_format.frame_size = Size::new(1920, 1080);
        params.resolution_change_policy = ResolutionChangePolicy::FixedResolution;
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::new(1920, 1080),
                max_frame_size: Size::new(1920, 1080),
                fixed_aspect_ratio: false,
            },
            &params.suggest_constraints(),
        );

        // Test: Max 1080p resolution, fixed aspect ratio.
        params.requested_format.frame_size = Size::new(1920, 1080);
        params.resolution_change_policy = ResolutionChangePolicy::FixedAspectRatio;
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::new(320, 180),
                max_frame_size: Size::new(1920, 1080),
                fixed_aspect_ratio: true,
            },
            &params.suggest_constraints(),
        );

        // Test: Max 1080p resolution, any aspect ratio.
        params.requested_format.frame_size = Size::new(1920, 1080);
        params.resolution_change_policy = ResolutionChangePolicy::AnyWithinLimit;
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::new(2, 2),
                max_frame_size: Size::new(1920, 1080),
                fixed_aspect_ratio: false,
            },
            &params.suggest_constraints(),
        );

        // Test: Odd-valued resolution, fixed aspect ratio.
        params.requested_format.frame_size = Size::new(999, 777);
        params.resolution_change_policy = ResolutionChangePolicy::FixedAspectRatio;
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::new(232, 180),
                max_frame_size: Size::new(998, 776),
                fixed_aspect_ratio: true,
            },
            &params.suggest_constraints(),
        );

        // Test: Max resolution less the hard-coded 180-line minimum, fixed
        // aspect.
        params.requested_format.frame_size = Size::new(160, 90);
        params.resolution_change_policy = ResolutionChangePolicy::FixedAspectRatio;
        expect_equal_constraints(
            &SuggestedConstraints {
                min_frame_size: Size::new(160, 90),
                max_frame_size: Size::new(160, 90),
                fixed_aspect_ratio: true,
            },
            &params.suggest_constraints(),
        );
    }

    #[test]
    fn video_capture_params() {
        let params = VideoCaptureParams::default();
        assert!(!params.is_secure);
    }
}
