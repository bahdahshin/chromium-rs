// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/client/cli/logging_audio_stream_consumer.{h,cc}`.
//!
//! The consumer logs the format of each audio packet and drops the packet.
//! `CLIENT_LOG` writes to standard error here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::audio::AudioPacket;
use remoting_protocol_s2::audio_stub::AudioStub;

/// `remoting::LoggingAudioStreamConsumer`.
///
/// The C++ class owns a `WeakPtrFactory`. Here the consumer is shared as
/// `Rc<RefCell<_>>` so that [`LoggingAudioStreamConsumer::get_weak_ptr`] can
/// hand out a `Weak` to it.
#[derive(Debug, Default)]
pub struct LoggingAudioStreamConsumer;

impl LoggingAudioStreamConsumer {
    /// Creates a consumer, shared so that weak pointers can be taken.
    pub fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self))
    }

    /// `GetWeakPtr()`: a weak pointer to the consumer in `this`.
    pub fn get_weak_ptr(this: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(this)
    }

    /// The line that `ProcessAudioPacket` logs for `packet`. The values are
    /// printed as the integers of the protocol enums, as the C++ `<<` does.
    pub fn log_line(packet: &AudioPacket) -> String {
        format!(
            "ProcessAudioPacket encoding: {}, sampling_rate: {}, channels: {}, bytes per sample: {}",
            packet.encoding().0,
            packet.sampling_rate().0,
            packet.channels().0,
            packet.bytes_per_sample().0,
        )
    }
}

impl AudioStub for LoggingAudioStreamConsumer {
    fn process_audio_packet(&mut self, audio_packet: Box<AudioPacket>, done: Box<dyn FnOnce()>) {
        eprintln!("{}", Self::log_line(&audio_packet));
        done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::remoting::proto::audio::{
        AudioPacket_BytesPerSample, AudioPacket_Channels, AudioPacket_Encoding,
        AudioPacket_SamplingRate,
    };
    use std::cell::Cell;

    #[test]
    fn log_line_prints_the_format_of_the_packet() {
        let packet = AudioPacket {
            encoding: Some(AudioPacket_Encoding(1)),
            sampling_rate: Some(AudioPacket_SamplingRate(48000)),
            channels: Some(AudioPacket_Channels(2)),
            bytes_per_sample: Some(AudioPacket_BytesPerSample(2)),
            ..Default::default()
        };
        assert_eq!(
            LoggingAudioStreamConsumer::log_line(&packet),
            "ProcessAudioPacket encoding: 1, sampling_rate: 48000, channels: 2, bytes per sample: 2"
        );
    }

    #[test]
    fn log_line_of_an_empty_packet_prints_invalid_values() {
        let packet = AudioPacket::default();
        assert_eq!(
            LoggingAudioStreamConsumer::log_line(&packet),
            "ProcessAudioPacket encoding: -1, sampling_rate: -1, channels: -1, bytes per sample: -1"
        );
    }

    #[test]
    fn process_audio_packet_runs_done() {
        let consumer = LoggingAudioStreamConsumer::new();
        let done_ran = Rc::new(Cell::new(false));
        let flag = done_ran.clone();
        consumer.borrow_mut().process_audio_packet(
            Box::new(AudioPacket::default()),
            Box::new(move || flag.set(true)),
        );
        assert!(done_ran.get());
    }

    #[test]
    fn weak_ptr_follows_the_consumer() {
        let consumer = LoggingAudioStreamConsumer::new();
        let weak = LoggingAudioStreamConsumer::get_weak_ptr(&consumer);
        assert!(weak.upgrade().is_some());
        drop(consumer);
        assert!(weak.upgrade().is_none());
    }
}
