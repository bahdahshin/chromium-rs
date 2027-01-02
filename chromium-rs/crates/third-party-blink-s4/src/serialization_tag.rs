// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/bindings/core/v8/serialization/serialization_tag.h`.
//!
//! The tags are the bytes of the structured-clone format. Their values are
//! the values of the C++ enum, and are kept exactly.

/// A tag of the serialized script value. Each tag is followed by its data, as
/// described in the C++ header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SerializationTag {
    MessagePortTag = b'M',
    MojoHandleTag = b'h',
    BlobTag = b'b',
    BlobIndexTag = b'i',
    FileTag = b'f',
    FileIndexTag = b'e',
    DomFileSystemTag = b'd',
    FileSystemFileHandleTag = b'n',
    FileSystemDirectoryHandleTag = b'N',
    FileListTag = b'l',
    FileListIndexTag = b'L',
    ImageDataTag = b'#',
    ImageBitmapTag = b'g',
    ImageBitmapTransferTag = b'G',
    ElementImageTransferTag = b'J',
    OffscreenCanvasTransferTag = b'H',
    ReadableStreamTransferTag = b'r',
    TransformStreamTransferTag = b'm',
    WritableStreamTransferTag = b'w',
    MediaStreamTrack = b's',
    DomPointTag = b'Q',
    DomPointReadOnlyTag = b'W',
    DomRectTag = b'E',
    DomRectReadOnlyTag = b'R',
    DomQuadTag = b'T',
    DomMatrixTag = b'Y',
    DomMatrixReadOnlyTag = b'U',
    DomMatrix2DTag = b'I',
    DomMatrix2DReadOnlyTag = b'O',
    CryptoKeyTag = b'K',
    RtcCertificateTag = b'k',
    RtcEncodedAudioFrameTag = b'A',
    RtcEncodedVideoFrameTag = b'V',
    RtcDataChannel = b'p',
    AudioDataTag = b'a',
    VideoFrameTag = b'v',
    EncodedAudioChunkTag = b'y',
    EncodedVideoChunkTag = b'z',
    CropTargetTag = b'c',
    RestrictionTargetTag = b'D',
    MediaSourceHandleTag = b'S',
    /// Used by the Shape Detection API between M71 and M81 only.
    DeprecatedDetectedBarcodeTag = b'B',
    /// Used by the Shape Detection API between M71 and M81 only.
    DeprecatedDetectedFaceTag = b'F',
    /// Used by the Shape Detection API between M71 and M81 only.
    DeprecatedDetectedTextTag = b't',
    FencedFrameConfigTag = b'C',
    DomExceptionTag = b'x',
    QuotaExceededErrorTag = b'q',
    WebTransportErrorTag = b'P',
    ToolExecutionErrorTag = b'X',
    /// `offset:uint64_t` (fixed width, network order) from the buffer start,
    /// then `size:uint32_t` (fixed width, network order).
    TrailerOffsetTag = 0xFE,
    /// `version:uint32_t`: the file version.
    VersionTag = 0xFF,
    /// Tags used in trailers.
    TrailerRequiresInterfacesTag = 0xA0,
}

/// The version of the format of a WebTransport error.
pub const WEB_TRANSPORT_ERROR_FORMAT_VERSION: u32 = 1;

/// The source of a WebTransport error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum WebTransportErrorSourceTag {
    Stream = 0,
    Session = 1,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_values() {
        assert_eq!(SerializationTag::MessagePortTag as u8, 0x4D);
        assert_eq!(SerializationTag::VersionTag as u8, 0xFF);
        assert_eq!(SerializationTag::TrailerOffsetTag as u8, 0xFE);
        assert_eq!(SerializationTag::TrailerRequiresInterfacesTag as u8, 0xA0);
        assert_eq!(SerializationTag::DomExceptionTag as u8, b'x');
        assert_eq!(WebTransportErrorSourceTag::Session as u32, 1);
        assert_eq!(WEB_TRANSPORT_ERROR_FORMAT_VERSION, 1);
    }
}
