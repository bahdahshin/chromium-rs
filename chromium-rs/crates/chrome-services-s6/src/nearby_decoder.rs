// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/decoder/nearby_decoder.{h,cc}`.

use std::rc::Rc;

use chrome_services_s5::advertisement::Advertisement;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_decoder::NearbySharingDecoder as NearbySharingDecoderInterface;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_decoder_types as mojom;
use chromium_proto::chrome::services::sharing::public::proto::wire_format as proto;
use chromium_proto::wire::Message;

use crate::advertisement_decoder;

fn convert_file_metadata_type(file_type: proto::FileMetadata_Type) -> mojom::FileMetadata_Type {
    if file_type == proto::FileMetadata_Type::IMAGE {
        mojom::FileMetadata_Type::kImage
    } else if file_type == proto::FileMetadata_Type::VIDEO {
        mojom::FileMetadata_Type::kVideo
    } else if file_type == proto::FileMetadata_Type::APP {
        mojom::FileMetadata_Type::kApp
    } else if file_type == proto::FileMetadata_Type::AUDIO {
        mojom::FileMetadata_Type::kAudio
    } else {
        mojom::FileMetadata_Type::kUnknown
    }
}

fn get_file_metadata(proto_frame: &proto::IntroductionFrame) -> Vec<mojom::FileMetadata> {
    proto_frame
        .file_metadata
        .iter()
        .map(|metadata| mojom::FileMetadata {
            name: metadata.name().to_owned(),
            r#type: convert_file_metadata_type(metadata.r#type()),
            payload_id: metadata.payload_id(),
            // The C++ converts the int64 size to uint64 implicitly, which
            // wraps a negative value.
            size: metadata.size() as u64,
            mime_type: metadata.mime_type().to_owned(),
            id: metadata.id(),
        })
        .collect()
}

fn convert_text_metadata_type(text_type: proto::TextMetadata_Type) -> mojom::TextMetadata_Type {
    if text_type == proto::TextMetadata_Type::TEXT {
        mojom::TextMetadata_Type::kText
    } else if text_type == proto::TextMetadata_Type::URL {
        mojom::TextMetadata_Type::kUrl
    } else if text_type == proto::TextMetadata_Type::ADDRESS {
        mojom::TextMetadata_Type::kAddress
    } else if text_type == proto::TextMetadata_Type::PHONE_NUMBER {
        mojom::TextMetadata_Type::kPhoneNumber
    } else {
        mojom::TextMetadata_Type::kUnknown
    }
}

fn get_text_metadata(proto_frame: &proto::IntroductionFrame) -> Vec<mojom::TextMetadata> {
    proto_frame
        .text_metadata
        .iter()
        .map(|metadata| mojom::TextMetadata {
            text_title: metadata.text_title().to_owned(),
            r#type: convert_text_metadata_type(metadata.r#type()),
            payload_id: metadata.payload_id(),
            size: metadata.size() as u64,
            id: metadata.id(),
        })
        .collect()
}

fn convert_security_type(
    security_type: proto::WifiCredentialsMetadata_SecurityType,
) -> mojom::WifiCredentialsMetadata_SecurityType {
    if security_type == proto::WifiCredentialsMetadata_SecurityType::OPEN {
        mojom::WifiCredentialsMetadata_SecurityType::kOpen
    } else if security_type == proto::WifiCredentialsMetadata_SecurityType::WPA_PSK {
        mojom::WifiCredentialsMetadata_SecurityType::kWpaPsk
    } else if security_type == proto::WifiCredentialsMetadata_SecurityType::WEP {
        mojom::WifiCredentialsMetadata_SecurityType::kWep
    } else {
        mojom::WifiCredentialsMetadata_SecurityType::kUnknownSecurityType
    }
}

fn get_wifi_metadata(
    proto_frame: &proto::IntroductionFrame,
) -> Vec<mojom::WifiCredentialsMetadata> {
    proto_frame
        .wifi_credentials_metadata
        .iter()
        .map(|metadata| mojom::WifiCredentialsMetadata {
            ssid: metadata.ssid().to_owned(),
            security_type: convert_security_type(metadata.security_type()),
            payload_id: metadata.payload_id(),
            id: metadata.id(),
        })
        .collect()
}

