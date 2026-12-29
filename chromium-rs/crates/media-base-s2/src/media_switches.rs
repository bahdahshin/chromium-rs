// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_switches.cc` and `media_switches.h`.
//!
//! The C++ reads the global `base::FeatureList` and `CommandLine`. Here they
//! are passed in: `features` and `command_line` arguments.
//!
//! The `BUILD_*` constants below stand for the `BUILDFLAG`s of the C++. They
//! hold the values of a Linux desktop build on x86-64 with PulseAudio, not
//! ChromeOS. See the crate documentation.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::string_to_int;
use chromium_base::time::TimeDelta;
use media_base_s1::audio_parameters::AudioParameters;
use ui_gl_s1::angle_implementation::ANGLEImplementation;

use crate::switches;

/// `BUILDFLAG(IS_CHROMEOS)`. Only the Linux desktop value is used.
pub const BUILD_IS_CHROMEOS: bool = false;
/// `BUILDFLAG(IS_LINUX)`.
pub const BUILD_IS_LINUX: bool = true;
/// `BUILDFLAG(ENABLE_LIBRARY_CDMS)`.
pub const BUILD_ENABLE_LIBRARY_CDMS: bool = true;
/// `BUILDFLAG(ENABLE_PASSTHROUGH_AUDIO_CODECS)`.
pub const BUILD_ENABLE_PASSTHROUGH_AUDIO_CODECS: bool = true;
/// `BUILDFLAG(ENABLE_IAMF_TOOLS)`.
pub const BUILD_ENABLE_IAMF_TOOLS: bool = true;
/// `BUILDFLAG(ENABLE_PLATFORM_IAMF_AUDIO)`.
pub const BUILD_ENABLE_PLATFORM_IAMF_AUDIO: bool = false;
/// `BUILDFLAG(CHROME_WIDE_ECHO_CANCELLATION)`.
pub const BUILD_CHROME_WIDE_ECHO_CANCELLATION: bool = false;
/// `BUILDFLAG(SYSTEM_LOOPBACK_AS_AEC_REFERENCE)`.
pub const BUILD_SYSTEM_LOOPBACK_AS_AEC_REFERENCE: bool = false;
/// `BUILDFLAG(USE_CRAS)`.
pub const BUILD_USE_CRAS: bool = false;
/// `defined(USE_PULSEAUDIO)`.
pub const BUILD_USE_PULSEAUDIO: bool = true;
/// `BUILDFLAG(USE_VAAPI)`.
pub const BUILD_USE_VAAPI: bool = true;
/// `BUILDFLAG(USE_LINUX_VIDEO_ACCELERATION)`.
pub const BUILD_USE_LINUX_VIDEO_ACCELERATION: bool = true;
/// `defined(ARCH_CPU_X86_FAMILY)`.
pub const BUILD_ARCH_CPU_X86_FAMILY: bool = true;
/// `defined(ARCH_CPU_ARM_FAMILY)`.
pub const BUILD_ARCH_CPU_ARM_FAMILY: bool = false;
/// `BUILDFLAG(USE_CHROMEOS_PROTECTED_MEDIA)`.
pub const BUILD_USE_CHROMEOS_PROTECTED_MEDIA: bool = false;
/// `BUILDFLAG(USE_MPRIS)`.
pub const BUILD_USE_MPRIS: bool = true;

// The features. Each has the name and default of its BASE_FEATURE. The name
// is the C++ identifier without its leading `k`, unless the C++ gives a name.
// Features that exist only for Windows, Apple, Android and Fuchsia are not
// ported.
pub static AUDIO_FOCUS_DUCK_FLASH: Feature = Feature {
    name: "AudioFocusDuckFlash",
    enabled_by_default: false,
};

pub static AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE: Feature = Feature {
    name: "AudioRendererMixerImmediatePause",
    enabled_by_default: false,
};

pub static AUTO_PICTURE_IN_PICTURE_ON_WINDOW_OCCLUDED: Feature = Feature {
    name: "AutoPictureInPictureOnWindowOccluded",
    enabled_by_default: true,
};

pub static AUTO_PICTURE_IN_PICTURE_SURVEYS: Feature = Feature {
    name: "AutoPictureInPictureSurveys",
    enabled_by_default: false,
};

pub static AUTOPLAY_DISABLE_SETTINGS: Feature = Feature {
    name: "AutoplayDisableSettings",
    enabled_by_default: false,
};

pub static BROWSER_INITIATED_AUTOMATIC_PICTURE_IN_PICTURE_DRY_RUN: Feature = Feature {
    name: "BrowserInitiatedAutomaticPictureInPictureDryRun",
    enabled_by_default: false,
};

pub static CAST_STREAMING_AV1: Feature = Feature {
    name: "CastStreamingAv1",
    enabled_by_default: false,
};

pub static CAST_STREAMING_HARDWARE_HEVC: Feature = Feature {
    name: "CastStreamingHardwareHevc",
    enabled_by_default: false,
};

pub static CAST_STREAMING_MAX_VIDEO_BITRATE: Feature = Feature {
    name: "CastStreamingMaxVideoBitrate",
    enabled_by_default: true,
};

pub static CAST_STREAMING_PERFORMANCE_OVERLAY: Feature = Feature {
    name: "CastStreamingPerformanceOverlay",
    enabled_by_default: false,
};

pub static CAST_VIDEO_ENCODER_FRAME_DROP: Feature = Feature {
    name: "CastVideoEncoderFrameDrop",
    enabled_by_default: false,
};

pub static CDM_PROCESS_PRIORITY_ELEVATION: Feature = Feature {
    name: "CdmProcessPriorityElevation",
    enabled_by_default: true,
};

pub static CDM_THREAD_PRIORITY_ELEVATION: Feature = Feature {
    name: "CdmThreadPriorityElevation",
    enabled_by_default: true,
};

pub static CDM_VP8_SUPPORT: Feature = Feature {
    name: "CdmVp8Support",
    enabled_by_default: false,
};

pub static COARSE_WALL_CLOCK_TIME_SOURCE: Feature = Feature {
    name: "CoarseWallClockTimeSource",
    enabled_by_default: true,
};

