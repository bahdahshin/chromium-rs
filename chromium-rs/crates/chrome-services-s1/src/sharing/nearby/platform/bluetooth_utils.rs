// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bluetooth_utils.{h,cc}`.

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use super::Uuid;

/// `BluetoothUuidToNearbyUuid`: the 16 bytes of the Bluetooth UUID, big-endian,
/// split into two halves. A byte that is missing (an invalid UUID has no bytes)
/// is read as zero.
pub fn bluetooth_uuid_to_nearby_uuid(bluetooth_service_uuid: &BluetoothUuid) -> Uuid {
    let uint_bytes = bluetooth_service_uuid.get_bytes();
    let byte = |index: usize| u64::from(uint_bytes.get(index).copied().unwrap_or(0));
    let mut most_sig_bits: u64 = 0;
    let mut least_sig_bits: u64 = 0;
    for i in 0..8 {
        most_sig_bits |= byte(i) << ((7 - i) * 8);
        least_sig_bits |= byte(i + 8) << ((7 - i) * 8);
    }
    Uuid {
        most_sig_bits,
        least_sig_bits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_conversion_successful() {
        let bt_uuid = BluetoothUuid::new("12345678-1234-5678-9abc-def123456789");
        assert!(bt_uuid.is_valid());
        let nearby_uuid = bluetooth_uuid_to_nearby_uuid(&bt_uuid);
        assert_eq!(nearby_uuid.most_sig_bits, 0x1234_5678_1234_5678);
        assert_eq!(nearby_uuid.least_sig_bits, 0x9abc_def1_2345_6789);
        // The C++ test compares the UUID with one built from the string form.
        let text = format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            nearby_uuid.most_sig_bits >> 32,
            (nearby_uuid.most_sig_bits >> 16) & 0xffff,
            nearby_uuid.most_sig_bits & 0xffff,
            nearby_uuid.least_sig_bits >> 48,
            nearby_uuid.least_sig_bits & 0xffff_ffff_ffff,
        );
        assert_eq!(bt_uuid, BluetoothUuid::new(text));
    }
}