fn get_introduction_frame(proto_frame: &proto::IntroductionFrame) -> mojom::IntroductionFrame {
    mojom::IntroductionFrame {
        file_metadata: get_file_metadata(proto_frame),
        text_metadata: get_text_metadata(proto_frame),
        // The C++ always sets this, also when the proto field is empty.
        required_package: Some(proto_frame.required_package().to_owned()),
        wifi_credentials_metadata: get_wifi_metadata(proto_frame),
    }
}

fn convert_connection_response_status(
    status: proto::ConnectionResponseFrame_Status,
) -> mojom::ConnectionResponseFrame_Status {
    if status == proto::ConnectionResponseFrame_Status::ACCEPT {
        mojom::ConnectionResponseFrame_Status::kAccept
    } else if status == proto::ConnectionResponseFrame_Status::REJECT {
        mojom::ConnectionResponseFrame_Status::kReject
    } else if status == proto::ConnectionResponseFrame_Status::NOT_ENOUGH_SPACE {
        mojom::ConnectionResponseFrame_Status::kNotEnoughSpace
    } else if status == proto::ConnectionResponseFrame_Status::UNSUPPORTED_ATTACHMENT_TYPE {
        mojom::ConnectionResponseFrame_Status::kUnsupportedAttachmentType
    } else if status == proto::ConnectionResponseFrame_Status::TIMED_OUT {
        mojom::ConnectionResponseFrame_Status::kTimedOut
    } else {
        mojom::ConnectionResponseFrame_Status::kUnknown
    }
}

fn get_connection_response_frame(
    proto_frame: &proto::ConnectionResponseFrame,
) -> mojom::ConnectionResponseFrame {
    mojom::ConnectionResponseFrame {
        status: convert_connection_response_status(proto_frame.status()),
    }
}

fn get_paired_key_encryption_frame(
    proto_frame: &proto::PairedKeyEncryptionFrame,
) -> mojom::PairedKeyEncryptionFrame {
    mojom::PairedKeyEncryptionFrame {
        signed_data: proto_frame.signed_data().to_vec(),
        secret_id_hash: proto_frame.secret_id_hash().to_vec(),
        optional_signed_data: proto_frame
            .has_optional_signed_data()
            .then(|| proto_frame.optional_signed_data().to_vec()),
    }
}

fn convert_paired_key_status(
    status: proto::PairedKeyResultFrame_Status,
) -> mojom::PairedKeyResultFrame_Status {
    if status == proto::PairedKeyResultFrame_Status::SUCCESS {
        mojom::PairedKeyResultFrame_Status::kSuccess
    } else if status == proto::PairedKeyResultFrame_Status::FAIL {
        mojom::PairedKeyResultFrame_Status::kFail
    } else if status == proto::PairedKeyResultFrame_Status::UNABLE {
        mojom::PairedKeyResultFrame_Status::kUnable
    } else {
        mojom::PairedKeyResultFrame_Status::kUnknown
    }
}

fn get_paired_key_result_frame(
    proto_frame: &proto::PairedKeyResultFrame,
) -> mojom::PairedKeyResultFrame {
    mojom::PairedKeyResultFrame {
        status: convert_paired_key_status(proto_frame.status()),
    }
}

fn get_certificate_info_frame(
    proto_frame: &proto::CertificateInfoFrame,
) -> mojom::CertificateInfoFrame {
    let public_certificate = proto_frame
        .public_certificate
        .iter()
        .map(|certificate| {
            // The timestamps are milliseconds since the Unix epoch.
            let start = Time::UNIX_EPOCH + TimeDelta::from_millis(certificate.start_time());
            let end = Time::UNIX_EPOCH + TimeDelta::from_millis(certificate.end_time());
            mojom::PublicCertificate {
                secret_id: certificate.secret_id().to_vec(),
                authenticity_key: certificate.authenticity_key().to_vec(),
                public_key: certificate.public_key().to_vec(),
                start_time: start,
                end_time: end,
                encrypted_metadata_bytes: certificate.encrypted_metadata_bytes().to_vec(),
                metadata_encryption_key_tag: certificate.metadata_encryption_key_tag().to_vec(),
            }
        })
        .collect();
    mojom::CertificateInfoFrame { public_certificate }
}

