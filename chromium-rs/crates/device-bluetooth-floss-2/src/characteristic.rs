// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `bluetooth_gatt_characteristic_floss.{h,cc}`.
//!
//! Converts properties and permissions between Floss's bit values and the
//! `device` component's bit values. The Floss values come from the core
//! specification (table 3.5 in Core 5.3).

// Floss property bits, `floss::GattCharacteristic::Property`.
pub const GATT_CHAR_PROP_BIT_BROADCAST: u8 = 1 << 0;
pub const GATT_CHAR_PROP_BIT_READ: u8 = 1 << 1;
pub const GATT_CHAR_PROP_BIT_WRITE_NR: u8 = 1 << 2;
pub const GATT_CHAR_PROP_BIT_WRITE: u8 = 1 << 3;
pub const GATT_CHAR_PROP_BIT_NOTIFY: u8 = 1 << 4;
pub const GATT_CHAR_PROP_BIT_INDICATE: u8 = 1 << 5;
pub const GATT_CHAR_PROP_BIT_AUTH: u8 = 1 << 6;
pub const GATT_CHAR_PROP_BIT_EXT_PROP: u8 = 1 << 7;

// Floss permission bits, `floss::GattCharacteristic::Permission`.
pub const GATT_PERM_READ: u16 = 1 << 0;
pub const GATT_PERM_READ_ENCRYPTED: u16 = 1 << 1;
pub const GATT_PERM_READ_ENC_MITM: u16 = 1 << 2;
pub const GATT_PERM_WRITE: u16 = 1 << 4;
pub const GATT_PERM_WRITE_ENCRYPTED: u16 = 1 << 5;
pub const GATT_PERM_WRITE_ENC_MITM: u16 = 1 << 6;
pub const GATT_PERM_WRITE_SIGNED: u16 = 1 << 7;
pub const GATT_PERM_WRITE_SIGNED_MITM: u16 = 1 << 8;

// `device::BluetoothGattCharacteristic::Properties` bits.
pub const PROPERTY_NONE: u16 = 0;
pub const PROPERTY_BROADCAST: u16 = 1 << 0;
pub const PROPERTY_READ: u16 = 1 << 1;
pub const PROPERTY_WRITE_WITHOUT_RESPONSE: u16 = 1 << 2;
pub const PROPERTY_WRITE: u16 = 1 << 3;
pub const PROPERTY_NOTIFY: u16 = 1 << 4;
pub const PROPERTY_INDICATE: u16 = 1 << 5;
pub const PROPERTY_AUTHENTICATED_SIGNED_WRITES: u16 = 1 << 6;
pub const PROPERTY_EXTENDED_PROPERTIES: u16 = 1 << 7;
pub const PROPERTY_READ_ENCRYPTED: u16 = 1 << 10;
pub const PROPERTY_WRITE_ENCRYPTED: u16 = 1 << 11;
pub const PROPERTY_READ_ENCRYPTED_AUTHENTICATED: u16 = 1 << 12;
pub const PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED: u16 = 1 << 13;

// `device::BluetoothGattCharacteristic::Permissions` bits.
pub const PERMISSION_NONE: u16 = 0;
pub const PERMISSION_READ: u16 = 1 << 0;
pub const PERMISSION_WRITE: u16 = 1 << 1;
pub const PERMISSION_READ_ENCRYPTED: u16 = 1 << 2;
pub const PERMISSION_WRITE_ENCRYPTED: u16 = 1 << 3;
pub const PERMISSION_READ_ENCRYPTED_AUTHENTICATED: u16 = 1 << 4;
pub const PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED: u16 = 1 << 5;

/// Pairs of (Floss permission bit, device permission bit), in the C++ order.
/// The order decides nothing, since each bit is tested on its own.
///
/// `GATT_PERM_WRITE_SIGNED` is not listed. It only affects properties, see
/// [`convert_props_and_perms_from_floss`]. Two Floss bits map to the same
/// device bit (`WRITE_SIGNED_MITM` and `WRITE_ENC_MITM`), so the reverse
/// conversion sets both.
const PERMISSION_MAPPING: [(u16, u16); 7] = [
    (GATT_PERM_READ, PERMISSION_READ),
    (GATT_PERM_READ_ENCRYPTED, PERMISSION_READ_ENCRYPTED),
    (
        GATT_PERM_READ_ENC_MITM,
        PERMISSION_READ_ENCRYPTED_AUTHENTICATED,
    ),
    (GATT_PERM_WRITE, PERMISSION_WRITE),
    (GATT_PERM_WRITE_ENCRYPTED, PERMISSION_WRITE_ENCRYPTED),
    (
        GATT_PERM_WRITE_ENC_MITM,
        PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED,
    ),
    (
        GATT_PERM_WRITE_SIGNED_MITM,
        PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED,
    ),
];

