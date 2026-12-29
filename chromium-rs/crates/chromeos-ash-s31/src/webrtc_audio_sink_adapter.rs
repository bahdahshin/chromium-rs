// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_audio_sink_adapter.{h,cc}`.
//!
//! [`WebrtcAudioSinkAdapter`] receives the PCM samples of the first audio track of
//! a media stream and passes them to an [`AudioStub`] as raw audio packets.
//!
//! The C++ version uses `webrtc::AudioTrackSinkInterface` and
//! `webrtc::MediaStreamInterface`, which are not available here. The sink and the
//! track are the traits of `remoting_protocol_s3`, and the media stream is the
//! [`MediaStream`] trait below. The C++ task runner is passed in as a
//! [`TaskQueue`], and the `AudioStub` is held as `Weak<RefCell<dyn AudioStub>>`,
//! the Rust form of `base::WeakPtr`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::audio::{
    AudioPacket, AudioPacket_BytesPerSample, AudioPacket_Channels, AudioPacket_Encoding,
    AudioPacket_SamplingRate,
};
use remoting_protocol_s2::audio_stub::AudioStub;
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::{AudioTrack, AudioTrackSink};

/// The part of `webrtc::MediaStreamInterface` that the adapter uses.
pub trait MediaStream {
    /// `GetAudioTracks()`.
    fn get_audio_tracks(&self) -> Vec<Rc<dyn AudioTrack>>;
}

/// `WebrtcAudioSinkAdapter`: the sink of the first audio track of a stream. It is
/// added to the track on construction and removed from it on drop.
pub struct WebrtcAudioSinkAdapter {
    task_queue: TaskQueue,
    audio_stub: Weak<RefCell<dyn AudioStub>>,
    // The sink that is registered with the track. It is kept so that the same
    // sink can be removed on drop.
    sink: Weak<dyn AudioTrackSink>,
    audio_track: Rc<dyn AudioTrack>,
}

impl WebrtcAudioSinkAdapter {
    /// The constructor. `stream` must contain at least one audio track: the C++
    /// caller checks this, and this function returns `None` instead of crashing
    /// when it does not. Only the first track is used; a warning is logged for
    /// more than one.
    pub fn new(
        stream: &dyn MediaStream,
        audio_stub: Weak<RefCell<dyn AudioStub>>,
        task_queue: TaskQueue,
    ) -> Option<Rc<Self>> {
        let audio_tracks = stream.get_audio_tracks();
        // The C++ DCHECKs that the stream has audio tracks.
        let audio_track = audio_tracks.first()?.clone();
        if audio_tracks.len() > 1 {
            // LOG(WARNING): the stream has multiple audio tracks.
        }

        let adapter = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            task_queue,
            audio_stub,
            sink: weak.clone(),
            audio_track,
        });
        adapter.audio_track.add_sink(adapter.sink.clone());
        Some(adapter)
    }
}

impl Drop for WebrtcAudioSinkAdapter {
    fn drop(&mut self) {
        self.audio_track.remove_sink(&self.sink);
    }
}

impl AudioTrackSink for WebrtcAudioSinkAdapter {
    /// `OnData`. Builds a raw audio packet from the samples and posts it to the
    /// audio stub. Samples in an unsupported format are dropped with a warning.
    fn on_data(
        &self,
        audio_data: &[u8],
        bits_per_sample: i32,
        sample_rate: i32,
        number_of_channels: usize,
        number_of_frames: usize,
    ) {
        let mut audio_packet = AudioPacket {
            encoding: Some(AudioPacket_Encoding::ENCODING_RAW),
            ..AudioPacket::default()
        };

        match sample_rate {
            44100 => {
                audio_packet.sampling_rate = Some(AudioPacket_SamplingRate::SAMPLING_RATE_44100)
            }
            48000 => {
                audio_packet.sampling_rate = Some(AudioPacket_SamplingRate::SAMPLING_RATE_48000)
            }
            _ => {
                // LOG(WARNING): unsupported sampling rate.
                return;
            }
        }

        if bits_per_sample != 16 {
            // LOG(WARNING): unsupported bits per sample.
            return;
        }
        audio_packet.bytes_per_sample = Some(AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2);

        match number_of_channels {
            1 => audio_packet.channels = Some(AudioPacket_Channels::CHANNELS_MONO),
            2 => audio_packet.channels = Some(AudioPacket_Channels::CHANNELS_STEREO),
            _ => {
                // LOG(WARNING): unsupported number of channels.
                return;
            }
        }

        let bytes_per_sample = usize::try_from(bits_per_sample / 8).unwrap_or(0);
        let data_size = number_of_frames * number_of_channels * bytes_per_sample;
        // The C++ reads `data_size` bytes unconditionally. Here a buffer that is too
        // short is dropped, rather than read past its end.
        let Some(data) = audio_data.get(..data_size) else {
            return;
        };
        audio_packet.data.push(data.to_vec());

        let audio_stub = self.audio_stub.clone();
        let packet = Box::new(audio_packet);
        self.task_queue.post(move || {
            // The C++ posts `AudioStub::ProcessAudioPacket` on a `base::WeakPtr`,
            // which does nothing once the stub is destroyed.
            if let Some(stub) = audio_stub.upgrade() {
                stub.borrow_mut()
                    .process_audio_packet(packet, Box::new(|| {}));
            }
        });
    }
}
