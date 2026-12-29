// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/tracks_builder.{h,cc}`: writes a WebM Tracks
//! element from track descriptions.
//!
//! The C++ `int` fields are `i32` here, and sizes are computed in `i64`.
//! Conversions from `int` to `uint64_t` sign-extend, as they do in C++.

use chromium_base::bytes::Writer;
use webm_parser::constants::{
    ID_AUDIO, ID_CHANNELS, ID_CODEC_ID, ID_DEFAULT_DURATION, ID_LANGUAGE, ID_NAME, ID_PIXEL_HEIGHT,
    ID_PIXEL_WIDTH, ID_SAMPLING_FREQUENCY, ID_TRACKS, ID_TRACK_ENTRY, ID_TRACK_NUMBER,
    ID_TRACK_TYPE, ID_TRACK_UID, ID_VIDEO, TRACK_TYPE_AUDIO, TRACK_TYPE_SUBTITLES_OR_CAPTIONS,
    TRACK_TYPE_VIDEO,
};

/// `kWebMTrackTypeVideo` and friends, as the `int` values the C++ uses.
const WEBM_TRACK_TYPE_VIDEO: i32 = TRACK_TYPE_VIDEO as i32;
const WEBM_TRACK_TYPE_AUDIO: i32 = TRACK_TYPE_AUDIO as i32;
const WEBM_TRACK_TYPE_SUBTITLES_OR_CAPTIONS: i32 = TRACK_TYPE_SUBTITLES_OR_CAPTIONS as i32;

/// Returns the size of an integer, formatted using Matroska serialization.
fn get_uint_mkv_size(value: u64) -> i64 {
    if value < 0x07F {
        return 1;
    }
    if value < 0x03FFF {
        return 2;
    }
    if value < 0x01FFFFF {
        return 3;
    }
    if value < 0x0FFFFFFF {
        return 4;
    }
    if value < 0x07FFFFFFFF {
        return 5;
    }
    if value < 0x03FFFFFFFFFF {
        return 6;
    }
    if value < 0x01FFFFFFFFFFFF {
        return 7;
    }
    8
}

/// Returns the minimum size required to serialize an integer value.
fn get_uint_size(value: u64) -> i64 {
    if value < 0x0100 {
        return 1;
    }
    if value < 0x010000 {
        return 2;
    }
    if value < 0x01000000 {
        return 3;
    }
    if value < 0x0100000000 {
        return 4;
    }
    if value < 0x010000000000 {
        return 5;
    }
    if value < 0x01000000000000 {
        return 6;
    }
    if value < 0x0100000000000000 {
        return 7;
    }
    8
}

fn master_element_size(element_id: u32, payload_size: i64) -> i64 {
    get_uint_size(u64::from(element_id)) + get_uint_mkv_size(payload_size as u64) + payload_size
}

fn uint_element_size(element_id: u32, value: u64) -> i64 {
    get_uint_size(u64::from(element_id)) + 1 + get_uint_size(value)
}

fn double_element_size(element_id: u32) -> i64 {
    get_uint_size(u64::from(element_id)) + 1 + 8
}

fn string_element_size(element_id: u32, value: &str) -> i64 {
    get_uint_size(u64::from(element_id))
        + get_uint_mkv_size(value.len() as u64)
        + value.len() as i64
}

/// Writes the low `size` bytes of `value`, most significant first.
fn serialize_int(writer: &mut Writer, value: i64, size: i64) {
    for idx in 1..=size {
        // The shift is below 64 for every size the callers use (at most 8).
        writer.u8((value >> ((size - idx) * 8)) as u8);
    }
}

fn serialize_double(writer: &mut Writer, value: f64) {
    // Reinterpret `value`'s bit pattern as an integer, then write those bytes in
    // big-endian form.
    serialize_int(writer, value.to_bits() as i64, 8);
}

fn write_element_id(writer: &mut Writer, element_id: u32) {
    serialize_int(
        writer,
        i64::from(element_id),
        get_uint_size(u64::from(element_id)),
    );
}

fn write_uint(writer: &mut Writer, value: u64) {
    let size = get_uint_mkv_size(value);
    // Matroska formatting.
    let value = value | (1u64 << (size * 7));
    serialize_int(writer, value as i64, size);
}

fn write_master_element(writer: &mut Writer, element_id: u32, payload_size: i64) {
    write_element_id(writer, element_id);
    write_uint(writer, payload_size as u64);
}

fn write_uint_element(writer: &mut Writer, element_id: u32, value: u64) {
    write_element_id(writer, element_id);

    let size = get_uint_size(value);
    write_uint(writer, size as u64);

    serialize_int(writer, value as i64, size);
}