/// Pairs of (Floss property bit, device property bit).
const PROPERTY_MAPPING: [(u8, u16); 8] = [
    (GATT_CHAR_PROP_BIT_BROADCAST, PROPERTY_BROADCAST),
    (GATT_CHAR_PROP_BIT_READ, PROPERTY_READ),
    (GATT_CHAR_PROP_BIT_WRITE_NR, PROPERTY_WRITE_WITHOUT_RESPONSE),
    (GATT_CHAR_PROP_BIT_WRITE, PROPERTY_WRITE),
    (GATT_CHAR_PROP_BIT_NOTIFY, PROPERTY_NOTIFY),
    (GATT_CHAR_PROP_BIT_INDICATE, PROPERTY_INDICATE),
    (
        GATT_CHAR_PROP_BIT_AUTH,
        PROPERTY_AUTHENTICATED_SIGNED_WRITES,
    ),
    (GATT_CHAR_PROP_BIT_EXT_PROP, PROPERTY_EXTENDED_PROPERTIES),
];

fn convert_permissions_from_floss(permissions: u16) -> u16 {
    let mut result = PERMISSION_NONE;
    for (floss, device) in PERMISSION_MAPPING {
        if permissions & floss != 0 {
            result |= device;
        }
    }
    result
}

fn convert_permissions_to_floss(permissions: u16) -> u16 {
    let mut result = 0;
    for (floss, device) in PERMISSION_MAPPING {
        if permissions & device != 0 {
            result |= floss;
        }
    }
    result
}

fn convert_properties_from_floss(properties: u8) -> u16 {
    let mut result = PROPERTY_NONE;
    for (floss, device) in PROPERTY_MAPPING {
        if properties & floss != 0 {
            result |= device;
        }
    }
    result
}

fn convert_properties_to_floss(properties: u16) -> u8 {
    let mut result = 0;
    for (floss, device) in PROPERTY_MAPPING {
        if properties & device != 0 {
            result |= floss;
        }
    }
    result
}

/// Converts Floss properties and permissions to the `device` representation.
///
/// Returns `(properties, permissions)`. The device properties carry some
/// encryption and signing bits that come from the permissions, because the
/// device component stores more than the spec's eight property bits.
pub fn convert_props_and_perms_from_floss(properties: u8, permissions: u16) -> (u16, u16) {
    let out_permissions = convert_permissions_from_floss(permissions);
    let mut out_properties = convert_properties_from_floss(properties);

    // Encryption properties come from permissions. The MITM bit wins over the
    // plain encrypted bit, so only one of the two is set.
    if permissions & GATT_PERM_READ_ENC_MITM != 0 {
        out_properties |= PROPERTY_READ_ENCRYPTED_AUTHENTICATED;
    } else if permissions & GATT_PERM_READ_ENCRYPTED != 0 {
        out_properties |= PROPERTY_READ_ENCRYPTED;
    }
    if permissions & GATT_PERM_WRITE_ENC_MITM != 0 {
        out_properties |= PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED;
    } else if permissions & GATT_PERM_WRITE_ENCRYPTED != 0 {
        out_properties |= PROPERTY_WRITE_ENCRYPTED;
    }

    // Either signed permission gives signed writes.
    if permissions & (GATT_PERM_WRITE_SIGNED | GATT_PERM_WRITE_SIGNED_MITM) != 0 {
        out_properties |= PROPERTY_AUTHENTICATED_SIGNED_WRITES;
    }

    (out_properties, out_permissions)
}

