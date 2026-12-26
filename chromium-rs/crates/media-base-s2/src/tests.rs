// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests for the files that have no unit test in the C++ tree. The expected
//! values come from reading the C++.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::TimeDelta;
use chromium_base::value::Value;

use crate::buffering_state::{
    buffering_state_to_string, AudioKind, BufferingState, BufferingStateChangeReason, PipelineKind,
    SerializableBufferingState,
};
use crate::encryption_scheme::{get_encryption_scheme_name, EncryptionScheme, EncryptionSchemeSet};
use crate::media_serializers_base::{media_serialize, serialize_string};
use crate::media_switches::{
    get_aec_added_delay, get_effective_autoplay_policy, get_passthrough_audio_formats,
    is_system_loopback_capture_supported, is_video_capture_accelerated_jpeg_decoding_enabled,
    time_delta_param, HARDWARE_SECURE_DECRYPTION_FALLBACK_MIN_DISABLING_DAYS,
    LIVE_CAPTION_SCROLLABLE_MAX_LINES, UNIFIED_AUTOPLAY,
};
use crate::video_spatial_format::{VideoProjectionType, VideoSpatialFormat, VideoStereoMode};
use crate::waiting::WaitingReason;

fn command_line(args: &[&str]) -> CommandLine {
    let mut argv = vec!["chrome"];
    argv.extend_from_slice(args);
    CommandLine::from_argv(argv)
}

#[test]
fn effective_autoplay_policy() {
    let features = FeatureList::default();
    // The switch wins.
    let line = command_line(&["--autoplay-policy=user-gesture-required"]);
    assert_eq!(
        get_effective_autoplay_policy(&features, &line),
        "user-gesture-required"
    );
    // The default is "no-user-gesture-required", unless the feature is on.
    // The feature is on by default.
    let line = command_line(&[]);
    assert_eq!(
        get_effective_autoplay_policy(&features, &line),
        "document-user-activation-required"
    );
    let mut features = FeatureList::default();
    features.set_enabled(&UNIFIED_AUTOPLAY, false);
    assert_eq!(
        get_effective_autoplay_policy(&features, &line),
        "no-user-gesture-required"
    );
}

#[test]
fn passthrough_audio_formats() {
    assert_eq!(get_passthrough_audio_formats(&command_line(&[])), 0);
    assert_eq!(
        get_passthrough_audio_formats(&command_line(&["--audio-codecs-from-edid=5"])),
        5
    );
    // An invalid value gives 0.
    assert_eq!(
        get_passthrough_audio_formats(&command_line(&["--audio-codecs-from-edid=x"])),
        0
    );
}

#[test]
fn jpeg_decoding_and_loopback() {
    assert!(!is_video_capture_accelerated_jpeg_decoding_enabled(
        &command_line(&[])
    ));
    assert!(is_video_capture_accelerated_jpeg_decoding_enabled(
        &command_line(&["--use-fake-mjpeg-decode-accelerator"])
    ));
    assert!(!is_video_capture_accelerated_jpeg_decoding_enabled(
        &command_line(&[
            "--disable-accelerated-mjpeg-decode",
            "--use-fake-mjpeg-decode-accelerator",
        ])
    ));
    assert!(is_system_loopback_capture_supported());
}

#[test]
fn feature_defaults_and_params() {
    let features = FeatureList::default();
    assert!(features.is_enabled(&UNIFIED_AUTOPLAY));
    assert_eq!(LIVE_CAPTION_SCROLLABLE_MAX_LINES.get(&features), 250);
    assert_eq!(
        HARDWARE_SECURE_DECRYPTION_FALLBACK_MIN_DISABLING_DAYS.get(&features),
        30
    );
    let mut features = FeatureList::default();
    features.set_param(
        &crate::media_switches::LIVE_CAPTION_SCROLLABLE,
        "live_caption_scrollable_max_lines",
        "7",
    );
    // The feature is off by default, so its parameter is not read.
    assert_eq!(LIVE_CAPTION_SCROLLABLE_MAX_LINES.get(&features), 250);
    features.set_enabled(&crate::media_switches::LIVE_CAPTION_SCROLLABLE, true);
    assert_eq!(LIVE_CAPTION_SCROLLABLE_MAX_LINES.get(&features), 7);
}

