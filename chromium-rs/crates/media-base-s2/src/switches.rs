// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command-line switch names, `switches::` in `media/base/media_switches.h`.
//!
//! Only the switches of the Linux and ChromeOS builds are here. The switches
//! that exist only for Windows, Apple, Android and Fuchsia are not ported.

/// `switches::autoplay::`, the values of `--autoplay-policy`.
pub mod autoplay {
    pub const DOCUMENT_USER_ACTIVATION_REQUIRED_POLICY: &str = "document-user-activation-required";
    pub const NO_USER_GESTURE_REQUIRED_POLICY: &str = "no-user-gesture-required";
    pub const USER_GESTURE_REQUIRED_POLICY: &str = "user-gesture-required";
}

pub const AUDIO_BUFFER_SIZE: &str = "audio-buffer-size";
pub const AUTO_GRANT_CAPTURED_SURFACE_CONTROL_PROMPT: &str =
    "auto-grant-captured-surface-control-prompt";
pub const AUTOPLAY_POLICY: &str = "autoplay-policy";
pub const CAST_STREAMING_FORCE_DISABLE_HARDWARE_AV1: &str =
    "cast-streaming-force-disable-hardware-av1";
pub const CAST_STREAMING_FORCE_DISABLE_HARDWARE_H264: &str =
    "cast-streaming-force-disable-hardware-h264";
pub const CAST_STREAMING_FORCE_DISABLE_HARDWARE_HEVC: &str =
    "cast-streaming-force-disable-hardware-hevc";
pub const CAST_STREAMING_FORCE_DISABLE_HARDWARE_VP8: &str =
    "cast-streaming-force-disable-hardware-vp8";
pub const CAST_STREAMING_FORCE_DISABLE_HARDWARE_VP9: &str =
    "cast-streaming-force-disable-hardware-vp9";
pub const CAST_STREAMING_FORCE_ENABLE_HARDWARE_AV1: &str =
    "cast-streaming-force-enable-hardware-av1";
pub const CAST_STREAMING_FORCE_ENABLE_HARDWARE_H264: &str =
    "cast-streaming-force-enable-hardware-h264";
pub const CAST_STREAMING_FORCE_ENABLE_HARDWARE_HEVC: &str =
    "cast-streaming-force-enable-hardware-hevc";
pub const CLEAR_KEY_CDM_PATH_FOR_TESTING: &str = "clear-key-cdm-path-for-testing";
pub const DISABLE_ACCELERATED_MJPEG_DECODE: &str = "disable-accelerated-mjpeg-decode";
pub const DISABLE_AUDIO_INPUT: &str = "disable-audio-input";
pub const DISABLE_AUDIO_OUTPUT: &str = "disable-audio-output";
pub const DISABLE_BACKGROUND_MEDIA_SUSPEND: &str = "disable-background-media-suspend";
pub const DISABLE_RTC_SMOOTHNESS_ALGORITHM: &str = "disable-rtc-smoothness-algorithm";
pub const ENABLE_LIVE_CAPTION_PREF_FOR_TESTING: &str = "enable-live-caption-pref-for-testing";
pub const FAIL_AUDIO_STREAM_CREATION: &str = "fail-audio-stream-creation";
pub const FAKE_BACKGROUND_BLUR_TOGGLE_PERIOD: &str = "fake-background-blur-toggle-period";
pub const FORCE_VIDEO_OVERLAYS: &str = "force-video-overlays";
pub const MSE_AUDIO_BUFFER_SIZE_LIMIT_MB: &str = "mse-audio-buffer-size-limit-mb";
pub const MSE_VIDEO_BUFFER_SIZE_LIMIT_MB: &str = "mse-video-buffer-size-limit-mb";
pub const MUTE_AUDIO: &str = "mute-audio";
pub const OVERRIDE_ENABLED_CDM_INTERFACE_VERSION: &str = "override-enabled-cdm-interface-version";
pub const OVERRIDE_HARDWARE_SECURE_CODECS_FOR_TESTING: &str =
    "override-hardware-secure-codecs-for-testing";
pub const REPORT_VP9_AS_AN_UNSUPPORTED_MIME_TYPE: &str = "report-vp9-as-an-unsupported-mime-type";
pub const UNSAFELY_ALLOW_PROTECTED_MEDIA_IDENTIFIER_FOR_DOMAIN: &str =
    "unsafely-allow-protected-media-identifier-for-domain";
pub const USE_FAKE_DEVICE_FOR_MEDIA_STREAM: &str = "use-fake-device-for-media-stream";
pub const USE_FAKE_MJPEG_DECODE_ACCELERATOR: &str = "use-fake-mjpeg-decode-accelerator";
pub const USE_FILE_FOR_FAKE_AUDIO_CAPTURE: &str = "use-file-for-fake-audio-capture";
pub const USE_FILE_FOR_FAKE_VIDEO_CAPTURE: &str = "use-file-for-fake-video-capture";
pub const VIDEO_THREADS: &str = "video-threads";
pub const AUDIO_CODECS_FROM_EDID: &str = "audio-codecs-from-edid";
pub const ALLOW_RA_IN_DEV_MODE: &str = "allow-ra-in-dev-mode";
pub const ALSA_INPUT_DEVICE: &str = "alsa-input-device";
pub const ALSA_OUTPUT_DEVICE: &str = "alsa-output-device";
pub const USE_CRAS: &str = "use-cras";
pub const HARDWARE_VIDEO_DECODE_FRAME_RATE: &str = "hardware-video-decode-framerate";
pub const ENABLE_PRIMARY_NODE_ACCESS_FOR_VKMS_TESTING: &str =
    "enable-primary-node-access-for-vkms-testing";
pub const HARDWARE_VIDEO_DEVICE_PATH: &str = "hardware-video-device-path";