/// Decodes the endpoint info of an advertisement. Calls `callback` with `None`
/// if it cannot be decoded.
fn decode_advertisement(data: &[u8], callback: impl FnOnce(Option<mojom::Advertisement>)) {
    let Some(advertisement): Option<Advertisement> =
        advertisement_decoder::from_endpoint_info(data)
    else {
        callback(None);
        return;
    };
    callback(Some(mojom::Advertisement {
        salt: *advertisement.salt(),
        encrypted_metadata_key: *advertisement.encrypted_metadata_key(),
        device_type: advertisement.device_type(),
        device_name: advertisement.device_name().cloned(),
    }));
}

/// Decodes a Nearby Share frame. Calls `callback` with `None` if the frame is
/// not valid.
fn decode_frame(data: &[u8], callback: impl FnOnce(Option<mojom::Frame>)) {
    // Parse incoming data into a protobuf.
    let Ok(proto_frame) = proto::Frame::decode(data) else {
        callback(None);
        return;
    };

    if !proto_frame.has_version() || proto_frame.version() != proto::Frame_Version::V1 {
        callback(None);
        return;
    }

    if !proto_frame.has_v1() {
        callback(None);
        return;
    }

    let v1 = proto_frame.v1();
    // Determine the frame type of the protobuf.
    let proto_frame_type = v1.r#type();
    let mojo_v1frame = if proto_frame_type == proto::V1Frame_FrameType::INTRODUCTION {
        if !v1.has_introduction() {
            callback(None);
            return;
        }
        mojom::V1Frame::Introduction(get_introduction_frame(v1.introduction()))
    } else if proto_frame_type == proto::V1Frame_FrameType::RESPONSE {
        if !v1.has_connection_response() {
            callback(None);
            return;
        }
        mojom::V1Frame::ConnectionResponse(get_connection_response_frame(v1.connection_response()))
    } else if proto_frame_type == proto::V1Frame_FrameType::PAIRED_KEY_ENCRYPTION {
        if !v1.has_paired_key_encryption() {
            callback(None);
            return;
        }
        mojom::V1Frame::PairedKeyEncryption(get_paired_key_encryption_frame(
            v1.paired_key_encryption(),
        ))
    } else if proto_frame_type == proto::V1Frame_FrameType::PAIRED_KEY_RESULT {
        if !v1.has_paired_key_result() {
            callback(None);
            return;
        }
        mojom::V1Frame::PairedKeyResult(get_paired_key_result_frame(v1.paired_key_result()))
    } else if proto_frame_type == proto::V1Frame_FrameType::CERTIFICATE_INFO {
        if !v1.has_certificate_info() {
            callback(None);
            return;
        }
        mojom::V1Frame::CertificateInfo(get_certificate_info_frame(v1.certificate_info()))
    } else if proto_frame_type == proto::V1Frame_FrameType::CANCEL {
        mojom::V1Frame::CancelFrame(mojom::CancelFrame::default())
    } else {
        // An unknown type of v1frame cannot be processed.
        callback(None);
        return;
    };

    callback(Some(mojom::Frame::V1(mojo_v1frame)));
}

/// The object that the mojo pipe calls. It keeps no state, so the receiver that
/// holds it does not form a reference cycle with `NearbySharingDecoder`.
struct DecoderTarget;

impl NearbySharingDecoderInterface for DecoderTarget {
    fn decode_advertisement(
        &self,
        data: Vec<u8>,
        callback: Box<dyn FnOnce(Option<mojom::Advertisement>)>,
    ) {
        decode_advertisement(&data, callback);
    }

    fn decode_frame(&self, data: Vec<u8>, callback: Box<dyn FnOnce(Option<mojom::Frame>)>) {
        decode_frame(&data, callback);
    }
}

/// Decodes advertisements and frames for a Nearby Share service, which is
/// reached through a mojo receiver.
pub struct NearbySharingDecoder {
    /// Kept so that the pipe stays open while the decoder exists.
    _receiver: Receiver<dyn NearbySharingDecoderInterface>,
}

impl NearbySharingDecoder {
    /// Serves `receiver`. `on_disconnect` runs when the remote end closes.
    pub fn new(
        receiver: PendingReceiver<dyn NearbySharingDecoderInterface>,
        on_disconnect: impl FnOnce() + 'static,
    ) -> Self {
        let receiver = receiver.bind(Rc::new(DecoderTarget));
        receiver.set_disconnect_handler(on_disconnect);
        Self {
            _receiver: receiver,
        }
    }