#[test]
fn time_delta_feature_param() {
    let features = FeatureList::default();
    let param = crate::media_switches::AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE_DELAY;
    assert_eq!(
        time_delta_param(&param, &features),
        TimeDelta::from_micros(0)
    );
    let mut features = FeatureList::default();
    features.set_enabled(
        &crate::media_switches::AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE,
        true,
    );
    features.set_param(
        &crate::media_switches::AUDIO_RENDERER_MIXER_IMMEDIATE_PAUSE,
        "delay",
        "2s",
    );
    assert_eq!(time_delta_param(&param, &features), TimeDelta::from_secs(2));
}

#[test]
#[should_panic]
fn aec_added_delay_needs_the_loopback_feature() {
    // The loopback as AEC reference is not available in this build.
    let _ = get_aec_added_delay(&FeatureList::default());
}

#[test]
fn feature_names_are_the_cpp_names() {
    let feature: &Feature = &crate::media_switches::LOG_SODA_LOAD_FAILURES;
    assert_eq!(feature.name, "kLogSodaLoadFailures");
    assert!(!feature.enabled_by_default);
}

#[test]
fn encryption_scheme_names_and_sets() {
    assert_eq!(
        get_encryption_scheme_name(EncryptionScheme::Unencrypted),
        "Unencrypted"
    );
    assert_eq!(get_encryption_scheme_name(EncryptionScheme::Cenc), "CENC");
    assert_eq!(get_encryption_scheme_name(EncryptionScheme::Cbcs), "CBCS");
    assert_eq!(EncryptionScheme::Cbcs.to_string(), "CBCS");
    let mut set = EncryptionSchemeSet::new();
    set.insert(EncryptionScheme::Cenc);
    assert!(set.contains(&EncryptionScheme::Cenc));
    assert!(!set.contains(&EncryptionScheme::Cbcs));
}

#[test]
fn buffering_state_strings() {
    assert_eq!(
        buffering_state_to_string(
            BufferingState::HaveNothing,
            BufferingStateChangeReason::Unknown
        ),
        "BUFFERING_HAVE_NOTHING"
    );
    assert_eq!(
        buffering_state_to_string(
            BufferingState::HaveNothing,
            BufferingStateChangeReason::DemuxerUnderflow
        ),
        "BUFFERING_HAVE_NOTHING (DEMUXER_UNDERFLOW)"
    );
    assert_eq!(
        buffering_state_to_string(
            BufferingState::HaveEnough,
            BufferingStateChangeReason::RemotingNetworkCongestion
        ),
        "BUFFERING_HAVE_ENOUGH (REMOTING_NETWORK_CONGESTION)"
    );
    let state = SerializableBufferingState::<PipelineKind>::new(
        BufferingState::HaveEnough,
        BufferingStateChangeReason::Unknown,
    );
    assert!(!state.suspended_start);
    let audio = SerializableBufferingState::<AudioKind>::new(
        BufferingState::HaveNothing,
        BufferingStateChangeReason::DecoderUnderflow,
    );
    assert_eq!(
        audio.kind(),
        crate::buffering_state::SerializableBufferingStateType::Audio
    );
}

#[test]
fn buffering_state_callback_is_callable() {
    let calls = Rc::new(std::cell::Cell::new(0));
    let counter = calls.clone();
    let cb: crate::buffering_state::BufferingStateCb =
        Rc::new(move |_, _| counter.set(counter.get() + 1));
    cb(
        BufferingState::HaveEnough,
        BufferingStateChangeReason::Unknown,
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn serializers() {
    assert_eq!(media_serialize("abc"), Value::String("abc".to_owned()));
    assert_eq!(serialize_string(b"abc"), Value::String("abc".to_owned()));
    // Not UTF-8: empty string.
    assert_eq!(
        serialize_string(&[0xff, 0x61]),
        Value::String(String::new())
    );
    // A noncharacter is allowed.
    assert_eq!(
        serialize_string("\u{FFFF}".as_bytes()),
        Value::String("\u{FFFF}".to_owned())
    );
}

#[test]
fn waiting_reasons_are_distinct() {
    assert_ne!(WaitingReason::NoCdm, WaitingReason::SecureSurfaceLost);
    assert_eq!(
        crate::waiting::WAITING_REASON_MAX_VALUE,
        WaitingReason::SecureSurfaceLost
    );
}

#[test]
fn spatial_format_to_string() {
    assert_eq!(
        VideoSpatialFormat::default().to_string(),
        "projection_type: none, stereo_mode: mono"
    );
    let format = VideoSpatialFormat {
        projection_type: VideoProjectionType::Equirect360,
        stereo_mode: VideoStereoMode::TopBottomLeftFirst,
    };
    assert_eq!(
        format.to_string(),
        "projection_type: equirect360, stereo_mode: top-bottom-left-first"
    );
}
