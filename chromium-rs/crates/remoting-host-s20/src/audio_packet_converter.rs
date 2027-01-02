// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/boca_receiver_app_ui/audio_packet_converter.{h,cc}`.
//!
//! The C++ returns a `boca_receiver::mojom::DecodedAudioPacketPtr`. That mojom
//! is not in any crate, so the port defines the struct it uses here, with the
//! fields that the converter sets.

use chromium_proto::remoting::proto::audio::{AudioPacket, AudioPacket_Encoding};

/// The decoded audio that the receiver app gets: `DecodedAudioPacket` of
/// `boca_receiver.mojom`. `data` holds native-endian 16-bit samples, as the
/// converter copies the bytes of the packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedAudioPacket {
    /// The sampling rate, as the `AudioPacket::SamplingRate` value.
    pub sample_rate: i32,
    /// The channels, as the `AudioPacket::Channels` value.
    pub channels: i32,
    /// The samples.
    pub data: Vec<i16>,
}

/// `ConvertAudioPacketToMojom`: converts a raw 16-bit audio packet. Returns
/// `None` if the packet has settings or a data layout that the converter does
/// not accept.
pub fn convert_audio_packet_to_mojom(proto_packet: &AudioPacket) -> Option<DecodedAudioPacket> {
    if proto_packet.encoding() != AudioPacket_Encoding::ENCODING_RAW
        || proto_packet.bytes_per_sample() != chromium_proto::remoting::proto::audio::AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2
        || proto_packet.sampling_rate()
            == chromium_proto::remoting::proto::audio::AudioPacket_SamplingRate::SAMPLING_RATE_INVALID
        || proto_packet.channels()
            == chromium_proto::remoting::proto::audio::AudioPacket_Channels::CHANNELS_INVALID
    {
        // Unexpected audio packet settings.
        return None;
    }
    let [raw_data] = proto_packet.data.as_slice() else {
        // Unexpected audio packet size: the packet must have exactly one entry.
        return None;
    };

    // The size of an audio sample is 2 bytes, so the number of samples is the
    // number of whole samples in the data. A trailing odd byte is not copied.
    let data = raw_data
        .chunks_exact(std::mem::size_of::<i16>())
        .map(|sample| i16::from_ne_bytes([sample[0], sample[1]]))
        .collect();

    Some(DecodedAudioPacket {
        sample_rate: proto_packet.sampling_rate().0,
        channels: proto_packet.channels().0,
        data,
    })
}

#[cfg(test)]
mod tests {
    use chromium_proto::remoting::proto::audio::{
        AudioPacket_BytesPerSample, AudioPacket_Channels, AudioPacket_Encoding,
        AudioPacket_SamplingRate,
    };

    use super::*;

    fn native_bytes(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    fn create_valid_packet() -> AudioPacket {
        AudioPacket {
            encoding: Some(AudioPacket_Encoding::ENCODING_RAW),
            bytes_per_sample: Some(AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_2),
            sampling_rate: Some(AudioPacket_SamplingRate::SAMPLING_RATE_48000),
            channels: Some(AudioPacket_Channels::CHANNELS_STEREO),
            data: vec![native_bytes(&[1, 2, 3, 4])],
            ..Default::default()
        }
    }

    #[test]
    fn convert_valid_packet() {
        let mut proto_packet = create_valid_packet();
        let test_data: [i16; 5] = [32767, -32768, 0, 12345, -1];
        proto_packet.data = vec![native_bytes(&test_data)];

        let mojom_packet = convert_audio_packet_to_mojom(&proto_packet);
        let Some(mojom_packet) = mojom_packet else {
            panic!("a valid packet must convert");
        };
        assert_eq!(
            mojom_packet.sample_rate,
            AudioPacket_SamplingRate::SAMPLING_RATE_48000.0
        );
        assert_eq!(
            mojom_packet.channels,
            AudioPacket_Channels::CHANNELS_STEREO.0
        );
        assert_eq!(mojom_packet.data, test_data.to_vec());
    }

    #[test]
    fn invalid_encoding() {
        let mut proto_packet = create_valid_packet();
        proto_packet.encoding = Some(AudioPacket_Encoding::ENCODING_OPUS);
        assert!(convert_audio_packet_to_mojom(&proto_packet).is_none());
    }

    #[test]
    fn invalid_bytes_per_sample() {
        let mut proto_packet = create_valid_packet();
        proto_packet.bytes_per_sample = Some(AudioPacket_BytesPerSample::BYTES_PER_SAMPLE_INVALID);
        assert!(convert_audio_packet_to_mojom(&proto_packet).is_none());
    }

    #[test]
    fn invalid_sampling_rate() {
        let mut proto_packet = create_valid_packet();
        proto_packet.sampling_rate = Some(AudioPacket_SamplingRate::SAMPLING_RATE_INVALID);
        assert!(convert_audio_packet_to_mojom(&proto_packet).is_none());
    }

    #[test]
    fn invalid_channels() {
        let mut proto_packet = create_valid_packet();
        proto_packet.channels = Some(AudioPacket_Channels::CHANNELS_INVALID);
        assert!(convert_audio_packet_to_mojom(&proto_packet).is_none());
    }

    #[test]
    fn multiple_data_entries() {
        let mut proto_packet = create_valid_packet();
        // Audio packets are only expected to have one entry in `data`.
        proto_packet.data.push(b"more data".to_vec());
        assert!(convert_audio_packet_to_mojom(&proto_packet).is_none());
    }

    #[test]
    fn trailing_odd_byte_is_not_copied() {
        let mut proto_packet = create_valid_packet();
        let mut bytes = native_bytes(&[7, 8]);
        bytes.push(9);
        proto_packet.data = vec![bytes];
        let mojom_packet = convert_audio_packet_to_mojom(&proto_packet);
        assert_eq!(mojom_packet.map(|p| p.data), Some(vec![7, 8]));
    }
}
