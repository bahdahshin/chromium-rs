// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The muxer interface, after `media/muxers/muxer.h` and `muxer.cc`.
//!
//! The C++ types depend on many classes outside this slice (`AudioParameters`,
//! `VideoFrame`, `DecoderBuffer`, `gfx::ColorSpace`, the codec enums). Here
//! they are type parameters. The caller supplies them, and the muxers and the
//! timestamp adapter only pass them on.

use std::fmt::{Display, Write as _};

use chromium_base::time::TimeDelta;

/// Force callback data output at a maximum rate of 10 Hz.
pub const MINIMUM_FORCED_OUTPUT_DURATION: TimeDelta = TimeDelta::from_millis(100);

/// The encoded data of one frame. In C++ this is a `scoped_refptr` to a
/// `DecoderBuffer`. The adapter needs only these four operations.
pub trait EncodedBuffer {
    /// Size of the data in bytes.
    fn size(&self) -> usize;

    /// Whether the data is a key frame.
    fn is_key_frame(&self) -> bool;

    /// Marks the data as a key frame or not.
    fn set_is_key_frame(&mut self, is_key_frame: bool);

    /// Whether the data has no bytes. Mirrors `DecoderBuffer::empty()`.
    fn is_empty(&self) -> bool {
        self.size() == 0
    }
}

/// The types that one muxer takes. A muxer and its timestamp adapter share
/// these.
pub trait MediaTypes {
    /// Parameters of an audio frame (`AudioParameters` in C++).
    type Audio;
    /// Parameters of a video frame (`Muxer::VideoParameters` in C++).
    type Video;
    /// The codec description of a frame (`AudioEncoder::CodecDescription` in
    /// C++). The C++ `static_assert` requires that the audio and video
    /// encoders use the same type. Here there is one type parameter for both.
    type CodecDescription;
    /// The encoded data of a frame.
    type Buffer: EncodedBuffer;
}

/// Parameters of one frame. In C++ this is `std::variant<AudioParameters,
/// VideoParameters>`.
#[derive(Clone, Debug, PartialEq)]
pub enum FrameParams<A, V> {
    Audio(A),
    Video(V),
}

/// Structure for passing encoded audio and video frames
/// (`Muxer::EncodedFrame`).
#[derive(Debug)]
pub struct EncodedFrame<T: MediaTypes + ?Sized> {
    /// Parameters of the frame. The variant gives the kind of the data.
    pub params: FrameParams<T::Audio, T::Video>,
    /// Codec description of the data, if any.
    pub codec_description: Option<T::CodecDescription>,
    /// Audio or video frame data.
    pub data: T::Buffer,
}

/// Interface for muxers that take encoded audio and/or video data and mux it
/// into a container. The format of the container is implementation specific,
/// as is how the output is delivered.
pub trait Muxer: MediaTypes {
    /// Drains and writes out all buffered frames and finalizes the output.
    /// Returns true on success, false otherwise.
    fn flush(&mut self) -> bool;

    /// Emits a frame to the muxer. The caller guarantees `relative_timestamp`
    /// is monotonically increasing over consecutive calls to `put_frame`.
    fn put_frame(&mut self, frame: EncodedFrame<Self>, relative_timestamp: TimeDelta) -> bool;

    /// Signals that the video track has ended. This is expected to unblock
    /// data output by not waiting for more data on the relevant track.
    fn on_video_ended(&mut self) {}
}

/// Size in pixels (`gfx::Size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

/// The parameters that a muxer uses from a video frame (`Muxer::VideoParameters`).
///
/// The C++ constructor that reads a `VideoFrame` is not ported here, because
/// `VideoFrame` is outside this slice. A caller builds the value with
/// [`VideoParameters::new`] from the same fields.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoParameters<C, S, T> {
    pub visible_rect_size: Size,
    pub frame_rate: f64,
    pub codec: C,
    pub color_space: Option<S>,
    pub transformation: Option<T>,
}

