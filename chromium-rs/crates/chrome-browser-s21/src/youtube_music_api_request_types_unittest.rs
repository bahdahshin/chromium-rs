// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/youtube_music/youtube_music_api_request_types_unittest.cc`,
//! with the JSON tests that the C++ does not have, whose expected strings are
//! read from the C++ writer.

use chromium_base::time::{Time, TimeDelta};

use crate::youtube_music_api_request_types::{
    parse_error_json, ConnectionType, ExplicitFilter, PlaybackQueueNextRequestPayload,
    PlaybackQueuePrepareRequestPayload, PlaybackState, ReportPlaybackParams,
    ReportPlaybackRequestPayload, ShuffleMode, WatchTimeSegment,
};

const TEST_JSON: &str = r#"
{
  "error": {
    "code": 400,
    "message": "Invalid Request.",
    "status": "INVALID_REQUEST",
    "details": [
    {
      "@type": "type.googleapis.com/google.rpc.ErrorInfo",
      "reason": "INVALID_REQUEST",
      "domain": "googleapis.com",
      "metadata": {
        "method": "google.youtube.mediaconnect.v1.TrackService.DownloadTrack",
        "service": "youtubemediaconnect.googleapis.com",
        "mediaConnectError": "UPDATE_REQUIRED"
      }
    },
    {
      "@type": "type.googleapis.com/google.rpc.LocalizedMessage",
      "locale": "en-US",
      "message": "Upgrade to a newer version of YouTube Music."
    }
    ]
  }
}"#;

#[test]
fn parse_error_json_finds_localized_message() {
    assert_eq!(
        parse_error_json(TEST_JSON.as_bytes()),
        "Upgrade to a newer version of YouTube Music."
    );
}

#[test]
fn parse_error_json_empty() {
    assert_eq!(parse_error_json(b""), "");
}

#[test]
fn parse_error_json_empty_dict() {
    assert_eq!(parse_error_json(b"{}"), "");
}

#[test]
fn parse_error_json_not_utf8_is_empty() {
    assert_eq!(parse_error_json(&[0xff, 0xfe, b'{']), "");
}

#[test]
fn prepare_payload_json_has_sorted_keys_and_optional_fields() {
    let full = PlaybackQueuePrepareRequestPayload::new(
        "abc".to_string(),
        Some(ExplicitFilter::BestEffort),
        Some(ShuffleMode::On),
    );
    assert_eq!(
        full.to_json(),
        r#"{"explicitFilter":"besteffort","playableId":"abc","shuffleMode":"ON"}"#
    );

    let bare = PlaybackQueuePrepareRequestPayload::new("xyz".to_string(), None, None);
    assert_eq!(bare.to_json(), r#"{"playableId":"xyz"}"#);
}

#[test]
#[should_panic]
fn prepare_payload_json_empty_id_panics() {
    PlaybackQueuePrepareRequestPayload::new(String::new(), None, None).to_json();
}

#[test]
fn next_payload_json_is_empty_dict() {
    assert_eq!(PlaybackQueueNextRequestPayload.to_json(), "{}");
}

#[test]
fn report_payload_json_initial_report_with_segment() {
    let epoch = Time::UNIX_EPOCH;
    let payload = ReportPlaybackRequestPayload::new(ReportPlaybackParams {
        initial_report: true,
        playback_reporting_token: "tok".to_string(),
        client_current_time: epoch,
        playback_start_offset: TimeDelta::from_secs(2),
        media_time_current: TimeDelta::from_millis(5_999),
        connection_type: ConnectionType::Wifi,
        playback_state: PlaybackState::Playing,
        watch_time_segments: vec![WatchTimeSegment {
            media_time_start: TimeDelta::from_secs(0),
            media_time_end: TimeDelta::from_secs(5),
            client_start_time: epoch,
        }],
    });
    assert_eq!(
        payload.to_json(),
        concat!(
            r#"{"clientCurrentTime":"1970-01-01T00:00:00.000Z","mediaTimeCurrent":"5s","#,
            r#""playbackReportingToken":"tok","playbackStartData":{"connectionType":"CONNECTION_TYPE_WIFI"},"#,
            r#""playbackStartOffset":"2s","playbackState":"PLAYBACK_STATE_PLAYING","#,
            r#""watchTimeSegments":[{"clientStartTime":"1970-01-01T00:00:00.000Z","#,
            r#""connectionType":"CONNECTION_TYPE_WIFI","mediaTimeEnd":"5s","mediaTimeStart":"0s"}]}"#
        )
    );
}

#[test]
fn report_payload_json_without_initial_report_or_segments() {
    let payload = ReportPlaybackRequestPayload::new(ReportPlaybackParams {
        initial_report: false,
        playback_reporting_token: "t".to_string(),
        client_current_time: Time::UNIX_EPOCH,
        playback_start_offset: TimeDelta::from_secs(0),
        media_time_current: TimeDelta::from_secs(1),
        connection_type: ConnectionType::Invalid,
        playback_state: PlaybackState::Completed,
        watch_time_segments: Vec::new(),
    });
    assert_eq!(
        payload.to_json(),
        concat!(
            r#"{"clientCurrentTime":"1970-01-01T00:00:00.000Z","mediaTimeCurrent":"1s","#,
            r#""playbackReportingToken":"t","playbackStartOffset":"0s","#,
            r#""playbackState":"PLAYBACK_STATE_COMPLETED"}"#
        )
    );
}

#[test]
#[should_panic]
fn report_payload_segment_must_end_after_start() {
    ReportPlaybackRequestPayload::new(ReportPlaybackParams {
        initial_report: false,
        playback_reporting_token: "t".to_string(),
        client_current_time: Time::UNIX_EPOCH,
        playback_start_offset: TimeDelta::from_secs(0),
        media_time_current: TimeDelta::from_secs(0),
        connection_type: ConnectionType::Wired,
        playback_state: PlaybackState::Paused,
        watch_time_segments: vec![WatchTimeSegment {
            media_time_start: TimeDelta::from_secs(5),
            media_time_end: TimeDelta::from_secs(5),
            client_start_time: Time::UNIX_EPOCH,
        }],
    });
}