    /// `DecodeAdvertisement`: calls `callback` with `None` if the data is not
    /// an advertisement.
    pub fn decode_advertisement(
        &self,
        data: &[u8],
        callback: impl FnOnce(Option<mojom::Advertisement>),
    ) {
        decode_advertisement(data, callback);
    }

    /// `DecodeFrame`: calls `callback` with `None` if the data is not a valid
    /// frame.
    pub fn decode_frame(&self, data: &[u8], callback: impl FnOnce(Option<mojom::Frame>)) {
        decode_frame(data, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, PendingRemote};
    use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_share_target_types::ShareTargetType;

    const DEVICE_NAME: &str = "deviceName";
    const SALT: [u8; chrome_services_s5::advertisement::SALT_SIZE] =
        [0; chrome_services_s5::advertisement::SALT_SIZE];
    const ENCRYPTED_METADATA_KEY: [u8;
        chrome_services_s5::advertisement::METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE] =
        [0; chrome_services_s5::advertisement::METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE];
    const DEVICE_TYPE: ShareTargetType = ShareTargetType::kPhone;

    /// The `Type_MAX` values of the proto enums: the largest defined values.
    const FILE_METADATA_TYPE_MAX: i32 = 4;
    const TEXT_METADATA_TYPE_MAX: i32 = 4;
    const WIFI_SECURITY_TYPE_MAX: i32 = 3;

    /// A decoder served by a pipe. The queue and the remote must outlive the
    /// decoder, so they are returned with it.
    struct Fixture {
        _queue: TaskQueue,
        _remote: PendingRemote<dyn NearbySharingDecoderInterface>,
        decoder: NearbySharingDecoder,
    }

    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        let (remote, receiver) = pipe::<dyn NearbySharingDecoderInterface>(&queue);
        let decoder = NearbySharingDecoder::new(receiver, || {});
        Fixture {
            _queue: queue,
            _remote: remote,
            decoder,
        }
    }

    fn decode_advertisement(
        decoder: &NearbySharingDecoder,
        data: &[u8],
    ) -> Option<mojom::Advertisement> {
        let mut answer = None;
        decoder.decode_advertisement(data, |advertisement| answer = Some(advertisement));
        answer.expect("the callback runs")
    }

    fn decode_frame(decoder: &NearbySharingDecoder, data: &[u8]) -> Option<mojom::Frame> {
        let mut answer = None;
        decoder.decode_frame(data, |frame| answer = Some(frame));
        answer.expect("the callback runs")
    }

    fn expect_equals(advertisement: &Advertisement, other: &mojom::Advertisement) {
        assert_eq!(advertisement.device_type(), other.device_type);
        assert_eq!(advertisement.device_name(), other.device_name.as_ref());
        assert_eq!(advertisement.salt(), &other.salt);
        assert_eq!(
            advertisement.encrypted_metadata_key(),
            &other.encrypted_metadata_key
        );
    }

    /// Serializes `frame` and returns the data a remote would send.
    fn serialize(frame: &proto::Frame) -> Vec<u8> {
        frame.encode()
    }

    /// Asserts that `frame` is not decoded, through the decoder.
    fn expect_null_frame(decoder: &NearbySharingDecoder, frame: &proto::Frame) {
        assert!(decode_frame(decoder, &serialize(frame)).is_none());
    }