pub static CONTEXT_MENU_SEARCH_FOR_VIDEO_FRAME: Feature = Feature {
    name: "ContextMenuSearchForVideoFrame",
    enabled_by_default: true,
};

pub static D3_D11_VIDEO_DECODER_USE_SHARED_HANDLE: Feature = Feature {
    name: "D3D11VideoDecoderUseSharedHandle",
    enabled_by_default: true,
};

pub static DEDICATED_MEDIA_SERVICE_THREAD: Feature = Feature {
    name: "DedicatedMediaServiceThread",
    enabled_by_default: true,
};

pub static DEFER_AUDIO_FOCUS_UNTIL_AUDIBLE: Feature = Feature {
    name: "DeferAudioFocusUntilAudible",
    enabled_by_default: false,
};

pub static DISALLOW_MIXED_OPAQUE_MEDIA_RESPONSES: Feature = Feature {
    name: "DisallowMixedOpaqueMediaResponses",
    enabled_by_default: true,
};

pub static DOCUMENT_PICTURE_IN_PICTURE_ANIMATE_RESIZE: Feature = Feature {
    name: "DocumentPictureInPictureAnimateResize",
    enabled_by_default: false,
};

pub static DOCUMENT_PICTURE_IN_PICTURE_CAPTURE: Feature = Feature {
    name: "DocumentPictureInPictureCapture",
    enabled_by_default: true,
};

pub static DOCUMENT_PICTURE_IN_PICTURE_NAVIGATION: Feature = Feature {
    name: "DocumentPictureInPictureNavigation",
    enabled_by_default: false,
};

pub static DOCUMENT_PICTURE_IN_PICTURE_REPARENTING: Feature = Feature {
    name: "DocumentPictureInPictureReparenting",
    enabled_by_default: false,
};

pub static ENABLE_RTCP_REPORTING: Feature = Feature {
    name: "EnableRtcpReporting",
    enabled_by_default: true,
};

pub static ENABLE_TAB_MUTING: Feature = Feature {
    name: "EnableTabMuting",
    enabled_by_default: false,
};

pub static ENCRYPTED_MEDIA_OCCLUSION_TRACKING: Feature = Feature {
    name: "EncryptedMediaOcclusionTracking",
    enabled_by_default: false,
};

pub static ENCRYPTED_MEDIA_WEB_AUDIO_RESTRICTION: Feature = Feature {
    name: "EncryptedMediaWebAudioRestriction",
    enabled_by_default: false,
};

pub static EXTENDED_AUDIO_BITSTREAM_VALIDATION: Feature = Feature {
    name: "ExtendedAudioBitstreamValidation",
    enabled_by_default: true,
};

pub static EXTENDED_VIDEO_BITSTREAM_VALIDATION: Feature = Feature {
    name: "ExtendedVideoBitstreamValidation",
    enabled_by_default: true,
};

pub static EXTERNAL_CLEAR_KEY_FOR_TESTING: Feature = Feature {
    name: "ExternalClearKeyForTesting",
    enabled_by_default: false,
};

pub static HARDEN_URL_PROVISION_FETCHER: Feature = Feature {
    name: "HardenUrlProvisionFetcher",
    enabled_by_default: true,
};

pub static FAIL_URL_PROVISION_FETCHER_FOR_TESTING: Feature = Feature {
    name: "FailUrlProvisionFetcherForTesting",
    enabled_by_default: false,
};

pub static FALLBACK_AFTER_DECODE_ERROR: Feature = Feature {
    name: "FallbackAfterDecodeError",
    enabled_by_default: true,
};

pub static FEATURE_MANAGEMENT_LIVE_TRANSLATE_CR_OS: Feature = Feature {
    name: "FeatureManagementLiveTranslateCrOS",
    enabled_by_default: false,
};

pub static F_FMPEG_DEMUXER_IT35_METADATA_TRACK: Feature = Feature {
    name: "FFmpegDemuxerIT35MetadataTrack",
    enabled_by_default: true,
};

pub static FORCE_SOFTWARE_FOR_RTC_LOW_RESOLUTIONS: Feature = Feature {
    name: "ForceSoftwareForRtcLowResolutions",
    enabled_by_default: true,
};

pub static GET_DISPLAY_MEDIA_CONFERS_ACTIVATION: Feature = Feature {
    name: "GetDisplayMediaConfersActivation",
    enabled_by_default: true,
};

pub static GLOBAL_MEDIA_CONTROLS_AUTO_DISMISS: Feature = Feature {
    name: "GlobalMediaControlsAutoDismiss",
    enabled_by_default: true,
};

pub static GLOBAL_MEDIA_CONTROLS_SAVE_VIDEO_FRAME: Feature = Feature {
    name: "GlobalMediaControlsSaveVideoFrame",
    enabled_by_default: true,
};

pub static GLOBAL_MEDIA_CONTROLS_SEAMLESS_TRANSFER: Feature = Feature {
    name: "GlobalMediaControlsSeamlessTransfer",
    enabled_by_default: false,
};

pub static GLOBAL_VAAPI_LOCK: Feature = Feature {
    name: "GlobalVaapiLock",
    enabled_by_default: false,
};

pub static H264_IDR_KEYFRAME_REQUIRES_PARAMETER_SETS: Feature = Feature {
    name: "H264IDRKeyframeRequiresParameterSets",
    enabled_by_default: false,
};

pub static H264_SKIP_UNSPECIFIED_NALUS: Feature = Feature {
    name: "H264SkipUnspecifiedNalus",
    enabled_by_default: false,
};

pub static HARDWARE_MEDIA_KEY_HANDLING: Feature = Feature {
    name: "HardwareMediaKeyHandling",
    enabled_by_default: true,
};

pub static HARDWARE_SECURE_DECRYPTION: Feature = Feature {
    name: "HardwareSecureDecryption",
    enabled_by_default: true,
};

pub static HARDWARE_SECURE_DECRYPTION_AV1: Feature = Feature {
    name: "HardwareSecureDecryptionAv1",
    enabled_by_default: true,
};

