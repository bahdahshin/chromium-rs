// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d_status.h`: the status codes of the D3D
//! video decoders, and the `D3DStatus` type.
//!
//! The C++ `OnCreateFrom` gets an `HRESULT`, and calls
//! `logging::SystemErrorCodeToString` on it. That function is in no crate, so
//! the caller passes the message in [`HResultData::system_message`].

use media_base_s4::status::{
    OnCreateFrom, StatusCodeType, StatusCodes, TypedStatus, TypedStatusTraits,
};

/// `D3DStatusCode`. The values are the C++ ones, and 25 is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum D3DStatusCode {
    Ok = 0,
    FailedToGetAngleDevice = 1,
    UnsupportedFeatureLevel = 2,
    FailedToGetVideoDevice = 3,
    FailedToGetDeviceContext = 4,
    FailedToInitializeGpuProcess = 5,
    DecoderFailedDecode = 6,
    DecoderUnsupportedProfile = 7,
    DecoderUnsupportedCodec = 8,
    DecoderUnsupportedConfig = 9,
    DecoderCreationFailed = 10,
    MakeContextCurrentFailed = 11,
    CreateTextureSelectorFailed = 12,
    QueryId3d11MultithreadFailed = 13,
    GetDecoderConfigCountFailed = 14,
    GetDecoderConfigFailed = 15,
    ProcessTextureFailed = 16,
    UnsupportedTextureFormatForBind = 17,
    CreateDecoderOutputViewFailed = 18,
    AllocateTextureForCopyingWrapperFailed = 19,
    CreateDecoderOutputTextureFailed = 20,
    CreateVideoProcessorInputViewFailed = 21,
    VideoProcessorBltFailed = 22,
    CreateVideoProcessorOutputViewFailed = 23,
    CreateVideoProcessorFailed = 24,
    AcceleratorFlushFailed = 26,
    TryAgainNotSupported = 27,
    CryptoConfigFailed = 28,
    DecoderBeginFrameFailed = 29,
    GetPicParamBufferFailed = 30,
    ReleasePicParamBufferFailed = 31,
    GetBitstreamBufferFailed = 32,
    ReleaseBitstreamBufferFailed = 33,
    GetSliceControlBufferFailed = 34,
    ReleaseSliceControlBufferFailed = 35,
    DecoderEndFrameFailed = 36,
    SubmitDecoderBuffersFailed = 37,
    GetQuantBufferFailed = 38,
    ReleaseQuantBufferFailed = 39,
    BitstreamBufferSliceTooBig = 40,
    CreateSharedImageFailed = 41,
    GetKeyedMutexFailed = 42,
    AcquireKeyedMutexFailed = 43,
    ReleaseKeyedMutexFailed = 44,
    CreateSharedHandleFailed = 45,
    ProduceVideoDecodeImageRepresentationFailed = 46,
    VideoDecodeImageRepresentationBeginScopedWriteAccessFailed = 47,
    GetCommandBufferHelperFailed = 48,
    DecoderGetCreationParametersFailed = 49,
    GetDeviceFailed = 50,
    CreateFenceFailed = 51,
    FenceSignalFailed = 52,
    WaitForFenceFailed = 53,
}

