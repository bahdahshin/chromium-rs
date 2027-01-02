// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/patch/public/mojom/file_patcher_mojom_traits.h`.
//!
//! The C++ `mojo::EnumTraits` specialization becomes the struct
//! [`EnumTraitsZucchiniStatus`] with the two functions of the traits.

use chromium_mojom::components::services::patch::public::mojom::file_patcher::ZucchiniStatus;
use components_zucchini_s2::zucchini::status::Code;

/// `mojo::EnumTraits<patch::mojom::ZucchiniStatus, zucchini::status::Code>`.
pub struct EnumTraitsZucchiniStatus;

impl EnumTraitsZucchiniStatus {
    /// `ToMojom`: the mojom status of a Zucchini status code.
    pub fn to_mojom(input: Code) -> ZucchiniStatus {
        match input {
            Code::Success => ZucchiniStatus::kStatusSuccess,
            Code::InvalidParam => ZucchiniStatus::kStatusInvalidParam,
            Code::FileReadError => ZucchiniStatus::kStatusFileReadError,
            Code::FileWriteError => ZucchiniStatus::kStatusFileWriteError,
            Code::PatchReadError => ZucchiniStatus::kStatusPatchReadError,
            Code::PatchWriteError => ZucchiniStatus::kStatusPatchWriteError,
            Code::InvalidOldImage => ZucchiniStatus::kStatusInvalidOldImage,
            Code::InvalidNewImage => ZucchiniStatus::kStatusInvalidNewImage,
            Code::DiskFull => ZucchiniStatus::kStatusDiskFull,
            Code::IoError => ZucchiniStatus::kStatusIoError,
            Code::Fatal => ZucchiniStatus::kStatusFatal,
        }
    }

    /// `FromMojom`: the Zucchini status code of a mojom status.
    pub fn from_mojom(input: ZucchiniStatus) -> Code {
        match input {
            ZucchiniStatus::kStatusSuccess => Code::Success,
            ZucchiniStatus::kStatusInvalidParam => Code::InvalidParam,
            ZucchiniStatus::kStatusFileReadError => Code::FileReadError,
            ZucchiniStatus::kStatusFileWriteError => Code::FileWriteError,
            ZucchiniStatus::kStatusPatchReadError => Code::PatchReadError,
            ZucchiniStatus::kStatusPatchWriteError => Code::PatchWriteError,
            ZucchiniStatus::kStatusInvalidOldImage => Code::InvalidOldImage,
            ZucchiniStatus::kStatusInvalidNewImage => Code::InvalidNewImage,
            ZucchiniStatus::kStatusDiskFull => Code::DiskFull,
            ZucchiniStatus::kStatusIoError => Code::IoError,
            ZucchiniStatus::kStatusFatal => Code::Fatal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_of_every_status() {
        for status in ZucchiniStatus::ALL {
            let code = EnumTraitsZucchiniStatus::from_mojom(*status);
            assert_eq!(EnumTraitsZucchiniStatus::to_mojom(code), *status);
        }
    }

    #[test]
    fn statuses_keep_their_order() {
        assert_eq!(
            EnumTraitsZucchiniStatus::to_mojom(Code::Fatal),
            ZucchiniStatus::kStatusFatal
        );
        assert_eq!(
            EnumTraitsZucchiniStatus::from_mojom(ZucchiniStatus::kStatusDiskFull),
            Code::DiskFull
        );
    }
}