pub static HARDWARE_SECURE_DECRYPTION_FALLBACK: Feature = Feature {
    name: "HardwareSecureDecryptionFallback",
    enabled_by_default: true,
};

pub static HARDWARE_SECURE_DECRYPTION_VP9: Feature = Feature {
    name: "HardwareSecureDecryptionVp9",
    enabled_by_default: false,
};

pub static HEADLESS_CAPTION_EARLY_START: Feature = Feature {
    name: "HeadlessCaptionEarlyStart",
    enabled_by_default: false,
};

pub static HEADLESS_LIVE_CAPTION: Feature = Feature {
    name: "HeadlessLiveCaption",
    enabled_by_default: false,
};

pub static HLS_ENFORCE_MANIFEST_MIME_AND_NOSNIFF: Feature = Feature {
    name: "HlsEnforceManifestMimeAndNosniff",
    enabled_by_default: true,
};

pub static HLS_RESTRICT_CROSS_ORIGIN_MANIFESTS: Feature = Feature {
    name: "HlsRestrictCrossOriginManifests",
    enabled_by_default: true,
};

pub static IAMF_WEB_AUDIO_STREAM_LAYOUT: Feature = Feature {
    name: "IamfWebAudioStreamLayout",
    enabled_by_default: true,
};

pub static INTERNAL_MEDIA_SESSION: Feature = Feature {
    name: "InternalMediaSession",
    enabled_by_default: false,
};

pub static LIVE_CAPTION: Feature = Feature {
    name: "LiveCaption",
    enabled_by_default: true,
};

