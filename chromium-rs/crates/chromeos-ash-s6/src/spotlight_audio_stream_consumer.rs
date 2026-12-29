// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/spotlight/spotlight_audio_stream_consumer.h`
//! and `.cc`.

use chromium_proto::remoting::proto::audio::AudioPacket;
use remoting_protocol_s2::audio_stub::AudioStub;
use std::rc::{Rc, Weak};

/// `ash::boca::SpotlightAudioStreamConsumer`: passes each audio packet to the
/// callback.
pub struct SpotlightAudioStreamConsumer {
    /// `audio_packet_received_callback_`. It runs for every packet received.
    audio_packet_received_callback: Box<dyn FnMut(Box<AudioPacket>)>,
}

impl SpotlightAudioStreamConsumer {
    /// The constructor. `callback` runs for every packet received.
    pub fn new(callback: Box<dyn FnMut(Box<AudioPacket>)>) -> Self {
        Self {
            audio_packet_received_callback: callback,
        }
    }

    /// `GetWeakPtr()`. Only an `Rc` of the consumer can give a weak pointer.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

impl AudioStub for SpotlightAudioStreamConsumer {
    /// `ProcessAudioPacket`: runs the callback with the packet, then `done`.
    fn process_audio_packet(&mut self, audio_packet: Box<AudioPacket>, done: Box<dyn FnOnce()>) {
        (self.audio_packet_received_callback)(audio_packet);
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
    use std::cell::{Cell, RefCell};

    #[test]
    fn process_audio_packet() {
        let received: Rc<RefCell<Vec<Box<AudioPacket>>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&received);
        let mut consumer = SpotlightAudioStreamConsumer::new(Box::new(move |packet| {
            sink.borrow_mut().push(packet);
        }));

        let expected_packet = AudioPacket {
            timestamp: Some(123),
            encoding: Some(AudioPacket_Encoding::ENCODING_RAW),
            sampling_rate: Some(AudioPacket_SamplingRate::SAMPLING_RATE_48000),
            bytes_per_sample: Some(AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2),
            channels: Some(AudioPacket_Channels::CHANNELS_STEREO),
            // Silent (zero) audio data.
            data: vec![vec![0u8; 1024]],
            ..Default::default()
        };

        let done_called = Rc::new(Cell::new(false));
        let done_flag = Rc::clone(&done_called);
        consumer.process_audio_packet(
            Box::new(expected_packet.clone()),
            Box::new(move || done_flag.set(true)),
        );

        assert!(done_called.get());
        let received = received.borrow();
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].as_ref(), &expected_packet);
    }
}
