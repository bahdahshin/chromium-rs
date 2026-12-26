// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/cable/fido_ble_uuids.h` and `.cc`: the UUIDs of the FIDO GATT
//! service and of the caBLE advertisements.

/// `kFidoServiceUUID`: the FIDO service, 0xFFFD in the long form.
pub const FIDO_SERVICE_UUID: &str = "0000fffd-0000-1000-8000-00805f9b34fb";
/// `kFidoControlPointUUID`.
pub const FIDO_CONTROL_POINT_UUID: &str = "f1d0fff1-deaa-ecee-b42f-c9ba7ed623bb";
/// `kFidoStatusUUID`.
pub const FIDO_STATUS_UUID: &str = "f1d0fff2-deaa-ecee-b42f-c9ba7ed623bb";
/// `kFidoControlPointLengthUUID`.
pub const FIDO_CONTROL_POINT_LENGTH_UUID: &str = "f1d0fff3-deaa-ecee-b42f-c9ba7ed623bb";
/// `kFidoServiceRevisionUUID`: 0x2A28 in the long form.
pub const FIDO_SERVICE_REVISION_UUID: &str = "00002a28-0000-1000-8000-00805f9b34fb";
/// `kFidoServiceRevisionBitfieldUUID`.
pub const FIDO_SERVICE_REVISION_BITFIELD_UUID: &str = "f1d0fff4-deaa-ecee-b42f-c9ba7ed623bb";
/// `kGoogleCableUUID128`: the 16-bit UUID allocated to Google for caBLE.
pub const GOOGLE_CABLE_UUID128: &str = "0000fde2-0000-1000-8000-00805f9b34fb";
/// `kGoogleCableUUID16`: the 16-bit version of `GOOGLE_CABLE_UUID128`.
pub const GOOGLE_CABLE_UUID16: &str = "fde2";
/// `kGoogleCableUUID`: the binary form of `GOOGLE_CABLE_UUID128`.
pub const GOOGLE_CABLE_UUID: [u8; 16] = [
    0x00, 0x00, 0xfd, 0xe2, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0x80, 0x5f, 0x9b, 0x34, 0xfb,
];
/// `kFIDOCableUUID128`: the 16-bit UUID assigned to FIDO for caBLEv2.
pub const FIDO_CABLE_UUID128: &str = "0000fff9-0000-1000-8000-00805f9b34fb";
/// `kFIDOCableUUID`: the binary form of `FIDO_CABLE_UUID128`.
pub const FIDO_CABLE_UUID: [u8; 16] = [
    0x00, 0x00, 0xff, 0xf9, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0x80, 0x5f, 0x9b, 0x34, 0xfb,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_uuids_match_their_text_forms() {
        // The 16-byte forms are the text forms without the dashes.
        let google: String = GOOGLE_CABLE_UUID
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(google, "0000fde200001000800000805f9b34fb");
        let fido: String = FIDO_CABLE_UUID.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(fido, "0000fff900001000800000805f9b34fb");
    }
}
