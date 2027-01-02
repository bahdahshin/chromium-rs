// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/chromebox_for_meetings/public/cpp/appid_util.cc`.
//!
//! Tells whether an app id is one of the hashed ids of the Chromebox for
//! Meetings apps. The id is compared as bytes, as in the C++ `std::string`.

/// The hashed ids of the internal apps, for the Stable, Beta, Alpha and Dev
/// channels. Keep in sync with app_info.ts (go/googlehotrodappids).
const INTERNAL_HOTROD_HASHED_APP_IDS: [&[u8]; 4] = [
    b"4F25792AF1AA7483936DE29C07806F203C7170A0", // Stable
    b"BD8781D757D830FC2E85470A1B6E8A718B7EE0D9", // Beta
    b"4AC2B6C63C6480D150DFDA13E4A5956EB1D0DDBB", // Alpha
    b"81986D4F846CEDDDB962643FA501D1780DD441BB", // Dev
];

/// The hashed ids of the external apps, for the four channels and TestGaia.
/// Keep in sync with app_info.ts (go/hotrodappids).
const EXTERNAL_HOTROD_HASHED_APP_IDS: [&[u8]; 5] = [
    b"E703483CEF33DEC18B4B6DD84B5C776FB9182BDB", // Stable
    b"A3BC37E2148AC4E99BE4B16AF9D42DD1E592BBBE", // Beta
    b"1C93BD3CF875F4A73C0B2A163BB8FBDA8B8B3D80", // Alpha
    b"307E96539209F95A1A8740C713E6998A73657D96", // Dev
    b"A9A9FC0228ADF541F0334F22BEFB8F9C245B21D7", // TestGaia
];

/// `IsInternalHotrodHashedAppId`.
fn is_internal_hotrod_hashed_app_id(app_id: &[u8]) -> bool {
    INTERNAL_HOTROD_HASHED_APP_IDS.contains(&app_id)
}

/// `IsExternalHotrodHashedAppId`.
fn is_external_hotrod_hashed_app_id(app_id: &[u8]) -> bool {
    EXTERNAL_HOTROD_HASHED_APP_IDS.contains(&app_id)
}

/// `chromeos::cfm::IsChromeboxForMeetingsHashedAppId`: true for an internal or
/// an external hashed app id.
pub fn is_chromebox_for_meetings_hashed_app_id(app_id: &[u8]) -> bool {
    is_external_hotrod_hashed_app_id(app_id) || is_internal_hotrod_hashed_app_id(app_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_hashed_app_id_is_true() {
        let hashed_app_id = b"81986D4F846CEDDDB962643FA501D1780DD441BB";
        assert!(is_chromebox_for_meetings_hashed_app_id(hashed_app_id));
    }

    #[test]
    fn external_hashed_app_id_is_true() {
        let hashed_app_id = b"A9A9FC0228ADF541F0334F22BEFB8F9C245B21D7";
        assert!(is_chromebox_for_meetings_hashed_app_id(hashed_app_id));
    }

    #[test]
    fn hashed_app_id_is_false() {
        let hashed_app_id = b"FAKE_APP_ID";
        assert!(!is_chromebox_for_meetings_hashed_app_id(hashed_app_id));
    }

    #[test]
    fn lowercase_hashed_app_id_is_false() {
        let hashed_app_id = b"81986d4f846cedddb962643fa501d1780dd441bb";
        assert!(!is_chromebox_for_meetings_hashed_app_id(hashed_app_id));
    }
}
