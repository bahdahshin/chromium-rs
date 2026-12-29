// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_decoder.h` and `video_decoder.cc`.
//!
//! [`VideoDecoder`] is the trait for video decoders. The C++ class has pure
//! virtual methods and virtual methods with defaults. The defaults are the
//! trait's default methods.

use std::rc::Rc;
use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use media_base_s1::limits::{MAX_VIDEO_DECODE_THREADS, MIN_VIDEO_DECODE_THREADS};
use media_base_s2::switches::VIDEO_THREADS;
use media_base_s2::waiting::WaitingCb;
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::CdmContext;
use media_base_s6::decoder_status::DecoderStatus;
use media_base_s7::video_frame::VideoFrame;

/// Callback for decoder initialization.
pub type InitCb = Box<dyn FnOnce(DecoderStatus)>;

/// Callback for the decoder to return a decoded frame whenever it becomes
/// available. Only non-EOS frames are returned through this callback.
pub type OutputCb = Rc<dyn Fn(Rc<VideoFrame>)>;

/// Callback type for `decode`. Called after the decoder has completed decoding
/// the corresponding buffer. `kOk` implies success. `kAborted` implies that the
/// decode was aborted, which does not necessarily indicate an error. Any other
/// status code means that the decoder must be reset.
pub type DecodeCb = Box<dyn FnOnce(DecoderStatus)>;

/// The C++ `VideoDecoder`: the decoder interface for video.
pub trait VideoDecoder: Decoder {
    /// Initializes the decoder with `config`, and runs `init_cb` when done.
    /// `output_cb` is called for each output frame decoded by `decode`.
    ///
    /// If `low_delay` is true, the decoder must not queue frames, except for
    /// out-of-order frames. Initialization fails if `low_delay` is true and the
    /// decoder cannot satisfy that.
    ///
    /// `cdm_context` handles encrypted buffers. It may be None if the stream is
    /// not encrypted. `waiting_cb` is called when the decoder is stalled.
    ///
    /// The decoder is reinitialized if it was initialized before, and all its
    /// buffered frames are dropped. `init_cb` may run before this returns.
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        low_delay: bool,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    );

    /// Requests that `buffer` is decoded. `decode_cb` runs after the decoder has
    /// finished with the buffer, and never from within this method. An end of
    /// stream buffer flushes the decoder: `output_cb` is called for each pending
    /// frame, and then `decode_cb` runs.
    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb);

    /// Resets the decoder state. All pending decode requests finish or are
    /// aborted before `closure` runs.
    fn reset(&mut self, closure: Box<dyn FnOnce()>);

    /// Returns true if the decoder needs bitstream conversion before decoding.
    fn needs_bitstream_conversion(&self) -> bool {
        false
    }

    /// Returns true if the decoder can currently decode and return a frame.
    /// Decoders that use a fixed set of frames override this and return false.
    fn can_read_without_stalling(&self) -> bool {
        true
    }

    /// Returns the maximum number of parallel decode requests.
    fn get_max_decode_requests(&self) -> i32 {
        1
    }

    /// Returns true if the output frames hold resources that must stay alive
    /// while the client needs them.
    fn frames_hold_external_resources(&self) -> bool {
        false
    }

    /// Returns the type of the decoder, for statistics. Meta-decoders return
    /// the type of the decoder they wrap, if it is known.
    fn get_decoder_type(&self) -> VideoDecoderType;
}

/// Returns the number of logical processors, as `base::SysInfo` does. It is
/// never less than one.
pub fn number_of_processors() -> i32 {
    let count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// Returns the recommended number of threads for software video decoding. See
/// [`get_recommended_thread_count_for_processors`].
pub fn get_recommended_thread_count(command_line: &CommandLine, desired_threads: i32) -> i32 {
    get_recommended_thread_count_for_processors(
        command_line,
        desired_threads,
        number_of_processors(),
    )
}

/// Like [`get_recommended_thread_count`], with the number of logical processors
/// given. If the `--video-threads` switch holds a number above zero, that
/// number is returned. Otherwise `desired_threads` is clamped to
/// `number_of_processors` and then to
/// `[MIN_VIDEO_DECODE_THREADS, MAX_VIDEO_DECODE_THREADS]`.
pub fn get_recommended_thread_count_for_processors(
    command_line: &CommandLine,
    desired_threads: i32,
    number_of_processors: i32,
) -> i32 {
    // If the thread count is given on the command line, respect it as long as
    // it is greater than zero. The C++ `base::StringToInt` accepts the same
    // text as `i32::from_str`: an optional sign and decimal digits.
    if let Ok(decode_threads) = command_line.switch_value(VIDEO_THREADS).parse::<i32>() {
        if decode_threads > 0 {
            return decode_threads;
        }
    }
    // Clamp to the number of available logical processors.
    let desired_threads = desired_threads.min(number_of_processors);
    // Always use at least two threads for video decoding, since decoding must
    // progress outside of each Decode() call. A single thread means that
    // decoding runs on the calling thread.
    desired_threads.clamp(MIN_VIDEO_DECODE_THREADS, MAX_VIDEO_DECODE_THREADS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line_with_threads(threads: &str) -> CommandLine {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(VIDEO_THREADS, threads);
        command_line
    }

    #[test]
    fn switch_overrides_thread_count() {
        let command_line = command_line_with_threads("7");
        assert_eq!(
            get_recommended_thread_count_for_processors(&command_line, 1, 1),
            7
        );
    }

    #[test]
    fn switch_of_zero_or_bad_text_is_ignored() {
        for value in ["0", "-3", "abc", "", " 5", "5 "] {
            let command_line = command_line_with_threads(value);
            assert_eq!(
                get_recommended_thread_count_for_processors(&command_line, 4, 8),
                4,
                "switch value {value:?}"
            );
        }
        let no_switch = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            get_recommended_thread_count_for_processors(&no_switch, 4, 8),
            4
        );
    }

    #[test]
    fn clamps_to_processors_and_limits() {
        let no_switch = CommandLine::from_argv(["chrome"]);
        // Desired threads are reduced to the number of processors.
        assert_eq!(
            get_recommended_thread_count_for_processors(&no_switch, 16, 6),
            6
        );
        // A single processor still gives the minimum of two threads.
        assert_eq!(
            get_recommended_thread_count_for_processors(&no_switch, 16, 1),
            MIN_VIDEO_DECODE_THREADS
        );
        // The maximum is applied.
        assert_eq!(
            get_recommended_thread_count_for_processors(&no_switch, 100, 100),
            MAX_VIDEO_DECODE_THREADS
        );
        // Zero desired threads gives the minimum.
        assert_eq!(
            get_recommended_thread_count_for_processors(&no_switch, 0, 8),
            MIN_VIDEO_DECODE_THREADS
        );
    }

    #[test]
    fn number_of_processors_is_positive() {
        assert!(number_of_processors() >= 1);
    }
}
