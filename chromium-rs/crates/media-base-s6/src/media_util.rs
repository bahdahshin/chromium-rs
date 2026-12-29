// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_util.h` and `media_util.cc`.
//!
//! `MediaTraceIsEnabled` checks the trace categories of the C++ tracing
//! system, which is not ported. `IsOpenH264SoftwareEncoderEnabled` depends on
//! the `ENABLE_OPENH264` build flag and a feature list, which are not passed
//! in here, so it is not ported either.

use crate::media_log::MediaLog;
use media_base_s1::audio_parameters::Format as AudioBitstreamFormat;
use media_base_s2::audio_codecs::AudioCodec;

/// `EmptyExtraData()`: an empty byte vector.
pub fn empty_extra_data() -> Vec<u8> {
    Vec::new()
}

/// `NullMediaLog`: a media log that drops every record. The C++ class overrides
/// `AddLogRecordLocked` to do nothing, which is what the backend below does.
pub struct NullMediaLogBackend;

impl crate::media_log::MediaLogBackend for NullMediaLogBackend {
    fn add_log_record_locked(&mut self, record: media_base_s4::media_log_record::MediaLogRecord) {
        let _ = record;
    }
}

/// Makes a `NullMediaLog`: a root media log that drops every record.
pub fn null_media_log() -> MediaLog {
    MediaLog::with_backend(Box::new(NullMediaLogBackend))
}

/// `ConvertAudioCodecToBitstreamFormat(codec)`: the bitstream format of
/// `codec`, or `AUDIO_FAKE` for codecs that have none. DTS-HD has no format
/// here, as in C++.
pub fn convert_audio_codec_to_bitstream_format(codec: AudioCodec) -> AudioBitstreamFormat {
    match codec {
        AudioCodec::Ac3 => AudioBitstreamFormat::BitstreamAc3,
        AudioCodec::Eac3 => AudioBitstreamFormat::BitstreamEac3,
        AudioCodec::Dts => AudioBitstreamFormat::BitstreamDts,
        AudioCodec::DtsXp2 => AudioBitstreamFormat::BitstreamDtsxP2,
        _ => AudioBitstreamFormat::Fake,
    }
}