pub static LIVE_CAPTION_AUTOMATIC_LANGUAGE_DOWNLOAD: Feature = Feature {
    name: "LiveCaptionAutomaticLanguageDownload",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_EXPERIMENTAL_LANGUAGES: Feature = Feature {
    name: "LiveCaptionExperimentalLanguages",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_LOG_FLICKER_RATE: Feature = Feature {
    name: "LiveCaptionLogFlickerRate",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_RIGHT_CLICK: Feature = Feature {
    name: "LiveCaptionRightClick",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_SCROLLABLE: Feature = Feature {
    name: "LiveCaptionScrollable",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_SPEECH_RECOGNITION_SMALL_EXPERT_MODEL: Feature = Feature {
    name: "LiveCaptionSpeechRecognitionSmallExpertModel",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_USE_GREEDY_TEXT_STABILIZER: Feature = Feature {
    name: "LiveCaptionUseGreedyTextStabilizer",
    enabled_by_default: true,
};

pub static LIVE_CAPTION_USE_WAIT_K: Feature = Feature {
    name: "LiveCaptionUseWaitK",
    enabled_by_default: false,
};

pub static LIVE_CAPTION_WEB_AUDIO: Feature = Feature {
    name: "LiveCaptionWebAudio",
    enabled_by_default: true,
};

pub static LOG_SODA_LOAD_FAILURES: Feature = Feature {
    name: "kLogSodaLoadFailures",
    enabled_by_default: false,
};

pub static MP4_TIMED_METADATA_TRACK: Feature = Feature {
    name: "MP4TimedMetadataTrack",
    enabled_by_default: true,
};

pub static MATCH_SOURCE_AUDIO_CHANNEL_LAYOUT: Feature = Feature {
    name: "MatchSourceAudioChannelLayout",
    enabled_by_default: false,
};

pub static MEDIA_CAPABILITIES_QUERY_GPU_FACTORIES: Feature = Feature {
    name: "MediaCapabilitiesQueryGpuFactories",
    enabled_by_default: true,
};

pub static MEDIA_CAPABILITIES_STRICT_MIME_TYPE_VALIDATION: Feature = Feature {
    name: "MediaCapabilitiesStrictMimeTypeValidation",
    enabled_by_default: false,
};

pub static MEDIA_CAPABILITIES_WITH_PARAMETERS: Feature = Feature {
    name: "MediaCapabilitiesWithParameters",
    enabled_by_default: true,
};

pub static MEDIA_ENGAGEMENT_BYPASS_AUTOPLAY_POLICIES: Feature = Feature {
    name: "MediaEngagementBypassAutoplayPolicies",
    enabled_by_default: true,
};

pub static MEDIA_ENGAGEMENT_HTTPS_ONLY: Feature = Feature {
    name: "MediaEngagementHTTPSOnly",
    enabled_by_default: false,
};

pub static MEDIA_LOG_TO_CONSOLE: Feature = Feature {
    name: "MediaLogToConsole",
    enabled_by_default: false,
};

pub static MEDIA_OPTIMIZER: Feature = Feature {
    name: "JointMediaOptimizer",
    enabled_by_default: false,
};

pub static MEDIA_POWER_EXPERIMENT: Feature = Feature {
    name: "MediaPowerExperiment",
    enabled_by_default: false,
};

pub static MEDIA_SOURCE_SEI_RECOVERY_POINT_KEYFRAME: Feature = Feature {
    name: "MediaSourceSeiRecoveryPointKeyframe",
    enabled_by_default: true,
};

pub static MEDIA_TRASNCRIPTS_FLAG_IN_PAGE_METADATA: Feature = Feature {
    name: "MediaTrasncriptsFlagInPageMetadata",
    enabled_by_default: false,
};

pub static OGG_VIDEO: Feature = Feature {
    name: "OggVideo",
    enabled_by_default: true,
};

pub static ON_DEVICE_WEB_SPEECH: Feature = Feature {
    name: "OnDeviceWebSpeech",
    enabled_by_default: true,
};

pub static ON_DEVICE_WEB_SPEECH_GEMINI_NANO: Feature = Feature {
    name: "OnDeviceWebSpeechGeminiNano",
    enabled_by_default: false,
};

pub static ON_DEVICE_WEB_SPEECH_REQUIRES_STICKY_ACTIVATION: Feature = Feature {
    name: "OnDeviceWebSpeechRequiresStickyActivation",
    enabled_by_default: true,
};

pub static ON_DEVICE_WEB_SPEECH_SMALL_EXPERT_MODEL: Feature = Feature {
    name: "OnDeviceWebSpeechSmallExpertModel",
    enabled_by_default: false,
};

pub static ON_DEVICE_WEB_SPEECH_SMALL_EXPERT_MODEL_MULTI_LANGUAGE: Feature = Feature {
    name: "OnDeviceWebSpeechSmallExpertModelMultiLanguage",
    enabled_by_default: true,
};

pub static OVERLAY_FULLSCREEN_VIDEO: Feature = Feature {
    name: "overlay-fullscreen-video",
    enabled_by_default: true,
};

pub static PARSE_SEI_RECOVERY_POINTS: Feature = Feature {
    name: "ParseSEIRecoveryPoints",
    enabled_by_default: true,
};

pub static PAUSE_MUTED_BACKGROUND_AUDIO: Feature = Feature {
    name: "PauseMutedBackgroundAudio",
    enabled_by_default: false,
};

pub static PICTURE_IN_PICTURE_MUTE_CONTROL: Feature = Feature {
    name: "PictureInPictureMuteControl",
    enabled_by_default: true,
};

pub static PLATFORM_AUDIO_ENCODER: Feature = Feature {
    name: "PlatformAudioEncoder",
    enabled_by_default: false,
};

pub static PREEMPTIVE_SODA_DOWNLOAD: Feature = Feature {
    name: "PreemptiveSodaDownload",
    enabled_by_default: false,
};

pub static PRELOAD_MEDIA_ENGAGEMENT_DATA: Feature = Feature {
    name: "PreloadMediaEngagementData",
    enabled_by_default: true,
};

pub static RECORD_MEDIA_ENGAGEMENT_SCORES: Feature = Feature {
    name: "RecordMediaEngagementScores",
    enabled_by_default: true,
};

pub static RECORD_WEB_AUDIO_ENGAGEMENT: Feature = Feature {
    name: "RecordWebAudioEngagement",
    enabled_by_default: true,
};

pub static RENDER_MUTED_AUDIO: Feature = Feature {
    name: "RenderMutedAudio",
    enabled_by_default: true,
};

pub static RESOLUTION_BASED_DECODER_PRIORITY: Feature = Feature {
    name: "ResolutionBasedDecoderPriority",
    enabled_by_default: true,
};

pub static RESUME_BACKGROUND_VIDEO: Feature = Feature {
    name: "resume-background-video",
    enabled_by_default: false,
};

pub static REVOKE_MEDIA_SOURCE_OBJECT_URL_ON_ATTACH: Feature = Feature {
    name: "RevokeMediaSourceObjectURLOnAttach",
    enabled_by_default: true,
};

pub static SODA_OFF_MAIN_THREAD: Feature = Feature {
    name: "SodaOffMainThread",
    enabled_by_default: true,
};

pub static SODA_XNNPACK_DELEGATE: Feature = Feature {
    name: "SodaXnnpackDelegate",
    enabled_by_default: false,
};

pub static SPEAKER_CHANGE_DETECTION: Feature = Feature {
    name: "SpeakerChangeDetection",
    enabled_by_default: false,
};

pub static SPEC_COMPLIANT_CAN_PLAY_THROUGH: Feature = Feature {
    name: "SpecCompliantCanPlayThrough",
    enabled_by_default: true,
};

pub static SWITCH_RENDERER_ON_LATE_SET_CDM: Feature = Feature {
    name: "SwitchRendererOnLateSetCdm",
    enabled_by_default: true,
};

pub static UNIFIED_AUTOPLAY: Feature = Feature {
    name: "UnifiedAutoplay",
    enabled_by_default: true,
};

pub static USE_ANDROID_OVERLAY_FOR_SECURE_ONLY: Feature = Feature {
    name: "UseAndroidOverlayForSecureOnly",
    enabled_by_default: false,
};

pub static USE_FAKE_DEVICE_FOR_MEDIA_STREAM: Feature = Feature {
    name: "use-fake-device-for-media-stream",
    enabled_by_default: false,
};

pub static USE_SEQUENCED_TASK_RUNNER_FOR_MEDIA_SERVICE: Feature = Feature {
    name: "UseSequencedTaskRunnerForMediaService",
    enabled_by_default: false,
};

pub static USE_SEQUENCED_TASK_RUNNER_FOR_MOJO_VEA_PROVIDER: Feature = Feature {
    name: "UseSequencedTaskRunnerForMojoVEAProvider",
    enabled_by_default: false,
};

pub static USE_TASK_RUNNER_FOR_MOJO_AUDIO_DECODER_SERVICE: Feature = Feature {
    name: "UseTaskRunnerForMojoAudioDecoderService",
    enabled_by_default: false,
};

pub static USE_WINDOW_BOUNDS_FOR_PIP: Feature = Feature {
    name: "UseWindowBoundsForPip",
    enabled_by_default: true,
};

pub static VAAPI_EARLY_PPS_PARSING_FOR_CEN_CV1: Feature = Feature {
    name: "VaapiEarlyPPSParsingForCENCv1",
    enabled_by_default: false,
};

pub static VAAPI_LOW_POWER_ENCODER_GEN9X: Feature = Feature {
    name: "VaapiLowPowerEncoderGen9x",
    enabled_by_default: true,
};

pub static VAAPI_ON_NVIDIA_GP_US: Feature = Feature {
    name: "VaapiOnNvidiaGPUs",
    enabled_by_default: false,
};

pub static VAAPI_VIDEO_MIN_RESOLUTION_FOR_PERFORMANCE: Feature = Feature {
    name: "VaapiVideoMinResolutionForPerformance",
    enabled_by_default: true,
};

pub static VALIDATE_ENCRYPTION_PATTERN_SIZE: Feature = Feature {
    name: "ValidateEncryptionPatternSize",
    enabled_by_default: true,
};

pub static VIDEO_DECODE_BATCHING: Feature = Feature {
    name: "VideoDecodeBatching",
    enabled_by_default: true,
};

pub static WEB_CODECS_VIDEO_ENCODER_FRAME_DROP: Feature = Feature {
    name: "WebCodecsVideoEncoderFrameDrop",
    enabled_by_default: false,
};

pub static WEB_RTC_COLOR_ACCURACY: Feature = Feature {
    name: "WebRTCColorAccuracy",
    enabled_by_default: true,
};

pub static WEB_RTC_HARDWARE_VIDEO_ENCODER_FRAME_DROP: Feature = Feature {
    name: "WebRTCHardwareVideoEncoderFrameDrop",
    enabled_by_default: true,
};

pub static WEB_RTC_AUDIO_NEURAL_RESIDUAL_ECHO_ESTIMATION: Feature = Feature {
    name: "WebRtcAudioNeuralResidualEchoEstimation",
    enabled_by_default: true,
};

pub static WEBRTC_MEDIA_CAPABILITIES_PARAMETERS: Feature = Feature {
    name: "WebrtcMediaCapabilitiesParameters",
    enabled_by_default: true,
};

pub static WIDEVINE_PERSISTENT_LICENSE_SUPPORT: Feature = Feature {
    name: "WidevinePersistentLicenseSupport",
    enabled_by_default: false,
};

pub static ZERO_COPY_DESKTOP_CAPTURE: Feature = Feature {
    name: "ZeroCopyDesktopCapture",
    enabled_by_default: false,
};

pub static FILE_DIALOGS_BLOCK_PICTURE_IN_PICTURE: Feature = Feature {
    name: "FileDialogsBlockPictureInPicture",
    enabled_by_default: false,
};

pub static FILE_DIALOGS_TUCK_PICTURE_IN_PICTURE: Feature = Feature {
    name: "FileDialogsTuckPictureInPicture",
    enabled_by_default: false,
};

pub static MEDIA_REMOTING_WITHOUT_FULLSCREEN: Feature = Feature {
    name: "MediaRemotingWithoutFullscreen",
    enabled_by_default: true,
};

pub static PICTURE_IN_PICTURE_OCCLUSION_TRACKING: Feature = Feature {
    name: "PictureInPictureOcclusionTracking",
    enabled_by_default: true,
};

pub static PICTURE_IN_PICTURE_WEB_VTT_CAPTION_SURFACE: Feature = Feature {
    name: "PictureInPictureWebVttCaptionSurface",
    enabled_by_default: false,
};

pub static VIDEO_PIP_DISPLAY_SMOOTHNESS_OPTIMIZATION: Feature = Feature {
    name: "VideoPipDisplaySmoothnessOptimization",
    enabled_by_default: true,
};

pub static VIDEO_PIP_FORCE_TRUSTED_FOR_MEDIA_PLAYBACK_FOR_TESTING: Feature = Feature {
    name: "VideoPipForceTrustedForMediaPlaybackForTesting",
    enabled_by_default: false,
};

pub static CHROME_WIDE_ECHO_CANCELLATION: Feature = Feature {
    name: "ChromeWideEchoCancellation",
    enabled_by_default: true,
};

pub static WEB_RTC_VOICE_ISOLATION_DENOISER: Feature = Feature {
    name: "WebRtcVoiceIsolationDenoiser",
    enabled_by_default: false,
};

pub static WEB_RTC_VOICE_ISOLATION_PROCESSING_FIFO: Feature = Feature {
    name: "WebRtcVoiceIsolationProcessingFifo",
    enabled_by_default: false,
};

pub static DAV2D_VIDEO_DECODER: Feature = Feature {
    name: "Dav2dVideoDecoder",
    enabled_by_default: false,
};

pub static MEDIA_RECORDER_HEVC_SUPPORT: Feature = Feature {
    name: "MediaRecorderHEVCSupport",
    enabled_by_default: true,
};

pub static IAMF_AUDIO_DECODING: Feature = Feature {
    name: "IamfAudioDecoding",
    enabled_by_default: true,
};

pub static OPEN_H264_SOFTWARE_ENCODER: Feature = Feature {
    name: "OpenH264SoftwareEncoder",
    enabled_by_default: true,
};

pub static ALLOW_CLEAR_DOLBY_VISION_IN_MSE_WHEN_PLATFORM_ENCRYPTED_DV_ENABLED: Feature = Feature {
    name: "AllowClearDolbyVisionInMseWhenPlatformEncryptedDvEnabled",
    enabled_by_default: false,
};

pub static PLATFORM_ENCRYPTED_DOLBY_VISION: Feature = Feature {
    name: "PlatformEncryptedDolbyVision",
    enabled_by_default: false,
};

pub static PLATFORM_HEVC_DECODER_SUPPORT: Feature = Feature {
    name: "PlatformHEVCDecoderSupport",
    enabled_by_default: true,
};

pub static RUST_OPEN_H264_ENCODING: Feature = Feature {
    name: "RustOpenH264Encoding",
    enabled_by_default: true,
};

pub static SYMPHONIA_DEMUXING: Feature = Feature {
    name: "SymphoniaDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_AAC_DEMUXING: Feature = Feature {
    name: "SymphoniaAacDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_FLAC_DEMUXING: Feature = Feature {
    name: "SymphoniaFlacDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_ISOM_DEMUXING: Feature = Feature {
    name: "SymphoniaIsomDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_MKV_DEMUXING: Feature = Feature {
    name: "SymphoniaMkvDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_MP3_DEMUXING: Feature = Feature {
    name: "SymphoniaMp3Demuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_OGG_DEMUXING: Feature = Feature {
    name: "SymphoniaOggDemuxing",
    enabled_by_default: false,
};

pub static SYMPHONIA_RIFF_DEMUXING: Feature = Feature {
    name: "SymphoniaRiffDemuxing",
    enabled_by_default: false,
};

pub static AUDIO_FLEXIBLE_LOOPBACK_FOR_SYSTEM_LOOPBACK: Feature = Feature {
    name: "AudioFlexibleLoopbackForSystemLoopback",
    enabled_by_default: true,
};

pub static BACKGROUND_LISTENING: Feature = Feature {
    name: "BackgroundListening",
    enabled_by_default: false,
};

pub static CR_OS_DSP_BASED_AEC_DEACTIVATED_GROUPS: Feature = Feature {
    name: "CrOSDspBasedAecDeactivatedGroups",
    enabled_by_default: true,
};

pub static CR_OS_DSP_BASED_AGC_DEACTIVATED_GROUPS: Feature = Feature {
    name: "CrOSDspBasedAgcDeactivatedGroups",
    enabled_by_default: true,
};

pub static CR_OS_DSP_BASED_NS_DEACTIVATED_GROUPS: Feature = Feature {
    name: "CrOSDspBasedNsDeactivatedGroups",
    enabled_by_default: true,
};

pub static CR_OS_SYSTEM_AEC_DEACTIVATED_GROUPS: Feature = Feature {
    name: "CrOSSystemAECDeactivatedGroups",
    enabled_by_default: true,
};

pub static CR_OS_SYSTEM_VOICE_ISOLATION_OPTION: Feature = Feature {
    name: "CrOSSystemVoiceIsolationOption",
    enabled_by_default: false,
};

pub static IGNORE_UI_GAINS: Feature = Feature {
    name: "IgnoreUiGains",
    enabled_by_default: true,
};

pub static SHOW_FORCE_RESPECT_UI_GAINS_TOGGLE: Feature = Feature {
    name: "ShowForceRespectUiGainsToggle",
    enabled_by_default: true,
};

pub static REDUCE_HARDWARE_VIDEO_DECODER_BUFFERS: Feature = Feature {
    name: "ReduceHardwareVideoDecoderBuffers",
    enabled_by_default: false,
};

pub static USE_OUT_OF_PROCESS_VIDEO_ENCODING: Feature = Feature {
    name: "UseOutOfProcessVideoEncoding",
    enabled_by_default: false,
};

pub static V4_L2_H264_TEMPORAL_LAYER_HW_ENCODING: Feature = Feature {
    name: "V4L2H264TemporalLayerHWEncoding",
    enabled_by_default: false,
};

pub static ACCELERATED_VIDEO_DECODE_LINUX: Feature = Feature {
    name: "AcceleratedVideoDecoder",
    enabled_by_default: true,
};

pub static ACCELERATED_VIDEO_DECODE_LINUX_GL: Feature = Feature {
    name: "AcceleratedVideoDecodeLinuxGL",
    enabled_by_default: true,
};

pub static ACCELERATED_VIDEO_ENCODE_LINUX: Feature = Feature {
    name: "AcceleratedVideoEncoder",
    enabled_by_default: false,
};

pub static PREFER_V4_L2_VIDEO_ACCELERATION: Feature = Feature {
    name: "PreferV4L2VideoAcceleration",
    enabled_by_default: false,
};

pub static PULSEAUDIO_LOOPBACK_FOR_CAST: Feature = Feature {
    name: "PulseaudioLoopbackForCast",
    enabled_by_default: false,
};

pub static PULSEAUDIO_LOOPBACK_FOR_SCREEN_SHARE: Feature = Feature {
    name: "PulseaudioLoopbackForScreenShare",
    enabled_by_default: false,
};

pub static VAAPI_IGNORE_DRIVER_CHECKS: Feature = Feature {
    name: "VaapiIgnoreDriverChecks",
    enabled_by_default: false,
};

pub static VAAPI_BLOCK_DECODE_VULNERABLE_MESA_GALLIUM_DRIVERS: Feature = Feature {
    name: "VaapiBlockDecodeVulnerableMesaGalliumDrivers",
    enabled_by_default: true,
};

pub static SYSTEM_LOOPBACK_AS_AEC_REFERENCE: Feature = Feature {
    name: "SystemLoopbackAsAecReference",
    enabled_by_default: true,
};

pub static CHROME_OSHWVBR_ENCODING: Feature = Feature {
    name: "ChromeOSHWVBREncoding",
    enabled_by_default: true,
};

pub static LIMIT_CONCURRENT_DECODER_INSTANCES: Feature = Feature {
    name: "LimitConcurrentDecoderInstances",
    enabled_by_default: true,
};

pub static USE_SEQUENCED_TASK_RUNNER_FOR_VEA: Feature = Feature {
    name: "UseSequencedTaskRunnerForVEA",
    enabled_by_default: false,
};

pub static ENABLE_ARM_HWDRM10BIT_OVERLAYS: Feature = Feature {
    name: "EnableArmHwdrm10bitOverlays",
    enabled_by_default: true,
};

pub static ENABLE_PROTECTED_VULKAN_DETILING: Feature = Feature {
    name: "EnableProtectedVulkanDetiling",
    enabled_by_default: true,
};

pub static PREFER_GL_IMAGE_PROCESSOR: Feature = Feature {
    name: "PreferGLImageProcessor",
    enabled_by_default: false,
};

pub static PREFER_SOFTWARE_MT21: Feature = Feature {
    name: "PreferSoftwareMT21",
    enabled_by_default: false,
};

pub static USE_GL_FOR_SCALING: Feature = Feature {
    name: "UseGLForScaling",
    enabled_by_default: true,
};

pub static ENABLE_ARM_HWDRM: Feature = Feature {
    name: "EnableArmHwdrm",
    enabled_by_default: true,
};

pub static V_SYNC_MJPEG_DECODING: Feature = Feature {
    name: "VSyncMjpegDecoding",
    enabled_by_default: false,
};

pub static VAAPI_AV1_TEMPORAL_LAYER_HW_ENCODING: Feature = Feature {
    name: "VaapiAv1TemporalLayerEncoding",
    enabled_by_default: true,
};

pub static VAAPI_H264_SW_BITRATE_CONTROLLER: Feature = Feature {
    name: "VaapiH264SWBitrateController",
    enabled_by_default: false,
};

pub static VAAPI_VP9_S_MODE_HW_ENCODING: Feature = Feature {
    name: "VaapiVp9SModeHWEncoding",
    enabled_by_default: true,
};

// The feature parameters, `base::FeatureParam`.

/// `kAudioRendererMixerImmediatePauseDelay`.
pub static AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE,
    name: "delay",
    default: TimeDelta::from_micros(0),
};

/// `kCastStreamingMaxVideoBitrateMbps`.
pub static CAST_STREAMING_MAX_VIDEO_BITRATE_MBPS: FeatureParam<i32> = FeatureParam {
    feature: &CAST_STREAMING_MAX_VIDEO_BITRATE,
    name: "max_bitrate_mbps",
    default: 5,
};

/// `kMediaFoundationClearKeyCdmPathForTesting`.
pub static MEDIA_FOUNDATION_CLEAR_KEY_CDM_PATH_FOR_TESTING: FeatureParam<&'static str> =
    FeatureParam {
        feature: &EXTERNAL_CLEAR_KEY_FOR_TESTING,
        name: "media_foundation_cdm_path",
        default: "",
    };

/// `kHardwareSecureDecryptionFallbackPerSite`.
pub static HARDWARE_SECURE_DECRYPTION_FALLBACK_PER_SITE: FeatureParam<bool> = FeatureParam {
    feature: &HARDWARE_SECURE_DECRYPTION_FALLBACK,
    name: "per_site",
    default: true,
};

/// `kHardwareSecureDecryptionFallbackMinDisablingDays`.
pub static HARDWARE_SECURE_DECRYPTION_FALLBACK_MIN_DISABLING_DAYS: FeatureParam<i32> =
    FeatureParam {
        feature: &HARDWARE_SECURE_DECRYPTION_FALLBACK,
        name: "min_disabling_days",
        default: 30,
    };

/// `kHardwareSecureDecryptionFallbackMaxDisablingDays`.
pub static HARDWARE_SECURE_DECRYPTION_FALLBACK_MAX_DISABLING_DAYS: FeatureParam<i32> =
    FeatureParam {
        feature: &HARDWARE_SECURE_DECRYPTION_FALLBACK,
        name: "max_disabling_days",
        default: 180,
    };

/// `kHardwareSecureDecryptionFallbackOnHardwareContextReset`.
pub static HARDWARE_SECURE_DECRYPTION_FALLBACK_ON_HARDWARE_CONTEXT_RESET: FeatureParam<bool> =
    FeatureParam {
        feature: &HARDWARE_SECURE_DECRYPTION_FALLBACK,
        name: "on_hardware_context_reset",
        default: true,
    };

/// `kLiveCaptionScrollableMaxLines`.
pub static LIVE_CAPTION_SCROLLABLE_MAX_LINES: FeatureParam<usize> = FeatureParam {
    feature: &LIVE_CAPTION_SCROLLABLE,
    name: "live_caption_scrollable_max_lines",
    default: 250,
};

/// `kOnDeviceWebSpeechSmallExpertModelLanguages`.
pub static ON_DEVICE_WEB_SPEECH_SMALL_EXPERT_MODEL_LANGUAGES: FeatureParam<&'static str> =
    FeatureParam {
        feature: &ON_DEVICE_WEB_SPEECH_SMALL_EXPERT_MODEL_MULTI_LANGUAGE,
        name: "languages",
        default: "en-US,fr-FR,it-IT,de-DE,es-ES,ja-JP,hi-IN,pt-BR,ko-KR,pl-PL,th-TH,\
                  tr-TR,id-ID,cmn-Hans-CN,cmn-Hant-TW,vi-VN,ru-RU",
    };

/// `kWebRtcVoiceIsolationProcessingFifoSize`.
pub static WEB_RTC_VOICE_ISOLATION_PROCESSING_FIFO_SIZE: FeatureParam<i32> = FeatureParam {
    feature: &WEB_RTC_VOICE_ISOLATION_PROCESSING_FIFO,
    name: "fifo_size",
    default: 10,
};

/// `kSystemLoopbackAsAecReferenceForcedOn`.
pub static SYSTEM_LOOPBACK_AS_AEC_REFERENCE_FORCED_ON: FeatureParam<bool> = FeatureParam {
    feature: &SYSTEM_LOOPBACK_AS_AEC_REFERENCE,
    name: "forced_on",
    default: false,
};

/// `kAddedProcessingDelayMs`.
pub static ADDED_PROCESSING_DELAY_MS: FeatureParam<i32> = FeatureParam {
    feature: &SYSTEM_LOOPBACK_AS_AEC_REFERENCE,
    name: "added_delay_ms",
    default: 170,
};

/// `kAecDelayNumFilters`.
pub static AEC_DELAY_NUM_FILTERS: FeatureParam<i32> = FeatureParam {
    feature: &SYSTEM_LOOPBACK_AS_AEC_REFERENCE,
    name: "num_filters",
    default: 6,
};

/// `base::FeatureParam<TimeDelta>::Get()`. `chromium-base` has no
/// `ParamValue` for `TimeDelta`, so the parse is done here with
/// `time_delta_from_string`, as `base::FeatureParam` does.
pub fn time_delta_param(param: &FeatureParam<TimeDelta>, features: &FeatureList) -> TimeDelta {
    features
        .param(param.feature, param.name)
        .and_then(chromium_base::time::time_delta_from_string)
        .unwrap_or(param.default)
}

/// `GetEffectiveAutoplayPolicy`. The Android default is not ported.
pub fn get_effective_autoplay_policy(features: &FeatureList, command_line: &CommandLine) -> String {
    if command_line.has_switch(switches::AUTOPLAY_POLICY) {
        return command_line
            .switch_value(switches::AUTOPLAY_POLICY)
            .to_owned();
    }
    if features.is_enabled(&UNIFIED_AUTOPLAY) {
        return switches::autoplay::DOCUMENT_USER_ACTIVATION_REQUIRED_POLICY.to_owned();
    }
    switches::autoplay::NO_USER_GESTURE_REQUIRED_POLICY.to_owned()
}

/// `GetPassthroughAudioFormats`. The C++ caches the value of the process
/// command line in a static. Here it is read from `command_line` each time.
/// An invalid value gives 0. The C++ logs a warning, which is not ported.
pub fn get_passthrough_audio_formats(command_line: &CommandLine) -> u32 {
    if !BUILD_ENABLE_PASSTHROUGH_AUDIO_CODECS {
        return 0;
    }
    if !command_line.has_switch(switches::AUDIO_CODECS_FROM_EDID) {
        return 0;
    }
    string_to_int::<u32>(command_line.switch_value(switches::AUDIO_CODECS_FROM_EDID)).unwrap_or(0)
}

/// `IsApplicationLoopbackCaptureSupported`. Only the Windows and Apple
/// branches check features, and they are not ported. On Linux it is false.
pub fn is_application_loopback_capture_supported() -> bool {
    false
}

/// `IsAudioProcessMlModelUsageEnabled`.
pub fn is_audio_process_ml_model_usage_enabled(features: &FeatureList) -> bool {
    if !is_chrome_wide_echo_cancellation_enabled(features) {
        return false;
    }
    if BUILD_CHROME_WIDE_ECHO_CANCELLATION && features.is_enabled(&WEB_RTC_VOICE_ISOLATION_DENOISER)
    {
        return true;
    }
    features.is_enabled(&WEB_RTC_AUDIO_NEURAL_RESIDUAL_ECHO_ESTIMATION)
}

/// `IsChromeWideEchoCancellationEnabled`.
pub fn is_chrome_wide_echo_cancellation_enabled(features: &FeatureList) -> bool {
    BUILD_CHROME_WIDE_ECHO_CANCELLATION
        && features.is_enabled(&CHROME_WIDE_ECHO_CANCELLATION)
        && !is_system_echo_cancellation_enforced()
}

/// `IsDedicatedMediaServiceThreadEnabled`. Only Windows checks `impl`, and
/// that branch is not ported.
pub fn is_dedicated_media_service_thread_enabled(
    features: &FeatureList,
    _impl: ANGLEImplementation,
) -> bool {
    features.is_enabled(&DEDICATED_MEDIA_SERVICE_THREAD)
}

/// `IsHardwareSecureDecryptionEnabled`.
pub fn is_hardware_secure_decryption_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&HARDWARE_SECURE_DECRYPTION)
}

/// `IsIamfAudioDecodingSupported`.
pub fn is_iamf_audio_decoding_supported(features: &FeatureList) -> bool {
    if BUILD_ENABLE_PLATFORM_IAMF_AUDIO {
        return true;
    }
    if BUILD_ENABLE_IAMF_TOOLS {
        return features.is_enabled(&IAMF_AUDIO_DECODING);
    }
    false
}

/// `IsLiveTranslateEnabled`.
pub fn is_live_translate_enabled(features: &FeatureList) -> bool {
    if BUILD_IS_CHROMEOS {
        features.is_enabled(&FEATURE_MANAGEMENT_LIVE_TRANSLATE_CR_OS)
    } else {
        true
    }
}

/// `IsRestrictOwnAudioSupported`. Only Mac and Windows support it.
pub fn is_restrict_own_audio_supported() -> bool {
    false
}

/// `IsSystemEchoCancellationEnforced`. Only Mac and Windows enforce it.
pub fn is_system_echo_cancellation_enforced() -> bool {
    false
}

/// `IsSystemEchoCancellationEnforcedAndAllowAgcInTandem`. Only Mac and
/// Windows have it.
pub fn is_system_echo_cancellation_enforced_and_allow_agc_in_tandem() -> bool {
    false
}

/// `IsSystemEchoCancellationEnforcedAndAllowNsInTandem`. Only Mac and
/// Windows have it.
pub fn is_system_echo_cancellation_enforced_and_allow_ns_in_tandem() -> bool {
    false
}

/// `IsSystemLoopbackAsAecReferenceEnabled`. The Mac and Windows checks of
/// the process loopback support are not ported; they do not apply on Linux.
pub fn is_system_loopback_as_aec_reference_enabled(features: &FeatureList) -> bool {
    if BUILD_SYSTEM_LOOPBACK_AS_AEC_REFERENCE {
        features.is_enabled(&SYSTEM_LOOPBACK_AS_AEC_REFERENCE)
    } else {
        false
    }
}

/// `IsSystemLoopbackAsAecReferenceForcedOn`.
pub fn is_system_loopback_as_aec_reference_forced_on(features: &FeatureList) -> bool {
    BUILD_SYSTEM_LOOPBACK_AS_AEC_REFERENCE
        && is_system_loopback_as_aec_reference_enabled(features)
        && SYSTEM_LOOPBACK_AS_AEC_REFERENCE_FORCED_ON.get(features)
}

/// `IsSystemLoopbackCaptureSupported`. Windows, CRAS and PulseAudio on Linux.
pub fn is_system_loopback_capture_supported() -> bool {
    BUILD_USE_CRAS || (BUILD_IS_LINUX && BUILD_USE_PULSEAUDIO)
}

/// `IsVideoCaptureAcceleratedJpegDecodingEnabled`.
pub fn is_video_capture_accelerated_jpeg_decoding_enabled(command_line: &CommandLine) -> bool {
    if command_line.has_switch(switches::DISABLE_ACCELERATED_MJPEG_DECODE) {
        return false;
    }
    if command_line.has_switch(switches::USE_FAKE_MJPEG_DECODE_ACCELERATOR) {
        return true;
    }
    BUILD_IS_CHROMEOS
}

/// `GetAecAddedDelay`.
///
/// # Panics
///
/// Panics when `is_system_loopback_as_aec_reference_enabled` is false. The
/// C++ `CHECK` does the same.
pub fn get_aec_added_delay(features: &FeatureList) -> TimeDelta {
    assert!(
        is_system_loopback_as_aec_reference_enabled(features),
        "GetAecAddedDelay needs the system loopback as AEC reference feature"
    );
    TimeDelta::from_millis(i64::from(ADDED_PROCESSING_DELAY_MS.get(features)))
}

/// `GetAecDelayNumFilters`.
///
/// # Panics
///
/// Panics when `is_system_loopback_as_aec_reference_enabled` is false. The
/// C++ `CHECK` does the same.
pub fn get_aec_delay_num_filters(features: &FeatureList) -> i32 {
    assert!(
        is_system_loopback_as_aec_reference_enabled(features),
        "GetAecDelayNumFilters needs the system loopback as AEC reference feature"
    );
    AEC_DELAY_NUM_FILTERS.get(features)
}

/// `IsMacAVFoundationPlaybackSupported`. Only the Apple branch checks the
/// feature and the OS version; that branch is not ported. On Linux it is false.
pub fn is_mac_av_foundation_playback_supported(_params: &AudioParameters) -> bool {
    false
}