fn write_double_element(writer: &mut Writer, element_id: u32, value: f64) {
    write_element_id(writer, element_id);
    write_uint(writer, 8);
    serialize_double(writer, value);
}

fn write_string_element(writer: &mut Writer, element_id: u32, value: &str) {
    write_element_id(writer, element_id);

    let size = value.len() as u64;
    write_uint(writer, size);

    writer.write(value.as_bytes());
}

/// `TracksBuilder`: collects track descriptions and writes a WebM Tracks
/// element.
#[derive(Clone, Debug)]
pub struct TracksBuilder {
    tracks: Vec<Track>,
    allow_invalid_values: bool,
}

impl TracksBuilder {
    /// The C++ `TracksBuilder(bool allow_invalid_values)` constructor. If
    /// `allow_invalid_values` is false, some `add_*_track` parameters are
    /// checked, and they panic when they are out of range.
    pub fn new(allow_invalid_values: bool) -> Self {
        Self {
            tracks: Vec::new(),
            allow_invalid_values,
        }
    }

    /// Adds a video track. Only a non-negative `default_duration` is written
    /// as a DefaultDuration element. `video_pixel_width` and
    /// `video_pixel_height` are always written.
    ///
    /// # Panics
    ///
    /// When `allow_invalid_values` is false and a value is out of range. See
    /// [`Track::new`].
    #[allow(clippy::too_many_arguments)]
    pub fn add_video_track(
        &mut self,
        track_num: i32,
        track_uid: u64,
        codec_id: &str,
        name: &str,
        language: &str,
        default_duration: i32,
        video_pixel_width: i32,
        video_pixel_height: i32,
    ) {
        self.add_track_internal(
            track_num,
            WEBM_TRACK_TYPE_VIDEO,
            track_uid,
            codec_id,
            name,
            language,
            default_duration,
            video_pixel_width,
            video_pixel_height,
            -1,
            -1.0,
        );
    }

    /// Adds an audio track.
    ///
    /// # Panics
    ///
    /// When `allow_invalid_values` is false and a value is out of range. See
    /// [`Track::new`].
    #[allow(clippy::too_many_arguments)]
    pub fn add_audio_track(
        &mut self,
        track_num: i32,
        track_uid: u64,
        codec_id: &str,
        name: &str,
        language: &str,
        default_duration: i32,
        audio_channels: i32,
        audio_sampling_frequency: f64,
    ) {
        self.add_track_internal(
            track_num,
            WEBM_TRACK_TYPE_AUDIO,
            track_uid,
            codec_id,
            name,
            language,
            default_duration,
            -1,
            -1,
            audio_channels,
            audio_sampling_frequency,
        );
    }

    /// Adds a subtitles or captions track.
    ///
    /// # Panics
    ///
    /// When `allow_invalid_values` is false and a value is out of range. See
    /// [`Track::new`].
    pub fn add_text_track(
        &mut self,
        track_num: i32,
        track_uid: u64,
        codec_id: &str,
        name: &str,
        language: &str,
    ) {
        self.add_track_internal(
            track_num,
            WEBM_TRACK_TYPE_SUBTITLES_OR_CAPTIONS,
            track_uid,
            codec_id,
            name,
            language,
            -1,
            -1,
            -1,
            -1,
            -1.0,
        );
    }

    /// Returns the serialized Tracks element.
    ///
    /// # Panics
    ///
    /// When the size of the element is negative or does not fit in memory,
    /// or when the written size differs from the computed size. The C++ code
    /// `CHECK`s both.
    pub fn finish(&self) -> Vec<u8> {
        let size = self.get_tracks_size();
        let mut writer = Writer::default();

        self.write_tracks(&mut writer);
        assert_eq!(writer.as_slice().len() as i64, size);
        assert!(size >= 0, "the Tracks element size is negative");

        writer.into_vec()
    }

    #[allow(clippy::too_many_arguments)]
    fn add_track_internal(
        &mut self,
        track_num: i32,
        track_type: i32,
        track_uid: u64,
        codec_id: &str,
        name: &str,
        language: &str,
        default_duration: i32,
        video_pixel_width: i32,
        video_pixel_height: i32,
        audio_channels: i32,
        audio_sampling_frequency: f64,
    ) {
        self.tracks.push(Track::new(
            track_num,
            track_type,
            track_uid,
            codec_id,
            name,
            language,
            default_duration,
            video_pixel_width,
            video_pixel_height,
            audio_channels,
            audio_sampling_frequency,
            self.allow_invalid_values,
        ));
    }

    fn get_tracks_size(&self) -> i64 {
        master_element_size(ID_TRACKS, self.get_tracks_payload_size())
    }