/// Every code of `D3DStatusCode`, in value order.
const ALL_CODES: [D3DStatusCode; 53] = [
    D3DStatusCode::Ok,
    D3DStatusCode::FailedToGetAngleDevice,
    D3DStatusCode::UnsupportedFeatureLevel,
    D3DStatusCode::FailedToGetVideoDevice,
    D3DStatusCode::FailedToGetDeviceContext,
    D3DStatusCode::FailedToInitializeGpuProcess,
    D3DStatusCode::DecoderFailedDecode,
    D3DStatusCode::DecoderUnsupportedProfile,
    D3DStatusCode::DecoderUnsupportedCodec,
    D3DStatusCode::DecoderUnsupportedConfig,
    D3DStatusCode::DecoderCreationFailed,
    D3DStatusCode::MakeContextCurrentFailed,
    D3DStatusCode::CreateTextureSelectorFailed,
    D3DStatusCode::QueryId3d11MultithreadFailed,
    D3DStatusCode::GetDecoderConfigCountFailed,
    D3DStatusCode::GetDecoderConfigFailed,
    D3DStatusCode::ProcessTextureFailed,
    D3DStatusCode::UnsupportedTextureFormatForBind,
    D3DStatusCode::CreateDecoderOutputViewFailed,
    D3DStatusCode::AllocateTextureForCopyingWrapperFailed,
    D3DStatusCode::CreateDecoderOutputTextureFailed,
    D3DStatusCode::CreateVideoProcessorInputViewFailed,
    D3DStatusCode::VideoProcessorBltFailed,
    D3DStatusCode::CreateVideoProcessorOutputViewFailed,
    D3DStatusCode::CreateVideoProcessorFailed,
    D3DStatusCode::AcceleratorFlushFailed,
    D3DStatusCode::TryAgainNotSupported,
    D3DStatusCode::CryptoConfigFailed,
    D3DStatusCode::DecoderBeginFrameFailed,
    D3DStatusCode::GetPicParamBufferFailed,
    D3DStatusCode::ReleasePicParamBufferFailed,
    D3DStatusCode::GetBitstreamBufferFailed,
    D3DStatusCode::ReleaseBitstreamBufferFailed,
    D3DStatusCode::GetSliceControlBufferFailed,
    D3DStatusCode::ReleaseSliceControlBufferFailed,
    D3DStatusCode::DecoderEndFrameFailed,
    D3DStatusCode::SubmitDecoderBuffersFailed,
    D3DStatusCode::GetQuantBufferFailed,
    D3DStatusCode::ReleaseQuantBufferFailed,
    D3DStatusCode::BitstreamBufferSliceTooBig,
    D3DStatusCode::CreateSharedImageFailed,
    D3DStatusCode::GetKeyedMutexFailed,
    D3DStatusCode::AcquireKeyedMutexFailed,
    D3DStatusCode::ReleaseKeyedMutexFailed,
    D3DStatusCode::CreateSharedHandleFailed,
    D3DStatusCode::ProduceVideoDecodeImageRepresentationFailed,
    D3DStatusCode::VideoDecodeImageRepresentationBeginScopedWriteAccessFailed,
    D3DStatusCode::GetCommandBufferHelperFailed,
    D3DStatusCode::DecoderGetCreationParametersFailed,
    D3DStatusCode::GetDeviceFailed,
    D3DStatusCode::CreateFenceFailed,
    D3DStatusCode::FenceSignalFailed,
    D3DStatusCode::WaitForFenceFailed,
];

impl StatusCodes for D3DStatusCode {
    fn to_status_code(self) -> StatusCodeType {
        self as StatusCodeType
    }

    fn from_status_code(value: StatusCodeType) -> Option<Self> {
        ALL_CODES
            .iter()
            .copied()
            .find(|code| *code as StatusCodeType == value)
    }
}

/// `D3DStatusTraits`: the traits of `D3DStatus`.
pub struct D3DStatusTraits;

impl TypedStatusTraits for D3DStatusTraits {
    type Codes = D3DStatusCode;

    /// `D3DStatusTraits::Group`.
    fn group() -> &'static str {
        "D3DStatus"
    }

    fn ok_enum_value() -> Option<D3DStatusCode> {
        Some(D3DStatusCode::Ok)
    }
}

/// The data that `D3DStatusTraits::OnCreateFrom` takes. The C++ takes an
/// `HRESULT`, which is a 32 bit signed value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HResultData {
    /// The `HRESULT`.
    pub hresult: i32,
    /// `logging::SystemErrorCodeToString(hresult)`, as bytes. The caller
    /// produces it, since the function is not in any crate.
    pub system_message: Vec<u8>,
}

impl OnCreateFrom<HResultData> for D3DStatusTraits {
    /// `D3DStatusTraits::OnCreateFrom`.
    fn on_create_from(status: &mut TypedStatus<Self>, data: &HResultData) {
        // Store it as a string for easy human consumption. The C++ streams the
        // HRESULT in hex, and a `long` prints its bits as unsigned.
        status.set_data("hresult", format!("{:x}", data.hresult as u32));

        // Store it as an integer for easy machine consumption.
        status.set_data("hresult_raw", data.hresult);

        // Store the system error that might have been generated, if it's an
        // allowable string. `IsStringUTF8AllowingNoncharacters` accepts any
        // UTF-8, noncharacters included.
        if let Ok(sys_err) = std::str::from_utf8(&data.system_message) {
            status.set_data("hresult_msg", sys_err.to_string());
        }
    }
}

/// `D3DStatus`.
pub type D3DStatus = TypedStatus<D3DStatusTraits>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_and_ok_value() {
        assert_eq!(D3DStatusTraits::group(), "D3DStatus");
        assert_eq!(D3DStatusTraits::ok_enum_value(), Some(D3DStatusCode::Ok));
    }

    #[test]
    fn code_values_round_trip() {
        for code in ALL_CODES {
            assert_eq!(
                D3DStatusCode::from_status_code(code.to_status_code()),
                Some(code)
            );
        }
        assert_eq!(D3DStatusCode::from_status_code(25), None);
        assert_eq!(D3DStatusCode::from_status_code(54), None);
        assert_eq!(D3DStatusCode::WaitForFenceFailed.to_status_code(), 53);
    }
}