impl<C, S, T> VideoParameters<C, S, T> {
    pub fn new(
        visible_rect_size: Size,
        frame_rate: f64,
        codec: C,
        color_space: Option<S>,
        transformation: Option<T>,
    ) -> Self {
        Self {
            visible_rect_size,
            frame_rate,
            codec,
            color_space,
            transformation,
        }
    }
}

impl<C: Display, S, T> VideoParameters<C, S, T> {
    /// Returns a human-readable string describing `self`. For debugging and
    /// test output only.
    ///
    /// The frame rate is written the way C++ `std::ostream` writes a `double`
    /// with its default precision of six digits (see [`format_cpp_double`]).
    pub fn as_human_readable_string(&self) -> String {
        let mut s = String::new();
        // Writing to a String cannot fail.
        let _ = write!(
            s,
            "size: width ({}) height ({}), frame_rate: {}, video_codec: {}",
            self.visible_rect_size.width,
            self.visible_rect_size.height,
            format_cpp_double(self.frame_rate),
            self.codec
        );
        s
    }
}

/// Formats a `double` like C++ `std::ostream << double` with the default
/// precision of 6. That is the `%g` format of C.
///
/// Infinity and NaN are written as `inf`, `-inf` and `nan`, as in C.
pub fn format_cpp_double(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    // Six significant digits. The exponent is taken after rounding, as C does.
    let scientific = format!("{:.5e}", value);
    let (mantissa, exponent) = match scientific.split_once('e') {
        Some((m, e)) => (m, e),
        None => return scientific,
    };
    let exponent: i32 = match exponent.parse() {
        Ok(e) => e,
        Err(_) => return scientific,
    };
    if !(-4..6).contains(&exponent) {
        // Scientific form: trailing zeros removed from the mantissa, and the
        // exponent has a sign and at least two digits.
        let mantissa = trim_fraction_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{}e{}{:02}", mantissa, sign, exponent.unsigned_abs());
    }
    // Fixed form with 6 - 1 - exponent digits after the point.
    let decimals = (5 - exponent) as usize;
    trim_fraction_zeros(&format!("{:.*}", decimals, value)).to_string()
}

/// Removes trailing zeros after a decimal point, and then a trailing point.
/// Text without a point is returned unchanged.
fn trim_fraction_zeros(text: &str) -> &str {
    if !text.contains('.') {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.')
}

#[cfg(test)]
mod tests {
    use std::fmt;

    use super::*;

    #[derive(Debug)]
    struct Codec(&'static str);

    impl Display for Codec {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }
    }

    #[test]
    fn minimum_forced_output_duration_is_100_ms() {
        assert_eq!(MINIMUM_FORCED_OUTPUT_DURATION, TimeDelta::from_millis(100));
    }

    #[test]
    fn human_readable_string() {
        let params: VideoParameters<Codec, (), ()> = VideoParameters::new(
            Size {
                width: 160,
                height: 80,
            },
            30.0,
            Codec("vp8"),
            None,
            None,
        );
        assert_eq!(
            params.as_human_readable_string(),
            "size: width (160) height (80), frame_rate: 30, video_codec: vp8"
        );
    }

    #[test]
    fn cpp_double_format_matches_default_ostream() {
        assert_eq!(format_cpp_double(0.0), "0");
        assert_eq!(format_cpp_double(29.97), "29.97");
        assert_eq!(format_cpp_double(0.5), "0.5");
        assert_eq!(format_cpp_double(1e-5), "1e-05");
        assert_eq!(format_cpp_double(123_456_789.0), "1.23457e+08");
        assert_eq!(format_cpp_double(100_000.0), "100000");
        assert_eq!(format_cpp_double(1_000_000.0), "1e+06");
        assert_eq!(format_cpp_double(-2.5), "-2.5");
        assert_eq!(format_cpp_double(f64::INFINITY), "inf");
    }
}