    fn v1_frame(frame_type: proto::V1Frame_FrameType) -> proto::Frame {
        proto::Frame {
            version: Some(proto::Frame_Version::V1),
            v1: Some(proto::V1Frame {
                r#type: Some(frame_type),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn build_response_frame(status: proto::ConnectionResponseFrame_Status) -> proto::Frame {
        let mut frame = v1_frame(proto::V1Frame_FrameType::RESPONSE);
        if let Some(v1) = frame.v1.as_mut() {
            v1.connection_response = Some(proto::ConnectionResponseFrame {
                status: Some(status),
                ..Default::default()
            });
        }
        frame
    }

    fn build_paired_key_result_frame(status: proto::PairedKeyResultFrame_Status) -> proto::Frame {
        let mut frame = v1_frame(proto::V1Frame_FrameType::PAIRED_KEY_RESULT);
        if let Some(v1) = frame.v1.as_mut() {
            v1.paired_key_result = Some(proto::PairedKeyResultFrame {
                status: Some(status),
                ..Default::default()
            });
        }
        frame
    }

    fn expect_response(frame: Option<mojom::Frame>, status: mojom::ConnectionResponseFrame_Status) {
        match frame {
            Some(mojom::Frame::V1(mojom::V1Frame::ConnectionResponse(response))) => {
                assert_eq!(status, response.status)
            }
            other => panic!("expected a connection response, got {other:?}"),
        }
    }

    fn expect_paired_key_result(
        frame: Option<mojom::Frame>,
        status: mojom::PairedKeyResultFrame_Status,
    ) {
        match frame {
            Some(mojom::Frame::V1(mojom::V1Frame::PairedKeyResult(result))) => {
                assert_eq!(status, result.status)
            }
            other => panic!("expected a paired key result, got {other:?}"),
        }
    }

    #[test]
    fn v1_visible_to_everyone_advertisement_decoding() {
        let fixture = fixture();
        let advertisement = Advertisement::new_instance(
            SALT,
            ENCRYPTED_METADATA_KEY,
            DEVICE_TYPE,
            Some(DEVICE_NAME.to_owned()),
        )
        .expect("the name is short enough");
        let v1_endpoint_info = [
            2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 101, 118, 105, 99, 101, 78,
            97, 109, 101,
        ];
        let answer = decode_advertisement(&fixture.decoder, &v1_endpoint_info)
            .expect("the advertisement decodes");
        expect_equals(&advertisement, &answer);
    }

    #[test]
    fn invalid_device_name_advertisement_decoding() {
        let fixture = fixture();
        let v1_endpoint_info = [
            2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 226, 40, 161, 105, 99, 101, 78,
            97, 109, 101,
        ];
        assert!(decode_advertisement(&fixture.decoder, &v1_endpoint_info).is_none());
    }

    #[test]
    fn missing_frame_version_decoding() {
        let fixture = fixture();
        expect_null_frame(&fixture.decoder, &proto::Frame::default());
    }

    #[test]
    fn missing_v1_frame_decoding() {
        let fixture = fixture();
        let frame = proto::Frame {
            version: Some(proto::Frame_Version::V1),
            ..Default::default()
        };
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn v1_frame_missing_type_decoding() {
        let fixture = fixture();
        // The type is not set, so it is the default, which is unknown.
        let frame = proto::Frame {
            version: Some(proto::Frame_Version::V1),
            v1: Some(proto::V1Frame {
                introduction: Some(proto::IntroductionFrame::default()),
                ..Default::default()
            }),
            ..Default::default()
        };
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn v1_frame_missing_introduction_frame_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::INTRODUCTION);
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn introduction_frame_decoding() {
        let fixture = fixture();
        let mut intro = proto::IntroductionFrame::default();

        for i in 0..FILE_METADATA_TYPE_MAX {
            intro.file_metadata.push(proto::FileMetadata {
                name: Some(format!("file {i}")),
                r#type: Some(proto::FileMetadata_Type(i)),
                payload_id: Some(i64::from(i)),
                size: Some(i64::from(i)),
                mime_type: Some(format!("mime {i}")),
                id: Some(i64::from(i)),
                ..Default::default()
            });
        }

        for i in 0..TEXT_METADATA_TYPE_MAX {
            intro.text_metadata.push(proto::TextMetadata {
                text_title: Some(format!("title {i}")),
                r#type: Some(proto::TextMetadata_Type(i)),
                payload_id: Some(i64::from(i)),
                size: Some(i64::from(i)),
                id: Some(i64::from(i)),
                ..Default::default()
            });
        }

        let required_package = "foo package".to_owned();
        intro.required_package = Some(required_package.clone());

        for i in 0..WIFI_SECURITY_TYPE_MAX {
            intro
                .wifi_credentials_metadata
                .push(proto::WifiCredentialsMetadata {
                    ssid: Some(format!("ssid {i}")),
                    security_type: Some(proto::WifiCredentialsMetadata_SecurityType(i)),
                    payload_id: Some(i64::from(i)),
                    id: Some(i64::from(i)),
                    ..Default::default()
                });
        }

        let mut frame = v1_frame(proto::V1Frame_FrameType::INTRODUCTION);
        if let Some(v1) = frame.v1.as_mut() {
            v1.introduction = Some(intro);
        }

        let answer = decode_frame(&fixture.decoder, &serialize(&frame));
        let Some(mojom::Frame::V1(mojom::V1Frame::Introduction(intro))) = answer else {
            panic!("expected an introduction frame");
        };

        assert_eq!(intro.file_metadata.len(), FILE_METADATA_TYPE_MAX as usize);
        for (i, file) in intro.file_metadata.iter().enumerate() {
            let i = i as i32;
            assert_eq!(file.name, format!("file {i}"));
            assert_eq!(
                file.r#type,
                convert_file_metadata_type(proto::FileMetadata_Type(i))
            );
            assert_eq!(file.payload_id, i64::from(i));
            assert_eq!(file.size, u64::try_from(i).expect("non-negative"));
            assert_eq!(file.mime_type, format!("mime {i}"));
            assert_eq!(file.id, i64::from(i));
        }

        assert_eq!(intro.text_metadata.len(), TEXT_METADATA_TYPE_MAX as usize);
        for (i, text) in intro.text_metadata.iter().enumerate() {
            let i = i as i32;
            assert_eq!(text.text_title, format!("title {i}"));
            assert_eq!(
                text.r#type,
                convert_text_metadata_type(proto::TextMetadata_Type(i))
            );
            assert_eq!(text.payload_id, i64::from(i));
            assert_eq!(text.size, u64::try_from(i).expect("non-negative"));
            assert_eq!(text.id, i64::from(i));
        }

        assert_eq!(intro.required_package, Some(required_package));

        assert_eq!(
            intro.wifi_credentials_metadata.len(),
            WIFI_SECURITY_TYPE_MAX as usize
        );
        for (i, wifi) in intro.wifi_credentials_metadata.iter().enumerate() {
            let i = i as i32;
            assert_eq!(wifi.ssid, format!("ssid {i}"));
            assert_eq!(
                wifi.security_type,
                convert_security_type(proto::WifiCredentialsMetadata_SecurityType(i))
            );
            assert_eq!(wifi.payload_id, i64::from(i));
            assert_eq!(wifi.id, i64::from(i));
        }
    }

    #[test]
    fn v1_frame_missing_response_frame_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::RESPONSE);
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn response_frame_decodings() {
        let fixture = fixture();
        let cases = [
            (
                proto::ConnectionResponseFrame_Status::ACCEPT,
                mojom::ConnectionResponseFrame_Status::kAccept,
            ),
            (
                proto::ConnectionResponseFrame_Status::REJECT,
                mojom::ConnectionResponseFrame_Status::kReject,
            ),
            (
                proto::ConnectionResponseFrame_Status::NOT_ENOUGH_SPACE,
                mojom::ConnectionResponseFrame_Status::kNotEnoughSpace,
            ),
            (
                proto::ConnectionResponseFrame_Status::UNSUPPORTED_ATTACHMENT_TYPE,
                mojom::ConnectionResponseFrame_Status::kUnsupportedAttachmentType,
            ),
            (
                proto::ConnectionResponseFrame_Status::TIMED_OUT,
                mojom::ConnectionResponseFrame_Status::kTimedOut,
            ),
            (
                proto::ConnectionResponseFrame_Status::UNKNOWN,
                mojom::ConnectionResponseFrame_Status::kUnknown,
            ),
        ];
        for (proto_status, mojo_status) in cases {
            let frame = build_response_frame(proto_status);
            expect_response(
                decode_frame(&fixture.decoder, &serialize(&frame)),
                mojo_status,
            );
        }
    }

    #[test]
    fn v1_frame_missing_paired_key_encryption_frame_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::PAIRED_KEY_ENCRYPTION);
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn paired_key_encryption_frame_decoding() {
        let fixture = fixture();
        let mut frame = v1_frame(proto::V1Frame_FrameType::PAIRED_KEY_ENCRYPTION);
        if let Some(v1) = frame.v1.as_mut() {
            v1.paired_key_encryption = Some(proto::PairedKeyEncryptionFrame {
                signed_data: Some(b"foo".to_vec()),
                secret_id_hash: Some(b"bar".to_vec()),
                ..Default::default()
            });
        }
        let answer = decode_frame(&fixture.decoder, &serialize(&frame));
        match answer {
            Some(mojom::Frame::V1(mojom::V1Frame::PairedKeyEncryption(encryption))) => {
                assert_eq!(encryption.signed_data, b"foo".to_vec());
                assert_eq!(encryption.secret_id_hash, b"bar".to_vec());
                assert_eq!(encryption.optional_signed_data, None);
            }
            other => panic!("expected a paired key encryption frame, got {other:?}"),
        }
    }

    #[test]
    fn v1_frame_missing_paired_key_result_frame_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::PAIRED_KEY_RESULT);
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn cancel_frame_success_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::CANCEL);
        match decode_frame(&fixture.decoder, &serialize(&frame)) {
            Some(mojom::Frame::V1(mojom::V1Frame::CancelFrame(_))) => {}
            other => panic!("expected a cancel frame, got {other:?}"),
        }
    }

    #[test]
    fn paired_key_result_frame_decodings() {
        let fixture = fixture();
        let cases = [
            (
                proto::PairedKeyResultFrame_Status::SUCCESS,
                mojom::PairedKeyResultFrame_Status::kSuccess,
            ),
            (
                proto::PairedKeyResultFrame_Status::FAIL,
                mojom::PairedKeyResultFrame_Status::kFail,
            ),
            (
                proto::PairedKeyResultFrame_Status::UNABLE,
                mojom::PairedKeyResultFrame_Status::kUnable,
            ),
            (
                proto::PairedKeyResultFrame_Status::UNKNOWN,
                mojom::PairedKeyResultFrame_Status::kUnknown,
            ),
        ];
        for (proto_status, mojo_status) in cases {
            let frame = build_paired_key_result_frame(proto_status);
            expect_paired_key_result(
                decode_frame(&fixture.decoder, &serialize(&frame)),
                mojo_status,
            );
        }
    }

    #[test]
    fn v1_frame_missing_certificate_frame_decoding() {
        let fixture = fixture();
        let frame = v1_frame(proto::V1Frame_FrameType::CERTIFICATE_INFO);
        expect_null_frame(&fixture.decoder, &frame);
    }

    #[test]
    fn certificate_frame_decoding() {
        let fixture = fixture();
        let mut cert_frame = proto::CertificateInfoFrame::default();
        let num_certs = 5;
        let mut certs = Vec::new();
        for i in 0..num_certs {
            let cert = proto::PublicCertificate {
                secret_id: Some(format!("secret id {i}").into_bytes()),
                authenticity_key: Some(format!("auth key {i}").into_bytes()),
                public_key: Some(format!("public key {i}").into_bytes()),
                start_time: Some(25),
                end_time: Some(30),
                encrypted_metadata_bytes: Some(format!("metadata {i}").into_bytes()),
                metadata_encryption_key_tag: Some(format!("tag {i}").into_bytes()),
                ..Default::default()
            };
            cert_frame.public_certificate.push(cert.clone());
            certs.push(cert);
        }
        let mut frame = v1_frame(proto::V1Frame_FrameType::CERTIFICATE_INFO);
        if let Some(v1) = frame.v1.as_mut() {
            v1.certificate_info = Some(cert_frame);
        }

        let answer = decode_frame(&fixture.decoder, &serialize(&frame));
        let Some(mojom::Frame::V1(mojom::V1Frame::CertificateInfo(info))) = answer else {
            panic!("expected a certificate info frame");
        };
        assert_eq!(info.public_certificate.len(), certs.len());
        for (cert, expected) in info.public_certificate.iter().zip(&certs) {
            assert_eq!(cert.secret_id, expected.secret_id());
            assert_eq!(cert.authenticity_key, expected.authenticity_key());
            assert_eq!(cert.public_key, expected.public_key());
            assert_eq!(
                cert.start_time,
                Time::UNIX_EPOCH + TimeDelta::from_millis(expected.start_time())
            );
            assert_eq!(
                cert.end_time,
                Time::UNIX_EPOCH + TimeDelta::from_millis(expected.end_time())
            );
            assert_eq!(
                cert.encrypted_metadata_bytes,
                expected.encrypted_metadata_bytes()
            );
            assert_eq!(
                cert.metadata_encryption_key_tag,
                expected.metadata_encryption_key_tag()
            );
        }
    }
}