/// Converts `device` properties and permissions to the Floss representation.
///
/// Returns `(properties, permissions)`. Bits with no Floss equivalent are
/// dropped, so the result does not always convert back to the input.
pub fn convert_props_and_perms_to_floss(properties: u16, permissions: u16) -> (u8, u16) {
    (
        convert_properties_to_floss(properties),
        convert_permissions_to_floss(permissions),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_write_props_from_floss() {
        // Read (2) and write (8) with no permissions.
        let (props, perms) = convert_props_and_perms_from_floss(0b0000_1010, 0);
        assert_eq!(props, PROPERTY_READ | PROPERTY_WRITE);
        assert_eq!(perms, PERMISSION_NONE);
    }

    #[test]
    fn all_floss_property_bits_map() {
        let (props, _) = convert_props_and_perms_from_floss(0xff, 0);
        assert_eq!(
            props,
            PROPERTY_BROADCAST
                | PROPERTY_READ
                | PROPERTY_WRITE_WITHOUT_RESPONSE
                | PROPERTY_WRITE
                | PROPERTY_NOTIFY
                | PROPERTY_INDICATE
                | PROPERTY_AUTHENTICATED_SIGNED_WRITES
                | PROPERTY_EXTENDED_PROPERTIES
        );
    }

    #[test]
    fn read_mitm_wins_over_read_encrypted() {
        let perms = GATT_PERM_READ_ENCRYPTED | GATT_PERM_READ_ENC_MITM;
        let (props, out_perms) = convert_props_and_perms_from_floss(0, perms);
        assert_eq!(props, PROPERTY_READ_ENCRYPTED_AUTHENTICATED);
        assert_eq!(
            out_perms,
            PERMISSION_READ_ENCRYPTED | PERMISSION_READ_ENCRYPTED_AUTHENTICATED
        );
    }

    #[test]
    fn read_encrypted_alone_sets_encrypted_property() {
        let (props, perms) = convert_props_and_perms_from_floss(0, GATT_PERM_READ_ENCRYPTED);
        assert_eq!(props, PROPERTY_READ_ENCRYPTED);
        assert_eq!(perms, PERMISSION_READ_ENCRYPTED);
    }

    #[test]
    fn write_mitm_wins_over_write_encrypted() {
        let perms = GATT_PERM_WRITE_ENCRYPTED | GATT_PERM_WRITE_ENC_MITM;
        let (props, _) = convert_props_and_perms_from_floss(0, perms);
        assert_eq!(props, PROPERTY_WRITE_ENCRYPTED_AUTHENTICATED);
    }

    #[test]
    fn write_encrypted_alone_sets_encrypted_property() {
        let (props, perms) = convert_props_and_perms_from_floss(0, GATT_PERM_WRITE_ENCRYPTED);
        assert_eq!(props, PROPERTY_WRITE_ENCRYPTED);
        assert_eq!(perms, PERMISSION_WRITE_ENCRYPTED);
    }

    #[test]
    fn write_signed_only_sets_signed_writes_property_not_permission() {
        // GATT_PERM_WRITE_SIGNED has no permission mapping, only a property.
        let (props, perms) = convert_props_and_perms_from_floss(0, GATT_PERM_WRITE_SIGNED);
        assert_eq!(props, PROPERTY_AUTHENTICATED_SIGNED_WRITES);
        assert_eq!(perms, PERMISSION_NONE);
    }

    #[test]
    fn write_signed_mitm_sets_signed_writes_and_permission() {
        let (props, perms) = convert_props_and_perms_from_floss(0, GATT_PERM_WRITE_SIGNED_MITM);
        assert_eq!(props, PROPERTY_AUTHENTICATED_SIGNED_WRITES);
        assert_eq!(perms, PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED);
    }

    #[test]
    fn to_floss_sets_both_mitm_bits_for_one_device_bit() {
        // The device bit PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED maps back to
        // both Floss MITM bits.
        let (props, perms) =
            convert_props_and_perms_to_floss(0, PERMISSION_WRITE_ENCRYPTED_AUTHENTICATED);
        assert_eq!(props, 0);
        assert_eq!(
            perms,
            GATT_PERM_WRITE_ENC_MITM | GATT_PERM_WRITE_SIGNED_MITM
        );
    }

    #[test]
    fn to_floss_properties_and_read_permission() {
        let (props, perms) = convert_props_and_perms_to_floss(
            PROPERTY_READ | PROPERTY_NOTIFY | PROPERTY_EXTENDED_PROPERTIES,
            PERMISSION_READ,
        );
        assert_eq!(
            props,
            GATT_CHAR_PROP_BIT_READ | GATT_CHAR_PROP_BIT_NOTIFY | GATT_CHAR_PROP_BIT_EXT_PROP
        );
        assert_eq!(perms, GATT_PERM_READ);
    }

    #[test]
    fn device_only_bits_are_dropped_going_to_floss() {
        // PROPERTY_RELIABLE_WRITE (1 << 8) and PROPERTY_READ_ENCRYPTED have
        // no Floss property bit, so they are dropped.
        const PROPERTY_RELIABLE_WRITE: u16 = 1 << 8;
        let (props, perms) = convert_props_and_perms_to_floss(
            PROPERTY_RELIABLE_WRITE | PROPERTY_READ_ENCRYPTED,
            PERMISSION_READ_ENCRYPTED,
        );
        assert_eq!(props, 0);
        assert_eq!(perms, GATT_PERM_READ_ENCRYPTED);
    }
}