    fn get_tracks_payload_size(&self) -> i64 {
        self.tracks.iter().map(Track::get_size).sum()
    }

    fn write_tracks(&self, writer: &mut Writer) {
        write_master_element(writer, ID_TRACKS, self.get_tracks_payload_size());

        for track in &self.tracks {
            track.write(writer);
        }
    }
}

impl Default for TracksBuilder {
    /// The C++ `TracksBuilder()` constructor, which sets
    /// `allow_invalid_values` to false.
    fn default() -> Self {
        Self::new(false)
    }
}

/// One TrackEntry. The fields are the C++ `int` values, so the track UID is
/// stored as `i32` and sign-extended when written, as the C++ does.
#[derive(Clone, Debug)]
struct Track {
    track_num: i32,
    track_type: i32,
    track_uid: i32,
    codec_id: String,
    name: String,
    language: String,
    default_duration: i32,
    video_pixel_width: i32,
    video_pixel_height: i32,
    audio_channels: i32,
    audio_sampling_frequency: f64,
}

impl Track {
    /// Creates a track. When `allow_invalid_values` is false, the values are
    /// checked as in the C++ `CHECK`s.
    ///
    /// # Panics
    ///
    /// When `allow_invalid_values` is false and a value is out of range. The
    /// C++ code `CHECK`s the same conditions. The track UID is checked after
    /// it is stored as `i32`, as in the C++.
    #[allow(clippy::too_many_arguments)]
    fn new(
        track_num: i32,
        track_type: i32,
        track_uid: u64,
        codec_id: &str,
        name: &str,
        language: &str,
        default_duration: i32,
        video_pixel_width: i32,
        video_pixel_height: i32,
        audio_channels: i32,
        audio_sampling_frequency: f64,
        allow_invalid_values: bool,
    ) -> Self {
        let track = Self {
            track_num,
            track_type,
            track_uid: track_uid as i32,
            codec_id: codec_id.to_owned(),
            name: name.to_owned(),
            language: language.to_owned(),
            default_duration,
            video_pixel_width,
            video_pixel_height,
            audio_channels,
            audio_sampling_frequency,
        };
        if !allow_invalid_values {
            track.check_values(track_type);
        }
        track
    }

    fn check_values(&self, track_type: i32) {
        assert!(self.track_num > 0);
        assert!(self.track_type > 0);
        assert!(self.track_type < 255);
        assert!(self.track_uid > 0);
        if track_type != WEBM_TRACK_TYPE_VIDEO && track_type != WEBM_TRACK_TYPE_AUDIO {
            assert_eq!(self.default_duration, -1);
        } else {
            assert!(self.default_duration == -1 || self.default_duration > 0);
        }

        if track_type == WEBM_TRACK_TYPE_VIDEO {
            assert!(self.video_pixel_width > 0);
            assert!(self.video_pixel_height > 0);
        } else {
            assert_eq!(self.video_pixel_width, -1);
            assert_eq!(self.video_pixel_height, -1);
        }

        if track_type == WEBM_TRACK_TYPE_AUDIO {
            assert!(self.audio_channels > 0);
            assert!(self.audio_sampling_frequency > 0.0);
        } else {
            assert_eq!(self.audio_channels, -1);
            assert_eq!(self.audio_sampling_frequency, -1.0);
        }
    }

    fn get_size(&self) -> i64 {
        master_element_size(ID_TRACK_ENTRY, self.get_payload_size())
    }

    fn get_video_payload_size(&self) -> i64 {
        let mut payload_size = 0;

        if self.video_pixel_width >= 0 {
            payload_size += uint_element_size(ID_PIXEL_WIDTH, self.video_pixel_width as u64);
        }
        if self.video_pixel_height >= 0 {
            payload_size += uint_element_size(ID_PIXEL_HEIGHT, self.video_pixel_height as u64);
        }

        payload_size
    }

    fn get_audio_payload_size(&self) -> i64 {
        let mut payload_size = 0;

        if self.audio_channels >= 0 {
            payload_size += uint_element_size(ID_CHANNELS, self.audio_channels as u64);
        }
        if self.audio_sampling_frequency >= 0.0 {
            payload_size += double_element_size(ID_SAMPLING_FREQUENCY);
        }

        payload_size
    }

