// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/readaloud/read_aloud_constants.h`.

use chromium_base::time::TimeDelta;
use media_base_s1::channel_layout::ChannelLayout;

use crate::time_util::{milliseconds, seconds};

pub const AUDIO_SAMPLE_RATE: i32 = 48000;
pub const AUDIO_CHANNEL_LAYOUT: ChannelLayout = ChannelLayout::Mono;
pub const AUDIO_FRAMES_PER_BUFFER: i32 = 480;
pub const MAX_MOJO_PAYLOAD_SIZE_BYTES: usize = 512_000;
pub const AUDIO_BUFFER_MIN_DURATION: TimeDelta = seconds(5);
pub const AUDIO_BUFFER_PREFETCH_WATERMARK: TimeDelta = seconds(15);
pub const MAX_DECODED_AUDIO_DURATION: TimeDelta = seconds(50);
pub const NETWORK_TIMEOUT: TimeDelta = seconds(5);
pub const BUFFER_STALL_TIMEOUT: TimeDelta = seconds(15);
pub const BROWSER_BUFFERING_WATCHDOG: TimeDelta = seconds(30);
pub const VOLUME_RAMP_DURATION: TimeDelta = milliseconds(10);
pub const OVERVIEW_GENERATION_TIMEOUT: TimeDelta = seconds(200);
pub const MAX_RETRY_ATTEMPTS: i32 = 3;
pub const MAX_TEXT_SEGMENTS: usize = 1000;
/// 64 KB max characters per segment.
pub const MAX_TEXT_LENGTH_PER_SEGMENT: usize = 65536;
pub const MAX_VOICE_ID_LENGTH: usize = 256;
pub const MAX_TEXT_CHUNKS: usize = 10000;
pub const MAX_OVERVIEW_METADATA_LENGTH: usize = 1024;
pub const MAX_LANGUAGE_CODE_LENGTH: usize = 32;
pub const MIN_PLAYBACK_RATE: f32 = 0.25;
pub const MAX_PLAYBACK_RATE: f32 = 4.0;
pub const AI_OVERVIEW_LANGUAGE_CODE: &str = "en";