    fn get_payload_size(&self) -> i64 {
        let mut size = 0;

        size += uint_element_size(ID_TRACK_NUMBER, self.track_num as u64);
        size += uint_element_size(ID_TRACK_TYPE, self.track_type as u64);
        size += uint_element_size(ID_TRACK_UID, self.track_uid as u64);

        if self.default_duration >= 0 {
            size += uint_element_size(ID_DEFAULT_DURATION, self.default_duration as u64);
        }

        if !self.codec_id.is_empty() {
            size += string_element_size(ID_CODEC_ID, &self.codec_id);
        }

        if !self.name.is_empty() {
            size += string_element_size(ID_NAME, &self.name);
        }

        if !self.language.is_empty() {
            size += string_element_size(ID_LANGUAGE, &self.language);
        }

        if self.get_video_payload_size() > 0 {
            size += master_element_size(ID_VIDEO, self.get_video_payload_size());
        }

        if self.get_audio_payload_size() > 0 {
            size += master_element_size(ID_AUDIO, self.get_audio_payload_size());
        }

        size
    }

    fn write(&self, writer: &mut Writer) {
        write_master_element(writer, ID_TRACK_ENTRY, self.get_payload_size());

        write_uint_element(writer, ID_TRACK_NUMBER, self.track_num as u64);
        write_uint_element(writer, ID_TRACK_TYPE, self.track_type as u64);
        write_uint_element(writer, ID_TRACK_UID, self.track_uid as u64);

        if self.default_duration >= 0 {
            write_uint_element(writer, ID_DEFAULT_DURATION, self.default_duration as u64);
        }

        if !self.codec_id.is_empty() {
            write_string_element(writer, ID_CODEC_ID, &self.codec_id);
        }

        if !self.name.is_empty() {
            write_string_element(writer, ID_NAME, &self.name);
        }

        if !self.language.is_empty() {
            write_string_element(writer, ID_LANGUAGE, &self.language);
        }

        if self.get_video_payload_size() > 0 {
            write_master_element(writer, ID_VIDEO, self.get_video_payload_size());

            if self.video_pixel_width >= 0 {
                write_uint_element(writer, ID_PIXEL_WIDTH, self.video_pixel_width as u64);
            }

            if self.video_pixel_height >= 0 {
                write_uint_element(writer, ID_PIXEL_HEIGHT, self.video_pixel_height as u64);
            }
        }

        if self.get_audio_payload_size() > 0 {
            write_master_element(writer, ID_AUDIO, self.get_audio_payload_size());

            if self.audio_channels >= 0 {
                write_uint_element(writer, ID_CHANNELS, self.audio_channels as u64);
            }

            if self.audio_sampling_frequency >= 0.0 {
                write_double_element(writer, ID_SAMPLING_FREQUENCY, self.audio_sampling_frequency);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_track_serializes_to_the_expected_bytes() {
        let mut builder = TracksBuilder::default();
        builder.add_video_track(1, 2, "V_VP9", "", "", -1, 320, 240);
        // Tracks (1 byte size, 4 bytes ID), TrackEntry, TrackNumber, TrackType,
        // TrackUID (2 byte ID), CodecID and Video (1 byte ID, 1 byte size, 7 byte
        // payload). The sizes use the Matroska format, so 0x80 | size.
        let expected: [u8; 33] = [
            0x16, 0x54, 0xAE, 0x6B, 0x9C, // Tracks, payload 28.
            0xAE, 0x9A, // TrackEntry, payload 26.
            0xD7, 0x81, 0x01, // TrackNumber = 1.
            0x83, 0x81, 0x01, // TrackType = 1 (video).
            0x73, 0xC5, 0x81, 0x02, // TrackUID = 2.
            0x86, 0x85, b'V', b'_', b'V', b'P', b'9', // CodecID.
            0xE0, 0x87, // Video, payload 7.
            0xB0, 0x82, 0x01, 0x40, // PixelWidth = 320.
            0xBA, 0x81, 0xF0, // PixelHeight = 240.
        ];
        assert_eq!(builder.finish(), expected);
    }

    #[test]
    fn empty_builder_writes_an_empty_tracks_element() {
        let builder = TracksBuilder::new(true);
        // The Tracks element ID, then a size of 0.
        assert_eq!(builder.finish(), [0x16, 0x54, 0xAE, 0x6B, 0x80]);
    }

    #[test]
    fn invalid_video_size_panics_when_checked() {
        let result = std::panic::catch_unwind(|| {
            let mut builder = TracksBuilder::default();
            builder.add_video_track(1, 2, "V_VP9", "", "", -1, 0, 240);
        });
        assert!(result.is_err());
    }

    #[test]
    fn invalid_video_size_is_written_when_allowed() {
        let mut builder = TracksBuilder::new(true);
        builder.add_video_track(1, 2, "", "", "", -1, 0, 240);
        // The zero width is written as an element, with one byte of value 0.
        assert!(builder.finish().len() > 5);
    }
}
